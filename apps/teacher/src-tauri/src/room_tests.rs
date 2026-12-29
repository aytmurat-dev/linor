//! Lesson rules, templates and the journal against real agent cores (2.8.13).

use crate::engine::RoomSnapshot;
use crate::journal::{prune, pull, query, EventGroup, LogFilter, PAGE_ROWS};
use crate::layer::{clear, set, use_template, LayerChange, LayerList, Part};
use crate::lesson_tests::{wait_pc, Pc, Room, ALL};
use crate::link::guard_now;
use crate::policy::{publish, set_draft};
use crate::templates::{delete, save, sync};
use crate::{agents, lesson, org};
use linor_agent::app::App as AgentApp;
use linor_agent::dns::handler::Rules;
use linor_core::consts::{MAX_EVENT_STREAMS, STATE_DIR, TEMPLATES_DIR};
use linor_core::doc::{DocKind, PermitDoc, SignedDoc, TemplateDoc};
use linor_core::permit::SignerCheck;
use linor_core::policy::base::{MayAllow, PolicySettings};
use linor_core::policy::layer::LayerMode;
use linor_core::policy::{normalize_rule, Rule};
use linor_core::proto::EventRow;
use linor_core::time::now_ms;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

fn block(text: &str) -> LayerChange {
    let (list, text) = (LayerList::Block, text.to_owned());
    LayerChange::Add { list, text }
}

fn allow(text: &str) -> LayerChange {
    let (list, text) = (LayerList::Allow, text.to_owned());
    LayerChange::Add { list, text }
}

/// Hosts that the lesson closes on the computer; `None` without a layer.
fn closed(app: &AgentApp) -> Option<Vec<String>> {
    let layer = app.guard.layer()?;
    Some(layer.layer.block.iter().map(Rule::to_string).collect())
}

fn has(app: &AgentApp, hosts: &[&str]) -> bool {
    closed(app).is_some_and(|c| c == hosts)
}

fn count(pc: &Pc, kind: &str) -> usize {
    pc.app.db.flush().unwrap();
    let rows = pc.app.db.events_after(0, 5000).unwrap();
    rows.iter().filter(|r| r.kind == kind).count()
}

async fn publish_with(room: &Room, edit: impl FnOnce(&mut PolicySettings)) {
    let mut settings = PolicySettings::default();
    edit(&mut settings);
    set_draft(&room.app, room.room_id, &settings).unwrap();
    for result in publish(&room.app, room.room_id, true).await.unwrap() {
        assert_eq!(result.error, None);
    }
}

/// A room with one computer, a policy and a running lesson.
async fn lesson_room() -> (Room, Pc) {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    publish_with(&room, |_| {}).await;
    // A policy that comes after the rules makes the program send them again.
    room.wait("policy", |_| {
        let state = room.app.engine.state();
        let link = state.links.get(&pc.pk);
        link.is_some_and(|l| l.rpc.is_some() && l.base_serial == Some(1))
    })
    .await;
    lesson::start(&room.app, room.room_id, None).await.unwrap();
    (room, pc)
}

