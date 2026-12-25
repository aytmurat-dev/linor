//! Lesson layer and saved templates (2.5).
mod common;

use common::{claim, code, ok, wait_for, Teacher, TestAgent};
use linor_agent::commands::dispatch;
use linor_agent::conn::ConnCtx;
use linor_agent::ops::Via;
use linor_agent::state::{load, state_file};
use linor_core::consts::{
    ALPN_SESSION, LESSON_LAYER_MAX_MS, POLICY_LESSON_FILE, STATE_DIR, TEMPLATES_DIR,
    TEMPLATES_PER_OWNER,
};
use linor_core::doc::{sign_doc, DocKind, PermitDoc, Role, Role::Teacher as TeacherRole};
use linor_core::policy::Action;
use linor_core::proto::{ErrCode, HelperMsg};
use linor_net::rpc::RpcClient;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use uuid::Uuid;

const LONG: u64 = 120_000;

/// An agent with a policy and a teacher who runs a lesson on it.
async fn lesson(ttl_ms: u64) -> (TestAgent, Teacher, RpcClient, Uuid) {
    let a = TestAgent::start(true, ttl_ms).await;
    a.put_policy(1, json!({"guard": {"block": ["games.com"]}}))
        .await;
    let t = a.teacher("A", &[TeacherRole]).await;
    let rpc = a.session(&t).await;
    let id = Uuid::new_v4();
    ok(&rpc, "lesson.claim", claim(id, false)).await;
    (a, t, rpc, id)
}

fn action(a: &TestAgent, host: &str) -> Action {
    a.app.guard.engine().unwrap().decide(host).action
}

fn stored(a: &TestAgent) -> bool {
    state_file(&a.dir, POLICY_LESSON_FILE).exists()
}

fn template(t: &Teacher, id: Uuid, name: &str) -> Value {
    let payload = json!({
        "template_id": id, "name": name, "owner_pk": t.key.public(),
        "layer": {"block": ["wikipedia.org"]}
    });
    let doc = sign_doc(DocKind::Template, &payload, &t.key, Some(t.permit.clone()));
    json!({"doc": doc.unwrap()})
}

fn over_net(t: &Teacher) -> ConnCtx {
    let permit: PermitDoc = t.permit.payload().unwrap();
    ConnCtx {
        peer_pk: t.key.public(),
        holder_name: permit.holder_name,
        roles: permit.roles,
        serial: permit.serial,
        via: Via::Net,
        alpn: ALPN_SESSION,
        not_after_ms: i64::MAX,
        demo_id: None,
        log_told: Default::default(),
        thumbs: std::sync::Arc::default(),
    }
}

#[tokio::test]
async fn layer_is_applied_and_cleared() {
    let (a, _t, rpc, _) = lesson(LONG).await;
    let status = || async { ok(&rpc, "status.get", json!({})).await["guard"].clone() };
    assert_eq!(
        status().await,
        json!({"base_serial": 1, "lesson_active": false})
    );

    let flushes = a.platform.flushes.load(Ordering::SeqCst);
    let layer = json!({
        "mode": "allowlist", "allow": ["games.com"], "block": ["wikipedia.org"],
        "open_categories": ["video"], "dev_mode": true
    });
    let reply = ok(&rpc, "guard.lesson.apply", json!({ "layer": layer })).await;
    assert_eq!(
        reply,
        json!({
            "until_ms": a.app.clock.now_ms() + LESSON_LAYER_MAX_MS,
            "effective": {
                "mode": "allowlist", "may_allow": "soft", "open_categories": [], "dev_mode": true
            }
        })
    );
    assert_eq!(action(&a, "uz.wikipedia.org"), Action::Block);
    assert_eq!(action(&a, "games.com"), Action::Allow);
    assert_eq!(action(&a, "other.com"), Action::Block);
    assert_eq!(status().await["lesson_active"], true);
    wait_for("the DNS cache is not emptied", || {
        a.platform.flushes.load(Ordering::SeqCst) > flushes
    })
    .await;

    // A new policy keeps the layer.
    a.put_policy(2, json!({"guard": {"hard": ["games.com"]}}))
        .await;
    assert_eq!(action(&a, "games.com"), Action::Block);
    assert_eq!(action(&a, "wikipedia.org"), Action::Block);

    // The next layer replaces the whole previous one.
    let next = json!({"layer": {"block": ["b.com"]}});
    ok(&rpc, "guard.lesson.apply", next).await;
    assert_eq!(action(&a, "wikipedia.org"), Action::Allow);
    assert!(stored(&a));

    ok(&rpc, "guard.lesson.clear", json!({})).await;
    ok(&rpc, "guard.lesson.clear", json!({})).await;
    assert_eq!(action(&a, "b.com"), Action::Allow);
    assert!(!stored(&a));
    let rows = a.events();
    let of = |kind: &str| rows.iter().filter(|(k, _)| k == kind).count();
    assert_eq!((of("layer_on"), of("layer_off")), (2, 1));
    let (_, detail) = rows.iter().find(|(k, _)| k == "layer_off").unwrap();
    assert_eq!(*detail, json!({"template_id": null, "by": "A"}));
}

