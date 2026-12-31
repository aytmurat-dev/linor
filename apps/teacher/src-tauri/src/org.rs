//! Organization: creation, backup, restoration (1.8.4–1.8.8).

use crate::admin::Pass;
use crate::app::App;
use crate::backup::{self, More};
use crate::db::{
    AgentRow, Extra, NewOrg, NewPermit, ACTIVE, M_FORMER_PERMIT, M_MY_NAME, M_ORG_NAME, M_ORG_PK,
};
use crate::error::{AppError, Result};
use crate::keys::{load_key, read_password_key, save_password_key, OrgKeyFile};
use crate::policy;
use crate::revocations;
use crate::templates;
use base64::prelude::{Engine as _, BASE64_STANDARD as BASE64};
use linor_core::consts::{AAD_BACKUP, ADMIN_KEY_FILE, ADMIN_SEED_FILE, ORG_KEY_FILE};
use linor_core::crypto::{open, seal, KeyPair, Pk, Zeroizing};
use linor_core::doc::{sign_doc, DocKind, MembershipDoc, PermitDoc, Role, RoomDoc, SignedDoc};
use linor_core::state::atomic_write;
use linor_core::time::now_ms;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::Path;
use uuid::Uuid;

/// The key of the organization that is taking the place of the old one.
pub const NEXT_KEY_FILE: &str = "org_key.next.json";
const PERMIT_BEFORE_MS: i64 = 86_400_000;
const PERMIT_AFTER_MS: i64 = 315_360_000_000;
/// Far longer than the section stays open: the clock of a computer may be wrong.
const PASS_MS: i64 = 7 * 86_400_000;
const MIN_PASSWORD: usize = 8;
const MAX_ORG_NAME: usize = 80;
const MAX_MY_NAME: usize = 60;
const MAX_ROOM_NAME: usize = 40;
const MAX_STUDENT_NAME: usize = 80;
const MAX_CLASS_NAME: usize = 20;

/// Trims and checks a name entered by the person.
/// A change while the content is read; more than one is rare.
const BACKUP_TRIES: usize = 5;

fn name(text: &str, max: usize) -> Result<String> {
    let text = text.trim();
    let len = text.chars().count();
    if len == 0 || len > max || text.chars().any(char::is_control) {
        return Err(AppError::new("bad_name").with("max", max));
    }
    Ok(text.to_owned())
}

pub fn my_name(text: &str) -> Result<String> {
    name(text, MAX_MY_NAME)
}

pub fn template_name(text: &str) -> Result<String> {
    name(text, MAX_ROOM_NAME)
}

pub fn student_name(text: &str) -> Result<String> {
    name(text, MAX_STUDENT_NAME)
}

pub fn class_name(text: &str) -> Result<String> {
    name(text, MAX_CLASS_NAME)
}

pub fn room_name(text: &str) -> Result<String> {
    name(text, MAX_ROOM_NAME)
}

/// `linor-org-backup.lnrkey`: the key opens with the password, and the rest with the key. So
/// the names of the children are not readable, and nobody can change the file.
#[derive(Debug, Serialize, Deserialize)]
struct SealedBackup {
    v: u32,
    org_key: OrgKeyFile,
    nonce: String,
    /// Base64 of an encrypted [`Backup`].
    ct: String,
}

