//! Category lists, programs and requests of the students against real agent cores.

use crate::app::App;
use crate::engine::RequestInfo;
use crate::layer::{changed, set, LayerChange, LayerList};
use crate::lesson_tests::{Pc, Room};
use crate::lists::{import, sync, ImportedList};
use crate::policy::{new_draft, normalize_exe, normalize_folder, options, publish, set_draft};
use crate::testing::TempDir;
use crate::{lesson, org, rooms};
use linor_agent::events::Event;
use linor_core::consts::{APPLOCKER_OK, EXT_ID_CHROME, EXT_ID_EDGE, LISTS_DIR, STATE_DIR};
use linor_core::crypto::KeyPair;
use linor_core::policy::base::{ApplockerMode, CategoryLevel, MayAllow, PolicySettings};
use linor_core::policy::{Action, Layer};
use linor_core::proto::AccessRequest;
use serde_json::json;
use std::path::PathBuf;

fn text_file(dir: &TempDir, text: &str) -> PathBuf {
    let path = dir.path().join("downloaded.txt");
    std::fs::write(&path, text).unwrap();
    path
}

async fn publish_with(room: &Room, edit: impl FnOnce(&mut PolicySettings)) {
    let mut settings = PolicySettings::default();
    edit(&mut settings);
    set_draft(&room.app, room.room_id, &settings).unwrap();
    for result in publish(&room.app, room.room_id, true).await.unwrap() {
        assert_eq!(result.error, None);
    }
}

fn level(settings: &mut PolicySettings, name: &str, level: CategoryLevel) {
    settings.guard.categories.insert(name.into(), level);
}

fn on_pc(pc: &Pc, name: &str) -> PathBuf {
    let dir = pc.dir.join(STATE_DIR).join(LISTS_DIR);
    dir.join(format!("{name}.fst"))
}

fn blocked(pc: &Pc, host: &str) -> bool {
    pc.app.guard.engine().unwrap().decide(host).action == Action::Block
}

#[test]
fn import_of_a_list() {
    let dir = TempDir::new();
    let app = App::open(dir.path()).unwrap();
    org::create(&app, "O", "T", "olma-anor-1").unwrap();
    let names = |app: &App| {
        let all = app.lists.list().into_iter();
        all.map(|l| (l.name, l.builtin)).collect::<Vec<_>>()
    };
    let builtin = ["ai", "bypass", "doh", "games"].map(|n| (n.to_owned(), true));
    assert_eq!(names(&app), builtin);
    assert!(app.lists.list().iter().all(|l| l.domains >= 30));

    let file = text_file(&dir, "a.uz\n0.0.0.0 b.uz\nb.uz\nnot a domain\n# c\n");
    let done = import(&app, &file, " Adult ").unwrap();
    let expected = ImportedList {
        name: "adult".into(),
        domains: 2,
        bad: 1,
    };
    assert_eq!(done, expected);
    assert!(dir.path().join(LISTS_DIR).join("adult.fst").exists());
    // The same name again replaces the list.
    let more = text_file(&dir, "a.uz\nb.uz\nc.uz\n");
    assert_eq!(import(&app, &more, "adult").unwrap().domains, 3);

    let code = |name: &str| import(&app, &more, name).unwrap_err().code;
    assert_eq!(code("games"), "list_builtin");
    for name in ["", "a b", "..\\x", &"x".repeat(33)] {
        assert_eq!(code(name), "bad_list_name");
    }
    let empty = text_file(&dir, "# nothing\n");
    assert_eq!(import(&app, &empty, "x").unwrap_err().code, "list_empty");
    let missing = dir.path().join("missing");
    assert_eq!(import(&app, &missing, "x").unwrap_err().code, "file");
    app.admin.lock();
    assert_eq!(import(&app, &file, "x").unwrap_err().code, "admin_locked");
    assert_eq!(options(&app).unwrap_err().code, "admin_locked");
    drop(app);

    // After a restart; a damaged file and a foreign one are left out.
    let lists = dir.path().join(LISTS_DIR);
    std::fs::write(lists.join("broken.fst"), b"x").unwrap();
    std::fs::copy(lists.join("adult.fst"), lists.join("games.fst")).unwrap();
    let app = App::open(dir.path()).unwrap();
    let found = names(&app);
    assert_eq!(found[0], ("adult".to_owned(), false));
    assert_eq!(found[1..], builtin);
    assert!(app.lists.category("adult").unwrap().contains_host("x.c.uz"));
}

