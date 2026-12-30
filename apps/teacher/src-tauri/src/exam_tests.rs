//! Exams against real agents (7.9).

use crate::exam::{self, is_violation, ExamArgs, ExamInfo};
use crate::layer::LayerChange;
use crate::lesson_tests::{wait_pc, Room};
use crate::{layer, lesson, policy, templates};
use linor_core::policy::base::PolicySettings;
use linor_core::policy::layer::LayerMode;
use linor_core::proto::ErrCode;
use std::io::Read;

fn args() -> ExamArgs {
    let list = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect();
    ExamArgs {
        allow: list(&["https://test.uz/"]),
        apps: list(&["Chrome.exe"]),
        block_exe: list(&["game.exe"]),
        minutes: 45,
        mute: true,
    }
}

async fn wait(room: &Room, what: &str, ok: impl Fn(&ExamInfo) -> bool) {
    room.wait(what, |s| s.exam.as_ref().is_some_and(&ok)).await;
}

async fn publish(room: &Room, may_allowlist: bool) {
    let mut settings = PolicySettings::default();
    settings.lesson.may_allowlist = may_allowlist;
    policy::set_draft(&room.app, room.room_id, &settings).unwrap();
    for result in policy::publish(&room.app, room.room_id, true)
        .await
        .unwrap()
    {
        assert_eq!(result.error, None);
    }
}

#[test]
fn a_program_that_is_not_allowed() {
    let apps = ["chrome.exe".to_owned()];
    for good in ["chrome.exe", "Chrome.EXE", "Explorer.exe", "SearchHost.exe"] {
        assert!(!is_violation(good, &apps), "{good}");
    }
    for bad in ["telegram.exe", "chrome", "chrome.exe.exe", ""] {
        assert!(is_violation(bad, &apps), "{bad}");
    }
}

