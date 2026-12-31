//! Programs that a student asks for (Phase 12), on a computer that is not real.
mod common;

use common::{claim, code, ok, wait_for, TestAgent};
use linor_agent::app::App;
use linor_agent::pipes::serve_ui;
use linor_core::consts::{INSTALLS_DIR, INSTALL_TRIES, SOFT_DIR, SOFT_MAX_BYTES};
use linor_core::crypto::{sha256_hex, KeyPair};
use linor_core::doc::Role::{Admin, Teacher};
use linor_core::doc::{sign_doc, DocKind};
use linor_core::installs::{code_hash, InstallAnswer, InstallGrant, InstallState, InstallStep};
use linor_core::proto::{ErrCode, UiMsg};
use linor_core::soft::{InstalledProgram, Removal, Scope};
use linor_core::time::now_ms;
use linor_net::frame::{read_json, write_bin, write_json};
use linor_net::rpc::RpcClient;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::DuplexStream;
use tokio::time::timeout;
use uuid::Uuid;

const BYTES: &[u8] = b"MZ an installer Nullsoft.NSIS";
const CODE: &str = "ABCD2345";
const WAIT: Duration = Duration::from_secs(10);

/// The stream, and states that came before the answer that was waited for.
struct Ui(DuplexStream, VecDeque<InstallState>);

impl Ui {
    fn new(app: &Arc<App>) -> Self {
        let (ours, theirs) = tokio::io::duplex(1 << 20);
        let (app, rx) = (app.clone(), app.ui.attach());
        tokio::spawn(async move { serve_ui(&app, theirs, rx).await });
        Self(ours, VecDeque::new())
    }

    async fn send(&mut self, msg: UiMsg) {
        write_json(&mut self.0, &msg).await.unwrap();
    }

    /// The next message about installing.
    async fn next(&mut self) -> UiMsg {
        loop {
            let msg = timeout(WAIT, read_json(&mut self.0)).await.unwrap();
            let msg = msg.unwrap();
            if let UiMsg::FileNext { .. } | UiMsg::InstallState(_) | UiMsg::Re { .. } = msg {
                return msg;
            }
        }
    }

    /// The answer of the agent: empty, or its code and number.
    async fn re(&mut self) -> String {
        loop {
            match self.next().await {
                UiMsg::Re { ok: true, .. } => return String::new(),
                UiMsg::Re { msg, count, .. } => return format!("{msg} {count}"),
                UiMsg::InstallState(state) => self.1.push_back(state),
                _ => {}
            }
        }
    }

    async fn state(&mut self) -> (InstallStep, String) {
        if let Some(state) = self.1.pop_front() {
            return (state.step, state.text);
        }
        loop {
            if let UiMsg::InstallState(state) = self.next().await {
                return (state.step, state.text);
            }
        }
    }

    async fn ask(&mut self, name: &str, size: u64, bytes: &[u8]) -> String {
        let rid = Uuid::new_v4();
        let name = name.into();
        self.send(UiMsg::InstallAsk { rid, name, size }).await;
        let mut chunks = bytes.chunks(10);
        loop {
            match self.next().await {
                UiMsg::FileNext { .. } => {
                    if let Some(chunk) = chunks.next() {
                        self.send(UiMsg::FileChunk { rid }).await;
                        write_bin(&mut self.0, chunk).await.unwrap();
                    }
                }
                UiMsg::Re { ok: true, .. } => return String::new(),
                UiMsg::Re { msg, count, .. } => return format!("{msg} {count}"),
                UiMsg::InstallState(state) => self.1.push_back(state),
                _ => {}
            }
        }
    }

    async fn asks(&mut self) {
        assert_eq!(self.ask("a.exe", BYTES.len() as u64, BYTES).await, "");
        assert_eq!(self.state().await.0, InstallStep::Waiting);
    }

    async fn types(&mut self, code: &str) -> String {
        let (rid, code) = (Uuid::new_v4(), code.into());
        self.send(UiMsg::InstallCode { rid, code }).await;
        self.re().await
    }
}

/// A computer where programs are installed only with a permission, and its administrator.
async fn start() -> (TestAgent, common::Teacher, RpcClient) {
    let a = TestAgent::with_recovery().await;
    a.put_policy(1, json!({"windows": {"installs_locked": true}}))
        .await;
    let t = a.teacher("Admin", &[Admin, Teacher]).await;
    let rpc = a.admin(&t).await;
    *a.platform.adds.lock().unwrap() = Some(InstalledProgram {
        key: "m64\\A".into(),
        name: "A".into(),
        version: "1".into(),
        publisher: String::new(),
        scope: Scope::Machine,
        removal: Removal::Nsis,
        protected: false,
    });
    (a, t, rpc)
}

async fn waiting(rpc: &RpcClient) -> Value {
    ok(rpc, "installs.get", json!({})).await["request"].clone()
}

