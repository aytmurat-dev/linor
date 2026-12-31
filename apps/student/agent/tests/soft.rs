//! Orders to install and remove programs (Phase 10), on a computer that is not real.
mod common;

use common::{claim, code, ok, wait_for, Teacher, TestAgent};
use linor_agent::app::App;
use linor_agent::soft::Soft;
use linor_agent::state::state_file;
use linor_core::consts::{
    COUNTERS_FILE, LOGS_DIR, PERMIT_SKEW_MS, SOFT_DIR, SOFT_JOBS_FILE, SOFT_LOG_FILE,
    SOFT_MAX_BYTES,
};
use linor_core::crypto::{sha256_hex, KeyPair};
use linor_core::doc::{sign_doc, DocKind, PermitDoc, Role, RoomDoc, SignedDoc};
use linor_core::freeze::UwfStatus;
use linor_core::proto::ErrCode;
use linor_core::soft::{
    InstalledProgram, InstallerExt, InstallerKind, Removal, Scope, SoftJob, Step,
};
use linor_core::time::now_ms;
use linor_net::rpc::{RpcClient, RpcError};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;
use uuid::Uuid;

const BYTES: &[u8] = b"MZ an installer";

fn program(name: &str, version: &str, removal: Removal) -> InstalledProgram {
    InstalledProgram {
        key: format!("m64\\{name}"),
        name: name.into(),
        version: version.into(),
        publisher: "Test".into(),
        scope: Scope::Machine,
        removal,
        protected: false,
    }
}

fn install(kind: InstallerKind) -> Step {
    Step::Install {
        sha256: sha256_hex(BYTES),
        ext: InstallerExt::Exe,
        kind,
        args: "/S".into(),
        name: "7-Zip".into(),
        version: "2.0".into(),
        ok_codes: Vec::new(),
    }
}

fn remove(name: &str, args: Option<&str>) -> Step {
    Step::Remove {
        key: format!("m64\\{name}"),
        name: name.into(),
        args: args.map(Into::into),
    }
}

fn job(a: &TestAgent, steps: Vec<Step>) -> SoftJob {
    SoftJob {
        job_id: Uuid::new_v4(),
        issued_ms: now_ms(),
        targets: vec![a.app.agent_pk()],
        steps,
    }
}

fn signed(job: &SoftJob, key: &KeyPair) -> SignedDoc {
    sign_doc(DocKind::SoftJob, job, key, None).unwrap()
}

async fn put_as(rpc: &RpcClient, args: Value, bytes: &[u8]) -> Result<Value, (ErrCode, String)> {
    let mut upload = rpc.upload("soft.put", &args).await.unwrap();
    for chunk in bytes.chunks(4) {
        if !upload.send(chunk).await.unwrap() {
            break;
        }
    }
    match upload.finish(Duration::from_secs(20)).await {
        Err(RpcError::Remote { code, msg, .. }) => Err((code, msg)),
        reply => Ok(reply.unwrap()),
    }
}

fn put_args() -> Value {
    json!({"sha256": sha256_hex(BYTES), "size": BYTES.len(), "ext": "exe"})
}

async fn put(rpc: &RpcClient) {
    put_as(rpc, put_args(), BYTES).await.unwrap();
}

async fn send(a: &TestAgent, rpc: &RpcClient, steps: Vec<Step>) -> Uuid {
    let job = job(a, steps);
    ok(rpc, "soft.run", json!({ "doc": signed(&job, &a.org) })).await;
    job.job_id
}

/// State of an order, for example `done` or `failed exit 2`.
fn state(app: &App, id: Uuid) -> String {
    let jobs = linor_agent::soft::jobs(app).jobs;
    let job = jobs.iter().find(|j| j.job_id == id).unwrap();
    let job = serde_json::to_value(job).unwrap();
    let mut text = job["state"].as_str().unwrap().to_owned();
    for name in ["code", "exit"] {
        if !job[name].is_null() {
            text += &format!(" {}", job[name].to_string().trim_matches('"'));
        }
    }
    text
}

