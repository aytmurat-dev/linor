//! Permits of other teachers and deputy administrators (8.1).

use crate::admin::Pass;
use crate::app::App;
use crate::db::{NewPermit, ACTIVE, PENDING, REMOVED};
use crate::discovery::{check_membership, on_here};
use crate::error::Result;
use crate::lesson_tests::{Pc, Room};
use crate::permits::{self, Candidate, IssueArgs, PermitState};
use crate::policy::{self, accept_elsewhere, publish, published};
use crate::testing::TempDir;
use crate::{agents, lesson, org, rooms};
use linor_core::consts::{ADMIN_KEY_FILE, ADMIN_SEED_FILE, ORG_KEY_FILE, TEACHER_KEY_FILE};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::doc::{sign_doc, DocKind, PermitDoc, Role, SignedDoc};
use linor_core::permit::SignerCheck;
use linor_core::policy::base::{BasePolicy, PolicySettings};
use linor_core::proto::{AgentState, Here, Kept};
use linor_core::time::now_ms;
use serde_json::{json, Value};
use std::net::Ipv4Addr;
use std::path::Path;
use uuid::Uuid;

const DAY: i64 = 86_400_000;

fn new_app(dir: &TempDir) -> App {
    App::open(dir.path()).unwrap()
}

fn args(candidate: &Candidate, rooms: Option<Vec<Uuid>>, admin: bool) -> IssueArgs {
    IssueArgs {
        teacher_pk: candidate.teacher_pk.clone(),
        admin_pk: candidate.admin_pk.clone(),
        name: candidate.name.clone(),
        rooms,
        admin,
        net: true,
        not_before_ms: now_ms() - DAY,
        not_after_ms: now_ms() + 365 * DAY,
    }
}

fn change(path: &Path, edit: impl FnOnce(&mut Value)) {
    let mut json: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    edit(&mut json);
    std::fs::write(path, json.to_string()).unwrap();
}

/// Gives `app` a permit for the rooms of `owner`.
pub fn enter(owner: &App, app: &App, dir: &TempDir, name: &str, admin: bool) {
    let (ask, permit) = (
        dir.path().join("a.lnrteacher"),
        dir.path().join("a.lnrpermit"),
    );
    permits::ask(app, name, &ask).unwrap();
    let candidate = permits::candidate(owner, &ask).unwrap();
    permits::issue(owner, &args(&candidate, None, admin), &permit).unwrap();
    permits::join(app, &permit).unwrap();
}