/// Versions up to 0.9.1 wrote it as it is, with `v` 1.
#[derive(Debug, Serialize, Deserialize)]
struct Backup {
    v: u32,
    org_name: String,
    org_key: OrgKeyFile,
    #[serde(default)]
    rooms: Vec<SignedDoc>,
    #[serde(default)]
    agents: Vec<BackupAgent>,
    #[serde(flatten)]
    more: More,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupAgent {
    agent_pk: Pk,
    room_id: Uuid,
    pc_name: String,
    membership_doc: Option<SignedDoc>,
    /// Place of the card (7.2.1).
    #[serde(default)]
    seat: Option<(i64, i64)>,
}

/// Permit for the daily work. The role `admin` needs the password, see [`owner_pass`].
pub fn my_permit(holder: Pk, holder_name: &str, org: &KeyPair) -> Result<(PermitDoc, SignedDoc)> {
    let now = now_ms();
    let permit = PermitDoc {
        serial: Uuid::new_v4(),
        holder_pk: holder,
        holder_name: holder_name.to_owned(),
        roles: vec![Role::Teacher],
        admin_pk: None,
        rooms: vec!["*".into()],
        net: true,
        not_before_ms: now - PERMIT_BEFORE_MS,
        not_after_ms: now + PERMIT_AFTER_MS,
    };
    let doc = sign_doc(DocKind::Permit, &permit, org, None)?;
    Ok((permit, doc))
}

/// Rights of the owner for one opening of the section: a new key that stays in the memory.
pub fn owner_pass(org: &KeyPair, name: &str) -> Result<Pass> {
    let key = KeyPair::generate()?;
    let now = now_ms();
    let permit = PermitDoc {
        serial: Uuid::new_v4(),
        holder_pk: key.public(),
        holder_name: name.to_owned(),
        roles: vec![Role::Admin],
        admin_pk: None,
        rooms: vec!["*".into()],
        net: true,
        not_before_ms: now - PERMIT_BEFORE_MS,
        not_after_ms: now + PASS_MS,
    };
    let doc = sign_doc(DocKind::Permit, &permit, org, None)?;
    Ok(Pass::new(key, doc))
}

pub fn check_new(app: &App) -> Result<()> {
    if app.db.meta(M_ORG_PK)?.is_some() {
        return Err(AppError::new("already_configured"));
    }
    Ok(())
}

/// The name is part of the permit, so a new one is signed, and with it the templates.
pub fn rename_me(app: &App, teacher: &str) -> Result<()> {
    let teacher = my_name(teacher)?;
    let (permit, doc) = my_permit(app.teacher.public(), &teacher, &app.admin.key()?)?;
    let templates = templates::signed_with(app, &doc)?;
    app.db.replace_my_permit(&NewPermit {
        permit: (&permit, &doc),
        templates: &templates,
        rooms: &[],
        agents: &[],
        switch: None,
    })?;
    app.db.mark_changed()
}

/// The key of this application is not the one of its permit: Windows did not open the old one,
/// or the person deleted it. The computers refuse everything until there is a new permit.
pub fn key_lost(app: &App) -> Result<bool> {
    let permit = app.db.my_permit()?;
    let permit = permit.map(|doc| doc.payload::<PermitDoc>()).transpose()?;
    Ok(permit.is_some_and(|p| p.holder_pk != app.teacher.public()))
}

pub fn read_key_file(app: &App) -> Result<OrgKeyFile> {
    let next = app.dir.join(NEXT_KEY_FILE);
    if next.exists() {
        // The key was being replaced: the database tells whether that was done.
        let new = read_password_key(&next)?
            .filter(|f| app.org_pk().ok().flatten() == Some(f.org_pk.clone()));
        if let Some(new) = new {
            write_key_file(app, &new)?;
        }
        std::fs::remove_file(&next).map_err(AppError::internal)?;
    }
    read_password_key(&app.dir.join(ORG_KEY_FILE))?.ok_or_else(|| AppError::new("bad_key_file"))
}

/// The key file is written first: a database without its key would be useless, while a
/// key file without a database is replaced by the next attempt.
pub fn write_key_file(app: &App, file: &OrgKeyFile) -> Result<()> {
    let path = app.dir.join(ORG_KEY_FILE);
    if path.exists() {
        // Left without its database. It may be the only copy of that key.
        let kept = path.with_extension(format!("{}.json", now_ms()));
        std::fs::rename(&path, kept).map_err(AppError::file)?;
    }
    save_password_key(&path, file)
}

/// What people type first, and whoever finds the key file tries first.
const COMMON: [&str; 15] = [
    "password",
    "parol",
    "qwerty",
    "qwertyui",
    "asdfgh",
    "zxcvbn",
    "iloveyou",
    "admin",
    "maktab",
    "linor",
    "teacher",
    "uzbekistan",
    // The example that the page of the first password shows.
    "yomgirkitobderaza",
    "ёмғиркитобдераза",
    "дождькнигаокно",
];

pub fn strong(password: &str) -> Result<()> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(AppError::new("weak_password").with("min", MIN_PASSWORD));
    }
    let codes: Vec<i64> = password
        .to_lowercase()
        .chars()
        .map(|c| i64::from(u32::from(c)))
        .collect();
    // The same character, or a run such as 12345678.
    let run = (-1..=1).any(|step| codes.windows(2).all(|w| w[1] - w[0] == step));
    let word: String = password.chars().filter(|c| c.is_alphabetic()).collect();
    let tail = password.chars().count() - word.chars().count();
    let common = tail < 5 && COMMON.contains(&word.to_lowercase().as_str());
    if run || common {
        return Err(AppError::new("easy_password"));
    }
    Ok(())
}