/// The answer to the request that waits now.
async fn grant(a: &TestAgent, rpc: &RpcClient, answer: InstallAnswer) -> InstallGrant {
    let request = waiting(rpc).await;
    InstallGrant {
        request_id: serde_json::from_value(request["request_id"].clone()).unwrap(),
        agent_pk: a.app.agent_pk(),
        sha256: request["sha256"].as_str().unwrap().into(),
        issued_ms: now_ms(),
        args: "/S".into(),
        answer,
    }
}

fn signed(grant: &InstallGrant, key: &KeyPair) -> Value {
    json!({ "doc": sign_doc(DocKind::InstallGrant, grant, key, None).unwrap() })
}

async fn gives_code(a: &TestAgent, rpc: &RpcClient, code: &str) {
    let sha256 = String::new();
    let mut grant = grant(a, rpc, InstallAnswer::Code { sha256 }).await;
    let sha256 = code_hash(grant.request_id, code);
    grant.answer = InstallAnswer::Code { sha256 };
    ok(rpc, "installs.answer", signed(&grant, &a.org)).await;
}

fn started(a: &TestAgent) -> usize {
    a.platform.started.lock().unwrap().len()
}

fn files(a: &TestAgent) -> usize {
    let of = |dir| {
        std::fs::read_dir(a.dir.join(dir))
            .into_iter()
            .flatten()
            .flatten()
    };
    of(INSTALLS_DIR).count() + of(SOFT_DIR).filter(|e| e.file_name() != "tmp").count()
}

