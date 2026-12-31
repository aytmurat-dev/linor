//! Teachers of the organization and their permits (8.1, F.10).

use crate::app::App;
use crate::db::{
    AgentRow, Extra, NewOrg, NewPermit, PermitRow, Switch, ACTIVE, M_MY_NAME, M_ORG_PK,
};
use crate::error::{AppError, Result};
use crate::keys::load_key;
use crate::org::{admin_pk, check_new, key_lost, my_name};
use crate::{policy, revocations, rotation, templates};
use linor_core::consts::{ADMIN_KEY_FILE, ADMIN_SEED_FILE};
use linor_core::crypto::Pk;
use linor_core::doc::{sign_doc, DocKind, PermitDoc, Role, RoomDoc, SignedDoc};
use linor_core::permit::{verify_permit, PermitError};
use linor_core::proto::valid_pc_name;
use linor_core::state::atomic_write;
use linor_core::time::now_ms;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::Ordering;
use uuid::Uuid;

const DAY_MS: i64 = 86_400_000;
/// Far more than an organization needs.
const MAX_FILE: u64 = 16 * 1024 * 1024;
/// `.lnrteacher`
#[derive(Debug, Serialize, Deserialize)]
struct TeacherFile {
    v: u32,
    teacher_pk: Pk,
    /// Used when the teacher becomes a deputy administrator.
    #[serde(default)]
    admin_pk: Option<Pk>,
    name: String,
}