#[tokio::test]
async fn wrong_requests() {
    let (a, t, rpc, _) = lesson(LONG).await;
    let layer = json!({"layer": {"block": ["b.com"]}});
    for args in [
        json!({}),
        json!({"layer": {}, "template_id": Uuid::new_v4()}),
        json!({"layer": {"block": ["Not a rule"]}}),
        json!({"layer": {"duration_ms": 1}}),
    ] {
        assert_eq!(
            code(&rpc, "guard.lesson.apply", args).await,
            ErrCode::BadRequest
        );
    }
    let missing = json!({"template_id": Uuid::new_v4()});
    let got = code(&rpc, "guard.lesson.apply", missing).await;
    assert_eq!(got, ErrCode::NotFound);

    let other = a.teacher("B", &[TeacherRole]).await;
    let other = a.session(&other).await;
    for op in ["guard.lesson.apply", "guard.lesson.clear"] {
        assert_eq!(code(&other, op, layer.clone()).await, ErrCode::NotOwner);
    }

    let net = over_net(&t);
    let refused = dispatch(&a.app, &net, "guard.lesson.apply", layer).await;
    assert_eq!(refused.unwrap_err().code, ErrCode::LanOnly);
    assert!(a.app.guard.layer().is_none() && !stored(&a));

    let bare = TestAgent::start(true, LONG).await;
    let t = bare.teacher("A", &[TeacherRole]).await;
    let rpc = bare.session(&t).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    let got = code(&rpc, "guard.lesson.apply", json!({"layer": {}})).await;
    assert_eq!(got, ErrCode::NotFound);
}