#[test]
fn both_files() {
    let (dir, dir2, dir3) = (TempDir::new(), TempDir::new(), TempDir::new());
    let (owner, app) = (new_app(&dir), new_app(&dir2));
    org::create(&owner, "Maktab", "Ega", "olma-anor-1").unwrap();
    let known = rooms::create(&owner, "9-xona").unwrap();
    rooms::create(&owner, "10-xona").unwrap();
    let pc = KeyPair::generate().unwrap().public();
    owner.db.insert_agent(&pc, known, "PC-1", "active").unwrap();
    let waiting = KeyPair::generate().unwrap().public();
    owner
        .db
        .insert_agent(&waiting, known, "X", "pending")
        .unwrap();

    let ask = dir.path().join("a.lnrteacher");
    assert!(!permits::joining(&app).unwrap());
    permits::ask(&app, " Karim ", &ask).unwrap();
    assert!(permits::joining(&app).unwrap());
    let karim = permits::candidate(&owner, &ask).unwrap();
    assert_eq!(karim.name, "Karim");
    assert!(app
        .teacher
        .public()
        .as_str()
        .starts_with(&karim.code[..4].to_lowercase()));
    // 80 bits: nobody finds another key with the same code.
    assert!(karim.code.len() == 24 && !karim.known);

    let file = dir.path().join("a.lnrpermit");
    let code = |r: Result<()>| r.unwrap_err().code;
    let mut wrong = args(&karim, Some(vec![]), false);
    assert_eq!(code(permits::issue(&owner, &wrong, &file)), "bad_request");
    wrong.rooms = Some(vec![Uuid::new_v4()]);
    assert_eq!(
        code(permits::issue(&owner, &wrong, &file)),
        "permit_no_rooms"
    );
    let nowhere = dir.path().join("no").join("a.lnrpermit");
    let one = args(&karim, Some(vec![known]), false);
    assert_eq!(code(permits::issue(&owner, &one, &nowhere)), "file");
    assert_eq!(permits::list(&owner).unwrap().len(), 1);
    permits::issue(&owner, &one, &file).unwrap();
    let list = permits::list(&owner).unwrap();
    assert!(list[0].mine && list[0].rooms.is_none());
    assert_eq!(list[1].rooms, Some(vec!["9-xona".to_owned()]));
    assert_eq!((list[1].state, list[1].admin), (PermitState::Active, false));
    assert_eq!(owner.db.audit_actions(), ["permit_issue"]);

    // A file for somebody else, and damaged ones.
    let other = new_app(&dir3);
    assert_eq!(code(permits::join(&other, &file)), "permit_not_mine");
    let good = std::fs::read(&file).unwrap();
    let stranger = KeyPair::generate().unwrap();
    let mut room = owner.db.room(known).unwrap().doc.verified_room().unwrap();
    room.org_pk = stranger.public();
    let foreign = sign_doc(DocKind::Room, &room, &stranger, None).unwrap();
    let denied = owner
        .db
        .rooms()
        .unwrap()
        .into_iter()
        .find(|r| r.room_id != known);
    let denied = denied.unwrap().doc;
    type Edit = Box<dyn FnOnce(&mut Value)>;
    let edits: Vec<Edit> = vec![
        Box::new(|j| j["v"] = json!(2)),
        Box::new(|j| j["rooms"] = json!([])),
        Box::new(|j| j["permit"]["sig"] = j["rooms"][0]["sig"].clone()),
        Box::new(|j| j["rooms"][0]["sig"] = j["permit"]["sig"].clone()),
        Box::new(move |j| j["rooms"][0] = serde_json::to_value(foreign).unwrap()),
        Box::new(move |j| j["rooms"][0] = serde_json::to_value(denied).unwrap()),
        Box::new(|j| j["rooms"] = json!([j["rooms"][0], j["rooms"][0]])),
        Box::new(|j| j["agents"][0]["room_id"] = json!(Uuid::new_v4())),
        Box::new(|j| j["agents"][0]["pc_name"] = json!("a\nb")),
    ];
    for (n, edit) in edits.into_iter().enumerate() {
        std::fs::write(&file, &good).unwrap();
        change(&file, edit);
        assert_eq!(code(permits::join(&app, &file)), "bad_permit_file", "{n}");
    }
    let signed = |not_after_ms| {
        let mut permit: PermitDoc = serde_json::from_slice::<Value>(&good)
            .and_then(|j| serde_json::from_value::<SignedDoc>(j["permit"].clone()))
            .unwrap()
            .payload()
            .unwrap();
        permit.not_after_ms = not_after_ms;
        let org = owner.admin.key().unwrap();
        serde_json::to_value(sign_doc(DocKind::Permit, &permit, &org, None).unwrap()).unwrap()
    };
    std::fs::write(&file, &good).unwrap();
    change(&file, |j| j["permit"] = signed(now_ms() - DAY));
    assert_eq!(code(permits::join(&app, &file)), "permit_expired");
    assert!(app.org_pk().unwrap().is_none());

    std::fs::write(&file, &good).unwrap();
    permits::join(&app, &file).unwrap();
    assert_eq!(app.org_pk().unwrap(), owner.org_pk().unwrap());
    let rows = app.db.rooms().unwrap();
    assert!(rows.len() == 1 && rows[0].room_id == known);
    let pcs = app.db.agents().unwrap();
    assert!(pcs.len() == 1 && pcs[0].agent_pk == pc && pcs[0].state == "active");
    assert_eq!(code(permits::join(&app, &file)), "already_configured");
    assert_eq!(org::access(&app).unwrap(), org::Access::None);
    assert_eq!(
        org::unlock(&app, "olma-anor-1").unwrap_err().code,
        "forbidden"
    );

    // One year more, now with a new computer.
    let new = KeyPair::generate().unwrap().public();
    owner
        .db
        .insert_agent(&new, known, "PC-2", "active")
        .unwrap();
    rooms::rename(&owner, known, "9-A").unwrap();
    permits::extend(&owner, list[1].serial, now_ms() + 86_400_000, &file).unwrap();
    permits::renew(&app, &file).unwrap();
    permits::renew(&app, &file).unwrap();
    assert_eq!(app.db.rooms().unwrap()[0].name, "9-A");
    assert_eq!(app.db.agents().unwrap().len(), 2);
    let again = permits::list(&owner).unwrap();
    assert!(again.len() == 2 && again[1].serial != list[1].serial);
    let mine = app.db.my_permit().unwrap().unwrap();
    assert_eq!(mine.payload::<PermitDoc>().unwrap().serial, again[1].serial);

    let stranger = new_app(&dir3);
    org::create(&stranger, "B", "T", "olma-anor-1").unwrap();
    let room = rooms::create(&stranger, "B").unwrap();
    permits::issue(&stranger, &args(&karim, Some(vec![room]), false), &file).unwrap();
    assert_eq!(code(permits::renew(&app, &file)), "permit_other_org");
}