/// `.lnrpermit`
#[derive(Debug, Serialize, Deserialize)]
struct PermitFile {
    v: u32,
    permit: SignedDoc,
    rooms: Vec<SignedDoc>,
    agents: Vec<PermitAgent>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PermitAgent {
    agent_pk: Pk,
    room_id: Uuid,
    pc_name: String,
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let bad = || AppError::new("bad_permit_file");
    if std::fs::metadata(path).map_err(AppError::file)?.len() > MAX_FILE {
        return Err(bad());
    }
    let bytes = std::fs::read(path).map_err(AppError::file)?;
    serde_json::from_slice(&bytes).map_err(|_| bad())
}

fn write(path: &Path, file: &impl Serialize) -> Result<()> {
    atomic_write(path, &serde_json::to_vec_pretty(file)?).map_err(AppError::file)
}

/// What two people compare. Long enough: nobody can make another key with the same one.
pub fn key_code(pk: &Pk) -> String {
    pk.pc_code_long()
}

// ---- the new teacher ----

/// Writes the request for the administrator. The name tells that this step was made.
pub fn ask(app: &App, name: &str, path: &Path) -> Result<()> {
    if !key_lost(app)? {
        check_new(app)?;
    }
    let name = my_name(name)?;
    let admin_pk = if app.dir.join(ADMIN_KEY_FILE).exists() {
        // A deputy keeps the key that the password opens.
        admin_pk(app)?
    } else {
        Some(load_key(&app.dir.join(ADMIN_SEED_FILE))?.public())
    };
    let file = TeacherFile {
        v: 1,
        teacher_pk: app.teacher.public(),
        admin_pk,
        name: name.clone(),
    };
    write(path, &file)?;
    app.db.set_meta(M_MY_NAME, &name)
}

/// A permit file whose every part was checked.
#[derive(Debug)]
struct Checked {
    permit: PermitDoc,
    doc: SignedDoc,
    rooms: Vec<(RoomDoc, SignedDoc)>,
    agents: Vec<AgentRow>,
}

fn check(file: PermitFile, me: &Pk) -> Result<Checked> {
    let bad = || AppError::new("bad_permit_file");
    if file.v != 1 || file.rooms.is_empty() {
        return Err(bad());
    }
    let mut permit = None;
    let mut rooms: Vec<(RoomDoc, SignedDoc)> = Vec::new();
    for doc in file.rooms {
        // Signed by the organization that it names.
        let room = doc.verified_room().map_err(|_| bad())?;
        let checked = verify_permit(&file.permit, &room.org_pk, me, room.room_id, now_ms(), &[]);
        permit = Some(checked.map_err(|e| match e {
            PermitError::HolderMismatch => AppError::new("permit_not_mine"),
            PermitError::Expired => AppError::new("permit_expired"),
            _ => bad(),
        })?);
        if rooms.iter().any(|(r, _)| r.room_id == room.room_id) {
            return Err(bad());
        }
        rooms.push((room, doc));
    }
    let known: HashSet<Uuid> = rooms.iter().map(|(r, _)| r.room_id).collect();
    let mut pks = HashSet::new();
    let mut agents = Vec::new();
    for a in file.agents {
        let fits = known.contains(&a.room_id) && valid_pc_name(&a.pc_name);
        if !fits || !pks.insert(a.agent_pk.clone()) {
            return Err(bad());
        }
        agents.push(AgentRow {
            agent_pk: a.agent_pk,
            room_id: a.room_id,
            pc_name: a.pc_name,
            state: ACTIVE.into(),
            membership_doc: None,
            last_ip: None,
            first_seen_ms: None,
            last_seen_ms: None,
            agent_ver: None,
            base_serial: 0,
            seat: None,
        });
    }
    Ok(Checked {
        permit: permit.ok_or_else(bad)?,
        doc: file.permit,
        rooms,
        agents,
    })
}

/// The first permit of this application.
pub fn join(app: &App, path: &Path) -> Result<()> {
    check_new(app)?;
    let file = check(read(path)?, &app.teacher.public())?;
    let org_name = file.rooms.first().map(|(r, _)| r.org_name.clone());
    app.db.create_org(&NewOrg {
        org_pk: &file.doc.signer,
        org_name: &org_name.unwrap_or_default(),
        my_name: &file.permit.holder_name,
        permit: (&file.permit, &file.doc),
        rooms: file.rooms,
        agents: file.agents,
        extra: Extra::default(),
    })
}

/// Another permit of the same organization.
pub fn renew(app: &App, path: &Path) -> Result<()> {
    let file = check(read(path)?, &app.teacher.public())?;
    let switch = if app.org_pk()?.as_ref() == Some(&file.doc.signer) {
        None
    } else {
        // The organization has another key; its recovery key proves that.
        rotation::check_moved(app, &file.rooms)?;
        Some(Switch {
            org_pk: &file.doc.signer,
            permits: &[],
            policies: &[],
            memberships: &[],
            former: "",
        })
    };
    let templates = templates::signed_with(app, &file.doc)?;
    app.db.replace_my_permit(&NewPermit {
        permit: (&file.permit, &file.doc),
        templates: &templates,
        rooms: &file.rooms,
        agents: &file.agents,
        switch,
    })?;
    app.unknown_room.store(false, Ordering::Relaxed);
    // An open section still works with the old permit.
    app.admin.lock();
    Ok(())
}

/// End of the permit of this application.
pub fn until_ms(app: &App) -> Result<Option<i64>> {
    let permit = app.db.my_permit()?;
    let permit = permit.map(|doc| doc.payload::<PermitDoc>()).transpose()?;
    Ok(permit.map(|p| p.not_after_ms))
}

pub fn for_all_rooms(app: &App) -> Result<bool> {
    let permit = app.db.my_permit()?;
    let permit = permit.map(|doc| doc.payload::<PermitDoc>()).transpose()?;
    Ok(permit.is_some_and(|p| p.rooms.iter().any(|r| r == "*")))
}

// ---- the owner of the organization ----

/// What the administrator compares with the new teacher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Candidate {
    pub teacher_pk: Pk,
    pub admin_pk: Option<Pk>,
    pub name: String,
    pub code: String,
    /// There is a permit in force: the new one takes its place.
    pub known: bool,
}

/// Permits of a teacher that still open something.
fn in_force(app: &App, holder: &Pk) -> Result<Vec<PermitDoc>> {
    let rows = app.db.permits()?.into_iter();
    let now = now_ms();
    Ok(rows
        .filter(|r| r.permit.holder_pk == *holder && !r.revoked && r.permit.not_after_ms >= now)
        .map(|r| r.permit)
        .collect())
}

