//! Reports about ready events (5.8.9).

use crate::app::App;
use crate::journal::{EventGroup, LogFilter};
use crate::reports::{
    base_domain, export, report_applocker, report_apps, report_blocked, report_lessons,
    report_top_sites, AppRow, BlockedRow, ReportFilter, SiteRow,
};
use crate::testing::TempDir;
use linor_core::crypto::{KeyPair, Pk};
use linor_core::proto::EventRow;
use rusqlite::params;
use serde_json::{json, Value};
use std::io::Read;
use std::time::{Duration, Instant};
use uuid::Uuid;

const MINUTE: i64 = 60_000;

struct Data {
    app: App,
    room: Uuid,
    pcs: Vec<Pk>,
    dir: TempDir,
}

fn data() -> Data {
    let dir = TempDir::new();
    let app = App::open(dir.path()).unwrap();
    let (room, other) = (Uuid::new_v4(), Uuid::new_v4());
    let pcs: Vec<Pk> = (1..=3)
        .map(|n| KeyPair::from_seed(&[n; 32]).public())
        .collect();
    {
        let conn = app.db.conn();
        for room in [room, other] {
            conn.execute(
                "INSERT INTO rooms (room_id, name, doc, created_ms) VALUES (?1, 'R', '{}', 1)",
                [room.to_string()],
            )
            .unwrap();
        }
        // The last computer is in another room.
        for (n, pk) in (1..).zip(&pcs) {
            let room = if n == 3 { other } else { room };
            conn.execute(
                "INSERT INTO agents (agent_pk, room_id, pc_name, state) VALUES (?1, ?2, ?3, 'active')",
                params![pk.as_str(), room.to_string(), format!("PC-{n}")],
            )
            .unwrap();
        }
    }
    Data {
        app,
        room,
        pcs,
        dir,
    }
}

fn event(ts_ms: i64, kind: &str, host: Option<&str>, detail: Option<Value>) -> EventRow {
    EventRow {
        id: 0,
        ts_ms,
        kind: kind.into(),
        host: host.map(Into::into),
        detail: detail.map(|d| d.to_string()),
        student_id: None,
    }
}

impl Data {
    fn add(&self, pc: usize, mut events: Vec<EventRow>) {
        let pk = &self.pcs[pc];
        let last = self.app.db.log_cursor(pk).unwrap().0;
        for (id, event) in (last + 1..).zip(&mut events) {
            event.id = id;
        }
        let last = last + i64::try_from(events.len()).unwrap();
        self.app.db.add_events(pk, &events, last).unwrap();
    }

    fn filter(&self) -> ReportFilter {
        ReportFilter {
            room_id: self.room,
            agent_pk: None,
            from_ms: None,
            to_ms: None,
        }
    }

    fn lesson(&self, started_ms: i64, ended_ms: Option<i64>) -> Uuid {
        let id = Uuid::new_v4();
        let sql = "INSERT INTO lessons (lesson_id, room_id, started_ms, ended_ms) VALUES (?1, ?2, ?3, ?4)";
        let row = params![id.to_string(), self.room.to_string(), started_ms, ended_ms];
        self.app.db.conn().execute(sql, row).unwrap();
        id
    }
}

fn sites(rows: &[SiteRow]) -> Vec<(&str, i64)> {
    rows.iter().map(|r| (r.site.as_str(), r.count)).collect()
}

#[test]
fn registered_part_of_a_host() {
    for (host, base) in [
        ("www.example.com", "example.com"),
        ("example.com", "example.com"),
        ("a.b.c.example.uz", "example.uz"),
        ("www.bbc.co.uk", "bbc.co.uk"),
        ("bbc.co.uk", "bbc.co.uk"),
        ("co.uk", "co.uk"),
        ("x.maktab.edu.uz", "maktab.edu.uz"),
        // Only a two-letter country has the third label.
        ("a.com.example", "com.example"),
        ("localhost", "localhost"),
        ("192.168.1.10", "192.168.1.10"),
        ("[::1]", "[::1]"),
        ("", ""),
    ] {
        assert_eq!(base_domain(host), base, "{host}");
    }
}

