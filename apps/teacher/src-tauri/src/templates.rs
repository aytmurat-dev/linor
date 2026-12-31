//! Saved lesson layers of the teacher (2.8.5, 2.8.6).

use crate::app::App;
use crate::db::{TemplateRow, ACTIVE};
use crate::engine::Link;
use crate::error::{AppError, Result};
use crate::exam::ExamExtra;
use crate::layer::WantedLayer;
use crate::link::open;
use crate::org::template_name;
use crate::way::Path;
use linor_core::consts::{ALPN_SESSION, TEMPLATES_PER_OWNER};
use linor_core::crypto::Pk;
use linor_core::doc::{sign_doc, DocKind, SignedDoc, TemplateDoc};
use linor_core::policy::Layer;
use linor_core::proto::{DocArgs, ErrCode, TemplateIdArgs, TemplateInfo, TemplateListData};
use linor_net::rpc::{RpcClient, RpcError};
use serde::Serialize;
use serde_json::{json, Value};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

const SYNC_EVERY: Duration = Duration::from_secs(30);

pub fn sign(
    app: &App,
    id: Uuid,
    name: &str,
    layer: &Layer,
    permit: SignedDoc,
) -> Result<SignedDoc> {
    let payload = TemplateDoc {
        template_id: id,
        name: name.to_owned(),
        owner_pk: app.teacher.public(),
        layer: layer.clone(),
    };
    let doc = sign_doc(DocKind::Template, &payload, &app.teacher, Some(permit))?;
    Ok(doc)
}

/// Every template signed again, for a new permit.
pub fn signed_with(app: &App, permit: &SignedDoc) -> Result<Vec<(Uuid, SignedDoc)>> {
    let rows = app.db.templates()?.into_iter();
    rows.map(|t| {
        let doc = sign(app, t.template_id, &t.name, &t.layer, permit.clone())?;
        Ok((t.template_id, doc))
    })
    .collect()
}

/// A template for the lists of the UI, with what is in it.
#[derive(Debug, Serialize)]
pub struct SavedTemplate {
    #[serde(flatten)]
    info: TemplateInfo,
    layer: Layer,
}

pub fn list(app: &App) -> Result<Vec<SavedTemplate>> {
    let rows = app.db.templates()?.into_iter();
    Ok(rows
        .map(|t| SavedTemplate {
            info: TemplateInfo {
                template_id: t.template_id,
                name: t.name,
            },
            layer: t.layer,
        })
        .collect())
}

/// Saves the layer of the running lesson. A known name replaces that template.
pub fn save(app: &App, name: &str) -> Result<Uuid> {
    let layer = {
        let state = app.engine.state();
        let lesson = state.lesson.as_ref();
        let lesson = lesson.ok_or_else(|| AppError::new("no_lesson"))?;
        lesson.desired.layer.layer().cloned()
    };
    // There is nothing to save yet.
    let layer = layer.ok_or_else(|| AppError::new("bad_request"))?;
    store(app, name, &layer, &ExamExtra::default())
}

/// Saves a layer. A known name replaces that template.
pub fn store(app: &App, name: &str, layer: &Layer, extra: &ExamExtra) -> Result<Uuid> {
    let name = template_name(name)?;
    let rows = app.db.templates()?;
    let id = match rows.iter().find(|t| t.name == name) {
        Some(row) => row.template_id,
        None if rows.len() >= TEMPLATES_PER_OWNER => {
            let error = AppError::new("too_many_templates");
            return Err(error.with("max", TEMPLATES_PER_OWNER));
        }
        None => Uuid::new_v4(),
    };
    let permit = app.db.my_permit()?;
    let permit = permit.ok_or_else(|| AppError::new("not_configured"))?;
    let doc = sign(app, id, &name, layer, permit)?;
    app.db.save_template(id, &name, layer, &doc, extra)?;
    app.db.mark_changed()?;
    Ok(id)
}