pub fn create(app: &App, org_name: &str, teacher: &str, password: &str) -> Result<()> {
    check_new(app)?;
    let org_name = name(org_name, MAX_ORG_NAME)?;
    let teacher = my_name(teacher)?;
    strong(password)?;
    let org = KeyPair::generate()?;
    let (permit, doc) = my_permit(app.teacher.public(), &teacher, &org)?;
    write_key_file(app, &OrgKeyFile::encrypt(&org, password)?)?;
    app.db.create_org(&NewOrg {
        org_pk: &org.public(),
        org_name: &org_name,
        my_name: &teacher,
        permit: (&permit, &doc),
        rooms: vec![],
        agents: vec![],
        extra: Extra::default(),
    })?;
    app.db.mark_changed()?;
    let pass = owner_pass(&org, &teacher)?;
    app.admin.unlock(Some(org), pass);
    Ok(())
}

/// The seed itself only signs.
fn backup_key(org: &KeyPair) -> Zeroizing<[u8; 32]> {
    let seed = org.seed();
    Zeroizing::new(Sha256::digest([AAD_BACKUP, &*seed].concat()).into())
}

fn seal_backup(backup: &Backup, org: &KeyPair) -> Result<Vec<u8>> {
    let text = Zeroizing::new(serde_json::to_vec(backup)?);
    let (nonce, ct) = seal(&backup_key(org), AAD_BACKUP, &text)?;
    Ok(serde_json::to_vec_pretty(&SealedBackup {
        v: 2,
        org_key: backup.org_key.clone(),
        nonce: hex::encode(nonce),
        ct: BASE64.encode(ct),
    })?)
}

/// Returns also the key of the organization.
fn open_backup(app: &App, bytes: &[u8], password: &str) -> Result<(Backup, KeyPair)> {
    let bad = || AppError::new("bad_backup");
    let Ok(file) = serde_json::from_slice::<SealedBackup>(bytes) else {
        let backup: Backup = serde_json::from_slice(bytes).map_err(|_| bad())?;
        if backup.v != 1 {
            return Err(bad());
        }
        let org = app.admin.open(&backup.org_key, password)?;
        return Ok((backup, org));
    };
    if file.v != 2 {
        return Err(bad());
    }
    let org = app.admin.open(&file.org_key, password)?;
    let nonce = hex::decode(&file.nonce).map_err(|_| bad())?;
    let nonce = nonce.try_into().map_err(|_| bad())?;
    let ct = BASE64.decode(&file.ct).map_err(|_| bad())?;
    let text = open(&backup_key(&org), AAD_BACKUP, &nonce, &ct).map_err(|_| bad())?;
    let backup = serde_json::from_slice(&Zeroizing::new(text)).map_err(|_| bad())?;
    Ok((backup, org))
}

pub fn export_backup(app: &App, path: &Path) -> Result<()> {
    // Everything in the file is of one moment.
    let mut seen = app.db.changed_ms()?;
    let mut all = content(app)?;
    for _ in 0..BACKUP_TRIES {
        let now = app.db.changed_ms()?;
        if now == seen {
            break;
        }
        seen = now;
        all = content(app)?;
    }
    let bytes = seal_backup(&all, &app.admin.key()?)?;
    atomic_write(path, &bytes).map_err(AppError::file)?;
    app.db.mark_backup(seen)
}

