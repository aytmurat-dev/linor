//! Administration of computers (1.9.14, 1.9.15).

use crate::app::App;
use crate::db::{AgentRow, ACTIVE, IGNORED, PENDING, REMOVED};
use crate::discovery::last_seen;
use crate::engine::by_name;
use crate::error::{AppError, Result};
use crate::lesson::ActionResult;
use crate::link::open;
use crate::org::admin_sign;
use crate::revocations;
use futures_util::future::join_all;
use linor_core::consts::{ALPN_ADMIN, ALPN_SESSION, RPC_TIMEOUT_MS};
use linor_core::crypto::Pk;
use linor_core::doc::{DocKind, MembershipDoc, SignedDoc};
use linor_core::proto::{
    valid_pc_name, AgentRenameArgs, DiagData, DocArgs, MembershipPutArgs, PC_NAME_MAX,
};
use linor_core::time::now_ms;
use linor_core::update::is_newer;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use uuid::Uuid;

/// One row of the "Computers" page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgentInfo {
    pub agent_pk: Pk,
    pub room_id: Uuid,
    pub pc_name: String,
    pub state: String,
    pub last_ip: Option<String>,
    pub first_seen_ms: Option<i64>,
    pub last_seen_ms: Option<i64>,
    /// The computer does not have the published rules of its room yet.
    pub old_rules: bool,
    pub agent_ver: Option<String>,
    /// The computer runs a later version than this application.
    pub newer: bool,
    pub online: bool,
    pub code: String,
    /// Another computer has the same short code. Then the page does not get the long one: the
    /// administrator reads it from the screen of the computer.
    pub code_duplicate: bool,
}

/// Short codes used by more than one pending or active computer.
fn duplicate_codes(rows: &[AgentRow]) -> HashSet<String> {
    let mut count: HashMap<String, usize> = HashMap::new();
    for row in rows {
        if [PENDING, ACTIVE].contains(&row.state.as_str()) {
            *count.entry(row.agent_pk.pc_code()).or_default() += 1;
        }
    }
    count.retain(|_, n| *n > 1);
    count.into_keys().collect()
}

pub fn list(app: &App) -> Result<Vec<AgentInfo>> {
    app.admin.check()?;
    let mut rows = app.db.agents()?;
    let duplicates = duplicate_codes(&rows);
    rows.retain(|r| r.state != REMOVED);
    rows.sort_by(by_name);
    let mut serials = HashMap::new();
    for room in app.db.rooms()? {
        let published = app.db.policy(room.room_id)?.published;
        serials.insert(room.room_id, published.map_or(0, |p| p.serial));
    }
    Ok(rows
        .into_iter()
        .map(|r| {
            let short = r.agent_pk.pc_code();
            let twice = r.state != IGNORED && duplicates.contains(&short);
            let serial = serials.get(&r.room_id).copied().unwrap_or(0);
            let old_rules = r.state == ACTIVE && r.base_serial < serial;
            AgentInfo {
                online: last_seen(app, &r.agent_pk),
                code_duplicate: twice,
                // Before the approval people compare the long code: somebody can make a key with
                // the same short one.
                code: if r.state == PENDING && !twice {
                    r.agent_pk.pc_code_long()
                } else {
                    short
                },
                last_ip: r.last_ip.map(|ip| ip.to_string()),
                agent_pk: r.agent_pk,
                room_id: r.room_id,
                pc_name: r.pc_name,
                state: r.state,
                first_seen_ms: r.first_seen_ms,
                last_seen_ms: r.last_seen_ms,
                old_rules,
                newer: (r.agent_ver.as_deref())
                    .is_some_and(|v| is_newer(v, env!("CARGO_PKG_VERSION"))),
                agent_ver: r.agent_ver,
            }
        })
        .collect())
}

fn pc_name(name: &str) -> Result<String> {
    let name = name.trim();
    if !valid_pc_name(name) {
        return Err(AppError::new("bad_pc_name").with("max", PC_NAME_MAX));
    }
    Ok(name.to_owned())
}