#[test]
fn draft_of_a_new_room() {
    let dir = TempDir::new();
    let app = App::open(dir.path()).unwrap();
    org::create(&app, "O", "T", "olma-anor-1").unwrap();
    let id = rooms::create(&app, "A").unwrap();
    let draft = app.db.policy(id).unwrap().draft;
    assert_eq!(draft, new_draft());
    for name in ["bypass", "doh"] {
        assert_eq!(draft.guard.categories[name], CategoryLevel::Hard);
    }
    assert!(draft.apps.deny_exe.iter().any(|exe| exe == "opera.exe"));
    let published = !EXT_ID_CHROME.is_empty() && !EXT_ID_EDGE.is_empty();
    assert_eq!(draft.browser.force_extension, published);
    draft.validate().unwrap();

    let mut applocker = draft.clone();
    applocker.apps.applocker = ApplockerMode::Audit;
    let saved = set_draft(&app, id, &applocker);
    assert_eq!(saved.is_ok(), APPLOCKER_OK);
}

#[test]
fn names_of_programs_and_folders() {
    assert_eq!(normalize_exe(" Telegram.EXE ").unwrap(), "telegram.exe");
    // The agent looks at the place of the file, so a protected name can be forbidden.
    for good in ["a b.exe", "svchost.exe", "игра.exe"] {
        assert_eq!(normalize_exe(good).unwrap(), good);
    }
    for bad in ["telegram", "a/b.exe", ".exe", "con.exe", ""] {
        assert_eq!(normalize_exe(bad).unwrap_err().code, "bad_exe", "{bad}");
    }
    assert_eq!(normalize_folder(" D:\\Apps ").unwrap(), "D:\\Apps\\");
    // The students can write to a whole disk and to the folders of the users.
    for bad in [
        "D:\\",
        "C:\\Users\\Student",
        "",
        "Apps",
        "\\\\server\\x",
        "C:\\a\\..\\b",
        "C:\\*",
    ] {
        let code = normalize_folder(bad).unwrap_err().code;
        assert_eq!(code, "bad_folder", "{bad}");
    }
}