/// Deletes the template here and on the computers that are online.
pub async fn delete(app: &App, id: Uuid) -> Result<()> {
    let holders = app.db.delete_template(id)?;
    app.db.mark_changed()?;
    if let Some(lesson) = &mut app.engine.state().lesson {
        // The lesson goes on with the same rules.
        if let WantedLayer::Template(used, layer) = &lesson.desired.layer {
            if *used == id {
                lesson.desired.layer = WantedLayer::Inline(layer.clone());
            }
        }
    }
    let calls = holders.iter().map(|pk| async move {
        // A computer that is away loses it when it gets another template.
        let result = with_rpc(app, pk, |rpc| async move { delete_on(&rpc, id).await }).await;
        if let Err(e) = result {
            tracing::info!(agent = %pk, "template is not deleted: {e}");
        }
    });
    futures_util::future::join_all(calls).await;
    Ok(())
}

// ---- computers ----

/// Runs `f` on the open connection of the room, or on a short one.
async fn with_rpc<F: Future<Output = Result<()>>>(
    app: &App,
    pk: &Pk,
    f: impl FnOnce(RpcClient) -> F,
) -> Result<()> {
    let addr = app.engine.address(pk)?;
    let linked = {
        let state = app.engine.state();
        // The templates change only on the local network.
        let link: Option<&Link> = state.links.get(pk).filter(|l| l.path() == Path::Lan);
        link.and_then(|l| l.rpc.clone())
    };
    if let Some(rpc) = linked {
        return f(rpc).await;
    }
    let (rpc, _) = open(app, pk, addr, ALPN_SESSION).await?;
    let result = f(rpc.clone()).await;
    rpc.close();
    result
}

async fn delete_on(rpc: &RpcClient, template_id: Uuid) -> Result<()> {
    let result: std::result::Result<Value, _> = rpc
        .call("template.delete", &TemplateIdArgs { template_id })
        .await;
    match result {
        Ok(_) => Ok(()),
        Err(RpcError::Remote {
            code: ErrCode::NotFound,
            ..
        }) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

async fn put_row(app: &App, pk: &Pk, rpc: &RpcClient, row: TemplateRow) -> Result<()> {
    let _: Value = rpc.call("template.put", &DocArgs { doc: row.doc }).await?;
    app.db.template_synced(row.template_id, pk, row.updated_ms)
}

pub async fn put(app: &App, pk: &Pk, rpc: &RpcClient, id: Uuid) -> Result<()> {
    put_row(app, pk, rpc, app.db.template(id)?).await
}

/// Sends the template unless the computer has it.
pub async fn put_missing(app: &App, pk: &Pk, rpc: &RpcClient, id: Uuid) -> Result<()> {
    if app.db.synced_templates(pk)?.contains(&id) {
        return Ok(());
    }
    put(app, pk, rpc, id).await
}

/// Deletes old templates of ours from one computer and sends the missing ones.
async fn sync_one(app: &App, pk: &Pk, rpc: &RpcClient) -> Result<()> {
    let there: TemplateListData = rpc.call("template.list", &json!({})).await?;
    // Read after the answer: a template that is there now was in the database before.
    let rows = app.db.templates()?;
    for info in there.templates {
        if !rows.iter().any(|r| r.template_id == info.template_id) {
            delete_on(rpc, info.template_id).await?;
        }
    }
    let synced = app.db.synced_templates(pk)?;
    for row in rows {
        if !synced.contains(&row.template_id) {
            put_row(app, pk, rpc, row).await?;
        }
    }
    Ok(())
}

/// One cycle: computers of all rooms that are seen and miss a template.
pub async fn sync(app: &App) -> Result<()> {
    let count = app.db.templates()?.len();
    let mut waiting = Vec::new();
    for row in app.db.agents()? {
        if row.state == ACTIVE
            && app.engine.address(&row.agent_pk).is_ok()
            && app.db.synced_templates(&row.agent_pk)?.len() < count
        {
            waiting.push(row.agent_pk);
        }
    }
    let calls = waiting.iter().map(|pk| async move {
        let result = with_rpc(app, pk, |rpc| async move { sync_one(app, pk, &rpc).await }).await;
        if let Err(e) = result {
            tracing::info!(agent = %pk, "templates are not sent: {e}");
        }
    });
    futures_util::future::join_all(calls).await;
    Ok(())
}

pub async fn sync_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(SYNC_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        if let Err(e) = sync(&app).await {
            tracing::error!("templates: {e}");
        }
    }
}
