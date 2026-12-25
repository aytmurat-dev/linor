//! Files of the category lists (5.4.4, 5.4.5).

use crate::app::App;
use crate::commands::{blocking, check_caller, log_admin, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::update::{receive, TempFile};
use anyhow::{Context, Result};
use linor_core::consts::{ALPN_ADMIN, LISTS_DIR, LIST_EXTENSION, LIST_MAX_BYTES, STATE_DIR};
use linor_core::lists::CategoryList;
use linor_core::policy::valid_category;
use linor_core::proto::{ErrCode, ListPutArgs};
use linor_net::iroh::endpoint::RecvStream;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn file(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.{LIST_EXTENSION}"))
}

/// `name` is a valid category name.
pub fn load(dir: &Path, name: &str) -> Result<CategoryList> {
    let path = file(dir, name);
    let bytes = std::fs::read(&path).with_context(|| path.display().to_string())?;
    CategoryList::from_bytes(bytes).with_context(|| path.display().to_string())
}

/// `lists.put`: the bytes follow the request.
pub async fn put(app: &Arc<App>, ctx: &ConnCtx, args: Value, recv: &mut RecvStream) -> Reply {
    check_caller(app, ctx, "lists.put")?;
    let args: ListPutArgs = parse(args)?;
    // The name becomes the name of a file.
    if !valid_category(&args.name) {
        return Err(CmdError::new(ErrCode::BadRequest, "name"));
    }
    // The content has no signature of its own, so the signed policy has to name it. A policy of
    // the first versions names nothing: then an administrator is enough.
    let policy = app.guard.policy();
    let hash = policy.as_ref().and_then(|p| p.base.lists.get(&args.name));
    let known = match hash {
        Some(hash) => hash.eq_ignore_ascii_case(&args.sha256),
        None => ctx.alpn == ALPN_ADMIN,
    };
    if !known {
        return Err(CmdError::new(ErrCode::Forbidden, "not in the policy"));
    }
    if args.size > LIST_MAX_BYTES {
        return Err(CmdError::new(ErrCode::TooLarge, "list"));
    }
    let _gate = app
        .lists
        .try_lock()
        .map_err(|_| CmdError::new(ErrCode::Busy, "another list is received"))?;
    let dir = app.cfg.data_dir.join(STATE_DIR).join(LISTS_DIR);
    let target = file(&dir, &args.name);
    let part = target.with_extension("tmp");
    let make = dir.clone();
    blocking(move || std::fs::create_dir_all(make)).await?;
    let guard = TempFile(Some(part.clone()));
    receive(recv, &part, args.size, &args.sha256).await?;

    let (state, name) = (app.clone(), args.name.clone());
    let app = app.clone();
    let done = move || -> Result<(), CmdError> {
        let bytes = std::fs::read(&part).map_err(CmdError::internal)?;
        let list = CategoryList::from_bytes(bytes)
            .map_err(|e| CmdError::new(ErrCode::BadRequest, format!("list: {e}")))?;
        if list.len() as u64 != args.count {
            return Err(CmdError::new(ErrCode::BadRequest, "count"));
        }
        drop(list);
        std::fs::rename(&part, &target).map_err(CmdError::internal)?;
        guard.keep();
        app.guard.list_changed(&args.name);
        // Old answers must not outlive a change of the rules.
        app.flush.notify_one();
        tracing::info!(name = args.name, domains = args.count, "list accepted");
        Ok(())
    };
    blocking(move || Ok::<_, String>(done())).await??;
    log_admin(&state, ctx, "list", Some(&name));
    Ok(json!({}))
}
