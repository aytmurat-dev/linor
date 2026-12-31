//! Programs that students ask for (Phase 12): the requests that wait on the computers, and the
//! answers of the administrator.

use crate::agents::admin_ask;
use crate::app::App;
use crate::db::{AgentRow, ACTIVE};
use crate::discovery::last_seen;
use crate::engine::by_name;
use crate::error::{AppError, Result};
use crate::rotation::recovery_pk;
use futures_util::future::join_all;
use linor_core::consts::{INSTALL_CODE_MS, INSTALL_REASON_MAX};
use linor_core::crypto::Pk;
use linor_core::doc::{sign_doc, DocKind};
use linor_core::installs::{code_hash, InstallAnswer, InstallGrant, InstallsData};
use linor_core::pair::{new_code, show_code};
use linor_core::proto::DocArgs;
use linor_core::soft::{quiet_install, valid_args, InstallerExt, InstallerKind};
use linor_core::time::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(10);

/// Shown until its time is over; the computer knows only its hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstallCode {
    /// `XXXX-XXXX`
    pub code: String,
    pub until_ms: i64,
}

/// The codes that this application has given out, by request.
#[derive(Default)]
pub struct Codes(Mutex<HashMap<Uuid, InstallCode>>);

fn codes(app: &App) -> MutexGuard<'_, HashMap<Uuid, InstallCode>> {
    let codes = app.install_codes.0.lock();
    let mut codes = codes.unwrap_or_else(PoisonError::into_inner);
    codes.retain(|_, c| c.until_ms > now_ms());
    codes
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstallAsk {
    pub agent_pk: Pk,
    pub room_id: Uuid,
    pub pc_name: String,
    pub request_id: Uuid,
    /// Name of the file.
    pub file: String,
    pub size: u64,
    pub sha256: String,
    pub ext: InstallerExt,
    pub kind: InstallerKind,
    /// What the file says about itself.
    pub name: Option<String>,
    pub version: Option<String>,
    pub publisher: Option<String>,
    /// `None`: nobody has signed the file.
    pub signer: Option<String>,
    /// `None`: the administrator has to say how it installs without a window.
    pub args: Option<String>,
    pub student: Option<String>,
    /// Seconds until the request is forgotten.
    pub left_s: u32,
    pub code: Option<InstallCode>,
}

fn asking(app: &App) -> Result<Vec<AgentRow>> {
    let mut rows = app.db.agents()?;
    let asks = |pk: &Pk| {
        let state = app.engine.state();
        state.seen.get(pk).is_some_and(|s| s.asks_install)
    };
    rows.retain(|r| r.state == ACTIVE && last_seen(app, &r.agent_pk) && asks(&r.agent_pk));
    rows.sort_by(by_name);
    Ok(rows)
}

/// How many computers ask; also while the administration section is closed.
pub fn count(app: &App) -> Result<usize> {
    Ok(asking(app)?.len())
}

pub async fn list(app: &App) -> Result<Vec<InstallAsk>> {
    app.admin.check()?;
    let asked = asking(app)?.into_iter().map(|row| async move {
        let args = &json!({});
        let answer = admin_ask::<InstallsData>(app, &row.agent_pk, "installs.get", args, WAIT);
        match answer.await {
            Ok(data) => data.request.map(|request| (row, request)),
            Err(e) => {
                tracing::info!(agent = %row.agent_pk, "request to install: {e}");
                None
            }
        }
    });
    let found = join_all(asked).await;
    let codes = codes(app);
    let asks = found
        .into_iter()
        .flatten()
        .map(|(row, request)| InstallAsk {
            agent_pk: row.agent_pk,
            room_id: row.room_id,
            pc_name: row.pc_name,
            code: codes
                .get(&request.request_id)
                .filter(|_| request.code)
                .cloned(),
            request_id: request.request_id,
            file: request.file,
            size: request.size,
            sha256: request.sha256,
            ext: request.ext,
            kind: request.kind,
            name: request.info.name,
            version: request.info.version,
            publisher: request.info.publisher,
            signer: request.info.signer,
            args: quiet_install(request.kind).map(Into::into),
            student: request.student,
            left_s: request.left_s,
        });
    Ok(asks.collect())
}

/// The request that the administrator has looked at.
#[derive(Debug, Clone, Deserialize)]
pub struct Asked {
    pub agent_pk: Pk,
    pub request_id: Uuid,
    pub sha256: String,
    pub file: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Answer {
    Allow { args: String },
    Refuse { reason: String },
    Code { args: String },
}

/// Signs the answer and brings it to the computer. Returns the code when one was wanted.
pub async fn answer(app: &App, asked: Asked, answer: Answer) -> Result<Option<InstallCode>> {
    let key = app.admin.key()?;
    let mut code = None;
    let (action, args, answer) = match answer {
        Answer::Refuse { reason } => {
            let clean = |c: char| if c.is_control() { ' ' } else { c };
            let reason: String = reason.trim().chars().map(clean).collect();
            let reason = reason.chars().take(INSTALL_REASON_MAX).collect();
            (
                "install_refuse",
                String::new(),
                InstallAnswer::Refuse { reason },
            )
        }
        Answer::Allow { args } => ("install_allow", args, InstallAnswer::Allow),
        Answer::Code { args } => {
            let new = new_code()?;
            let sha256 = code_hash(asked.request_id, &new);
            code = Some(InstallCode {
                code: show_code(&new),
                until_ms: 0,
            });
            ("install_code", args, InstallAnswer::Code { sha256 })
        }
    };
    if action != "install_refuse" && recovery_pk(app)?.is_none() {
        return Err(AppError::new("no_recovery"));
    }
    if !valid_args(&args) {
        return Err(AppError::new("bad_request"));
    }
    let grant = InstallGrant {
        request_id: asked.request_id,
        agent_pk: asked.agent_pk.clone(),
        sha256: asked.sha256,
        issued_ms: now_ms(),
        args: args.trim().to_owned(),
        answer,
    };
    let doc = sign_doc(DocKind::InstallGrant, &grant, &key, None)?;
    let args = DocArgs { doc };
    let sent = admin_ask::<Value>(app, &asked.agent_pk, "installs.answer", &args, WAIT);
    sent.await.map_err(meaning)?;
    if let Some(code) = &mut code {
        code.until_ms = now_ms() + i64::try_from(INSTALL_CODE_MS).unwrap_or(0);
        codes(app).insert(asked.request_id, code.clone());
    }
    let pk = Some(asked.agent_pk.as_str());
    app.db.audit(action, pk, Some(&asked.file))?;
    Ok(code)
}

fn meaning(e: AppError) -> AppError {
    match e.code.as_str() {
        "not_found" => AppError::new("install_gone"),
        "conflict" => AppError::new("install_not_now"),
        _ => e,
    }
}