#[test]
fn the_rules_of_an_exam() {
    let layer = args().layer().unwrap();
    assert!(layer.sticky && layer.mode == LayerMode::Allowlist);
    assert_eq!(layer.duration_ms, 45 * 60_000);
    assert_eq!(layer.allow[0].to_string(), "test.uz");
    assert_eq!(layer.block_exe, ["game.exe"]);
    for minutes in [0, 481] {
        let args = ExamArgs { minutes, ..args() };
        assert_eq!(args.layer().unwrap_err().code, "bad_request");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_exam_from_the_start_to_the_file() {
    let room = Room::new().await;
    let app = &room.app;
    let (pc1, pc2) = (room.add("PC-01").await, room.add("PC-02").await);
    room.wait_pcs("connected", |p| p.connected).await;
    assert_eq!(
        exam::start(app, args()).await.unwrap_err().code,
        "no_lesson"
    );
    lesson::start(app, room.room_id, None).await.unwrap();

    publish(&room, false).await;
    let refused = exam::start(app, args()).await.unwrap_err();
    assert_eq!(refused.code, "exam_not_allowed");
    assert_eq!(room.snapshot().exam, None);
    publish(&room, true).await;
    room.wait_pcs("policy", |p| p.connected).await;

    pc1.app.window_changed("Chrome.exe".into(), "Test".into());
    let done = exam::start(app, args()).await.unwrap();
    assert!(
        done.len() == 2 && done.iter().all(|r| r.error.is_none()),
        "{done:?}"
    );
    for pc in [&pc1, &pc2] {
        let layer = pc.app.guard.layer().unwrap();
        assert!(layer.layer.sticky && layer.layer.duration_ms <= 45 * 60_000);
        assert!(pc.app.inner().muted);
    }
    assert!(room.snapshot().pcs.iter().all(|p| p.partial.is_empty()));
    let again = exam::start(app, args()).await.unwrap_err();
    assert_eq!(again.code, "exam_running");
    assert_eq!(layer::clear(app).await.unwrap_err().code, "exam_running");
    let mode = LayerMode::Inherit;
    let open = layer::set(app, LayerChange::Mode { mode }).await;
    assert_eq!(open.unwrap_err().code, "exam_running");

    // More time: the rules on the computers last as long.
    let until = |pc: &crate::lesson_tests::Pc| pc.app.guard.layer().unwrap().until_ms;
    let (ends, before) = (room.snapshot().exam.unwrap().ends_ms, until(&pc1));
    exam::extend(app, 10).await.unwrap();
    assert_eq!(room.snapshot().exam.unwrap().ends_ms, ends + 600_000);
    assert!(until(&pc1) > before + 590_000);
    let long = exam::extend(app, 480).await.unwrap_err();
    assert_eq!(long.code, "exam_too_long");

    pc2.app.window_changed("Telegram.exe".into(), "Ali".into());
    wait(&room, "a violation", |e| e.wrong == [pc2.pk.clone()]).await;
    pc2.app.window_changed("chrome.exe".into(), String::new());
    wait(&room, "back at work", |e| e.wrong.is_empty()).await;
    let info = room.snapshot().exam.unwrap();
    assert_eq!(info.count, 1);
    let row = &info.violations[0];
    assert_eq!(
        [&row.name, &row.exe, &row.title].map(String::as_str),
        ["PC-02", "Telegram.exe", "Ali"]
    );
    let path = room.dir.path().join("exam.xlsx");
    exam::export(app, &path, 0).unwrap();
    let mut book = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut texts = String::new();
    let mut strings = book.by_name("xl/sharedStrings.xml").unwrap();
    strings.read_to_string(&mut texts).unwrap();
    assert!(texts.contains("PC-02") && texts.contains("Telegram.exe"));

    exam::end(app).await.unwrap();
    assert!(room.snapshot().exam.unwrap().ended_ms.is_some());
    for pc in [&pc1, &pc2] {
        assert!(pc.app.guard.layer().is_none() && !pc.app.inner().muted);
    }
    assert_eq!(
        exam::end(app).await.unwrap_err().code,
        ErrCode::NotFound.as_str()
    );
    exam::close(app);
    assert_eq!(room.snapshot().exam, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lesson_goes_on_after_the_exam() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    publish(&room, true).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    let game = LayerChange::Add {
        list: layer::LayerList::Block,
        text: "oyin.uz".into(),
    };
    layer::set(app, game).await.unwrap();
    lesson::sound_mute(app, &crate::lesson_tests::ALL, true)
        .await
        .unwrap();
    let rules = || pc.app.guard.layer().map(|l| l.layer.clone());
    let before = rules().unwrap();
    exam::start(app, args()).await.unwrap();
    assert!(rules().unwrap().sticky);

    // The application falls down in the middle of it.
    crate::saved::save(app).unwrap();
    exam::forget(app);
    assert_eq!(room.snapshot().exam, None);
    crate::saved::restore(app).unwrap();
    lesson::go_on(app).unwrap();
    assert_eq!(room.snapshot().exam.unwrap().ended_ms, None);

    exam::end(app).await.unwrap();
    wait_pc(&pc, "the rules of the lesson", |_| {
        rules().as_ref() == Some(&before)
    })
    .await;
    assert!(pc.app.inner().muted);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rules_outlive_the_lesson() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    publish(&room, true).await;
    exam::save(app, "Imtihon", &args()).unwrap();
    let saved = exam::saved(app).unwrap().remove(0);
    assert_eq!((saved.minutes, saved.mute), (45, true));
    assert_eq!(saved.apps, ["chrome.exe"]);
    lesson::start(app, room.room_id, None).await.unwrap();
    exam::start(app, args()).await.unwrap();
    lesson::end(app).await.unwrap();
    wait(&room, "the end", |e| e.ended_ms.is_some()).await;
    assert!(pc.app.guard.layer().is_some());
    assert_eq!(templates::list(app).unwrap().len(), 1);

    // The next lesson begins without them.
    lesson::start(app, room.room_id, None).await.unwrap();
    wait_pc(&pc, "no rules", |a| a.guard.layer().is_none()).await;
}