pub fn candidate(app: &App, path: &Path) -> Result<Candidate> {
    app.admin.key()?;
    let file: TeacherFile = read(path)?;
    if file.v != 1 {
        return Err(AppError::new("bad_permit_file"));
    }
    Ok(Candidate {
        code: key_code(&file.teacher_pk),
        known: !in_force(app, &file.teacher_pk)?.is_empty(),
        name: my_name(&file.name)?,
        teacher_pk: file.teacher_pk,
        admin_pk: file.admin_pk,
    })
}

#[derive(Debug, Clone, Deserialize)]
pub struct IssueArgs {
    pub teacher_pk: Pk,
    pub admin_pk: Option<Pk>,
    pub name: String,
    /// `None`: every room, also those of the future.
    pub rooms: Option<Vec<Uuid>>,
    pub admin: bool,
    /// The permit works also over the internet (H01-05).
    pub net: bool,
    pub not_before_ms: i64,
    pub not_after_ms: i64,
}

/// The earlier permits of the teacher are revoked: otherwise a file with fewer rights would
/// change nothing (H01-01).
pub fn issue(app: &App, args: &IssueArgs, path: &Path) -> Result<()> {
    app.admin.key()?;
    let name = my_name(&args.name)?;
    let times = args.not_before_ms < args.not_after_ms && args.not_after_ms > now_ms();
    let empty = args.rooms.as_ref().is_some_and(Vec::is_empty);
    if !times || empty || args.teacher_pk == app.teacher.public() {
        return Err(AppError::new("bad_request"));
    }
    let admin_pk = args.admin_pk.clone().filter(|_| args.admin);
    if args.admin && admin_pk.is_none() {
        return Err(AppError::new("permit_no_admin_key"));
    }
    let rooms = args.rooms.as_ref().map_or_else(
        || vec!["*".to_owned()],
        |ids| ids.iter().map(Uuid::to_string).collect(),
    );
    let permit = PermitDoc {
        serial: Uuid::new_v4(),
        holder_pk: args.teacher_pk.clone(),
        holder_name: name,
        roles: vec![Role::Teacher],
        admin_pk,
        rooms,
        net: args.net,
        not_before_ms: args.not_before_ms,
        not_after_ms: args.not_after_ms,
    };
    let old = in_force(app, &args.teacher_pk)?;
    give(app, &permit, path)?;
    if !old.is_empty() {
        let old: Vec<Uuid> = old.iter().map(|p| p.serial).collect();
        revocations::issue(app, &old)?;
        policy::sign_again(app);
    }
    Ok(())
}

/// The same permit with another end.
pub fn extend(app: &App, serial: Uuid, until_ms: i64, path: &Path) -> Result<()> {
    app.admin.key()?;
    let rows = app.db.permits()?;
    let row = rows.into_iter().find(|p| p.permit.serial == serial);
    let row = row.ok_or_else(|| AppError::new("not_found"))?;
    let now = now_ms();
    if row.mine || row.revoked || until_ms <= now {
        return Err(AppError::new("bad_request"));
    }
    let permit = PermitDoc {
        serial: Uuid::new_v4(),
        // Before 0.9.2 a deputy had the role itself, without a password.
        roles: vec![Role::Teacher],
        not_before_ms: now - DAY_MS,
        not_after_ms: until_ms,
        ..row.permit
    };
    give(app, &permit, path)
}