fn kinds(a: &TestAgent) -> Vec<String> {
    let ours = |k: &String| k.starts_with("install_") || k == "soft";
    a.events()
        .into_iter()
        .map(|(k, _)| k)
        .filter(ours)
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_allowed_program_is_installed_also_during_a_lesson() {
    let (a, t, rpc) = start().await;
    let session = a.session(&t).await;
    ok(&session, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    a.platform.described.lock().unwrap().name = Some("Scratch".into());
    let mut ui = Ui::new(&a.app);
    assert_eq!(waiting(&rpc).await, Value::Null);
    ui.asks().await;
    let request = waiting(&rpc).await;
    let found = ["file", "sha256", "kind", "ext", "name"].map(|n| request[n].as_str().unwrap());
    assert_eq!(
        found,
        ["a.exe", &sha256_hex(BYTES), "nsis", "exe", "Scratch"]
    );
    assert_eq!(request["signer"], Value::Null);
    let status = ok(&session, "status.get", json!({})).await;
    assert_eq!(status["install_waiting"], true);
    assert!(a.app.here(1).asks_install);
    // One at a time.
    assert_eq!(ui.ask("b.exe", 2, b"MZ").await, "busy 0");

    a.platform.hold.store(true, Ordering::SeqCst);
    let allow = grant(&a, &rpc, InstallAnswer::Allow).await;
    ok(&rpc, "installs.answer", signed(&allow, &a.org)).await;
    assert_eq!(ui.state().await.0, InstallStep::Installing);
    wait_for("the installer", || started(&a) == 1).await;
    // The answer is used up.
    let again = code(&rpc, "installs.answer", signed(&allow, &a.org)).await;
    assert_eq!(again, ErrCode::NotFound);
    a.platform.hold.store(false, Ordering::SeqCst);
    assert_eq!(ui.state().await, (InstallStep::Done, "Scratch".into()));
    let name = format!("{}.exe", sha256_hex(BYTES));
    assert_eq!(*a.platform.started.lock().unwrap(), [(name, "/S".into())]);
    wait_for("the file stays", || files(&a) == 0).await;
    assert_eq!(kinds(&a), ["install_ask", "install_allow", "soft"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_code_works_once_and_for_one_request() {
    let (a, _t, rpc) = start().await;
    let mut ui = Ui::new(&a.app);
    ui.asks().await;
    assert_eq!(ui.types(CODE).await, "no_code 0");
    gives_code(&a, &rpc, CODE).await;
    assert_eq!(ui.state().await.0, InstallStep::Code);
    assert_eq!(ui.types("abc").await, "bad_code 0");
    assert_eq!(
        ui.types("ABCD2346").await,
        format!("wrong_code {}", INSTALL_TRIES - 1)
    );
    // Two at the same time: one of them finds nothing.
    let both: Vec<_> = (0..2)
        .map(|_| Uuid::new_v4())
        .map(|rid| UiMsg::InstallCode {
            rid,
            code: "abcd-2345".into(),
        })
        .collect();
    for msg in both {
        ui.send(msg).await;
    }
    let mut answers = vec![ui.re().await, ui.re().await];
    answers.sort();
    assert_eq!(answers, ["", "no_code 0"]);
    assert_eq!(ui.state().await.0, InstallStep::Installing);
    assert_eq!(ui.state().await.0, InstallStep::Done);
    assert_eq!(started(&a), 1);

    // The same code for the next request.
    ui.asks().await;
    assert_eq!(ui.types(CODE).await, "no_code 0");
    // Nor does the hash of another request help.
    let hash = code_hash(Uuid::new_v4(), CODE);
    let foreign = grant(&a, &rpc, InstallAnswer::Code { sha256: hash }).await;
    ok(&rpc, "installs.answer", signed(&foreign, &a.org)).await;
    for left in (0..INSTALL_TRIES).rev() {
        assert_eq!(ui.types(CODE).await, format!("wrong_code {left}"));
    }
    assert_eq!(waiting(&rpc).await, Value::Null);
    assert!(ui.ask("a.exe", 2, b"MZ").await.starts_with("pause"));
    assert_eq!((started(&a), files(&a)), (1, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_key_of_the_organization_answers() {
    let (a, _t, rpc) = start().await;
    let mut ui = Ui::new(&a.app);
    ui.asks().await;
    let good = grant(&a, &rpc, InstallAnswer::Allow).await;
    let answer = |grant: InstallGrant, key: KeyPair| {
        let rpc = &rpc;
        async move { code(rpc, "installs.answer", signed(&grant, &key)).await }
    };
    let org = || KeyPair::from_seed(&a.org.seed());
    let stranger = KeyPair::generate().unwrap();
    let other_pc = InstallGrant {
        agent_pk: stranger.public(),
        ..good.clone()
    };
    let other_file = InstallGrant {
        sha256: sha256_hex(b"b"),
        ..good.clone()
    };
    let other_request = InstallGrant {
        request_id: Uuid::new_v4(),
        ..good.clone()
    };
    assert_eq!(answer(good.clone(), stranger).await, ErrCode::Forbidden);
    assert_eq!(answer(other_pc, org()).await, ErrCode::Forbidden);
    assert_eq!(answer(other_file, org()).await, ErrCode::NotFound);
    assert_eq!(answer(other_request, org()).await, ErrCode::NotFound);
    assert_eq!(started(&a), 0);

    let reason = "bu o'yin".to_owned();
    let refuse = grant(&a, &rpc, InstallAnswer::Refuse { reason }).await;
    ok(&rpc, "installs.answer", signed(&refuse, &a.org)).await;
    assert_eq!(ui.state().await, (InstallStep::Refused, "bu o'yin".into()));
    assert!(ui.ask("a.exe", 2, b"MZ").await.starts_with("pause"));
    tokio::time::sleep(Duration::from_millis(600)).await;
    ui.asks().await;
    assert_eq!(kinds(&a), ["install_ask", "install_refuse", "install_ask"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_requests_leave_nothing_behind() {
    let (a, _t, rpc) = start().await;
    let mut ui = Ui::new(&a.app);
    assert_eq!(ui.ask("..\\a.exe", 2, b"MZ").await, "name 0");
    assert_eq!(ui.ask("a.exe", 0, b"").await, "type 0");
    assert_eq!(
        ui.ask("a.exe", SOFT_MAX_BYTES + 1, b"").await,
        "too_large 0"
    );
    assert_eq!(ui.ask("a.exe", 5, b"hello").await, "type 0");
    // More bytes than it has said.
    assert_eq!(ui.ask("a.exe", 5, BYTES).await, "lost 0");
    a.platform.free.store(1000, Ordering::SeqCst);
    assert_eq!(ui.ask("a.exe", 2, b"MZ").await, "disk 0");
    a.platform.free.store(1 << 40, Ordering::SeqCst);

    // The student UI goes away in the middle.
    let rid = Uuid::new_v4();
    let (name, size) = ("a.exe".to_owned(), 100);
    ui.send(UiMsg::InstallAsk { rid, name, size }).await;
    assert!(matches!(ui.next().await, UiMsg::FileNext { .. }));
    drop(ui);
    let mut ui = Ui::new(&a.app);
    wait_for("the place stays taken", || files(&a) == 0).await;
    ui.asks().await;
    ui.send(UiMsg::InstallCancel).await;
    assert_eq!(ui.state().await.0, InstallStep::Cancelled);
    assert_eq!((waiting(&rpc).await, files(&a)), (Value::Null, 0));

    // A new student UI sees the request that waits.
    ui.asks().await;
    let mut ui = Ui::new(&a.app);
    ui.send(UiMsg::Ready { session_id: 1 }).await;
    assert_eq!(ui.state().await.0, InstallStep::Waiting);
    // The administrator lifts the restriction.
    a.put_policy(2, json!({})).await;
    assert_eq!(ui.state().await.0, InstallStep::Cancelled);
    assert_eq!(ui.ask("a.exe", 2, b"MZ").await, "off 0");
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_asked_without_a_recovery_key() {
    let a = TestAgent::start(true, 60_000).await;
    a.put_policy(1, json!({"windows": {"installs_locked": true}}))
        .await;
    let mut ui = Ui::new(&a.app);
    assert_eq!(ui.ask("a.exe", 2, b"MZ").await, "no_recovery 0");
}