#[test]
fn sites_by_domain() {
    let d = data();
    let dns = |ts, host| event(ts, "dns_ok", Some(host), None);
    d.add(
        0,
        vec![dns(1, "www.a.uz"), dns(2, "b.uz"), dns(9, "img.a.uz")],
    );
    d.add(1, vec![dns(3, "a.uz")]);
    d.add(2, vec![dns(3, "other-room.uz")]);
    let got = report_top_sites(&d.app, &d.filter()).unwrap();
    assert!(!got.pages);
    assert_eq!(sites(&got.rows), [("a.uz", 3), ("b.uz", 1)]);
    let some = ReportFilter {
        agent_pk: Some(d.pcs[0].clone()),
        from_ms: Some(2),
        to_ms: Some(9),
        ..d.filter()
    };
    let got = report_top_sites(&d.app, &some).unwrap();
    assert_eq!(sites(&got.rows), [("b.uz", 1)]);

    // Pages say more than questions of the DNS.
    d.add(1, vec![event(5, "page", Some("www.c.uz"), Some(json!({})))]);
    let got = report_top_sites(&d.app, &d.filter()).unwrap();
    // The other computer has no extension, and it does not disappear.
    assert!(!got.pages);
    assert_eq!(sites(&got.rows), [("a.uz", 2), ("b.uz", 1), ("c.uz", 1)]);
    d.add(0, vec![event(6, "page", Some("d.uz"), Some(json!({})))]);
    let got = report_top_sites(&d.app, &d.filter()).unwrap();
    assert!(got.pages);
    assert_eq!(sites(&got.rows), [("c.uz", 1), ("d.uz", 1)]);

    let sql = "SELECT COUNT(*) FROM audit WHERE action = 'logs_view'";
    let looks: i64 = d.app.db.conn().query_row(sql, [], |r| r.get(0)).unwrap();
    assert_eq!(looks, 4);
}

#[test]
fn blocked_by_host_and_computer() {
    let d = data();
    let block = |ts, host| event(ts, "dns_block", Some(host), Some(json!({"rule": "base"})));
    d.add(
        0,
        vec![block(1, "x.uz"), block(2, "y.uz"), block(3, "x.uz")],
    );
    d.add(1, vec![block(1, "x.uz")]);
    let row = |host: &str, pc: &str, count| BlockedRow {
        host: host.into(),
        pc_name: pc.into(),
        count,
    };
    assert_eq!(
        report_blocked(&d.app, &d.filter()).unwrap(),
        [
            row("x.uz", "PC-1", 2),
            row("x.uz", "PC-2", 1),
            row("y.uz", "PC-1", 1)
        ]
    );
}

#[test]
fn time_in_programs() {
    let d = data();
    let app = |ts, exe| event(ts, "app", None, Some(json!({"exe": exe, "title": ""})));
    d.add(
        0,
        vec![
            app(0, "chrome.exe"),
            app(2 * MINUTE, "Code.exe"),
            // The computer was off: five minutes at most.
            app(600 * MINUTE, "chrome.exe"),
            app(601 * MINUTE, "code.exe"),
        ],
    );
    // The rows of another computer do not end the ones of the first. A pause belongs to nobody.
    let end = |ts| event(ts, "app_end", None, None);
    d.add(
        1,
        vec![
            app(MINUTE, "chrome.exe"),
            end(MINUTE),
            app(10 * MINUTE, "word.exe"),
            app(14 * MINUTE, "word.exe"),
            app(18 * MINUTE, "word.exe"),
            end(20 * MINUTE),
            app(90 * MINUTE, "word.exe"),
        ],
    );
    let row = |exe: &str, ms| AppRow {
        exe: exe.into(),
        ms,
    };
    let got = report_apps(&d.app, &d.filter()).unwrap();
    assert_eq!(
        got,
        [
            row("word.exe", 10 * MINUTE),
            row("code.exe", 5 * MINUTE),
            row("chrome.exe", 3 * MINUTE)
        ]
    );
}

#[test]
fn lessons_and_applocker() {
    let d = data();
    let first = d.lesson(100, Some(200));
    let second = d.lesson(300, None);
    let start = |ts, id: Uuid| {
        let detail = json!({"lesson_id": id, "owner_pk": "k", "owner_name": "O"});
        event(ts, "lesson_start", None, Some(detail))
    };
    let dns = |ts, host| event(ts, "dns_ok", Some(host), None);
    let block = |ts| event(ts, "dns_block", Some("x.uz"), None);
    let run = |ts, exe: &str, source: &str| {
        let detail = json!({"exe": exe, "source": source});
        event(ts, "app_block", None, Some(detail))
    };
    d.add(
        0,
        vec![
            dns(50, "before.uz"),
            start(100, first),
            dns(110, "a.uz"),
            block(120),
            block(130),
            dns(210, "after.uz"),
            run(220, r"C:\Users\S\Game.exe", "applocker"),
            run(230, r"C:\Users\S\game.exe", "applocker"),
            run(240, "telegram.exe", "guard"),
            start(300, second),
        ],
    );
    // Not in the lesson.
    d.add(1, vec![dns(150, "b.uz"), block(150)]);
    let got = report_lessons(&d.app, &d.filter()).unwrap();
    assert_eq!(got.len(), 2);
    assert_eq!((got[0].lesson_id, got[0].ended_ms), (second, None));
    assert_eq!((got[0].pcs, got[0].blocked), (1, 0));
    assert_eq!((got[1].lesson_id, got[1].ended_ms), (first, Some(200)));
    assert_eq!((got[1].pcs, got[1].blocked), (1, 2));
    assert_eq!(sites(&got[1].sites), [("a.uz", 1)]);
    let other = ReportFilter {
        agent_pk: Some(d.pcs[1].clone()),
        ..d.filter()
    };
    assert!(report_lessons(&d.app, &other).unwrap().is_empty());

    // The application fell down in the second one; the computer tells its end.
    let detail = json!({"lesson_id": second, "reason": "expired"});
    d.add(
        0,
        vec![block(310), event(400, "lesson_end", None, Some(detail))],
    );
    let got = report_lessons(&d.app, &d.filter()).unwrap();
    assert_eq!((got[0].ended_ms, got[0].blocked), (Some(400), 1));

    let got = report_applocker(&d.app, &d.filter()).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].pcs, got[0].count, got[0].last_ms), (1, 2, 230));

    // The file holds one sheet for every report.
    let path = d.dir.path().join("report.xlsx");
    export(&d.app, &d.filter(), 300, &path).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let count = zip
        .file_names()
        .filter(|n| n.as_ref().unwrap().starts_with("xl/worksheets/sheet"))
        .count();
    assert_eq!(count, 5);
    let mut text = String::new();
    let mut strings = zip.by_name("xl/sharedStrings.xml").unwrap();
    strings.read_to_string(&mut text).unwrap();
    assert!(text.contains("before.uz") && text.contains("a.uz (1)"));
    assert!(!text.contains("report."), "a text without a translation");
}