/// Two cards with one name cannot be told apart.
fn free_name(app: &App, row: &AgentRow, name: &str) -> Result<()> {
    let name = name.to_lowercase();
    let same = |r: &AgentRow| {
        r.room_id == row.room_id
            && r.state == ACTIVE
            && r.agent_pk != row.agent_pk
            && r.pc_name.to_lowercase() == name
    };
    if app.db.agents()?.iter().any(same) {
        return Err(AppError::new("pc_name_used"));
    }
    Ok(())
}

fn row_in(app: &App, pk: &Pk, state: &str) -> Result<AgentRow> {
    let row = app.db.agent(pk)?;
    if row.state != state {
        return Err(AppError::new("not_found"));
    }
    Ok(row)
}

/// Short administration connection for one command; waits for its answer up to `wait`.
pub async fn admin_ask<T: DeserializeOwned>(
    app: &App,
    pk: &Pk,
    op: &str,
    args: &impl Serialize,
    wait: Duration,
) -> Result<T> {
    // The section may close itself before the answer.
    let _pass = app.admin.pass()?;
    ask(app, pk, (ALPN_ADMIN, op), args, wait).await
}

/// Files with the state and the last log lines of the computers that are switched on. Only an
/// administrator may read them, so there are none while the section is closed (H10-02).
pub async fn diag(app: &App) -> Result<Vec<(String, String)>> {
    if app.admin.check().is_err() {
        return Ok(Vec::new());
    }
    let mut rows = app.db.agents()?;
    rows.retain(|r| r.state == ACTIVE && last_seen(app, &r.agent_pk));
    let wait = Duration::from_millis(RPC_TIMEOUT_MS);
    let args = &json!({});
    let texts = join_all(rows.iter().map(|row| async move {
        let answer = admin_ask::<DiagData>(app, &row.agent_pk, "diag.get", args, wait).await;
        let text = match answer {
            Ok(data) => format!("{}\n{}", data.summary, data.log),
            Err(e) => format!("error: {e}\n"),
        };
        // Two rooms may have the same names.
        let name = format!("pcs/{}-{}.txt", row.pc_name, row.agent_pk.pc_code());
        (name, text)
    }))
    .await;
    app.db.audit("diag_save", None, None)?;
    Ok(texts)
}

/// Brings a document that is signed already: works also while the administration section is
/// closed.
pub async fn carry(app: &App, pk: &Pk, op: &str, doc: SignedDoc) -> Result<()> {
    let wait = Duration::from_millis(RPC_TIMEOUT_MS);
    ask::<Value>(app, pk, (ALPN_SESSION, op), &DocArgs { doc }, wait).await?;
    Ok(())
}

pub async fn ask<T: DeserializeOwned>(
    app: &App,
    pk: &Pk,
    (alpn, op): (&[u8], &str),
    args: &impl Serialize,
    wait: Duration,
) -> Result<T> {
    let addr = app.engine.address(pk)?;
    let (rpc, _) = open(app, pk, addr, alpn).await?;
    let result = rpc.clone().with_timeout(wait).call(op, args).await;
    rpc.close();
    Ok(result?)
}

async fn admin_call(app: &App, pk: &Pk, op: &str, args: &impl Serialize) -> Result<()> {
    let wait = Duration::from_millis(RPC_TIMEOUT_MS);
    admin_ask::<Value>(app, pk, op, args, wait).await?;
    Ok(())
}

/// `code_tail`: the last characters of the long code, required when the short code repeats.
pub async fn approve(app: &App, pk: &Pk, name: &str, code_tail: Option<&str>) -> Result<()> {
    app.admin.touch()?;
    let name = pc_name(name)?;
    let row = row_in(app, pk, PENDING)?;
    free_name(app, &row, &name)?;
    if duplicate_codes(&app.db.agents()?).contains(&pk.pc_code()) {
        let tail = code_tail.ok_or_else(|| AppError::new("code_duplicate"))?;
        if !pk.matches_code_tail(tail) {
            return Err(AppError::new("code_mismatch"));
        }
    }
    let payload = MembershipDoc {
        room_id: row.room_id,
        agent_pk: pk.clone(),
        pc_name: name.clone(),
        approved_ms: now_ms(),
    };
    let doc = admin_sign(app, DocKind::Membership, &payload)?;
    let args = MembershipPutArgs { doc };
    revocations::bring(app, pk).await;
    admin_call(app, pk, "membership.put", &args).await?;
    app.db.approve_agent(pk, &name, &args.doc)?;
    // A computer that refused the policy as `not_paired` gets it now.
    app.policy_refused.forget(pk);
    app.list_refused.forget(pk);
    app.db
        .audit("agent_approve", Some(pk.as_str()), Some(&name))?;
    app.db.mark_changed()
}

