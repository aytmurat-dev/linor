//! Attendance and raised hands with real agents (7.7).

use crate::attendance::{self, Period, Presence};
use crate::lesson_tests::Room;
use crate::testing::sheet;
use crate::{lesson, roster, students};
use std::io::Read;
use std::time::Duration;

#[tokio::test(flavor = "multi_thread")]
async fn everybody_is_written_once() {
    let room = Room::new().await;
    let app = &room.app;
    let ali = students::add(app, "Ali", "5-A").unwrap();
    let vali = students::add(app, "Vali", "5-A").unwrap();
    let guli = students::add(app, "Guli", "5-B").unwrap();
    students::add(app, "Soli", "5-B").unwrap();
    let (pc1, pc2) = (room.add("PC-01").await, room.add("PC-02").await);
    room.wait_pcs("connected", |p| p.connected).await;
    roster::publish(app).unwrap();
    roster::sync(app).await.unwrap();
    let come = async |pc: &crate::lesson_tests::Pc, i: usize, id| {
        lesson::student_assign(app, &pc.pk, id).await.unwrap();
        pc.app.login_confirm(true);
        let there = move |s: &crate::engine::RoomSnapshot| {
            s.pcs[i].student.as_ref().is_some_and(|s| s.id == id)
        };
        room.wait("the student", there).await;
    };
    // Without a class nothing is written.
    lesson::start(app, room.room_id, None).await.unwrap();
    come(&pc1, 0, ali).await;
    lesson::end(app).await.unwrap();
    let all = Period::default();
    let lessons = |period: &Period| {
        let found = attendance::lessons(app, room.room_id, period);
        found.unwrap().lessons
    };
    assert_eq!(lessons(&all), []);

    // The lesson has ended, so the computer is free; the student comes and changes it.
    lesson::start(app, room.room_id, Some("5-A".into()))
        .await
        .unwrap();
    let lesson_id = lessons(&all)[0].lesson_id;
    let list = || attendance::list(app, lesson_id).unwrap();
    let count = || {
        let conn = app.db.conn();
        conn.query_row(
            "SELECT COUNT(*) FROM attendance WHERE agent_pk <> ''",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
    };
    room.wait("nobody", |s| s.pcs[0].student.is_none()).await;
    come(&pc1, 0, ali).await;
    room.wait("Ali", |_| count() == 1).await;
    come(&pc2, 1, ali).await;
    come(&pc1, 0, guli).await;
    room.wait("Guli", |_| count() == 2).await;
    let short = |rows: Vec<Presence>| -> Vec<(String, bool, Option<String>)> {
        let rows = rows.into_iter();
        rows.map(|r| (r.name, r.present, r.pc_name)).collect()
    };
    let pc = || Some("PC-01".to_owned());
    assert_eq!(
        short(list()),
        [
            ("Ali".into(), true, pc()),
            ("Guli".into(), false, pc()),
            ("Vali".into(), false, None)
        ]
    );

    // She is from another class.
    let guests = |rows: Vec<Presence>| -> Vec<_> { rows.iter().map(|r| r.guest).collect() };
    assert_eq!(guests(list()), [false, true, false]);

    // What the teacher says is stronger, also while the student is at the computer.
    attendance::set(app, lesson_id, vali, true).unwrap();
    attendance::set(app, lesson_id, guli, false).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let marks: Vec<_> = list().into_iter().map(|r| (r.name, r.present)).collect();
    let marks: Vec<_> = marks.iter().map(|(n, p)| (n.as_str(), *p)).collect();
    assert_eq!(marks, [("Ali", true), ("Guli", false), ("Vali", true)]);
    assert_eq!(guests(list()), [false; 3]);
    lesson::end(app).await.unwrap();

    // The next year: the lesson keeps its class.
    students::edit(app, vali, "Vali", "6-A").unwrap();
    students::add(app, "Yangi", "5-A").unwrap();
    assert_eq!(list().len(), 3);

    let path = room.dir.path().join("a.xlsx");
    attendance::export(app, lesson_id, 300, &path).unwrap();
    // Every name stands next to its own mark.
    let rows = sheet(&path, 1);
    for (name, mark) in [("Ali", "bor"), ("Guli", "yo'q"), ("Vali", "bor")] {
        let row = rows.iter().find(|r| r.iter().any(|c| c == name)).unwrap();
        let marks: Vec<_> = row
            .iter()
            .filter(|c| ["bor", "yo'q"].contains(&c.as_str()))
            .collect();
        assert_eq!(marks, [mark], "{rows:?}");
    }

    // Several lessons in one file.
    let day = 86_400_000;
    app.db
        .lesson_started(uuid::Uuid::new_v4(), room.room_id, Some("5-A"), 10 * day)
        .unwrap();
    let class = |class: &str| Period {
        class: Some(class.into()),
        ..Period::default()
    };
    let early = Period {
        to_ms: Some(11 * day),
        ..Period::default()
    };
    let counts = [&all, &class("5-A"), &class("5-B"), &early].map(|p| lessons(p).len());
    assert_eq!(counts, [2, 2, 0, 1]);
    let none = attendance::export_period(app, room.room_id, &class("5-B"), 300, &path);
    assert_eq!(none.unwrap_err().code, "not_found");
    attendance::export_period(app, room.room_id, &all, 300, &path).unwrap();
    let mut book = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut texts = String::new();
    let mut strings = book.by_name("xl/sharedStrings.xml").unwrap();
    strings.read_to_string(&mut texts).unwrap();
    drop(strings);
    assert!(texts.contains("Yangi") && texts.contains("11.01.1970 05:00"));
    assert!(book.by_name("xl/worksheets/sheet2.xml").is_err());

    // One of them is forgotten.
    app.admin.key().unwrap();
    students::delete(app, vali).unwrap();
    assert_eq!(list().len(), 2);
    assert_eq!(students::delete(app, vali).unwrap_err().code, "not_found");
}

#[tokio::test(flavor = "multi_thread")]
async fn hands_are_up_until_the_end_of_the_lesson() {
    let room = Room::new().await;
    let app = &room.app;
    let (pc1, pc2) = (room.add("PC-01").await, room.add("PC-02").await);
    room.wait_pcs("connected", |p| p.connected).await;
    pc1.app.hand(true);
    assert!(!pc1.app.inner().hand);
    lesson::start(app, room.room_id, None).await.unwrap();
    let hand = |s: &crate::engine::RoomSnapshot, i: usize| s.pcs[i].hand_ms;
    pc2.app.hand(true);
    room.wait("the second hand", |s| hand(s, 1).is_some()).await;
    tokio::time::sleep(Duration::from_millis(5)).await;
    pc1.app.hand(true);
    room.wait("the first hand", |s| hand(s, 0).is_some()).await;
    let now = room.snapshot();
    assert!(hand(&now, 1) < hand(&now, 0));
    // A click right after another one is a flood.
    pc2.app.hand(false);
    assert!(pc2.app.inner().hand);
    tokio::time::sleep(Duration::from_secs(1)).await;
    pc2.app.hand(false);
    room.wait("down", |s| hand(s, 1).is_none()).await;
    lesson::end(app).await.unwrap();
    room.wait("the end", |s| hand(s, 0).is_none()).await;
    assert!(!pc1.app.inner().hand);
}