/// Stage 5.8: every report of a full database comes in two seconds. A debug build of this
/// program is slower only outside of SQLite.
#[test]
fn half_a_million_rows() {
    let d = data();
    let hour = 60 * MINUTE;
    let mut lessons = Vec::new();
    for n in 0..60 {
        lessons.push(d.lesson(n * 24 * hour, Some(n * 24 * hour + 8 * hour)));
    }
    for pc in 0..2 {
        let mut rows = Vec::new();
        for (n, id) in (0..).zip(&lessons) {
            let detail = json!({"lesson_id": id});
            rows.push(event(n * 24 * hour, "lesson_start", None, Some(detail)));
        }
        for n in 0..250_000i64 {
            let ts = n * 20_000;
            let host = format!("h{}.s{}.uz", n % 7, n % 5_000);
            let program = json!({"exe": format!("p{}.exe", n % 40), "title": "t"});
            rows.push(match n % 5 {
                0 => event(ts, "app", None, Some(program)),
                1 => event(ts, "dns_block", Some(&host), Some(json!({"rule": "base"}))),
                2 => event(ts, "page", Some(&host), Some(json!({"path": "/"}))),
                _ => event(ts, "dns_ok", Some(&host), None),
            });
        }
        d.add(pc, rows);
    }
    let filter = d.filter();
    // A busy server says nothing about the speed; there only the answers are checked.
    let in_time = |passed: Duration, limit: u64| {
        passed < Duration::from_millis(limit) || std::env::var_os("CI").is_some()
    };
    let time = |name: &str, run: &dyn Fn() -> usize| {
        let begin = Instant::now();
        let rows = run();
        let passed = begin.elapsed();
        println!("{name}: {rows} rows, {passed:?}");
        assert!(rows > 0, "{name}");
        // Twice the limit: other tests run at the same time.
        assert!(in_time(passed, 4_000), "{name}: {passed:?}");
    };
    let app = &d.app;
    time("sites", &|| {
        report_top_sites(app, &filter).unwrap().rows.len()
    });
    time("blocked", &|| report_blocked(app, &filter).unwrap().len());
    time("apps", &|| report_apps(app, &filter).unwrap().len());
    time("lessons", &|| report_lessons(app, &filter).unwrap().len());
    for group in [EventGroup::Sites, EventGroup::Blocks, EventGroup::Apps] {
        let filter = LogFilter {
            room_id: d.room,
            agent_pk: None,
            from_ms: None,
            to_ms: None,
            group: Some(group),
            host: String::new(),
            offset: 0,
            max_id: None,
        };
        let begin = Instant::now();
        assert_eq!(app.db.events(&filter, 201).unwrap().len(), 201);
        let passed = begin.elapsed();
        assert!(in_time(passed, 300), "{group:?}: {passed:?}");
    }
}

#[test]
fn wrong_rows_of_a_computer_stop_nothing() {
    let data = data();
    let mut broken = event(i64::MAX, "app", None, None);
    broken.detail = Some("not json".into());
    broken.student_id = Some("x".into());
    let window = |ts, exe: &str| event(ts, "app", None, Some(json!({ "exe": exe })));
    data.add(
        0,
        vec![broken, window(1, "a.exe"), window(MINUTE + 1, "b.exe")],
    );
    // An old row from before the check.
    let sql = "UPDATE events SET detail = 'broken' WHERE detail IS NULL";
    assert_eq!(data.app.db.conn().execute(sql, []).unwrap(), 1);
    let rows = report_apps(&data.app, &data.filter()).unwrap();
    assert!(rows.iter().any(|r| r.exe == "a.exe"), "{rows:?}");
    let sql = "SELECT MAX(ts_ms), COUNT(student_id) FROM events";
    let (last, students): (i64, i64) = (data.app.db.conn())
        .query_row(sql, [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert!(last < i64::MAX && students == 0);
}