/// Without the password nobody changes the list of computers, also not in the database alone.
#[tokio::test(flavor = "multi_thread")]
async fn computers_are_changed_only_by_the_administrator() {
    let (room, pc) = lesson_room().await;
    let (app, pk) = (&room.app, &pc.pk);
    let stored = || -> (String, String) {
        let sql = "SELECT state, pc_name FROM agents";
        let row = |r: &rusqlite::Row<'_>| Ok((r.get(0)?, r.get(1)?));
        app.db.conn().query_row(sql, [], row).unwrap()
    };
    let before = stored();
    let file = room.dir.path().join("diag.zip");
    let told = agents::diag(app).await.unwrap();
    assert!(told.len() == 1 && told[0].0.starts_with("pcs/PC-01-"));
    assert!(told[0].1.contains("disk_free_mb: "), "{told:?}");
    app.save_diag(&file, &told).unwrap();
    app.admin.lock();
    // The own logs may be saved by everybody, those of the computers not.
    assert_eq!(agents::diag(app).await.unwrap(), []);
    let results = [
        agents::list(app).map(drop),
        agents::approve(app, pk, "X", None).await,
        agents::approve_all(app, room.room_id, std::slice::from_ref(pk), "X")
            .await
            .map(drop),
        agents::reject(app, pk),
        agents::restore(app, pk),
        agents::rename(app, pk, "X").await,
        agents::remove(app, pk).await.map(drop),
    ];
    for (n, result) in results.into_iter().enumerate() {
        assert_eq!(result.unwrap_err().code, "admin_locked", "{n}");
    }
    assert_eq!(stored(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn rules_of_the_lesson() {
    let (room, pc1) = lesson_room().await;
    let app = &room.app;
    let done = set(app, block("a.uz")).await.unwrap();
    assert!(done.len() == 1 && done[0].error.is_none());
    assert!(has(&pc1.app, &["a.uz"]));
    // A repeated rule changes nothing, the lock keeps the rules.
    assert!(set(app, block("A.uz")).await.unwrap().is_empty());
    lesson::lock_set(app, &ALL, true, String::new())
        .await
        .unwrap();
    set(app, block("b.uz")).await.unwrap();
    assert!(has(&pc1.app, &["a.uz", "b.uz"]) && pc1.app.inner().locked);

    // A computer that comes late, or comes back, gets the same rules. It is without a policy
    // at first, which does not disturb the connection.
    let pc2 = room.add("PC-02").await;
    room.wait("no policy", |s| {
        s.pcs.len() == 2 && s.pcs[1].layer_error.as_deref() == Some("no_policy")
    })
    .await;
    assert!(room.snapshot().pcs[1].connected);
    let partly = set(app, block("c.uz")).await.unwrap();
    let failed: Vec<_> = partly.iter().filter_map(|r| r.error.as_deref()).collect();
    assert_eq!(failed, ["no_policy"]);
    crate::policy::send_waiting(app).await.unwrap();
    wait_pc(&pc2, "rules after the policy", |a| {
        has(a, &["a.uz", "b.uz", "c.uz"])
    })
    .await;
    room.wait_pcs("no errors", |p| p.layer_error.is_none())
        .await;
    let dir = pc1.stop().await;
    room.wait("gone", |s| !s.pcs[0].connected).await;
    let pc1 = Pc::start(&dir).await;
    room.see(&pc1);
    wait_pc(&pc1, "rules again", |a| has(a, &["a.uz", "b.uz", "c.uz"])).await;

    let shown = room.snapshot().layer.unwrap();
    assert_eq!((shown.layer.block.len(), shown.template_id), (3, None));
    clear(app).await.unwrap();
    assert!(closed(&pc1.app).is_none() && closed(&pc2.app).is_none());
    assert!(room.snapshot().layer.is_none());

    set(app, block("a.uz")).await.unwrap();
    lesson::end(app).await.unwrap();
    assert!(closed(&pc1.app).is_none());
    let error = set(app, block("a.uz")).await.unwrap_err();
    assert_eq!(error.code, "no_lesson");
}

#[tokio::test(flavor = "multi_thread")]
async fn lost_layer_is_restored_but_not_sent_all_the_time() {
    let (room, pc) = lesson_room().await;
    set(&room.app, block("a.uz")).await.unwrap();
    assert_eq!(count(&pc, "layer_on"), 1);
    // Statuses go on, every change of the window brings one.
    for n in 0..16 {
        pc.app.window_changed(format!("{n}.exe"), String::new());
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    assert_eq!(count(&pc, "layer_on"), 1);

    pc.app.end_layer(&mut pc.app.inner(), "time");
    pc.app.window_changed("x.exe".into(), String::new());
    assert!(closed(&pc.app).is_none());
    wait_pc(&pc, "restored", |a| has(a, &["a.uz"])).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(count(&pc, "layer_on"), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn parts_refused_by_the_policy() {
    let (room, pc) = lesson_room().await;
    let app = &room.app;
    let rights = room.snapshot().rights.unwrap();
    assert_eq!(
        (rights.may_allow, rights.may_allowlist),
        (MayAllow::Soft, true)
    );
    let mode = LayerMode::Allowlist;
    set(app, LayerChange::Mode { mode }).await.unwrap();
    set(app, allow("a.uz")).await.unwrap();
    assert!(room.snapshot().pcs[0].partial.is_empty());

    // The policy changes during the lesson, then it changes back.
    publish_with(&room, |s| {
        s.lesson.may_allow = MayAllow::None;
        s.lesson.may_allowlist = false;
    })
    .await;
    room.wait("partial", |s| s.pcs[0].partial == [Part::Mode, Part::Allow])
        .await;
    let rights = room.snapshot().rights.unwrap();
    assert_eq!(
        (rights.may_allow, rights.may_allowlist),
        (MayAllow::None, false)
    );
    assert!(pc.app.guard.layer().is_some());
    publish_with(&room, |_| {}).await;
    room.wait("complete", |s| s.pcs[0].partial.is_empty()).await;
    publish_with(&room, |s| s.lesson.may_allowlist = false).await;
    room.wait("partial", |s| s.pcs[0].partial == [Part::Mode])
        .await;
    clear(app).await.unwrap();
    assert!(room.snapshot().pcs[0].partial.is_empty());
}

fn template_file(pc: &Pc, id: Uuid) -> PathBuf {
    let dir = pc.app.cfg.data_dir.join(STATE_DIR).join(TEMPLATES_DIR);
    dir.join(format!("{id}.json"))
}

#[tokio::test(flavor = "multi_thread")]
async fn templates() {
    let (room, pc) = lesson_room().await;
    let app = &room.app;
    assert_eq!(save(app, "Bo'sh").unwrap_err().code, "bad_request");
    set(app, block("a.uz")).await.unwrap();
    assert_eq!(save(app, " ").unwrap_err().code, "bad_name");
    let id = save(app, "Test").unwrap();
    clear(app).await.unwrap();

    // Applied before the background task was there, and after the computer lost the file.
    for _ in 0..2 {
        let done = use_template(app, id).await.unwrap();
        assert_eq!(done[0].error, None);
        assert!(has(&pc.app, &["a.uz"]));
        let stored = pc.app.guard.layer().unwrap();
        assert_eq!(stored.template_id, Some(id));
        assert_eq!(room.snapshot().layer.unwrap().template_id, Some(id));
        clear(app).await.unwrap();
        std::fs::remove_file(template_file(&pc, id)).unwrap();
    }

    // The same name replaces the template, and the computer gets the new one.
    set(app, block("b.uz")).await.unwrap();
    assert_eq!(save(app, "Test").unwrap(), id);
    assert!(app.db.synced_templates(&pc.pk).unwrap().is_empty());
    use_template(app, id).await.unwrap();
    assert!(has(&pc.app, &["b.uz"]));
    // An edited template is an own layer again.
    set(app, block("c.uz")).await.unwrap();
    assert!(has(&pc.app, &["b.uz", "c.uz"]));
    assert_eq!(room.snapshot().layer.unwrap().template_id, None);

    // Deleting keeps the rules of the lesson.
    use_template(app, id).await.unwrap();
    delete(app, id).await.unwrap();
    assert!(!template_file(&pc, id).exists());
    assert!(app.db.templates().unwrap().is_empty());
    let shown = room.snapshot().layer.unwrap();
    assert_eq!((shown.template_id, shown.layer.block.len()), (None, 1));
    assert!(has(&pc.app, &["b.uz"]));
    assert_eq!(delete(app, id).await.unwrap_err().code, "not_found");
}

#[tokio::test(flavor = "multi_thread")]
async fn background_task_sends_and_deletes_templates() {
    let (room, pc) = lesson_room().await;
    let app = &room.app;
    set(app, block("a.uz")).await.unwrap();
    let old = save(app, "Eski").unwrap();
    // A short connection does when the room is not open.
    lesson::end(app).await.unwrap();
    crate::link::select_room(app, None).await.unwrap();
    sync(app).await.unwrap();
    assert!(template_file(&pc, old).exists());

    // Deleted while the computer is away.
    let seen = std::mem::take(&mut app.engine.state().seen);
    delete(app, old).await.unwrap();
    assert!(template_file(&pc, old).exists());
    app.engine.state().seen = seen;
    crate::link::select_room(app, Some(room.room_id))
        .await
        .unwrap();
    room.see(&pc);
    room.wait_pcs("connected", |p| p.connected).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    set(app, block("b.uz")).await.unwrap();
    let new = save(app, "Yangi").unwrap();
    sync(app).await.unwrap();
    assert!(!template_file(&pc, old).exists() && template_file(&pc, new).exists());

    // A new permit: signed again and sent again.
    let before = app.db.template(new).unwrap();
    org::rename_me(app, "Boshqa").unwrap();
    let after = app.db.template(new).unwrap();
    assert!(after.updated_ms > before.updated_ms && after.doc != before.doc);
    let permit: PermitDoc = after.doc.chain[0].payload().unwrap();
    assert_eq!(permit.holder_name, "Boshqa");
    assert_eq!(after.doc.kind, DocKind::Template);
    let org_pk = app.org_pk().unwrap().unwrap();
    let signer = SignerCheck {
        org_pk: &org_pk,
        room_id: Some(room.room_id),
        revoked: &[],
    };
    signer.teacher(&after.doc, now_ms()).unwrap();
    let payload: TemplateDoc = after.doc.payload().unwrap();
    assert_eq!(payload.layer, before.layer);
    assert!(app.db.synced_templates(&pc.pk).unwrap().is_empty());
    // The answer for the old document comes late: the new one is still missing.
    app.db
        .template_synced(new, &pc.pk, before.updated_ms)
        .unwrap();
    assert!(app.db.synced_templates(&pc.pk).unwrap().is_empty());
    sync(app).await.unwrap();
    assert_eq!(app.db.synced_templates(&pc.pk).unwrap().len(), 1);
    let bytes = std::fs::read(template_file(&pc, new)).unwrap();
    let stored: SignedDoc = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(stored, after.doc);
}

#[tokio::test(flavor = "multi_thread")]
async fn live_state() {
    let (room, pc) = lesson_room().await;
    let app = &room.app;
    publish_with(&room, |s| {
        s.guard.hard = vec![normalize_rule("bad.uz").unwrap()];
    })
    .await;
    pc.app.window_changed("chrome.exe".into(), "Dars".into());
    room.wait("window", |s| {
        let active = s.pcs[0].active.as_ref();
        active.is_some_and(|a| a.exe == "chrome.exe" && a.title == "Dars")
    })
    .await;
    for n in 0..120 {
        let host = format!("h{n}.bad.uz");
        let decision = pc.app.guard.engine().unwrap().decide(&host);
        pc.app.seen(&host, &decision);
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    room.wait("refused hosts", |s| {
        s.blocked.first().is_some_and(|b| b.host == "h119.bad.uz")
    })
    .await;
    let blocked = room.snapshot().blocked;
    assert_eq!(blocked.len(), 30); // `BLOCKED_PER_PC`
    assert_eq!(
        (blocked[0].pc_name.as_str(), blocked[0].rule.as_str()),
        ("PC-01", "hard")
    );
    let now = guard_now(app, &pc.pk).await.unwrap();
    assert_eq!(now.active.unwrap().exe, "chrome.exe");
    assert_eq!(now.hosts.len(), 20);

    lesson::end(app).await.unwrap();
    crate::link::select_room(app, None).await.unwrap();
    assert!(app.engine.state().blocked.is_empty());
    let offline = guard_now(app, &pc.pk).await.unwrap_err();
    assert_eq!(offline.code, "offline");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_stream_the_state_is_asked() {
    let room = Room::new().await;
    crate::link::select_room(&room.app, None).await.unwrap();
    let pc = room.add("PC-01").await;
    let (_endpoint, rpc) = room.colleague(&pc).await;
    let mut streams = Vec::new();
    for _ in 0..MAX_EVENT_STREAMS {
        let open = rpc.open_stream::<Value>("events.sub", &json!({})).await;
        streams.push(open.unwrap());
    }
    crate::link::select_room(&room.app, Some(room.room_id))
        .await
        .unwrap();
    let exe = |s: &RoomSnapshot| s.pcs[0].active.as_ref().map(|a| a.exe.clone());
    room.wait("status", |s| s.pcs[0].user.is_some()).await;
    pc.app.window_changed("a.exe".into(), String::new());
    room.wait("window", |s| exe(s).as_deref() == Some("a.exe"))
        .await;
    assert_eq!(pc.app.streams.available_permits(), 0);
    // A free place is taken.
    drop(streams);
    wait_pc(&pc, "own stream", |a| {
        a.streams.available_permits() == MAX_EVENT_STREAMS - 1
    })
    .await;
    pc.app.window_changed("b.exe".into(), String::new());
    room.wait("window", |s| exe(s).as_deref() == Some("b.exe"))
        .await;
}

fn filter(room: &Room) -> LogFilter {
    LogFilter {
        room_id: room.room_id,
        agent_pk: None,
        from_ms: None,
        to_ms: None,
        group: None,
        host: String::new(),
        offset: 0,
        max_id: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn logs_are_copied_once() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    for n in 0..2500 {
        pc.app
            .db
            .log_event("dns_ok", Some(&format!("h{n}.uz")), None);
    }
    pc.app.db.flush().unwrap();
    let total = || {
        let conn_rows = app.db.events(&filter(&room), 10_000).unwrap();
        conn_rows.iter().filter(|r| r.kind == "dns_ok").count()
    };
    room.wait("copied", |_| total() == 2500).await;
    let last = app.db.log_cursor(&pc.pk).unwrap().0;
    let rows = pc.app.db.events_after(0, 5000).unwrap();
    assert!(last >= rows[2499].id);
    // The same rows again, also with an old position.
    app.db.add_events(&pc.pk, &rows, 7).unwrap();
    assert_eq!(total(), 2500);
    assert!(app.db.log_cursor(&pc.pk).unwrap().0 >= last);
    // Only the new row is asked for.
    pc.app.db.log_event("dns_ok", Some("new.uz"), None);
    pc.app.db.flush().unwrap();
    let rpc = app.engine.state().links[&pc.pk].rpc.clone().unwrap();
    pull(app, &pc.pk, &rpc).await.unwrap();
    assert_eq!(total(), 2501);
    // The computer has begun a new log, for example after a damaged disk: its numbers start
    // again, and rows that are here already stay single.
    let epoch = app.db.log_cursor(&pc.pk).unwrap().1;
    assert_eq!(epoch, pc.app.db.log_epoch().unwrap());
    pc.app.db.meta_set("log_epoch", "other").unwrap();
    pc.app.db.log_event("dns_ok", Some("newer.uz"), None);
    pc.app.db.flush().unwrap();
    pull(app, &pc.pk, &rpc).await.unwrap();
    assert_eq!(total(), 2502);
    assert_eq!(app.db.log_cursor(&pc.pk).unwrap().1, "other");
}

#[tokio::test]
async fn journal_filters_and_audit() {
    let room = Room::new().await;
    let app = &room.app;
    let key = || linor_core::crypto::KeyPair::generate().unwrap().public();
    let (a, b, elsewhere) = (key(), key(), key());
    let other = crate::rooms::create(app, "B").unwrap();
    for (pk, id, name) in [
        (&a, room.room_id, "PC-10"),
        (&b, room.room_id, "PC-2"),
        (&elsewhere, other, "PC-1"),
    ] {
        app.db.insert_agent(pk, id, name, "active").unwrap();
    }
    let row = |id: i64, kind: &str, host: Option<&str>| EventRow {
        id,
        ts_ms: 1000 + id,
        kind: kind.into(),
        host: host.map(str::to_owned),
        detail: None,
        student_id: None,
    };
    let rows = [
        row(1, "boot", None),
        row(2, "dns_ok", Some("one.uz")),
        row(3, "dns_block", Some("two.uz")),
        row(4, "app", None),
        row(5, "dns_ok", Some("100%_x.uz")),
    ];
    app.db.add_events(&a, &rows, 5).unwrap();
    app.db
        .add_events(&b, &[row(1, "page", Some("one.uz"))], 1)
        .unwrap();
    app.db
        .add_events(&elsewhere, &[row(9, "dns_ok", Some("one.uz"))], 9)
        .unwrap();

    let ask = |edit: &dyn Fn(&mut LogFilter)| {
        let mut f = filter(&room);
        edit(&mut f);
        let page = query(app, &f).unwrap();
        let list = page.rows.iter();
        list.map(|r| (r.pc_name.clone(), r.ts_ms - 1000))
            .collect::<Vec<_>>()
    };
    let pc = |name: &str, ids: &[i64]| -> Vec<(String, i64)> {
        ids.iter().map(|id| (name.to_owned(), *id)).collect()
    };
    assert_eq!(ask(&|_| {}).len(), 6);
    assert_eq!(
        ask(&|f| f.agent_pk = Some(a.clone())),
        pc("PC-10", &[5, 4, 3, 2, 1])
    );
    let group = |g| ask(&|f| f.group = Some(g));
    assert_eq!(group(EventGroup::Blocks), pc("PC-10", &[3]));
    assert_eq!(group(EventGroup::Apps), pc("PC-10", &[4]));
    assert_eq!(group(EventGroup::System), pc("PC-10", &[1]));
    assert_eq!(
        group(EventGroup::Sites),
        [pc("PC-10", &[5, 2]), pc("PC-2", &[1])].concat()
    );
    let period = ask(&|f| {
        f.from_ms = Some(1002);
        f.to_ms = Some(1004);
    });
    assert_eq!(period, pc("PC-10", &[3, 2]));
    let host = |text: &str| ask(&|f| f.host = text.into());
    assert_eq!(
        host(" ONE "),
        [pc("PC-10", &[2]), pc("PC-2", &[1])].concat()
    );
    assert_eq!(host("%_"), pc("PC-10", &[5]));
    assert_eq!(host("_"), pc("PC-10", &[5]));

    // Every question is one row of the audit.
    let audit = app.db.audit_rows("logs_view");
    assert_eq!(audit.len(), 10);
    assert_eq!(audit[0].0, room.room_id.to_string());
    assert_eq!(audit[1].0, a.to_string());
    let detail: LogFilter = serde_json::from_str(&audit[2].1).unwrap();
    assert_eq!(detail.group, Some(EventGroup::Blocks));

    let many: Vec<_> = (100..350).map(|id| row(id, "dns_ok", None)).collect();
    app.db.add_events(&b, &many, 350).unwrap();
    let mut f = filter(&room);
    let first = query(app, &f).unwrap();
    assert!(first.rows.len() == PAGE_ROWS && first.more);
    let names: Vec<_> = first.pcs.iter().map(|p| p.pc_name.as_str()).collect();
    assert_eq!(names, ["PC-2", "PC-10"]);
    // Rows that come meanwhile do not move the next page.
    let late: Vec<_> = (400..450).map(|id| row(id, "dns_ok", None)).collect();
    app.db.add_events(&b, &late, 450).unwrap();
    f.offset = 200;
    f.max_id = Some(first.max_id);
    let second = query(app, &f).unwrap();
    assert!(second.rows.len() == 56 && !second.more);
    assert!(second.rows[0].ts_ms < first.rows[199].ts_ms);
}

#[tokio::test]
async fn old_events_are_deleted_by_the_policy_of_the_room() {
    let room = Room::new().await;
    let app = &room.app;
    let short = crate::rooms::create(app, "B").unwrap();
    let mut settings = PolicySettings::default();
    settings.logs.retention_days = 5;
    set_draft(app, short, &settings).unwrap();
    publish(app, short, true).await.unwrap();
    let left = |room_id| {
        let f = LogFilter {
            room_id,
            ..filter(&room)
        };
        app.db.events(&f, 100).unwrap().len()
    };
    for id in [room.room_id, short] {
        let pk = linor_core::crypto::KeyPair::generate().unwrap().public();
        app.db.insert_agent(&pk, id, "PC", "active").unwrap();
        let days = [1i64, 4, 6, 29, 31];
        let rows: Vec<_> = (1..)
            .zip(days)
            .map(|(id, days)| EventRow {
                id,
                ts_ms: now_ms() - days * 86_400_000,
                kind: "boot".into(),
                host: None,
                detail: None,
                student_id: None,
            })
            .collect();
        app.db.add_events(&pk, &rows, 5).unwrap();
    }
    let day = 86_400_000;
    let ali = crate::students::add(app, "Ali", "5-A").unwrap();
    for days in [10, 500] {
        let id = uuid::Uuid::new_v4();
        app.db
            .lesson_started(id, room.room_id, Some("5-A"), now_ms() - days * day)
            .unwrap();
        // Written by an earlier version.
        let row = "INSERT INTO attendance (lesson_id, student_id, agent_pk, ts_ms) VALUES (?1, ?2, '', 1)";
        let ids = [id.to_string(), ali.to_string()];
        app.db.conn().execute(row, ids).unwrap();
    }
    prune(app).unwrap();
    let lessons = app.db.kept_lessons().unwrap();
    assert!(lessons.len() == 1 && lessons[0].attendance.len() == 1);
    let rows = "SELECT COUNT(*) FROM attendance";
    let rows: i64 = app.db.conn().query_row(rows, [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 1);
    // Thirty days without a published policy.
    assert_eq!((left(room.room_id), left(short)), (4, 2));
}