/// The computer has lost the document that an administrator signed for it.
pub async fn approve_again(app: &App, pk: &Pk, doc: SignedDoc) -> Result<()> {
    revocations::bring(app, pk).await;
    admin_call(app, pk, "membership.put", &MembershipPutArgs { doc }).await?;
    app.policy_refused.forget(pk);
    app.list_refused.forget(pk);
    tracing::info!(agent = %pk, "the approval was brought again");
    Ok(())
}

pub async fn unpair(app: &App, pk: &Pk) -> Result<()> {
    admin_call(app, pk, "agent.unpair", &json!({})).await
}

/// Names for the given computers: `<prefix>-01`… by address. Names in use are skipped.
fn assign_names(rows: &mut [AgentRow], prefix: &str, used: &HashSet<String>) -> Vec<String> {
    rows.sort_by(|a, b| {
        (a.last_ip.is_none(), a.last_ip, a.agent_pk.as_str()).cmp(&(
            b.last_ip.is_none(),
            b.last_ip,
            b.agent_pk.as_str(),
        ))
    });
    (1..)
        .map(|n| format!("{prefix}-{n:02}"))
        .filter(|name| !used.contains(&name.to_lowercase()))
        .take(rows.len())
        .collect()
}

pub async fn approve_all(
    app: &App,
    room_id: Uuid,
    pks: &[Pk],
    prefix: &str,
) -> Result<Vec<ActionResult>> {
    app.admin.touch()?;
    let prefix = prefix.trim();
    // Room for the longest suffix.
    pc_name(&format!("{prefix}-000"))?;
    let rows = app.db.agents()?;
    let duplicates = duplicate_codes(&rows);
    let used = rows
        .iter()
        .filter(|r| r.room_id == room_id && r.state == ACTIVE)
        .map(|r| r.pc_name.to_lowercase())
        .collect();
    let mut chosen: Vec<AgentRow> = rows
        .into_iter()
        .filter(|r| {
            r.room_id == room_id
                && r.state == PENDING
                && pks.contains(&r.agent_pk)
                && !duplicates.contains(&r.agent_pk.pc_code())
        })
        .collect();
    let names = assign_names(&mut chosen, prefix, &used);
    let calls = chosen.iter().zip(&names).map(|(row, name)| async move {
        let result = approve(app, &row.agent_pk, name, None).await;
        ActionResult {
            agent_pk: row.agent_pk.clone(),
            error: result.err().map(|e| e.code),
        }
    });
    Ok(futures_util::future::join_all(calls).await)
}

/// Hides a foreign device; deleting the row would only bring it back.
pub fn reject(app: &App, pk: &Pk) -> Result<()> {
    app.admin.touch()?;
    row_in(app, pk, PENDING)?;
    app.db.set_agent_state(pk, IGNORED)
}

pub fn restore(app: &App, pk: &Pk) -> Result<()> {
    app.admin.touch()?;
    row_in(app, pk, IGNORED)?;
    app.db.set_agent_state(pk, PENDING)
}

pub async fn rename(app: &App, pk: &Pk, name: &str) -> Result<()> {
    app.admin.touch()?;
    let pc_name = pc_name(name)?;
    free_name(app, &row_in(app, pk, ACTIVE)?, &pc_name)?;
    let args = AgentRenameArgs { pc_name };
    admin_call(app, pk, "agent.rename", &args).await?;
    app.db.rename_agent(pk, &args.pc_name)?;
    app.db.mark_changed()
}