#[test]
fn password_of_a_deputy() {
    let (dir, dir2) = (TempDir::new(), TempDir::new());
    let (owner, app) = (new_app(&dir), new_app(&dir2));
    org::create(&owner, "O", "Ega", "olma-anor-1").unwrap();
    assert_eq!(org::access(&owner).unwrap(), org::Access::Owner);
    rooms::create(&owner, "R").unwrap();
    enter(&owner, &app, &dir, "Yordamchi", true);
    assert_eq!(org::access(&app).unwrap(), org::Access::Deputy);

    let code = |r: Result<()>| r.unwrap_err().code;
    assert_eq!(code(org::unlock(&app, "")), "no_password");
    assert_eq!(code(org::set_password(&app, "short")), "weak_password");
    assert_eq!(
        code(org::set_password(&owner, "olma-anor-2")),
        "bad_request"
    );
    org::set_password(&app, "olma-anor-2").unwrap();
    assert!(app.admin.is_unlocked());
    // Set once: whoever sits here later cannot replace it.
    assert_eq!(code(org::set_password(&app, "olma-anor-3")), "bad_request");
    app.admin.lock();
    assert_eq!(code(org::unlock(&app, "olma-anor-3")), "wrong_password");
    org::unlock(&app, "olma-anor-2").unwrap();
    // Without the encrypted key there is no way back in, also not with a new password (V09S-02).
    app.admin.lock();
    let key = app.dir.join(ADMIN_KEY_FILE);
    let kept = std::fs::read(&key).unwrap();
    std::fs::remove_file(&key).unwrap();
    assert_eq!(code(org::unlock(&app, "olma-anor-2")), "bad_key_file");
    assert_eq!(code(org::set_password(&app, "olma-anor-3")), "bad_request");
    crate::keys::load_key(&app.dir.join(ADMIN_SEED_FILE)).unwrap();
    assert_eq!(code(org::set_password(&app, "olma-anor-3")), "bad_request");
    std::fs::write(&key, kept).unwrap();
    org::unlock(&app, "olma-anor-2").unwrap();
    // The sheets of the organization stay closed.
    let refused = rooms::create(&app, "X").unwrap_err();
    assert_eq!(refused.code, "org_key_needed");
    assert_eq!(permits::list(&app).unwrap_err().code, "org_key_needed");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_closed_section_gives_no_rights() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    let app = &room.app;
    app.admin.lock();
    let refused = agents::rename(app, &pc.pk, "PC-07").await.unwrap_err();
    assert_eq!(refused.code, "admin_locked");
    // The file of the organization key is out of the way.
    let key = app.dir.join(ORG_KEY_FILE);
    std::fs::rename(&key, app.dir.join("x")).unwrap();
    assert_eq!(org::access(app).unwrap(), org::Access::None);
    assert!(org::set_password(app, "olma-anor-2").is_err());
    // The computers do not take the daily permit for one of an administrator either.
    let mine = app.db.my_permit().unwrap().unwrap();
    app.admin.unlock(None, Pass::new(app.teacher.clone(), mine));
    let refused = agents::rename(app, &pc.pk, "PC-07").await.unwrap_err();
    assert_eq!(refused.code, "forbidden");
}