/// Signs, remembers and writes the file for the teacher.
fn give(app: &App, permit: &PermitDoc, path: &Path) -> Result<()> {
    let org = app.admin.key()?;
    let all = permit.rooms.iter().any(|r| r == "*");
    let rooms: Vec<_> = app
        .db
        .rooms()?
        .into_iter()
        .filter(|r| all || permit.rooms.contains(&r.room_id.to_string()))
        .collect();
    if rooms.is_empty() {
        return Err(AppError::new("permit_no_rooms"));
    }
    let agents = app.db.agents()?.into_iter();
    let agents =
        agents.filter(|a| a.state == ACTIVE && rooms.iter().any(|r| r.room_id == a.room_id));
    let doc = sign_doc(DocKind::Permit, permit, &org, None)?;
    let file = PermitFile {
        v: 1,
        permit: doc.clone(),
        agents: agents
            .map(|a| PermitAgent {
                agent_pk: a.agent_pk,
                room_id: a.room_id,
                pc_name: a.pc_name,
            })
            .collect(),
        rooms: rooms.into_iter().map(|r| r.doc).collect(),
    };
    // A permit that nobody remembers could not be revoked, so the row comes first.
    app.db.insert_permit(permit, &doc)?;
    if let Err(e) = write(path, &file) {
        app.db.delete_permit(permit.serial)?;
        return Err(e);
    }
    app.db.mark_changed()?;
    let serial = permit.serial.to_string();
    app.db
        .audit("permit_issue", Some(&serial), Some(&permit.holder_name))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PermitState {
    Active,
    Future,
    Expired,
    Revoked,
}

/// A row of the "Teachers" sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PermitInfo {
    pub serial: Uuid,
    pub name: String,
    pub code: String,
    pub admin: bool,
    /// Names; `None`: every room.
    pub rooms: Option<Vec<String>>,
    pub net: bool,
    pub not_before_ms: i64,
    pub not_after_ms: i64,
    pub state: PermitState,
    pub mine: bool,
}

/// One row for every teacher: the newest permit, with the rights of all that are in force.
pub fn list(app: &App) -> Result<Vec<PermitInfo>> {
    app.admin.key()?;
    let rooms = app.db.rooms()?;
    let name_of = |id: &String| {
        let room = rooms.iter().find(|r| r.room_id.to_string() == *id);
        room.map(|r| r.name.clone())
    };
    let now = now_ms();
    let mut holders = HashSet::new();
    let all = app.db.permits()?;
    let rows = app.db.permits()?;
    let mut list: Vec<PermitInfo> = rows
        .into_iter()
        .rev()
        .filter(|row| holders.insert(row.permit.holder_pk.clone()))
        .map(|row| {
            let mut p = row.permit;
            // Versions up to 0.9.1 left an earlier permit in force next to a narrower one.
            let theirs = |r: &&PermitRow| r.permit.holder_pk == p.holder_pk && !r.revoked;
            for other in all.iter().filter(theirs) {
                if other.permit.not_after_ms >= now && !row.revoked {
                    p.admin_pk = p.admin_pk.or_else(|| other.permit.admin_pk.clone());
                    p.net |= other.permit.net;
                    p.rooms.extend(other.permit.rooms.iter().cloned());
                }
            }
            p.rooms.sort();
            p.rooms.dedup();
            let state = if row.revoked {
                PermitState::Revoked
            } else if now > p.not_after_ms {
                PermitState::Expired
            } else if now < p.not_before_ms {
                PermitState::Future
            } else {
                PermitState::Active
            };
            PermitInfo {
                serial: p.serial,
                code: key_code(&p.holder_pk),
                name: p.holder_name,
                admin: p.admin_pk.is_some(),
                rooms: (!p.rooms.iter().any(|r| r == "*"))
                    .then(|| p.rooms.iter().filter_map(name_of).collect()),
                net: p.net,
                not_before_ms: p.not_before_ms,
                not_after_ms: p.not_after_ms,
                state,
                mine: row.mine,
            }
        })
        .collect();
    list.sort_by_key(|p| (!p.mine, p.name.to_lowercase()));
    Ok(list)
}

/// The organization is known, or the request for a permit was written.
pub fn joining(app: &App) -> Result<bool> {
    Ok(app.db.meta(M_ORG_PK)?.is_none() && app.db.meta(M_MY_NAME)?.is_some())
}