fn content(app: &App) -> Result<Backup> {
    let org_name = app.db.meta(M_ORG_NAME)?;
    Ok(Backup {
        v: 1,
        org_name: org_name.ok_or_else(|| AppError::new("not_configured"))?,
        org_key: read_key_file(app)?,
        rooms: app.db.rooms()?.into_iter().map(|r| r.doc).collect(),
        agents: app
            .db
            .agents()?
            .into_iter()
            .filter(|a| a.state == ACTIVE)
            .map(|a| BackupAgent {
                agent_pk: a.agent_pk,
                room_id: a.room_id,
                pc_name: a.pc_name,
                membership_doc: a.membership_doc,
                seat: a.seat,
            })
            .collect(),
        more: backup::collect(app)?,
    })
}

/// The content of a backup as the versions up to 0.9.1 wrote it.
#[cfg(test)]
pub fn open_copy(app: &App) -> serde_json::Value {
    serde_json::to_value(content(app).unwrap()).unwrap()
}

/// The permit that `restore` returned, until somebody decides about it.
pub fn former(app: &App) -> Result<Option<Uuid>> {
    let id = app.db.meta(M_FORMER_PERMIT)?;
    Ok(id.and_then(|id| id.parse().ok()))
}

/// Returns the permit of the application that wrote the file: it is revoked when that computer
/// is lost (8.7.2).
pub fn restore(app: &App, path: &Path, password: &str, teacher: &str) -> Result<Option<Uuid>> {
    check_new(app)?;
    let teacher = my_name(teacher)?;
    let bytes = std::fs::read(path).map_err(AppError::file)?;
    let bad = || AppError::new("bad_backup");
    let (backup, org) = open_backup(app, &bytes, password)?;
    let org_pk = org.public();

    // Only documents of this organization are accepted.
    let mut rooms: Vec<(RoomDoc, SignedDoc)> = Vec::new();
    for doc in backup.rooms {
        let room = doc.verified_room().map_err(|_| bad())?;
        if room.org_pk != org_pk || rooms.iter().any(|(r, _)| r.room_id == room.room_id) {
            return Err(bad());
        }
        rooms.push((room, doc));
    }
    let mut agents: Vec<AgentRow> = Vec::new();
    for a in backup.agents {
        let known_room = rooms.iter().any(|(r, _)| r.room_id == a.room_id);
        let doc_ok = a.membership_doc.as_ref().is_none_or(|doc| {
            doc.kind == DocKind::Membership
                && doc.verify_sig()
                && doc
                    .payload::<MembershipDoc>()
                    .is_ok_and(|m| m.agent_pk == a.agent_pk)
        });
        if !known_room || !doc_ok || agents.iter().any(|b| b.agent_pk == a.agent_pk) {
            return Err(bad());
        }
        agents.push(AgentRow {
            agent_pk: a.agent_pk,
            room_id: a.room_id,
            pc_name: a.pc_name,
            state: ACTIVE.into(),
            membership_doc: a.membership_doc,
            last_ip: None,
            first_seen_ms: None,
            last_seen_ms: None,
            agent_ver: None,
            base_serial: 0,
            seat: a.seat,
        });
    }

    let (permit, doc) = my_permit(app.teacher.public(), &teacher, &org)?;
    let known: HashSet<Uuid> = rooms.iter().map(|(r, _)| r.room_id).collect();
    let former = backup.more.former_permit();
    let extra = backup.more.check(app, &org_pk, &known, &doc)?;
    write_key_file(app, &backup.org_key)?;
    // Before the rest: the question must not be lost when the application is closed here.
    let asked = former.map(|id| id.to_string()).unwrap_or_default();
    app.db.set_meta(M_FORMER_PERMIT, &asked)?;
    app.db.create_org(&NewOrg {
        org_pk: &org_pk,
        org_name: &backup.org_name,
        my_name: &teacher,
        permit: (&permit, &doc),
        rooms,
        agents,
        extra,
    })?;
    // The permit of this application is new, so the file just read is not complete any more.
    app.db.mark_changed()?;
    let pass = owner_pass(&org, &teacher)?;
    app.admin.unlock(Some(org), pass);
    Ok(former)
}

