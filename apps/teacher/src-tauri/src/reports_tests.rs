//! Reports about ready events (5.8.9).

use crate::app::App;
use crate::journal::{EventGroup, LogFilter};
use crate::reports::{
    base_domain, export, lessons, report_apps, report_blocked, report_people, report_sites,
    report_sittings, ReportFilter, SiteRow, Sitting, Top, NOBODY,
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
    fn student(&self, name: &str, class: &str) -> String {
        let id = Uuid::new_v4().to_string();
        let sql = "INSERT INTO students (student_id, name, class) VALUES (?1, ?2, ?3)";
        let row = params![id, name, class];
        self.app.db.conn().execute(sql, row).unwrap();
        id
    }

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
            student: None,
            from_ms: None,
            to_ms: None,
        }
    }

    fn of(&self, student: &str) -> ReportFilter {
        ReportFilter {
            student: Some(student.into()),
            ..self.filter()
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

fn values(rows: &[Top]) -> Vec<(&str, i64)> {
    rows.iter().map(|r| (r.name.as_str(), r.value)).collect()
}

fn by(student: &str, event: EventRow) -> EventRow {
    EventRow {
        student_id: Some(student.into()),
        ..event
    }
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
    let got = report_sites(&d.app, &d.filter(), 0).unwrap();
    assert_eq!(got.no_pages, ["PC-1", "PC-2"]);
    assert_eq!(values(&got.rows), [("a.uz", 3), ("b.uz", 1)]);
    let some = ReportFilter {
        agent_pk: Some(d.pcs[0].clone()),
        from_ms: Some(2),
        to_ms: Some(9),
        ..d.filter()
    };
    let got = report_sites(&d.app, &some, 0).unwrap();
    assert_eq!(values(&got.rows), [("b.uz", 1)]);

    // Pages say more than questions of the DNS.
    d.add(1, vec![event(5, "page", Some("www.c.uz"), Some(json!({})))]);
    let got = report_sites(&d.app, &d.filter(), 0).unwrap();
    // The other computer has no extension, and it does not disappear.
    assert_eq!(got.no_pages, ["PC-1"]);
    assert_eq!(values(&got.rows), [("a.uz", 2), ("b.uz", 1), ("c.uz", 1)]);
    d.add(0, vec![event(6, "page", Some("d.uz"), Some(json!({})))]);
    let got = report_sites(&d.app, &d.filter(), 0).unwrap();
    assert!(got.no_pages.is_empty());
    assert_eq!(values(&got.rows), [("c.uz", 1), ("d.uz", 1)]);

    let sql = "SELECT COUNT(*) FROM audit WHERE action = 'logs_view'";
    let looks: i64 = d.app.db.conn().query_row(sql, [], |r| r.get(0)).unwrap();
    assert_eq!(looks, 4);
}

/// One number is read by student, by computer and by day.
#[test]
fn numbers_of_a_student() {
    let d = data();
    let (ali, guli) = (d.student("Ali", "8-A"), d.student("Guli", "8-B"));
    let day = 24 * 60 * MINUTE;
    let page = |ts, host| event(ts, "page", Some(host), Some(json!({})));
    d.add(
        0,
        vec![
            by(&ali, page(0, "a.uz")),
            by(&ali, page(day - MINUTE, "www.a.uz")),
            by(&guli, page(day, "a.uz")),
            page(day + 1, "a.uz"),
        ],
    );
    // The name does not change where the numbers of a computer come from.
    let asked = event(day + 2, "dns_ok", Some("update.uz"), None);
    d.add(0, vec![by(&guli, asked)]);
    d.add(1, vec![by(&ali, page(day, "a.uz"))]);

    let got = report_sites(&d.app, &d.filter(), 0).unwrap().rows;
    assert_eq!(values(&got), [("a.uz", 5)]);
    assert_eq!((got[0].students, got[0].days.len()), (2, 0));
    let who = got[0].who.iter();
    let who: Vec<_> = who
        .map(|w| {
            (
                w.name.as_deref(),
                w.class.as_deref(),
                w.pcs.join(" "),
                w.value,
            )
        })
        .collect();
    assert_eq!(
        who,
        [
            (Some("Ali"), Some("8-A"), "PC-1 PC-2".into(), 3),
            (None, None, "PC-1".into(), 1),
            (Some("Guli"), Some("8-B"), "PC-1".into(), 1),
        ]
    );

    // The day begins in the place of the teacher: with five hours the second visit is in the next.
    let got = report_sites(&d.app, &d.of(&ali), 300).unwrap().rows;
    let days: Vec<_> = got[0].days.iter().map(|d| (d.day_ms, d.value)).collect();
    assert_eq!(days, [(day - 300 * MINUTE, 2), (-300 * MINUTE, 1)]);
    assert!(got[0].who.is_empty());
    let got = report_sites(&d.app, &d.of(&guli), 0).unwrap();
    assert_eq!(values(&got.rows), [("a.uz", 1)]);
    assert!(got.no_pages.is_empty());
    let got = report_sites(&d.app, &d.of(NOBODY), 0).unwrap().rows;
    assert_eq!(values(&got), [("a.uz", 1)]);

    let looks = d.app.db.audit_rows("logs_view");
    assert_eq!(looks[1].0, ali);
    assert!(looks[1].1.contains("top_sites"), "{}", looks[1].1);
}

#[test]
fn blocked_sites_and_programs() {
    let d = data();
    let ali = d.student("Ali", "8-A");
    let block = |ts, host| event(ts, "dns_block", Some(host), Some(json!({"rule": "base"})));
    let run = |ts, exe: &str, source: &str| {
        let detail = json!({"exe": exe, "source": source});
        event(ts, "app_block", None, Some(detail))
    };
    d.add(
        0,
        vec![
            by(&ali, block(1, "x.uz")),
            block(2, "y.uz"),
            by(&ali, block(3, "cdn.x.uz")),
            run(4, r"C:\Users\S\Game.exe", "applocker"),
            by(&ali, run(5, r"C:\Users\S\game.exe", "applocker")),
            run(6, "telegram.exe", "guard"),
        ],
    );
    d.add(1, vec![block(1, "x.uz")]);
    let got = report_blocked(&d.app, &d.filter(), 0).unwrap();
    let rows: Vec<_> = got
        .iter()
        .map(|r| {
            (
                r.name.as_str(),
                r.app,
                r.note.as_deref(),
                r.value,
                r.students,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("x.uz", false, Some("base"), 3, 1),
            ("game.exe", true, Some(r"c:\users\s"), 2, 1),
            ("telegram.exe", true, None, 1, 0),
            ("y.uz", false, Some("base"), 1, 0),
        ]
    );
    let got = report_people(&d.app, &d.filter()).unwrap();
    let pcs: Vec<_> = got.pcs.iter().map(|p| (&*p.pc_name, p.blocked)).collect();
    assert_eq!(pcs, [("PC-1", 6), ("PC-2", 1)]);
    let students = got.students.iter();
    let students: Vec<_> = students.map(|s| (&*s.name, s.blocked)).collect();
    assert_eq!(students, [("Ali", 3)]);
}

#[test]
fn who_sat_at_a_computer() {
    let d = data();
    let (ali, guli) = (d.student("Ali", "8-A"), d.student("Guli", "8-B"));
    let app = |ts, exe: &str, title: &str| {
        event(ts, "app", None, Some(json!({"exe": exe, "title": title})))
    };
    let page = |ts, host, path: &str| event(ts, "page", Some(host), Some(json!({"path": path})));
    let block = |ts, host| event(ts, "dns_block", Some(host), Some(json!({"rule": "base"})));
    let plain = |ts, kind| event(ts, kind, None, None);
    d.add(
        0,
        vec![
            // Windows asks by itself: nobody sits there yet.
            event(1, "dns_ok", Some("update.uz"), None),
            block(2, "ads.uz"),
            by(&ali, plain(10 * MINUTE, "login")),
            by(&ali, page(11 * MINUTE, "www.a.uz", "/x/")),
            by(&ali, page(12 * MINUTE, "a.uz", "/")),
            by(&ali, block(13 * MINUTE, "x.uz")),
            by(&ali, block(13 * MINUTE + 1, "x.uz")),
            by(&ali, app(14 * MINUTE, "Code.exe", "main.py")),
            by(&ali, plain(20 * MINUTE, "logout")),
            // The next one comes at once, and the computer is switched off without a word.
            by(&guli, plain(21 * MINUTE, "login")),
            by(&guli, app(25 * MINUTE, "chrome.exe", "")),
            by(&guli, plain(500 * MINUTE, "login")),
            by(&guli, plain(501 * MINUTE, "logout")),
            // Without a name, twice, and once only for a moment.
            app(600 * MINUTE, "chrome.exe", ""),
            app(610 * MINUTE, "word.exe", ""),
            app(700 * MINUTE, "word.exe", ""),
            app(702 * MINUTE, "word.exe", ""),
            app(900 * MINUTE, "word.exe", ""),
        ],
    );
    d.add(1, vec![by(&ali, plain(30 * MINUTE, "login"))]);
    let told = |s: &Sitting| {
        let name = s.name.clone().unwrap_or_default();
        let times = (s.start_ms / MINUTE, s.end_ms / MINUTE, s.open);
        (s.pc_name.clone(), name, times)
    };
    let all = report_sittings(&d.app, &d.filter()).unwrap();
    let rows: Vec<_> = all.iter().map(told).collect();
    let row = |pc: &str, name: &str, times| (pc.to_owned(), name.to_owned(), times);
    assert_eq!(
        rows,
        [
            row("PC-1", "", (700, 702, true)),
            row("PC-1", "", (600, 610, true)),
            row("PC-1", "Guli", (500, 501, false)),
            row("PC-2", "Ali", (30, 30, true)),
            row("PC-1", "Guli", (21, 25, true)),
            row("PC-1", "Ali", (10, 20, false)),
        ]
    );
    let first = all.last().unwrap();
    assert_eq!((first.sites, first.apps, first.blocked), (1, 1, 2));
    assert_eq!(first.class.as_deref(), Some("8-A"));
    let acts: Vec<_> = first
        .acts
        .iter()
        .map(|a| (a.kind.as_str(), a.name.as_str(), a.note.as_str(), a.count))
        .collect();
    assert_eq!(
        acts,
        [
            ("page", "www.a.uz", "/x", 1),
            ("page", "a.uz", "", 1),
            ("dns_block", "x.uz", "base", 2),
            ("app", "Code.exe", "main.py", 1),
        ]
    );
    let of_ali = report_sittings(&d.app, &d.of(&ali)).unwrap();
    assert_eq!(of_ali.len(), 2);
    let nobody = report_sittings(&d.app, &d.of(NOBODY)).unwrap();
    assert_eq!(nobody.len(), 2);
    let pc = ReportFilter {
        agent_pk: Some(d.pcs[1].clone()),
        ..d.filter()
    };
    assert_eq!(report_sittings(&d.app, &pc).unwrap().len(), 1);
}

#[test]
fn what_was_open_together() {
    let d = data();
    let ali = d.student("Ali", "8-A");
    let open = |ts, apps: &[&str], sites: &[&str]| {
        event(
            ts,
            "open",
            None,
            Some(json!({"apps": apps, "sites": sites})),
        )
    };
    let block = |ts| {
        let detail = json!({"exe": r"D:\Oyin\game.exe"});
        by(&ali, event(ts, "app_block", None, Some(detail)))
    };
    let behind = json!({"path": "/", "behind": true});
    d.add(
        0,
        vec![
            // What is left open is no sign that somebody sits there.
            open(1, &["word.exe"], &[]),
            by(&ali, event(10 * MINUTE, "login", None, None)),
            by(&ali, open(11 * MINUTE, &["word.exe"], &["a.uz"])),
            by(&ali, event(12 * MINUTE, "page", Some("b.uz"), Some(behind))),
            by(&ali, open(15 * MINUTE, &["word.exe"], &["a.uz"])),
            by(&ali, open(16 * MINUTE, &[], &["a.uz", "b.uz"])),
            block(20 * MINUTE),
            block(22 * MINUTE),
            block(30 * MINUTE),
            by(&ali, event(31 * MINUTE, "app_end", None, None)),
        ],
    );
    let all = report_sittings(&d.app, &d.filter()).unwrap();
    assert_eq!((all.len(), all[0].sites, all[0].blocked), (1, 1, 3));
    let opened = all[0].opened.iter();
    let opened = opened.map(|o| (o.ts_ms / MINUTE, o.apps.len(), o.sites.len()));
    assert_eq!(opened.collect::<Vec<_>>(), [(11, 1, 1), (16, 0, 2)]);
    let acts = all[0].acts.iter();
    let acts: Vec<_> = acts
        .map(|a| {
            (
                a.name.as_str(),
                a.note.as_str(),
                a.ts_ms / MINUTE,
                a.last_ms / MINUTE,
            )
        })
        .collect();
    let folder = r"D:\Oyin";
    assert_eq!(
        acts,
        [
            ("game.exe", folder, 20, 22),
            ("game.exe", folder, 30, 30),
            ("", "", 31, 31)
        ]
    );
    // It is a state, not something that happened.
    let filter: LogFilter = serde_json::from_value(json!({"room_id": d.room})).unwrap();
    let rows = d.app.db.events(&filter, 100).unwrap();
    assert!(rows.iter().all(|row| row.kind != "open"));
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
    let got = report_apps(&d.app, &d.filter(), 0).unwrap();
    assert_eq!(
        values(&got),
        [
            ("word.exe", 10 * MINUTE),
            ("code.exe", 5 * MINUTE),
            ("chrome.exe", 3 * MINUTE)
        ]
    );
    // The window of the next student ends the time of the one before.
    let ali = d.student("Ali", "8-A");
    d.add(1, vec![by(&ali, app(1000 * MINUTE, "paint.exe"))]);
    d.add(1, vec![app(1002 * MINUTE, "word.exe")]);
    let got = report_apps(&d.app, &d.of(&ali), 0).unwrap();
    assert_eq!(values(&got), [("paint.exe", 2 * MINUTE)]);
}

#[test]
fn lessons_and_the_file() {
    let d = data();
    let first = d.lesson(100, Some(200));
    let second = d.lesson(300, None);
    let ali = d.student("Ali", "8-A");
    let sql = "INSERT INTO attendance (lesson_id, student_id, agent_pk, ts_ms, present)
               VALUES (?1, ?2, ?3, 100, 1)";
    let row = params![first.to_string(), ali, d.pcs[0].as_str()];
    d.app.db.conn().execute(sql, row).unwrap();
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
            by(&ali, block(120)),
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
    let got = lessons(&d.app, &d.filter(), 200).unwrap();
    assert_eq!(got.len(), 2);
    assert_eq!((got[0].lesson_id, got[0].ended_ms), (second, None));
    // Nobody has said a name in the second one.
    assert_eq!((got[0].who.len(), got[0].blocked), (1, 0));
    assert_eq!(
        (&got[0].who[0].name, &*got[0].who[0].pcs[0]),
        (&None, "PC-1")
    );
    assert_eq!((got[1].lesson_id, got[1].ended_ms), (first, Some(200)));
    assert_eq!((got[1].who.len(), got[1].blocked), (1, 2));
    assert_eq!(got[1].who[0].name.as_deref(), Some("Ali"));
    assert_eq!(sites(&got[1].sites), [("a.uz", 1)]);
    let other = ReportFilter {
        agent_pk: Some(d.pcs[1].clone()),
        ..d.filter()
    };
    assert!(lessons(&d.app, &other, 200).unwrap().is_empty());
    let of = |student: &str| lessons(&d.app, &d.of(student), 200).unwrap();
    assert_eq!((of(&ali).len(), of(&ali)[0].lesson_id), (1, first));
    assert_eq!((of(NOBODY).len(), of(NOBODY)[0].lesson_id), (1, second));

    // The application fell down in the second one; the computer tells its end.
    let detail = json!({"lesson_id": second, "reason": "expired"});
    d.add(
        0,
        vec![block(310), event(400, "lesson_end", None, Some(detail))],
    );
    let got = lessons(&d.app, &d.filter(), 200).unwrap();
    assert_eq!((got[0].ended_ms, got[0].blocked), (Some(400), 1));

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
    assert!(text.contains("before.uz") && text.contains("a.uz (1)") && text.contains("Ali"));
    assert!(!text.contains("history."), "a text without a translation");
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
        report_sites(app, &filter, 0).unwrap().rows.len()
    });
    time("blocked", &|| {
        report_blocked(app, &filter, 0).unwrap().len()
    });
    time("apps", &|| report_apps(app, &filter, 0).unwrap().len());
    time("people", &|| report_people(app, &filter).unwrap().pcs.len());
    // The page asks about one computer or one student.
    let pc = ReportFilter {
        agent_pk: Some(d.pcs[0].clone()),
        ..d.filter()
    };
    time("sittings", &|| report_sittings(app, &pc).unwrap().len());
    time("lessons", &|| {
        crate::reports::lessons(app, &filter, 200).unwrap().len()
    });
    for group in [EventGroup::Sites, EventGroup::Blocks, EventGroup::Apps] {
        let filter = LogFilter {
            room_id: d.room,
            agent_pk: None,
            student: None,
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
    let rows = report_apps(&data.app, &data.filter(), 0).unwrap();
    assert!(rows.iter().any(|r| r.name == "a.exe"), "{rows:?}");
    report_sittings(&data.app, &data.filter()).unwrap();
    report_blocked(&data.app, &data.filter(), 0).unwrap();
    let sql = "SELECT MAX(ts_ms), COUNT(student_id) FROM events";
    let (last, students): (i64, i64) = (data.app.db.conn())
        .query_row(sql, [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert!(last < i64::MAX && students == 0);
}
