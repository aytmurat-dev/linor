//! Saved lesson layers of the teachers (2.5.4–2.5.6).

use crate::app::{lock, App};
use crate::commands::{blocking, data, empty, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::policy::room;
use crate::state::load_or_mark_bad;
use anyhow::{ensure, Result};
use linor_core::consts::{STATE_DIR, TEMPLATES_DIR, TEMPLATES_PER_OWNER};
use linor_core::crypto::Pk;
use linor_core::doc::{DocKind, SignedDoc, TemplateDoc};
use linor_core::permit::SignerCheck;
use linor_core::policy::Layer;
use linor_core::proto::{DocArgs, ErrCode, TemplateIdArgs, TemplateInfo, TemplateListData};
use linor_core::state::{atomic_write, read_json_opt};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

fn dir(app: &App) -> PathBuf {
    app.cfg.data_dir.join(STATE_DIR).join(TEMPLATES_DIR)
}

fn file(app: &App, id: Uuid) -> PathBuf {
    dir(app).join(format!("{id}.json"))
}

/// Reads a stored template and checks that its owner signed it. The permit is not checked:
/// the connection of the owner is already verified.
fn read(path: &Path) -> Option<TemplateDoc> {
    load_or_mark_bad(path, |path| {
        let Some(doc) = read_json_opt::<SignedDoc>(path)? else {
            return Ok(None);
        };
        parse_doc(&doc).map(Some)
    })
}

fn parse_doc(doc: &SignedDoc) -> Result<TemplateDoc> {
    ensure!(doc.kind == DocKind::Template, "not a template");
    ensure!(doc.verify_sig(), "bad_signature");
    let template: TemplateDoc = doc.payload()?;
    ensure!(template.owner_pk == doc.signer, "owner_pk");
    template.layer.validate()?;
    Ok(template)
}

fn owned(app: &App, owner: &Pk) -> Result<Vec<TemplateDoc>, CmdError> {
    let entries = std::fs::read_dir(dir(app)).map_err(CmdError::internal)?;
    Ok(entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|path| read(&path))
        .filter(|t| t.owner_pk == *owner)
        .collect())
}

fn not_found() -> CmdError {
    CmdError::new(ErrCode::NotFound, "template")
}

/// The layer of a template of `owner`.
pub fn layer_of(app: &App, id: Uuid, owner: &Pk) -> Result<Layer, CmdError> {
    read(&file(app, id))
        .filter(|t| t.owner_pk == *owner)
        .map(|t| t.layer)
        .ok_or_else(not_found)
}

pub async fn put(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    let doc = parse::<DocArgs>(args)?.doc;
    let room = room(app)?;
    let bad = |msg: String| CmdError::new(ErrCode::BadRequest, msg);
    if doc.kind != DocKind::Template {
        return Err(bad("not a template".into()));
    }
    let forbidden = |msg: &str| CmdError::new(ErrCode::Forbidden, msg);
    let signer = SignerCheck {
        org_pk: &room.org_pk,
        room_id: Some(room.room_id),
        revoked: &app.revoked().revoked,
    };
    signer
        .teacher(&doc, app.clock.now_ms())
        .map_err(|e| forbidden(e.code()))?;
    if doc.signer != ctx.peer_pk {
        return Err(forbidden("signed by another teacher"));
    }
    let template = parse_doc(&doc).map_err(|e| bad(e.to_string()))?;
    let app = app.clone();
    blocking(move || Ok::<_, String>(store(&app, &doc, &template))).await??;
    empty()
}

fn store(app: &App, doc: &SignedDoc, template: &TemplateDoc) -> Result<(), CmdError> {
    let _write = lock(&app.templates);
    let path = file(app, template.template_id);
    if read(&path).is_some_and(|t| t.owner_pk != template.owner_pk) {
        return Err(CmdError::new(
            ErrCode::Forbidden,
            "template of another teacher",
        ));
    }
    let others = owned(app, &template.owner_pk)?
        .iter()
        .filter(|t| t.template_id != template.template_id)
        .count();
    if others >= TEMPLATES_PER_OWNER {
        return Err(CmdError::new(ErrCode::TooLarge, "too many templates"));
    }
    let bytes = serde_json::to_vec(doc).map_err(CmdError::internal)?;
    atomic_write(&path, &bytes).map_err(CmdError::internal)
}

pub async fn list(app: &Arc<App>, ctx: &ConnCtx) -> Reply {
    let (app, owner) = (app.clone(), ctx.peer_pk.clone());
    let mut templates: Vec<TemplateInfo> = blocking(move || Ok::<_, String>(owned(&app, &owner)))
        .await??
        .into_iter()
        .map(|t| TemplateInfo {
            template_id: t.template_id,
            name: t.name,
        })
        .collect();
    templates.sort_by(|a, b| a.name.cmp(&b.name));
    data(&TemplateListData { templates })
}

pub async fn delete(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    let id = parse::<TemplateIdArgs>(args)?.template_id;
    let (app, owner) = (app.clone(), ctx.peer_pk.clone());
    let done = move || {
        let _write = lock(&app.templates);
        layer_of(&app, id, &owner)?;
        std::fs::remove_file(file(&app, id)).map_err(CmdError::internal)
    };
    blocking(move || Ok::<_, String>(done())).await??;
    empty()
}