#[tokio::test]
async fn layer_ends_with_its_time_or_lesson() {
    let (a, _t, rpc, id) = lesson(LONG).await;
    let apply = |layer: Value| json!({ "layer": layer });
    ok(
        &rpc,
        "guard.lesson.apply",
        apply(json!({"duration_ms": 60_000})),
    )
    .await;
    a.clock.advance(59_999);
    a.app.tick();
    assert!(a.app.guard.layer().is_some());
    a.clock.advance(1);
    a.app.tick();
    assert!(a.app.guard.layer().is_none() && !stored(&a));

    ok(&rpc, "guard.lesson.apply", apply(json!({}))).await;
    ok(&rpc, "lesson.release", json!({"lesson_id": id})).await;
    assert!(a.app.guard.layer().is_none() && !stored(&a));

    // A sticky layer stays until its own end; the next owner may clear it.
    ok(&rpc, "lesson.claim", claim(id, false)).await;
    ok(&rpc, "guard.lesson.apply", apply(json!({"sticky": true}))).await;
    ok(&rpc, "lesson.release", json!({"lesson_id": id})).await;
    assert!(a.app.guard.layer().is_some() && stored(&a));
    let other = a.teacher("B", &[TeacherRole]).await;
    let other = a.session(&other).await;
    ok(&other, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    ok(&other, "guard.lesson.clear", json!({})).await;
    assert!(a.app.guard.layer().is_none());
}

#[tokio::test]
async fn layer_ends_when_the_teacher_disappears() {
    let (a, _t, rpc, _) = lesson(2_000).await;
    ok(&rpc, "guard.lesson.apply", json!({"layer": {}})).await;
    wait_for("the layer stays", || a.app.guard.layer().is_none()).await;
}

#[tokio::test]
async fn only_a_sticky_layer_survives_a_restart() {
    let (a, _t, rpc, _) = lesson(LONG).await;
    let now = a.app.clock.now_ms();
    let layer = json!({"layer": {"sticky": true, "duration_ms": 60_000}});
    ok(&rpc, "guard.lesson.apply", layer).await;
    assert!(load(&a.dir, now + 59_999).unwrap().layer.is_some());
    assert!(load(&a.dir, now + 60_000).unwrap().layer.is_none());
    assert!(!stored(&a));
    ok(&rpc, "guard.lesson.apply", json!({"layer": {}})).await;
    assert!(stored(&a));
    assert!(load(&a.dir, now).unwrap().layer.is_none());
    assert!(!stored(&a));
}

#[tokio::test]
async fn an_exam_guards_the_clipboard() {
    let (a, _t, rpc, id) = lesson(LONG).await;
    let mut helper = a.app.helper.attach();
    let apply = |sticky: bool| json!({"layer": {"sticky": sticky, "duration_ms": 60_000}});
    let guard = |on| Some(HelperMsg::ClipboardGuard { on });
    ok(&rpc, "guard.lesson.apply", apply(false)).await;
    ok(&rpc, "guard.lesson.apply", apply(true)).await;
    assert_eq!(helper.recv().await, guard(true));
    ok(&rpc, "guard.lesson.apply", apply(false)).await;
    assert_eq!(helper.recv().await, guard(false));

    ok(&rpc, "guard.lesson.apply", apply(true)).await;
    assert_eq!(helper.recv().await, guard(true));
    ok(&rpc, "lesson.release", json!({"lesson_id": id})).await;
    // A new helper learns about the exam.
    let mut helper = a.app.helper.attach();
    a.app.helper_ready();
    let mut last = None;
    while let Ok(msg) = helper.try_recv() {
        last = Some(msg);
    }
    assert_eq!(last, guard(true));
    a.clock.advance(60_000);
    a.app.tick();
    assert_eq!(helper.recv().await, guard(false));
}

#[tokio::test]
async fn templates_belong_to_their_teacher() {
    let (a, t, rpc, _) = lesson(LONG).await;
    let other = a.teacher("B", &[TeacherRole]).await;
    let other_rpc = a.session(&other).await;
    let id = Uuid::new_v4();
    ok(&rpc, "template.put", template(&t, id, "Matematika")).await;
    ok(&rpc, "template.put", template(&t, id, "Fizika")).await;
    let list = ok(&rpc, "template.list", json!({})).await;
    assert_eq!(
        list,
        json!({"templates": [{"template_id": id, "name": "Fizika"}]})
    );
    let list = ok(&other_rpc, "template.list", json!({})).await;
    assert_eq!(list, json!({"templates": []}));

    // Another teacher can neither send, replace, delete nor apply it.
    let foreign = template(&t, id, "x");
    assert_eq!(
        code(&other_rpc, "template.put", foreign).await,
        ErrCode::Forbidden
    );
    let taken = template(&other, id, "x");
    assert_eq!(
        code(&other_rpc, "template.put", taken).await,
        ErrCode::Forbidden
    );
    let by_id = json!({ "template_id": id });
    let got = code(&other_rpc, "template.delete", by_id.clone()).await;
    assert_eq!(got, ErrCode::NotFound);
    let mut as_other = over_net(&t);
    as_other.peer_pk = other.key.public();
    let layer = linor_agent::templates::layer_of(&a.app, id, &other.key.public());
    assert_eq!(layer.unwrap_err().code, ErrCode::NotFound);

    // Over the internet the owner may apply it, but not change the stored ones.
    let net = over_net(&t);
    for (op, args) in [
        ("template.put", template(&t, id, "x")),
        ("template.delete", by_id.clone()),
    ] {
        let refused = dispatch(&a.app, &net, op, args).await;
        assert_eq!(refused.unwrap_err().code, ErrCode::LanOnly);
    }
    dispatch(&a.app, &net, "guard.lesson.apply", by_id.clone())
        .await
        .unwrap();
    assert_eq!(action(&a, "wikipedia.org"), Action::Block);
    let active = a.app.guard.layer().unwrap();
    assert_eq!(active.template_id, Some(id));
    // The rest of an exam is shorter than the template; more than the template is not possible.
    let whole = active.layer.duration_ms;
    for (asked, got) in [(120_000, 120_000), (whole + 1, whole)] {
        let args = json!({"template_id": id, "duration_ms": asked});
        dispatch(&a.app, &net, "guard.lesson.apply", args)
            .await
            .unwrap();
        let active = a.app.guard.layer().unwrap();
        assert_eq!(active.layer.duration_ms, got);
    }

    ok(&rpc, "template.delete", by_id.clone()).await;
    assert_eq!(
        code(&rpc, "template.delete", by_id).await,
        ErrCode::NotFound
    );
}

#[tokio::test]
async fn wrong_templates() {
    let (a, t, rpc, _) = lesson(LONG).await;
    let sign = |payload: Value, chain: bool| {
        let chain = chain.then(|| t.permit.clone());
        json!({"doc": sign_doc(DocKind::Template, &payload, &t.key, chain).unwrap()})
    };
    let payload = |owner: Value, layer: Value| json!({"template_id": Uuid::new_v4(), "name": "x", "owner_pk": owner, "layer": layer});
    let own = json!(t.key.public());
    let good = payload(own.clone(), json!({}));
    let foreign = payload(json!(a.org.public()), json!({}));
    let invalid = payload(own, json!({"duration_ms": 1}));
    for (args, want) in [
        (sign(good, false), ErrCode::Forbidden),
        (sign(foreign, true), ErrCode::BadRequest),
        (sign(invalid, true), ErrCode::BadRequest),
    ] {
        assert_eq!(code(&rpc, "template.put", args).await, want);
    }

    // A file changed on the disk is not used.
    let id = Uuid::new_v4();
    ok(&rpc, "template.put", template(&t, id, "x")).await;
    let dir = a.dir.join(STATE_DIR).join(TEMPLATES_DIR);
    let path = dir.join(format!("{id}.json"));
    let mut doc: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    doc["sig"] = json!("00".repeat(64));
    std::fs::write(&path, doc.to_string()).unwrap();
    let got = code(&rpc, "guard.lesson.apply", json!({"template_id": id})).await;
    assert_eq!(got, ErrCode::NotFound);
}

#[tokio::test]
async fn fifty_templates_at_most() {
    let (a, t, rpc, _) = lesson(LONG).await;
    let first = Uuid::new_v4();
    ok(&rpc, "template.put", template(&t, first, "0")).await;
    for i in 1..TEMPLATES_PER_OWNER {
        let doc = template(&t, Uuid::new_v4(), &i.to_string());
        ok(&rpc, "template.put", doc).await;
    }
    let extra = template(&t, Uuid::new_v4(), "x");
    assert_eq!(code(&rpc, "template.put", extra).await, ErrCode::TooLarge);
    ok(&rpc, "template.put", template(&t, first, "again")).await;
    let other = a.teacher("B", &[TeacherRole, Role::Admin]).await;
    let doc = template(&other, Uuid::new_v4(), "x");
    ok(&a.session(&other).await, "template.put", doc).await;
}
