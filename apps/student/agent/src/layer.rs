//! Lesson layer: applied by the owner of the lesson, removed by itself (2.5, F.2).

use crate::app::{App, Inner};
use crate::commands::{blocking, data, empty, owned_lesson, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::ops::Via;
use crate::state::{load_or_mark_bad, state_file};
use crate::templates;
use linor_core::consts::POLICY_LESSON_FILE;
use linor_core::policy::{effective, StoredLayer};
use linor_core::proto::{ErrCode, HelperMsg, LayerApplyArgs, LayerApplyData};
use linor_core::state::{read_json_opt, NewFile};
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

fn remove_file(path: &Path) {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => tracing::error!("{}: {e}", path.display()),
        _ => {}
    }
}

/// Only a sticky layer that has not ended survives a restart.
pub fn load_layer(data_dir: &Path, now_ms: i64) -> Option<StoredLayer> {
    let path = state_file(data_dir, POLICY_LESSON_FILE);
    let stored = load_or_mark_bad(&path, |path| Ok(read_json_opt::<StoredLayer>(path)?))?;
    if stored.layer.sticky && now_ms < stored.until_ms && stored.layer.validate().is_ok() {
        return Some(stored);
    }
    remove_file(&path);
    None
}

pub async fn apply(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    let args: LayerApplyArgs = parse(args)?;
    if args.layer.is_some() == args.template_id.is_some() {
        return Err(CmdError::new(
            ErrCode::BadRequest,
            "exactly one of layer and template_id is required",
        ));
    }
    if args.layer.is_some() && ctx.via == Via::Net {
        return Err(CmdError::new(
            ErrCode::LanOnly,
            "over the internet only a saved template can be applied",
        ));
    }
    let (app, ctx) = (app.clone(), ctx.clone());
    let done = blocking(move || Ok::<_, String>(store(&app, &ctx, args))).await??;
    data(&done)
}

fn store(app: &App, ctx: &ConnCtx, args: LayerApplyArgs) -> Result<LayerApplyData, CmdError> {
    let mut layer = match (args.layer, args.template_id) {
        (Some(layer), _) => layer,
        (None, Some(id)) => templates::layer_of(app, id, &ctx.peer_pk)?,
        (None, None) => return Err(CmdError::new(ErrCode::BadRequest, "layer")),
    };
    if let Some(left) = args.duration_ms {
        layer.duration_ms = layer.duration_ms.min(left);
    }
    layer
        .validate()
        .map_err(|e| CmdError::new(ErrCode::BadRequest, e.0))?;

    let owned = |inner: &mut Inner| {
        owned_lesson(app, inner, ctx, "guard.lesson.apply").map(|lesson| lesson.lesson_id)
    };
    let lesson_id = owned(&mut app.inner())?;
    let policy = app
        .guard
        .policy()
        .ok_or_else(|| CmdError::new(ErrCode::NotFound, "no_policy"))?;
    let applied_ms = app.clock.now_ms();
    let until_ms = applied_ms.saturating_add(layer.duration_ms);
    let effective = effective(&policy.base, &layer);
    let stored = StoredLayer {
        layer,
        owner_pk: ctx.peer_pk.clone(),
        owner_name: ctx.holder_name.clone(),
        lesson_id,
        template_id: args.template_id,
        applied_ms,
        until_ms,
    };
    let bytes = serde_json::to_vec(&stored).map_err(CmdError::internal)?;
    // A slow disk must not hold the lock.
    let file = NewFile::write(&state_file(&app.cfg.data_dir, POLICY_LESSON_FILE), &bytes)
        .map_err(CmdError::internal)?;
    // From here the lock is held to the end: a lesson that ends meanwhile must not leave its
    // layer.
    let mut inner = app.inner();
    if owned(&mut inner)? != lesson_id {
        return Err(CmdError::new(ErrCode::NotOwner, "another lesson"));
    }
    file.replace().map_err(CmdError::internal)?;
    inner.layer_until = Some(Instant::now() + stored.left(applied_ms));
    let sticky = stored.layer.sticky;
    let before = app.guard.layer().is_some_and(|l| l.layer.sticky);
    app.guard.set_layer(Some(stored));
    if sticky != before {
        app.helper.send(HelperMsg::ClipboardGuard { on: sticky });
        app.ensure.notify_one();
    }
    let detail = json!({"template_id": args.template_id, "by": ctx.holder_name});
    app.db.log_event("layer_on", None, Some(&detail));
    app.flush.notify_one();
    app.changed();
    Ok(LayerApplyData {
        until_ms,
        effective,
    })
}

pub fn clear(app: &App, ctx: &ConnCtx) -> Reply {
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "guard.lesson.clear")?;
    app.end_layer(&mut inner, &ctx.holder_name);
    empty()
}

impl App {
    /// Removes the layer; without one it does nothing.
    pub fn end_layer(&self, inner: &mut Inner, by: &str) {
        let Some(layer) = self.guard.layer() else {
            return;
        };
        remove_file(&state_file(&self.cfg.data_dir, POLICY_LESSON_FILE));
        self.guard.set_layer(None);
        inner.layer_until = None;
        if layer.layer.sticky {
            self.helper.send(HelperMsg::ClipboardGuard { on: false });
            self.ensure.notify_one();
        }
        let detail = json!({"template_id": layer.template_id, "by": by});
        self.db.log_event("layer_off", None, Some(&detail));
        self.flush.notify_one();
        self.changed();
    }

    /// The layer of an ended lesson goes with it, unless it is sticky.
    pub(crate) fn layer_after_lesson(&self, inner: &mut Inner, owner: &str) {
        if self.guard.layer().is_some_and(|l| !l.layer.sticky) {
            self.end_layer(inner, owner);
        }
    }

    pub(crate) fn expire_layer(&self, inner: &mut Inner) {
        let over = inner.layer_until.is_some_and(|t| Instant::now() >= t);
        let expired = |l: &Arc<StoredLayer>| over || self.clock.now_ms() >= l.until_ms;
        if let Some(layer) = self.guard.layer().filter(expired) {
            self.end_layer(inner, &layer.owner_name);
        }
    }
}
