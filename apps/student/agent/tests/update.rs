//! Receiving an update and changing the version (3.2).
mod common;

use common::{claim, ok, wait_for, TestAgent};
use linor_agent::app::VERSION;
use linor_agent::state::state_file;
use linor_agent::update::{clean, report_version};
use linor_core::consts::{
    BIN_DIR, COUNTERS_FILE, CURRENT_FILE, PREVIOUS_FILE, UPDATES_DIR, UPDATE_MAX_BYTES,
    UPDATE_PRODUCT,
};
use linor_core::crypto::{sha256_hex, KeyPair};
use linor_core::doc::{sign_doc, DocKind, Role::Admin, Role::Teacher};
use linor_core::proto::ErrCode;
use linor_core::update::{describe, write_package, UpdateManifest, REQUIRED};
use linor_net::rpc::{RpcClient, RpcError};
use serde_json::{json, Value};
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;
use uuid::Uuid;

const LONG: u64 = 120_000;
const NEXT: &str = "99.0.0";

struct Package {
    args: Value,
    bytes: Vec<u8>,
}

fn package(key: &KeyPair, version: &str, min_launcher: &str) -> Package {
    let files: Vec<_> = REQUIRED
        .iter()
        .map(|n| ((*n).to_owned(), format!("{n} {version}").into_bytes()))
        .collect();
    let manifest = UpdateManifest {
        product: UPDATE_PRODUCT.into(),
        version: version.into(),
        created_ms: 1,
        min_launcher: min_launcher.into(),
        files: files.iter().map(|(n, b)| describe(n, b)).collect(),
    };
    let mut out = Cursor::new(Vec::new());
    write_package(&mut out, key, &manifest, &files).unwrap();
    let bytes = out.into_inner();
    let doc = sign_doc(DocKind::UpdateManifest, &manifest, key, None).unwrap();
    Package {
        args: json!({"manifest": doc, "size": bytes.len(), "sha256": sha256_hex(&bytes)}),
        bytes,
    }
}

/// Sends a package in frames of 100 bytes.
async fn put(rpc: &RpcClient, p: &Package) -> Result<Value, (ErrCode, String)> {
    let mut upload = rpc.upload("update.put", &p.args).await.unwrap();
    for chunk in p.bytes.chunks(100) {
        if !upload.send(chunk).await.unwrap() {
            break;
        }
    }
    match upload.finish(Duration::from_secs(20)).await {
        Err(RpcError::Remote { code, msg, .. }) => Err((code, msg)),
        reply => Ok(reply.unwrap()),
    }
}

fn names(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).unwrap();
    let mut names: Vec<_> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn updates(a: &TestAgent) -> Vec<Value> {
    let rows = a.events().into_iter();
    rows.filter(|(kind, _)| kind == "update")
        .map(|(_, detail)| detail)
        .collect()
}

fn restarts(a: &TestAgent) -> bool {
    a.app.update.restart.load(Ordering::SeqCst)
}

#[tokio::test]
async fn new_version_is_installed_and_started() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("Admin", &[Admin]).await;
    let p = package(&a.org, NEXT, "0.1.0");
    let reply = put(&a.admin(&t).await, &p).await.unwrap();
    assert_eq!(reply, json!({ "version": NEXT }));
    wait_for("the agent does not restart", || restarts(&a)).await;
    let read = |name: &str| std::fs::read_to_string(a.dir.join(name)).unwrap();
    assert_eq!(
        (read(CURRENT_FILE), read(PREVIOUS_FILE)),
        (NEXT.into(), VERSION.into())
    );
    let bin = a.dir.join(BIN_DIR);
    assert_eq!(names(&bin), [NEXT]);
    for name in REQUIRED {
        let text = std::fs::read_to_string(bin.join(NEXT).join(name)).unwrap();
        assert_eq!(text, format!("{name} {NEXT}"));
    }
    let switching = json!({"from": VERSION, "to": NEXT, "result": "switching"});
    assert_eq!(updates(&a), [switching]);
    assert!(*a.app.shutdown.borrow());
}

#[tokio::test]
async fn a_lesson_delays_the_change() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("Admin", &[Admin, Teacher]).await;
    let (admin, session) = (a.admin(&t).await, a.session(&t).await);
    let lesson_id = Uuid::new_v4();
    ok(&session, "lesson.claim", claim(lesson_id, false)).await;
    let p = package(&a.org, NEXT, "0.1.0");
    put(&admin, &p).await.unwrap();
    // The same package again is accepted at once.
    put(&admin, &p).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!restarts(&a) && !a.dir.join(CURRENT_FILE).exists());

    // Cleaning keeps the waiting version.
    std::fs::create_dir(a.dir.join(BIN_DIR).join("0.0.1")).unwrap();
    clean(&a.app);
    assert_eq!(names(&a.dir.join(BIN_DIR)), [NEXT]);
    assert!(names(&a.dir.join(UPDATES_DIR)).is_empty());

    ok(
        &session,
        "lesson.release",
        json!({ "lesson_id": lesson_id }),
    )
    .await;
    wait_for("the agent does not restart", || restarts(&a)).await;
}