/// What this application may do in the administration section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    /// Has the organization key.
    Owner,
    /// The permit names an administration key of this application (8.1.6).
    Deputy,
    None,
}

pub fn access(app: &App) -> Result<Access> {
    if app.dir.join(ORG_KEY_FILE).exists() {
        return Ok(Access::Owner);
    }
    Ok(match admin_pk(app)? {
        Some(_) => Access::Deputy,
        None => Access::None,
    })
}

/// Key that the permit of this application makes an administrator.
pub fn admin_pk(app: &App) -> Result<Option<Pk>> {
    let permit = app.db.my_permit()?;
    let permit = permit.map(|doc| doc.payload::<PermitDoc>()).transpose()?;
    Ok(permit.and_then(|p| p.admin_pk))
}

/// The administration key of a deputy that waits for its first password.
pub fn new_admin_key(app: &App) -> Result<Option<KeyPair>> {
    let seed = app.dir.join(ADMIN_SEED_FILE);
    if app.dir.join(ADMIN_KEY_FILE).exists() || !seed.exists() {
        return Ok(None);
    }
    let key = load_key(&seed)?;
    // Another key would only get refusals from the computers.
    Ok((Some(key.public()) == admin_pk(app)?).then_some(key))
}

fn deputy_pass(app: &App, key: KeyPair) -> Result<Pass> {
    let permit = app.db.my_permit()?;
    let permit = permit.ok_or_else(|| AppError::new("not_configured"))?;
    Ok(Pass::new(key, permit))
}

pub fn unlock(app: &App, password: &str) -> Result<()> {
    match access(app)? {
        Access::Owner => {
            let org = app.admin.open(&read_key_file(app)?, password)?;
            let name = app.db.meta(M_MY_NAME)?.unwrap_or_default();
            let pass = owner_pass(&org, &name)?;
            app.admin.unlock(Some(org), pass);
            let permit = app.db.my_permit()?;
            let permit = permit.map(|doc| doc.payload::<PermitDoc>()).transpose()?;
            // Versions up to 0.9.1 kept a permit that opened everything without the password.
            let open = permit.is_some_and(|p| p.roles.contains(&Role::Admin));
            if open || key_lost(app)? {
                revocations::renew_mine(app)?;
            }
        }
        Access::Deputy => {
            let file = read_password_key(&app.dir.join(ADMIN_KEY_FILE))?;
            let Some(file) = file else {
                let new = new_admin_key(app)?.is_some();
                let code = if new { "no_password" } else { "bad_key_file" };
                return Err(AppError::new(code));
            };
            let key = app.admin.open(&file, password)?;
            if Some(key.public()) != admin_pk(app)? {
                return Err(AppError::new("bad_key_file"));
            }
            app.admin.unlock(None, deputy_pass(app, key)?);
        }
        Access::None => return Err(AppError::new("forbidden")),
    }
    policy::sign_again(app);
    app.db.audit("admin_unlock", None, None)
}

/// Encrypts the key of the section with another password. The backups that were made before
/// open only with the old one.
pub fn change_password(app: &App, old: &str, new: &str) -> Result<()> {
    let owner = match access(app)? {
        Access::Owner => true,
        Access::Deputy => false,
        Access::None => return Err(AppError::new("forbidden")),
    };
    let path = app
        .dir
        .join(if owner { ORG_KEY_FILE } else { ADMIN_KEY_FILE });
    let file = read_password_key(&path)?;
    let file = file.ok_or_else(|| AppError::new("bad_key_file"))?;
    let key = app.admin.open(&file, old)?;
    strong(new)?;
    save_password_key(&path, &OrgKeyFile::encrypt(&key, new)?)?;
    app.db.mark_changed()?;
    app.db.audit("admin_password", None, None)
}