/// `false`: the computer did not take the order, so it keeps its room and its rules (8.5.2).
pub async fn remove(app: &App, pk: &Pk) -> Result<bool> {
    app.admin.touch()?;
    let row = row_in(app, pk, ACTIVE)?;
    let unpaired = match unpair(app, pk).await {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(agent = %pk, "agent.unpair: {e}");
            false
        }
    };
    app.db.set_agent_state(pk, REMOVED)?;
    app.db
        .audit("agent_remove", Some(pk.as_str()), Some(&row.pc_name))?;
    app.db.mark_changed()?;
    Ok(unpaired)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;
    use crate::{org, rooms};
    use linor_core::crypto::KeyPair;

    // Found with `cargo xtask dev code-twins`.
    const TWIN_A: &str = "2f1e2e8ee9a9702fb71e12b86a66b2c7d5905879ed543f335d0fbac1eabb7eb0";
    const TWIN_B: &str = "68eaedcc3e6f386fc8c2b2d95b3a797432e7d9453433a21f318ed8edf374ef14";

    fn twins() -> (Pk, Pk) {
        let pk = |seed| KeyPair::from_seed_hex(seed).unwrap().public();
        (pk(TWIN_A), pk(TWIN_B))
    }

    #[test]
    fn code_functions() {
        let (a, b) = twins();
        assert_ne!(a, b);
        assert_eq!(a.pc_code(), b.pc_code());
        assert_ne!(a.pc_code_long(), b.pc_code_long());
        assert!(a.pc_code_long().starts_with(&a.pc_code()));
        let long = a.pc_code_long();
        let tail = &long[long.len() - 9..];
        let plain = tail.replace('-', "").to_lowercase();
        assert_eq!(plain.len(), 8);
        for text in [tail, plain.as_str()] {
            assert!(a.matches_code_tail(text));
            assert!(!b.matches_code_tail(text));
        }
    }

    #[tokio::test]
    async fn repeated_codes_need_the_long_code() {
        let (a, b) = twins();
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
        let room = rooms::create(&app, "R").unwrap();
        app.db.insert_agent(&a, room, "A", PENDING).unwrap();
        assert!(!list(&app).unwrap()[0].code_duplicate);
        app.db.insert_agent(&b, room, "B", PENDING).unwrap();
        assert!(list(&app).unwrap().iter().all(|r| r.code_duplicate));

        let code = |r: Result<()>| r.unwrap_err().code;
        assert_eq!(
            code(approve(&app, &a, "PC-1", None).await),
            "code_duplicate"
        );
        let foreign = b.pc_code_long();
        let mismatch = approve(&app, &a, "PC-1", Some(&foreign[foreign.len() - 9..])).await;
        assert_eq!(code(mismatch), "code_mismatch");
        assert_eq!(app.db.agent(&a).unwrap().state, PENDING);
        // The right code goes on to the connection, which has no address here.
        let own = a.pc_code_long();
        let accepted = approve(&app, &a, "PC-1", Some(&own[own.len() - 9..])).await;
        assert_eq!(code(accepted), "offline");
        assert!(approve_all(&app, room, &[a.clone(), b.clone()], "PC")
            .await
            .unwrap()
            .is_empty());

        // A rejected twin does not count any more.
        reject(&app, &b).unwrap();
        assert!(list(&app).unwrap().iter().all(|r| !r.code_duplicate));
        assert_eq!(
            code(approve(&app, &a, "bad name", None).await),
            "bad_pc_name"
        );
        restore(&app, &b).unwrap();
        assert!(list(&app).unwrap()[0].code_duplicate);
    }

    #[test]
    fn names_follow_addresses() {
        let row = |ip: Option<&str>| AgentRow {
            agent_pk: KeyPair::generate().unwrap().public(),
            room_id: Uuid::nil(),
            pc_name: String::new(),
            state: PENDING.into(),
            membership_doc: None,
            last_ip: ip.map(|s| s.parse().unwrap()),
            first_seen_ms: None,
            last_seen_ms: None,
            agent_ver: None,
            base_serial: 0,
            seat: None,
        };
        let mut rows = [row(None), row(Some("10.0.0.10")), row(Some("10.0.0.9"))];
        let names = assign_names(&mut rows, "PC", &HashSet::from(["pc-02".to_owned()]));
        assert_eq!(names, ["PC-01", "PC-03", "PC-04"]);
        let ips = rows.map(|r| r.last_ip.map(|ip| ip.to_string()));
        assert_eq!(
            ips,
            [Some("10.0.0.9".into()), Some("10.0.0.10".into()), None]
        );
    }
}