#[tokio::test]
async fn refused_before_the_upload() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("Admin", &[Admin, Teacher]).await;
    let rpc = a.admin(&t).await;
    let refused = |code, msg: &str| Err((code, msg.to_owned()));

    let foreign = package(&t.key, NEXT, "0.1.0");
    assert_eq!(put(&rpc, &foreign).await, refused(ErrCode::BadRequest, "3"));
    for version in ["0.0.1", VERSION] {
        let old = package(&a.org, version, "0.1.0");
        assert_eq!(put(&rpc, &old).await, refused(ErrCode::Conflict, VERSION));
    }
    let mut large = package(&a.org, NEXT, "0.1.0");
    large.args["size"] = json!(UPDATE_MAX_BYTES + 1);
    assert_eq!(put(&rpc, &large).await.unwrap_err().0, ErrCode::TooLarge);

    let p = package(&a.org, NEXT, "0.1.0");
    a.platform
        .free
        .store(3 * p.bytes.len() as u64, Ordering::SeqCst);
    assert_eq!(put(&rpc, &p).await.unwrap_err().0, ErrCode::Internal);
    a.platform.free.store(u64::MAX, Ordering::SeqCst);

    let counters = state_file(&a.dir, COUNTERS_FILE);
    std::fs::write(&counters, json!({"bad_versions": [NEXT]}).to_string()).unwrap();
    assert_eq!(
        put(&rpc, &p).await,
        refused(ErrCode::Conflict, "rolled_back")
    );

    // The signature of the package matters, not the role of the one who brings it.
    let session = a.session(&t).await;
    let refusal = refused(ErrCode::Conflict, "rolled_back");
    assert_eq!(put(&session, &p).await, refusal);
    assert!(names(&a.dir.join(UPDATES_DIR)).is_empty() && !restarts(&a));
}

#[tokio::test]
async fn damaged_uploads_leave_nothing() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("Admin", &[Admin]).await;
    let rpc = a.admin(&t).await;
    let good = || package(&a.org, NEXT, "0.1.0");
    let mut changed = good();
    changed.bytes[50] ^= 1;
    let mut short = good();
    short.bytes.pop();
    let mut long = good();
    long.bytes.push(0);
    // Correct bytes of another package behind a good manifest.
    let mut other = package(&a.org, "98.0.0", "0.1.0");
    other.args["manifest"] = good().args["manifest"].clone();
    let old_launcher = package(&a.org, NEXT, "0.1.1");
    for (p, rule) in [
        (changed, "1"),
        (short, "1"),
        (long, "1"),
        (other, "3"),
        (old_launcher, "6"),
    ] {
        let refused = Err((ErrCode::BadRequest, rule.to_owned()));
        assert_eq!(put(&rpc, &p).await, refused);
        assert!(names(&a.dir.join(UPDATES_DIR)).is_empty());
        assert!(names(&a.dir.join(BIN_DIR)).is_empty());
    }

    // A connection that breaks in the middle frees the place for the next upload.
    let p = good();
    let mut upload = rpc.upload("update.put", &p.args).await.unwrap();
    assert!(upload.send(&p.bytes[..100]).await.unwrap());
    let updates = a.dir.join(UPDATES_DIR);
    wait_for("the upload does not begin", || !names(&updates).is_empty()).await;
    let second = a.admin(&t).await;
    assert_eq!(put(&second, &p).await.unwrap_err().0, ErrCode::Busy);
    rpc.close();
    wait_for("the file stays", || names(&updates).is_empty()).await;
    put(&second, &p).await.unwrap();
}

#[tokio::test]
async fn first_start_of_a_version_is_reported() {
    let a = TestAgent::start(true, LONG).await;
    report_version(&a.app).unwrap();
    assert!(updates(&a).is_empty());
    a.app.db.meta_set("last_version", "0.0.1").unwrap();
    report_version(&a.app).unwrap();
    report_version(&a.app).unwrap();
    let ok = json!({"from": "0.0.1", "to": VERSION, "result": "ok"});
    assert_eq!(updates(&a), std::slice::from_ref(&ok));

    // This version runs again after a crash of the next one.
    let counters = state_file(&a.dir, COUNTERS_FILE);
    std::fs::write(&counters, json!({"bad_versions": [NEXT]}).to_string()).unwrap();
    a.app.db.meta_set("last_version", NEXT).unwrap();
    report_version(&a.app).unwrap();
    let back = json!({"from": NEXT, "to": VERSION, "result": "rolled_back"});
    assert_eq!(updates(&a), [ok, back]);
}