async fn becomes(a: &TestAgent, id: Uuid, wanted: &str) {
    for _ in 0..200 {
        if state(&a.app, id) == wanted {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("{} instead of {wanted}", state(&a.app, id));
}

fn started(a: &TestAgent) -> usize {
    a.platform.started.lock().unwrap().len()
}

fn files(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir.join(SOFT_DIR)).into_iter().flatten();
    let names = entries.map(|e| e.unwrap().file_name().into_string().unwrap());
    names.filter(|n| n != "tmp").collect()
}

/// The teacher keeps the connection open.
async fn admin(a: &TestAgent) -> (Teacher, RpcClient) {
    let t = a.teacher("Admin", &[Role::Admin, Role::Teacher]).await;
    let rpc = a.admin(&t).await;
    (t, rpc)
}

#[tokio::test]
async fn a_program_is_installed_updated_and_removed() {
    let a = TestAgent::with_recovery().await;
    let (_t, rpc) = admin(&a).await;
    let old = program("7-Zip", "1.0", Removal::Nsis);
    *a.platform.installed.lock().unwrap() = vec![old.clone()];
    let list = ok(&rpc, "soft.list", json!({})).await;
    assert_eq!(list["programs"][0]["removal"], "nsis");
    assert_eq!(list["truncated"], false);

    put(&rpc).await;
    let mut new = program("7-Zip", "2.0", Removal::Nsis);
    new.key.push('2');
    *a.platform.adds.lock().unwrap() = Some(new);
    let id = send(
        &a,
        &rpc,
        vec![install(InstallerKind::Nsis), remove("7-Zip", None)],
    )
    .await;
    becomes(&a, id, "done").await;
    let sha = sha256_hex(BYTES);
    assert_eq!(
        *a.platform.started.lock().unwrap(),
        [
            (format!("{sha}.exe"), "/S".to_owned()),
            ("7-Zip".into(), String::new())
        ]
    );
    assert_eq!(a.platform.installed.lock().unwrap().len(), 1);
    // The end of the old order does not take the file of a new one away.
    put(&rpc).await;
    a.app.soft.wake.notify_one();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(files(&a.dir).len(), 1);
    let id = send(&a, &rpc, vec![install(InstallerKind::Nsis)]).await;
    becomes(&a, id, "done").await;
    wait_for("the file stays", || files(&a.dir).is_empty()).await;

    let rows: Vec<_> = a
        .events()
        .into_iter()
        .filter(|(k, _)| k == "soft")
        .collect();
    assert_eq!(rows.len(), 3);
    let detail = json!({
        "action": "install", "name": "7-Zip", "version": "2.0",
        "result": "done", "exit": null, "by": "Admin",
    });
    assert_eq!(rows[0].1, detail);
}

#[tokio::test]
async fn failures_are_told() {
    let a = TestAgent::with_recovery().await;
    let (_t, rpc) = admin(&a).await;
    let mut linor = program("Linor Student", "1", Removal::Msi);
    linor.protected = true;
    *a.platform.installed.lock().unwrap() = vec![
        program("Hand", "1", Removal::Manual),
        linor,
        program("Nsis", "1", Removal::Nsis),
    ];
    for (exits, step, wanted) in [
        (vec![Some(2)], install(InstallerKind::Nsis), "failed exit 2"),
        // It says that it is done, but nothing is new.
        (
            vec![Some(0)],
            install(InstallerKind::Unknown),
            "failed no_change 0",
        ),
        (vec![None], install(InstallerKind::Nsis), "failed timeout"),
        (
            vec![Some(1618); 100],
            install(InstallerKind::Burn),
            "failed exit 1618",
        ),
        (vec![], remove("Hand", None), "failed manual"),
        (vec![Some(5)], remove("Nsis", None), "failed exit 5"),
        (
            vec![],
            remove("Linor Student", Some("/S")),
            "failed protected",
        ),
        (vec![], remove("Gone", None), "failed missing"),
        // The administrator knows the parameters.
        (vec![Some(0)], remove("Hand", Some("-q")), "done"),
    ] {
        put(&rpc).await;
        *a.platform.exits.lock().unwrap() = exits.into();
        let id = send(&a, &rpc, vec![step]).await;
        becomes(&a, id, wanted).await;
    }
    let log = a.dir.join(LOGS_DIR).join(SOFT_LOG_FILE);
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    put(&rpc).await;
    *a.platform.exits.lock().unwrap() = vec![Some(2)].into();
    let id = send(&a, &rpc, vec![install(InstallerKind::Nsis)]).await;
    becomes(&a, id, "failed exit 2").await;
    let diag = ok(&rpc, "diag.get", json!({})).await;
    assert!(diag["log"].as_str().unwrap().contains("MainEngineThread"));
}

#[tokio::test]
async fn windows_installer_is_waited_for() {
    let a = TestAgent::with_recovery().await;
    let (_t, rpc) = admin(&a).await;
    put(&rpc).await;
    *a.platform.exits.lock().unwrap() = vec![Some(1618), Some(1618), Some(3010)].into();
    *a.platform.installed.lock().unwrap() = vec![program("7-Zip", "2.0", Removal::Msi)];
    let id = send(&a, &rpc, vec![install(InstallerKind::Burn)]).await;
    becomes(&a, id, "reboot").await;
    assert_eq!(started(&a), 3);
}

#[tokio::test]
async fn a_lesson_is_not_disturbed() {
    let a = TestAgent::with_recovery().await;
    let t = a.teacher("Admin", &[Role::Admin, Role::Teacher]).await;
    let (rpc, session) = (a.admin(&t).await, a.session(&t).await);
    *a.platform.installed.lock().unwrap() = vec![
        program("A", "1", Removal::Nsis),
        program("B", "1", Removal::Nsis),
    ];
    let lesson_id = Uuid::new_v4();
    ok(&session, "lesson.claim", claim(lesson_id, false)).await;
    let id = send(&a, &rpc, vec![remove("A", None), remove("B", None)]).await;
    let other = send(&a, &rpc, vec![remove("A", None)]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!((state(&a.app, id).as_str(), started(&a)), ("queued", 0));
    // What waits can be taken back.
    ok(&rpc, "soft.cancel", json!({ "job_id": other })).await;
    assert_eq!(state(&a.app, other), "cancelled");
    let again = code(&rpc, "soft.cancel", json!({ "job_id": other })).await;
    assert_eq!(again, ErrCode::Conflict);
    let missing = code(&rpc, "soft.cancel", json!({ "job_id": Uuid::new_v4() })).await;
    assert_eq!(missing, ErrCode::NotFound);

    // A lesson that begins during a step waits for nothing, and the next step waits for it.
    a.platform.hold.store(true, Ordering::SeqCst);
    ok(
        &session,
        "lesson.release",
        json!({ "lesson_id": lesson_id }),
    )
    .await;
    wait_for("the first step", || started(&a) == 1).await;
    let status = ok(&session, "status.get", json!({})).await;
    assert_eq!(status["soft_busy"], true);
    let running = code(&rpc, "soft.cancel", json!({ "job_id": id })).await;
    assert_eq!(running, ErrCode::Conflict);
    ok(&session, "lesson.claim", claim(lesson_id, false)).await;
    a.platform.hold.store(false, Ordering::SeqCst);
    wait_for("the end of the step", || !a.app.soft.is_busy()).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!((state(&a.app, id).as_str(), started(&a)), ("queued", 1));
    ok(
        &session,
        "lesson.release",
        json!({ "lesson_id": lesson_id }),
    )
    .await;
    becomes(&a, id, "done").await;
}

#[tokio::test]
async fn only_the_key_of_the_organization_gives_orders() {
    let a = TestAgent::with_recovery().await;
    let (_t, rpc) = admin(&a).await;
    put(&rpc).await;
    let good = job(&a, vec![install(InstallerKind::Nsis)]);
    let run = |doc: SignedDoc| code(&rpc, "soft.run", json!({ "doc": doc }));
    let stranger = KeyPair::generate().unwrap();
    assert_eq!(run(signed(&good, &stranger)).await, ErrCode::Forbidden);

    // A deputy is an administrator, but its permit does not allow this.
    let permit = PermitDoc {
        serial: Uuid::new_v4(),
        holder_pk: stranger.public(),
        holder_name: "Deputy".into(),
        roles: vec![Role::Admin],
        admin_pk: None,
        rooms: vec!["*".into()],
        net: false,
        not_before_ms: 0,
        not_after_ms: i64::MAX,
    };
    let permit = sign_doc(DocKind::Permit, &permit, &a.org, None).unwrap();
    let deputy = sign_doc(DocKind::SoftJob, &good, &stranger, Some(permit)).unwrap();
    assert_eq!(run(deputy).await, ErrCode::Forbidden);

    let mut other = good.clone();
    other.targets = vec![stranger.public()];
    assert_eq!(run(signed(&other, &a.org)).await, ErrCode::Forbidden);
    let mut old = good.clone();
    old.issued_ms -= PERMIT_SKEW_MS + 60_000;
    assert_eq!(run(signed(&old, &a.org)).await, ErrCode::Forbidden);
    let mut absent = good.clone();
    absent.steps = vec![Step::Install {
        sha256: "0".repeat(64),
        ext: InstallerExt::Msi,
        kind: InstallerKind::Msi,
        args: String::new(),
        name: "x".into(),
        version: String::new(),
        ok_codes: Vec::new(),
    }];
    assert_eq!(run(signed(&absent, &a.org)).await, ErrCode::NotFound);
    assert_eq!(started(&a), 0);

    // The same order twice runs once.
    *a.platform.adds.lock().unwrap() = Some(program("7-Zip", "2.0", Removal::Nsis));
    let doc = json!({ "doc": signed(&good, &a.org) });
    ok(&rpc, "soft.run", doc.clone()).await;
    becomes(&a, good.job_id, "done").await;
    let info = ok(&rpc, "soft.run", doc).await;
    assert_eq!((info["state"].as_str(), started(&a)), (Some("done"), 1));
}

#[tokio::test]
async fn a_new_key_ends_the_old_orders() {
    let a = TestAgent::with_recovery().await;
    let t = a.teacher("Admin", &[Role::Admin, Role::Teacher]).await;
    let (rpc, session) = (a.admin(&t).await, a.session(&t).await);
    *a.platform.installed.lock().unwrap() = vec![program("A", "1", Removal::Nsis)];
    let lesson_id = Uuid::new_v4();
    ok(&session, "lesson.claim", claim(lesson_id, false)).await;
    let mut order = job(&a, vec![remove("A", None)]);
    order.issued_ms = now_ms();
    ok(&rpc, "soft.run", json!({ "doc": signed(&order, &a.org) })).await;

    // The order of the old key is in the file of the next start, with another room beside it.
    let jobs = std::fs::read_to_string(state_file(&a.dir, SOFT_JOBS_FILE)).unwrap();
    assert!(jobs.contains(&order.job_id.to_string()));
    let b = TestAgent::with_recovery().await;
    *b.platform.installed.lock().unwrap() = vec![program("A", "1", Removal::Nsis)];
    std::fs::write(state_file(&b.dir, SOFT_JOBS_FILE), jobs).unwrap();
    let left = Soft::load(&b.dir);
    assert!(!left.is_busy());
    b.app.soft.replace(left);
    b.app.soft.wake.notify_one();
    becomes(&b, order.job_id, "failed key").await;
    assert_eq!(started(&b), 0);
}

#[tokio::test]
async fn an_interrupted_step_is_not_repeated() {
    let a = TestAgent::with_recovery().await;
    let (_t, rpc) = admin(&a).await;
    a.platform.hold.store(true, Ordering::SeqCst);
    *a.platform.installed.lock().unwrap() = vec![
        program("A", "1", Removal::Nsis),
        program("B", "1", Removal::Nsis),
    ];
    let done = send(&a, &rpc, vec![remove("A", None)]).await;
    wait_for("the step", || started(&a) == 1).await;
    let running = std::fs::read(state_file(&a.dir, SOFT_JOBS_FILE)).unwrap();
    a.platform.hold.store(false, Ordering::SeqCst);

    for (installed, wanted) in [
        (vec![], "done"),
        (vec![program("A", "1", Removal::Nsis)], "failed interrupted"),
    ] {
        let dir = std::env::temp_dir().join(format!("linor-soft-{}", Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("state")).unwrap();
        std::fs::write(state_file(&dir, SOFT_JOBS_FILE), &running).unwrap();
        let b = TestAgent::with_recovery().await;
        *b.platform.installed.lock().unwrap() = installed;
        b.app.soft.replace(Soft::load(&dir));
        linor_agent::soft::settle(&b.app).unwrap();
        assert_eq!(state(&b.app, done), wanted);
        assert_eq!(started(&b), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[tokio::test]
async fn no_recovery_key_and_no_frozen_computer() {
    let a = TestAgent::start(true, 60_000).await;
    let (_t, rpc) = admin(&a).await;
    let refused = |msg: &str| Err((ErrCode::Conflict, msg.to_owned()));
    assert_eq!(
        put_as(&rpc, put_args(), BYTES).await,
        refused("no_recovery")
    );
    let order = job(&a, vec![remove("A", None)]);
    let doc = json!({ "doc": signed(&order, &a.org) });
    assert_eq!(code(&rpc, "soft.run", doc).await, ErrCode::Conflict);
    // The list says nothing dangerous.
    ok(&rpc, "soft.list", json!({})).await;

    let b = TestAgent::with_recovery().await;
    let (_t, rpc) = admin(&b).await;
    let mut uwf = UwfStatus::off();
    uwf.feature_enabled = true;
    uwf.current_enabled = true;
    uwf.volume_current = true;
    *b.platform.uwf.lock().unwrap() = Some(uwf);
    std::fs::write(state_file(&b.dir, COUNTERS_FILE), "{}").unwrap();
    ok(&rpc, "freeze.get", json!({})).await;
    assert_eq!(put_as(&rpc, put_args(), BYTES).await, refused("frozen"));
}

#[tokio::test]
async fn uploads() {
    let a = TestAgent::with_recovery().await;
    let (_t, rpc) = admin(&a).await;
    let with = |name: &str, value: Value| {
        let mut args = put_args();
        args[name] = value;
        args
    };
    let bad = |code, msg: &str| Err((code, msg.to_owned()));
    let hash = with("sha256", json!("..\\x"));
    assert_eq!(
        put_as(&rpc, hash, BYTES).await,
        bad(ErrCode::BadRequest, "sha256")
    );
    let large = with("size", json!(SOFT_MAX_BYTES + 1));
    assert_eq!(
        put_as(&rpc, large, BYTES).await,
        bad(ErrCode::TooLarge, "installer")
    );
    let foreign = with("ext", json!("bat"));
    assert_eq!(
        put_as(&rpc, foreign, BYTES).await.unwrap_err().0,
        ErrCode::BadRequest
    );
    // Other bytes, and an upload that stops.
    for bytes in [&b"MZ an insta11er"[..], &BYTES[..6]] {
        assert_eq!(
            put_as(&rpc, put_args(), bytes).await,
            bad(ErrCode::BadRequest, "1")
        );
        assert!(files(&a.dir).is_empty());
    }
    a.platform.free.store(2 << 30, Ordering::SeqCst);
    assert_eq!(
        put_as(&rpc, put_args(), BYTES).await,
        bad(ErrCode::Internal, "disk space")
    );
    a.platform.free.store(1 << 40, Ordering::SeqCst);
    put(&rpc).await;
    let name = format!("{}.exe", sha256_hex(BYTES));
    assert_eq!(files(&a.dir), [name]);
    // It is there already, so no byte is needed.
    let upload = rpc.upload("soft.put", &put_args()).await.unwrap();
    let reply: Value = upload.finish(Duration::from_secs(20)).await.unwrap();
    assert_eq!(reply, json!({}));

    // A changed file is not started.
    let id = {
        let path = a
            .dir
            .join(SOFT_DIR)
            .join(format!("{}.exe", sha256_hex(BYTES)));
        std::fs::write(path, "another").unwrap();
        send(&a, &rpc, vec![install(InstallerKind::Nsis)]).await
    };
    becomes(&a, id, "failed file").await;
    assert_eq!(started(&a), 0);
}

#[test]
fn rooms_of_older_versions_have_no_recovery_key() {
    let org = KeyPair::generate().unwrap().public();
    let room = json!({
        "org_pk": org, "org_name": "x", "room_id": Uuid::new_v4(), "room_name": "x", "created_ms": 1,
    });
    assert_eq!(
        serde_json::from_value::<RoomDoc>(room).unwrap().recovery_pk,
        None
    );
}