#[test]
fn an_old_permit_without_a_password_is_replaced() {
    let dir = TempDir::new();
    let app = new_app(&dir);
    org::create(&app, "O", "Ega", "olma-anor-1").unwrap();
    let mut old: PermitDoc = app.db.my_permit().unwrap().unwrap().payload().unwrap();
    old.serial = Uuid::new_v4();
    old.roles = vec![Role::Teacher, Role::Admin];
    let doc = sign_doc(DocKind::Permit, &old, &app.admin.key().unwrap(), None).unwrap();
    let new = NewPermit {
        permit: (&old, &doc),
        templates: &[],
        rooms: &[],
        agents: &[],
        switch: None,
    };
    app.db.replace_my_permit(&new).unwrap();
    app.admin.lock();
    org::unlock(&app, "olma-anor-1").unwrap();
    let mine: PermitDoc = app.db.my_permit().unwrap().unwrap().payload().unwrap();
    assert_eq!(mine.roles, [Role::Teacher]);
    assert!(crate::revocations::is_revoked(&app, old.serial).unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deputy_approves_and_publishes() {
    let room = Room::new().await;
    let id = room.room_id;
    let pc = room.add("PC-01").await;
    let deputy = room.other("Yordamchi", true).await;
    org::set_password(&deputy.app, "olma-anor-2").unwrap();
    deputy.see(&pc);

    let mut settings = PolicySettings::default();
    settings.lesson.may_dev_mode = true;
    policy::set_draft(&deputy.app, id, &settings).unwrap();
    let done = publish(&deputy.app, id, false).await.unwrap();
    assert_eq!(done[0].error, None);
    let doc = deputy.app.db.policy(id).unwrap().published.unwrap().doc;
    let org_pk = room.app.org_pk().unwrap().unwrap();
    assert_ne!(doc.signer, org_pk);
    let signer = SignerCheck {
        org_pk: &org_pk,
        room_id: Some(id),
        revoked: &[],
    };
    signer.new_admin(&doc, now_ms(), now_ms()).unwrap();
    agents::rename(&deputy.app, &pc.pk, "PC-07").await.unwrap();

    // The owner is told about it before the own rules go out, and takes them.
    let refused = publish(&room.app, id, false).await.unwrap_err();
    assert_eq!(refused.code, "policy_changed_elsewhere");
    assert_eq!(refused.params["name"], "Yordamchi");
    assert_eq!(refused.params["can_accept"], true);
    let now = policy::status(&room.app, id).unwrap();
    let theirs: BasePolicy = doc.payload().unwrap();
    assert!(now.can_accept && now.foreign_ms == Some(theirs.issued_ms));
    assert_eq!(room.app.db.policy(id).unwrap().published, None);
    accept_elsewhere(&room.app, id).unwrap();
    let ours = published(&room.app, id).unwrap().unwrap();
    assert!(ours.settings.lesson.may_dev_mode && ours.serial == 2);
    // Signed again: it does not need the permit of the deputy.
    let signed = room.app.db.policy(id).unwrap().published.unwrap().doc;
    assert_eq!(signed.signer, org_pk);
    assert_eq!(room.app.db.policy(id).unwrap().draft, settings);
    let now = policy::status(&room.app, id).unwrap();
    assert!(!now.unpublished && now.foreign.is_none());
    let nothing = accept_elsewhere(&room.app, id).unwrap_err();
    assert_eq!(nothing.code, "not_found");

    // Now the owner publishes, and the deputy insists.
    assert_eq!(publish(&room.app, id, false).await.unwrap()[0].error, None);
    policy::set_draft(&deputy.app, id, &PolicySettings::default()).unwrap();
    let refused = publish(&deputy.app, id, false).await.unwrap_err();
    assert_eq!(refused.params["name"], "O");
    assert_eq!(publish(&deputy.app, id, true).await.unwrap()[0].error, None);
    assert_eq!(published(&deputy.app, id).unwrap().unwrap().serial, 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_teacher_runs_a_lesson() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    let teacher = room.other("Karim", false).await;
    teacher.see(&pc);
    teacher.wait_pcs("connected", |p| p.connected).await;
    lesson::start(&teacher.app, room.room_id, None)
        .await
        .unwrap();
    let owner = pc.app.inner().lesson.as_ref().map(|l| l.owner_name.clone());
    assert_eq!(owner.as_deref(), Some("Karim"));
    assert_eq!(pc.app.here(1).lesson_of.as_deref(), Some("Karim"));
}

/// The reply of a computer to a probe, signed as in the network.
fn reply(key: &KeyPair, room: &Room, pc: Option<&Pc>) -> Here {
    let info = pc.map(|pc| pc.app.here(pc.addr.port()));
    let kept = info.map(|i| i.kept).unwrap_or_default();
    let mut here = Here {
        v: 1,
        nonce: String::new(),
        agent_pk: key.public(),
        lan_port: pc.map_or(9, |pc| pc.addr.port()),
        state: AgentState::Active,
        room_id: Some(room.room_id),
        pc_name: "PC-01".into(),
        ver: "1".into(),
        kept,
        ip: Ipv4Addr::LOCALHOST.into(),
        sig: String::new(),
        lesson_of: None,
        asks_install: false,
    };
    here.sign(key);
    here
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_signed_approval_makes_a_computer_active() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    let deputy = room.other("Yordamchi", true).await;
    let app = &deputy.app;
    let ip = Ipv4Addr::LOCALHOST.into();
    let state = |pk: &Pk| app.db.agent(pk).unwrap().state;

    // A computer that the owner has approved proves it to the deputy. The permit file named it.
    assert!(app.db.agent(&pc.pk).unwrap().membership_doc.is_none());
    app.db.set_agent_state(&pc.pk, PENDING).unwrap();
    let identity = pc.app.identity.clone();
    assert!(on_here(app, &reply(&identity, &room, Some(&pc)), ip).unwrap());
    assert_eq!(state(&pc.pk), PENDING);
    check_membership(app, &pc.pk).await.unwrap();
    assert_eq!(state(&pc.pk), ACTIVE);
    assert!(!on_here(app, &reply(&identity, &room, Some(&pc)), ip).unwrap());

    // A key without an approval only says so.
    let thief = KeyPair::generate().unwrap();
    assert!(on_here(app, &reply(&thief, &room, None), ip).unwrap());
    assert!(check_membership(app, &thief.public()).await.is_err());
    assert_eq!(state(&thief.public()), PENDING);

    // After the removal the old approval does not bring the computer back.
    app.db.set_agent_state(&pc.pk, REMOVED).unwrap();
    on_here(app, &reply(&identity, &room, Some(&pc)), ip).unwrap();
    check_membership(app, &pc.pk).await.unwrap_err();
    assert_eq!(state(&pc.pk), REMOVED);
    // It was away then. An administrator takes it out of the room when it shows up.
    org::set_password(app, "olma-anor-2").unwrap();
    assert!(on_here(app, &reply(&identity, &room, Some(&pc)), ip).unwrap());
    check_membership(app, &pc.pk).await.unwrap();
    assert!(*pc.app.shutdown.borrow() || !pc.dir.join("state").join("room.json").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_approval_is_brought_again() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    let ip = Ipv4Addr::LOCALHOST.into();
    pc.app.inner().membership = None;
    let mut here = reply(&pc.app.identity, &room, Some(&pc));
    here.state = AgentState::Pending;
    here.sign(&pc.app.identity);
    room.app.admin.lock();
    assert!(!on_here(&room.app, &here, ip).unwrap());
    org::unlock(&room.app, "olma-anor-1").unwrap();
    assert!(on_here(&room.app, &here, ip).unwrap());
    check_membership(&room.app, &pc.pk).await.unwrap();
    assert_eq!(pc.app.state(), AgentState::Active);
}

#[test]
fn a_new_permit_takes_the_place_of_the_old_one() {
    let (dir, dir2) = (TempDir::new(), TempDir::new());
    let (owner, app) = (new_app(&dir), new_app(&dir2));
    org::create(&owner, "O", "Ega", "olma-anor-1").unwrap();
    let (one, two) = (
        rooms::create(&owner, "R1").unwrap(),
        rooms::create(&owner, "R2").unwrap(),
    );
    let key = || KeyPair::generate().unwrap().public();
    let (a, b, late) = (key(), key(), key());
    owner.db.insert_agent(&a, one, "PC-1", ACTIVE).unwrap();
    owner.db.insert_agent(&b, one, "PC-2", ACTIVE).unwrap();
    enter(&owner, &app, &dir, "Yordamchi", true);
    let wide: PermitDoc = app.db.my_permit().unwrap().unwrap().payload().unwrap();
    app.db.insert_agent(&late, two, "PC-3", ACTIVE).unwrap();

    // Fewer rights: the old file must not give them back (H01-01).
    owner.db.set_agent_state(&b, REMOVED).unwrap();
    owner.db.rename_agent(&a, "PC-9").unwrap();
    let (ask, file) = (
        dir.path().join("b.lnrteacher"),
        dir.path().join("b.lnrpermit"),
    );
    // `ask` is for a new application or one that has lost its key.
    assert_eq!(
        permits::ask(&app, "X", &ask).unwrap_err().code,
        "already_configured"
    );
    let ask = dir.path().join("a.lnrteacher");
    let candidate = permits::candidate(&owner, &ask).unwrap();
    assert!(candidate.known);
    permits::issue(&owner, &args(&candidate, Some(vec![one]), false), &file).unwrap();
    assert!(crate::revocations::is_revoked(&owner, wide.serial).unwrap());
    assert!(!permits::list(&owner).unwrap()[1].admin);

    // What the file does not name is gone here; the journal of the room stays.
    permits::renew(&app, &file).unwrap();
    let rooms: Vec<Uuid> = app.db.rooms().unwrap().iter().map(|r| r.room_id).collect();
    assert_eq!(rooms, [one]);
    assert_eq!(app.db.hidden_rooms().unwrap(), [two]);
    let agent = |pk| app.db.agent(pk).unwrap();
    assert_eq!(
        (agent(&a).state.as_str(), agent(&a).pc_name.as_str()),
        (ACTIVE, "PC-9")
    );
    assert_eq!(
        (agent(&b).state.as_str(), agent(&late).state.as_str()),
        (REMOVED, REMOVED)
    );
}

#[test]
fn an_application_that_lost_its_key_gets_a_new_permit() {
    let (dir, dir2) = (TempDir::new(), TempDir::new());
    let (owner, app) = (new_app(&dir), new_app(&dir2));
    org::create(&owner, "O", "Ega", "olma-anor-1").unwrap();
    rooms::create(&owner, "R").unwrap();
    enter(&owner, &app, &dir, "Karim", false);
    let old = app.teacher.public();
    let damage = |app: App| {
        let dir = app.dir.clone();
        drop(app);
        std::fs::write(dir.join(TEACHER_KEY_FILE), b"nothing").unwrap();
        App::open(&dir).unwrap()
    };
    let app = damage(app);
    assert!(app.teacher.public() != old && org::key_lost(&app).unwrap());
    let (ask, file) = (
        dir.path().join("b.lnrteacher"),
        dir.path().join("b.lnrpermit"),
    );
    permits::ask(&app, "Karim", &ask).unwrap();
    let karim = permits::candidate(&owner, &ask).unwrap();
    permits::issue(&owner, &args(&karim, None, false), &file).unwrap();
    permits::renew(&app, &file).unwrap();
    assert!(!org::key_lost(&app).unwrap());

    // The owner only opens the section.
    let before: PermitDoc = owner.db.my_permit().unwrap().unwrap().payload().unwrap();
    let owner = damage(owner);
    assert!(org::key_lost(&owner).unwrap());
    org::unlock(&owner, "olma-anor-1").unwrap();
    assert!(!org::key_lost(&owner).unwrap());
    assert!(crate::revocations::is_revoked(&owner, before.serial).unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_that_lost_its_documents_gets_them_again() {
    let room = Room::new().await;
    let (app, id) = (&room.app, room.room_id);
    let pc = room.add("PC-01").await;
    let ip = Ipv4Addr::LOCALHOST.into();
    publish(app, id, false).await.unwrap();
    crate::roster::publish(app).unwrap();
    crate::roster::sync(app).await.unwrap();
    let known = || {
        let roster = app.db.roster_sync().unwrap()[pc.pk.as_str()];
        (app.db.agent(&pc.pk).unwrap().base_serial, roster)
    };
    assert_eq!(known(), (1, 1));
    let mut here = reply(&pc.app.identity, &room, Some(&pc));
    on_here(app, &here, ip).unwrap();
    assert_eq!(known(), (1, 1));
    here.kept = Kept::default();
    on_here(app, &here, ip).unwrap();
    assert_eq!(known(), (0, 0));
    // Sent again; the computer has it, so this is no refusal.
    policy::send_waiting(app).await.unwrap();
    assert_eq!(known(), (1, 0));
}