#[test]
fn categories_and_programs_of_a_layer() {
    let run = |layer: Layer, change: serde_json::Value| {
        let change: LayerChange = serde_json::from_value(change).unwrap();
        changed(layer, change).unwrap()
    };
    let mut layer = Layer::default();
    for _ in 0..2 {
        layer = run(
            layer,
            json!({"t": "category", "name": "games", "open": true}),
        );
        layer = run(
            layer,
            json!({"t": "exe", "name": "Chrome.exe", "block": true}),
        );
        layer = run(layer, json!({"t": "dev_mode", "on": true}));
    }
    assert_eq!(layer.open_categories, ["games"]);
    assert_eq!(layer.block_exe, ["chrome.exe"]);
    assert!(layer.dev_mode && layer.validate().is_ok());
    let bad = LayerChange::Exe {
        name: "explorer".into(),
        block: true,
    };
    let refused = changed(layer.clone(), bad).unwrap_err();
    assert_eq!(refused.code, "bad_exe");
    layer = run(
        layer,
        json!({"t": "category", "name": "games", "open": false}),
    );
    layer = run(
        layer,
        json!({"t": "exe", "name": "chrome.exe", "block": false}),
    );
    layer = run(layer, json!({"t": "dev_mode", "on": false}));
    assert_eq!(layer, Layer::default());
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_reach_the_computers() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    let file = text_file(&room.dir, "bad.uz\n");
    import(app, &file, "adult").unwrap();
    // Nothing is published yet.
    sync(app).await.unwrap();
    assert!(!on_pc(&pc, "adult").exists());

    publish_with(&room, |s| {
        level(s, "adult", CategoryLevel::Hard);
        level(s, "games", CategoryLevel::Block);
        level(s, "ai", CategoryLevel::Off);
        // A list that this application does not have.
        level(s, "unknown", CategoryLevel::Block);
    })
    .await;
    // The delivery does not need the open section.
    app.admin.lock();
    room.see(&pc);
    sync(app).await.unwrap();
    assert!(blocked(&pc, "x.bad.uz") && blocked(&pc, "poki.com"));
    assert!(!on_pc(&pc, "ai").exists() && !on_pc(&pc, "unknown").exists());
    let sent = app.db.list_sync(|_| true).unwrap();
    let names: Vec<_> = sent[pc.pk.as_str()].keys().collect();
    assert_eq!(names, ["adult", "games"]);

    // What the computer has is not sent again.
    std::fs::remove_file(on_pc(&pc, "games")).unwrap();
    room.see(&pc);
    sync(app).await.unwrap();
    assert!(!on_pc(&pc, "games").exists());
    // A new import is sent.
    org::unlock(app, "olma-anor-1").unwrap();
    import(app, &text_file(&room.dir, "other.uz\n"), "adult").unwrap();
    room.see(&pc);
    sync(app).await.unwrap();
    // The signed policy still names the old one (H01-09).
    assert!(blocked(&pc, "bad.uz"));
    publish_with(&room, |s| {
        level(s, "adult", CategoryLevel::Hard);
        level(s, "games", CategoryLevel::Block);
    })
    .await;
    room.see(&pc);
    sync(app).await.unwrap();
    assert!(blocked(&pc, "other.uz") && !blocked(&pc, "bad.uz"));
    assert!(!on_pc(&pc, "games").exists());

    // A computer that was installed again and approved again gets everything.
    app.db
        .move_agent(&pc.pk, room.room_id, "pending", "PC-01")
        .unwrap();
    assert!(app.db.list_sync(|_| true).unwrap().is_empty());
    sync(app).await.unwrap();
    assert!(!on_pc(&pc, "games").exists());
    app.db.set_agent_state(&pc.pk, "active").unwrap();
    room.see(&pc);
    sync(app).await.unwrap();
    assert!(on_pc(&pc, "games").exists());

    // A list that cannot be stored there is shown, and not sent again at once (V12C-05).
    std::fs::create_dir(on_pc(&pc, "ai")).unwrap();
    publish_with(&room, |s| level(s, "ai", CategoryLevel::Hard)).await;
    let state = || {
        let mut now = crate::policy::status(app, room.room_id).unwrap();
        let pc = now.pcs.remove(0);
        (pc.lists, pc.lists_error)
    };
    assert_eq!(state(), (vec!["ai".to_owned()], None));
    room.see(&pc);
    sync(app).await.unwrap();
    assert_eq!(state(), (vec!["ai".to_owned()], Some("internal".into())));
    std::fs::remove_dir(on_pc(&pc, "ai")).unwrap();
    room.see(&pc);
    sync(app).await.unwrap();
    assert!(!on_pc(&pc, "ai").exists());
    app.list_refused.clear();
    room.see(&pc);
    sync(app).await.unwrap();
    assert_eq!(state(), (Vec::new(), None));

    // Nothing is kept about a removed computer.
    app.db.set_agent_state(&pc.pk, "removed").unwrap();
    sync(app).await.unwrap();
    assert!(app.db.list_sync(|_| true).unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn rights_and_programs_of_the_room() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    publish_with(&room, |s| {
        level(s, "games", CategoryLevel::Block);
        level(s, "ai", CategoryLevel::Hard);
        level(s, "doh", CategoryLevel::Off);
        s.lesson.may_open_categories = vec!["games".into(), "ai".into(), "doh".into()];
        s.lesson.may_dev_mode = false;
    })
    .await;
    let rights = room.snapshot().rights.unwrap();
    assert_eq!(rights.may_open_categories, ["games"]);
    assert!(!rights.may_dev_mode && !rights.applocker);

    pc.app.window_changed("Chrome.exe".into(), "Dars".into());
    room.wait("program", |s| s.programs == ["chrome.exe"]).await;
    pc.app.window_changed("explorer.exe".into(), String::new());
    room.wait("protected program", |s| {
        s.programs.is_empty() && s.pcs[0].active.is_some()
    })
    .await;

    room.see(&pc);
    sync(&room.app).await.unwrap();
    lesson::start(&room.app, room.room_id, None).await.unwrap();
    assert!(blocked(&pc, "poki.com"));
    let open = LayerChange::Category {
        name: "games".into(),
        open: true,
    };
    let done = set(&room.app, open).await.unwrap();
    assert_eq!(done[0].error, None);
    assert!(!blocked(&pc, "poki.com"));
}

#[tokio::test(flavor = "multi_thread")]
async fn requests_of_the_students() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    publish_with(&room, |s| {
        s.guard.hard = vec!["hard.uz".to_owned().try_into().unwrap()];
        s.guard.block = vec!["a.uz".to_owned().try_into().unwrap()];
        level(s, "games", CategoryLevel::Hard);
    })
    .await;
    room.wait_pcs("connection", |p| p.connected).await;
    let ask = |host: &str| app.engine.state().add_request(&pc.pk, host);
    let hosts = |found: &[RequestInfo]| {
        let hosts = found.iter().map(|r| r.host.clone());
        hosts.collect::<Vec<_>>()
    };
    // Without a lesson there is nothing to allow.
    ask("early.uz");
    lesson::start(app, room.room_id, None).await.unwrap();
    assert!(room.snapshot().requests.is_empty());

    // The real event of the computer; the stream of events may not be open yet.
    room.wait("request", |s| {
        let host = "a.uz".into();
        let _ = pc.app.events.send(Event::Access(AccessRequest { host }));
        !s.requests.is_empty()
    })
    .await;
    for host in ["www.hard.uz", "poki.com", "a.uz", "a b", "a.uz/path", ""] {
        ask(host);
    }
    let found = room.snapshot().requests;
    assert_eq!(hosts(&found), ["a.uz", "poki.com", "hard.uz"]);
    let hard = found.iter().map(|r| r.hard.as_deref());
    let expected = [None, Some("hard_cat:games"), Some("hard")];
    assert!(hard.eq(expected) && found[0].pc_name == "PC-01");

    // An allowed site leaves the list and opens.
    let allow = LayerChange::Add {
        list: LayerList::Allow,
        text: "a.uz".into(),
    };
    assert_eq!(set(app, allow).await.unwrap()[0].error, None);
    assert_eq!(hosts(&room.snapshot().requests), ["poki.com", "hard.uz"]);
    assert!(!blocked(&pc, "a.uz"));

    for n in 0..15 {
        ask(&format!("s{n}.uz"));
    }
    let found = hosts(&room.snapshot().requests);
    assert_eq!((found.len(), found[0].as_str()), (10, "s14.uz"));
    app.engine.state().refuse_request(&pc.pk, "s14.uz");
    assert_eq!(hosts(&room.snapshot().requests), found[1..]);
    let found = hosts(&room.snapshot().requests);
    // Not a computer of the lesson.
    let stranger = KeyPair::generate().unwrap().public();
    app.engine.state().add_request(&stranger, "x.uz");
    assert_eq!(hosts(&room.snapshot().requests), found);

    assert_eq!(room.snapshot().rights.unwrap().may_allow, MayAllow::Soft);
    lesson::end(app).await.unwrap();
    assert!(room.snapshot().requests.is_empty());
    lesson::start(app, room.room_id, None).await.unwrap();
    assert!(room.snapshot().requests.is_empty());
}