/// The first password of a deputy administrator; opens the section.
pub fn set_password(app: &App, password: &str) -> Result<()> {
    if access(app)? != Access::Deputy {
        return Err(AppError::new("bad_request"));
    }
    let key = new_admin_key(app)?.ok_or_else(|| AppError::new("bad_request"))?;
    strong(password)?;
    save_password_key(
        &app.dir.join(ADMIN_KEY_FILE),
        &OrgKeyFile::encrypt(&key, password)?,
    )?;
    std::fs::remove_file(app.dir.join(ADMIN_SEED_FILE)).map_err(AppError::internal)?;
    app.admin.unlock(None, deputy_pass(app, key)?);
    app.db.audit("admin_unlock", None, None)
}

/// Signs as an administrator: with the organization key, or else with the administration key
/// of a deputy and its permit (D.3).
pub fn admin_sign<T: Serialize>(app: &App, kind: DocKind, payload: &T) -> Result<SignedDoc> {
    match app.admin.key() {
        Ok(org) => Ok(sign_doc(kind, payload, &org, None)?),
        Err(e) if e.code == "org_key_needed" => {
            let pass = app.admin.pass()?;
            Ok(sign_doc(
                kind,
                payload,
                &pass.key,
                Some(pass.permit.clone()),
            )?)
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rooms;
    use crate::testing::TempDir;
    use linor_core::permit::verify_permit;

    fn app(dir: &TempDir) -> App {
        App::open(dir.path()).unwrap()
    }

    #[test]
    fn created_permit_is_valid() {
        let dir = TempDir::new();
        let app = app(&dir);
        assert_eq!(
            create(&app, "O", "T", "short").unwrap_err().code,
            "weak_password"
        );
        assert_eq!(
            create(&app, " ", "T", "olma-anor-1").unwrap_err().code,
            "bad_name"
        );
        create(&app, " Maktab ", "Ustoz", "olma-anor-1").unwrap();
        let again = create(&app, "O", "T", "olma-anor-1").unwrap_err();
        assert_eq!(again.code, "already_configured");
        assert_eq!(app.db.meta(M_ORG_NAME).unwrap().as_deref(), Some("Maktab"));
        let org_pk = Pk::new(app.db.meta(M_ORG_PK).unwrap().unwrap()).unwrap();
        let permit = app.db.my_permit().unwrap().unwrap();
        let me = app.teacher.public();
        let doc = verify_permit(&permit, &org_pk, &me, Uuid::new_v4(), now_ms(), &[]).unwrap();
        assert_eq!(doc.holder_name, "Ustoz");
        assert_eq!(doc.roles, [Role::Teacher]);
    }

    #[test]
    fn unlocking_is_audited() {
        let dir = TempDir::new();
        let app = app(&dir);
        create(&app, "O", "T", "olma-anor-1").unwrap();
        app.admin.lock();
        assert_eq!(rooms::create(&app, "R").unwrap_err().code, "admin_locked");
        assert_eq!(
            unlock(&app, "olma-anor-2").unwrap_err().code,
            "wrong_password"
        );
        unlock(&app, "olma-anor-1").unwrap();
        rooms::create(&app, "R").unwrap();
        assert_eq!(app.db.audit_actions(), ["admin_unlock"]);
        rename_me(&app, "Yangi").unwrap();
        let permit = app.db.my_permit().unwrap().unwrap();
        assert_eq!(permit.payload::<PermitDoc>().unwrap().holder_name, "Yangi");
    }

    #[test]
    fn another_password() {
        let dir = TempDir::new();
        let app = app(&dir);
        for easy in [
            "12345678",
            "87654321",
            "aaaaaaaa",
            "Password1",
            "qwerty12",
            "yomg'ir kitob deraza",
        ] {
            let refused = create(&app, "O", "Ega", easy).unwrap_err();
            assert_eq!(refused.code, "easy_password", "{easy}");
        }
        // A key file without its database: it may be the only copy.
        std::fs::write(dir.path().join(ORG_KEY_FILE), "old").unwrap();
        create(&app, "O", "Ega", "olma-anor-1").unwrap();
        let files = std::fs::read_dir(dir.path()).unwrap();
        let kept = files.filter(|f| {
            let path = f.as_ref().unwrap().path();
            std::fs::read(path).is_ok_and(|text| text == b"old")
        });
        assert_eq!(kept.count(), 1);

        let code = |r: Result<()>| r.unwrap_err().code;
        let change = |old, new| change_password(&app, old, new);
        assert_eq!(code(change("nope", "olma-anor-2")), "wrong_password");
        assert_eq!(code(change("olma-anor-1", "short")), "weak_password");
        change("olma-anor-1", "olma-anor-2").unwrap();
        app.admin.lock();
        assert_eq!(code(unlock(&app, "olma-anor-1")), "wrong_password");
        unlock(&app, "olma-anor-2").unwrap();
        assert!(app.db.backup_stale().unwrap());
    }

    #[test]
    fn backup_and_restore() {
        let (dir, dir2) = (TempDir::new(), TempDir::new());
        let first = app(&dir);
        create(&first, "Maktab", "Ustoz", "olma-anor-1").unwrap();
        let room_id = rooms::create(&first, "9-xona").unwrap();
        let pc = KeyPair::generate().unwrap().public();
        let gone = KeyPair::generate().unwrap().public();
        first
            .db
            .insert_agent(&pc, room_id, "PC-1", "pending")
            .unwrap();
        first
            .db
            .insert_agent(&gone, room_id, "PC-2", "removed")
            .unwrap();
        let payload = MembershipDoc {
            room_id,
            agent_pk: pc.clone(),
            pc_name: "PC-1".into(),
            approved_ms: 0,
        };
        let org = first.admin.key().unwrap();
        let doc = sign_doc(DocKind::Membership, &payload, &org, None).unwrap();
        first.db.approve_agent(&pc, "PC-1", &doc).unwrap();
        assert!(first.db.backup_stale().unwrap());
        let file = dir.path().join("b.lnrkey");
        export_backup(&first, &file).unwrap();
        assert!(!first.db.backup_stale().unwrap());

        let second = app(&dir2);
        let wrong = restore(&second, &file, "olma-anor-2", "Yangi").unwrap_err();
        assert_eq!(wrong.code, "wrong_password");
        restore(&second, &file, "olma-anor-1", "Yangi").unwrap();
        assert_eq!(
            second.db.meta(M_ORG_PK).unwrap(),
            first.db.meta(M_ORG_PK).unwrap()
        );
        assert_eq!(second.db.rooms().unwrap(), first.db.rooms().unwrap());
        let agents = second.db.agents().unwrap();
        assert_eq!(agents.len(), 1);
        assert_eq!(
            (&agents[0].agent_pk, &agents[0].membership_doc),
            (&pc, &Some(doc))
        );
        // Works like the original: the key opens with the same password.
        second.admin.lock();
        unlock(&second, "olma-anor-1").unwrap();
        // The file does not know the new permit of this application.
        assert!(second.db.backup_stale().unwrap());

        // Nothing but the key file can be read, and no byte can be changed.
        let mut json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert!(!json.to_string().contains("PC-1"));
        json["ct"] = json["ct"].as_str().unwrap().replacen('A', "B", 1).into();
        std::fs::write(&file, json.to_string()).unwrap();
        let dir4 = TempDir::new();
        let refused = restore(&app(&dir4), &file, "olma-anor-1", "X").unwrap_err();
        assert_eq!(refused.code, "bad_backup");

        // An open file of an earlier version asks for a new backup.
        let mut json = open_copy(&first);
        std::fs::write(&file, json.to_string()).unwrap();
        let fourth = app(&dir4);
        restore(&fourth, &file, "olma-anor-1", "X").unwrap();
        assert!(fourth.db.backup_stale().unwrap());

        // A room of another organization is refused.
        let foreign = KeyPair::generate().unwrap();
        let mut room = first.db.rooms().unwrap()[0].doc.verified_room().unwrap();
        room.org_pk = foreign.public();
        let doc = sign_doc(DocKind::Room, &room, &foreign, None).unwrap();
        json["rooms"][0] = serde_json::to_value(doc).unwrap();
        std::fs::write(&file, json.to_string()).unwrap();
        let dir3 = TempDir::new();
        let refused = restore(&app(&dir3), &file, "olma-anor-1", "X").unwrap_err();
        assert_eq!(refused.code, "bad_backup");
    }
}
