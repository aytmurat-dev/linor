//! Questions against real agents (7.6). The student UI is a fake one.

use crate::lesson_tests::{Pc, Room, ALL};
use crate::quiz::{self, Question, Quiz, QuizInfo, Row};
use crate::testing::{sheet, TempDir};
use crate::{lesson, roster, students};
use linor_agent::pipes::serve_ui;
use linor_core::proto::{PollAnswer, UiMsg};
use linor_net::frame::{read_json, write_json};
use std::io::Read;

/// Answers the questions one after another; `None` is silence.
fn pupil(pc: &Pc, answers: Vec<Option<u32>>) {
    let (mut pipe, theirs) = tokio::io::duplex(1 << 16);
    let app = pc.app.clone();
    let rx = app.ui.attach();
    tokio::spawn(async move { serve_ui(&app, theirs, rx).await.map_err(|_| ()) });
    tokio::spawn(async move {
        let mut answers = answers.into_iter();
        while let Ok(msg) = read_json::<_, UiMsg>(&mut pipe).await {
            let UiMsg::PollShow(poll) = msg else { continue };
            // The second answer must not count.
            for option in answers.next().flatten().into_iter().flat_map(|o| [o, 0]) {
                let answer = PollAnswer {
                    poll_id: poll.poll_id,
                    option,
                };
                let answer = UiMsg::PollAnswer(answer);
                write_json(&mut pipe, &answer).await.unwrap();
            }
        }
    });
}

fn question(text: &str, correct: Option<u32>) -> Question {
    Question {
        text: text.into(),
        options: ["a", "b", "c"].map(String::from).into(),
        correct,
        duration_s: 10,
    }
}

async fn wait(room: &Room, what: &str, ok: impl Fn(&QuizInfo) -> bool) {
    room.wait(what, |s| s.quiz.as_ref().is_some_and(&ok)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_test_from_the_first_question_to_the_file() {
    let room = Room::new().await;
    let app = &room.app;
    let ali = students::add(app, "Ali", "5-A").unwrap();
    let (pc1, pc2) = (room.add("PC-01").await, room.add("PC-02").await);
    let _pc3 = room.add("PC-03").await;
    room.wait_pcs("connected", |p| p.connected).await;
    pupil(&pc1, vec![Some(1), Some(2)]);
    pupil(&pc2, vec![Some(0), None]);
    let test = Quiz {
        title: "Kasrlar".into(),
        questions: vec![question("1?", Some(1)), question("2?", Some(2))],
    };
    let begin = || quiz::start(app, ALL, test.clone());
    assert_eq!(begin().await.unwrap_err().code, "no_lesson");
    roster::publish(app).unwrap();
    roster::sync(app).await.unwrap();
    lesson::start(app, room.room_id, None).await.unwrap();
    let done = lesson::student_assign(app, &pc1.pk, ali).await.unwrap();
    assert_eq!(done[0].error, None);
    pc1.app.login_confirm(true);
    room.wait("Ali", |s| s.pcs[0].student.is_some()).await;

    let sent = begin().await.unwrap();
    // Nobody is logged on at the third computer.
    let failed = sent.iter().filter(|r| r.error.is_some()).count();
    assert_eq!((sent.len(), failed), (3, 1));
    assert_eq!(begin().await.unwrap_err().code, "quiz_running");
    // Everybody has answered, so the second question does not wait for the end of the time.
    wait(&room, "second question", |q| q.at == 1).await;
    wait(&room, "an answer", |q| q.answers.get(&pc1.pk) == Some(&2)).await;
    let info = room.snapshot().quiz.unwrap();
    assert!(info.running && info.answers.len() == 1);
    assert_eq!((info.sent, info.count), (2, 2));
    // The second click on the first question came late.
    quiz::next(app, 0);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(room.snapshot().quiz.unwrap().running);
    quiz::next(app, 1);
    wait(&room, "the end", |q| !q.running).await;

    let results = quiz::results(app, None).unwrap();
    let row = |name: &str, class: &str, answers: [Option<u32>; 2], score| Row {
        name: name.into(),
        class: class.into(),
        answers: answers.into(),
        score,
    };
    assert_eq!(
        results.rows,
        [
            row("PC-02", "", [Some(0), None], 0),
            row("Ali", "5-A", [Some(1), Some(2)], 2)
        ]
    );
    let path = room.dir.path().join("test.xlsx");
    quiz::export(app, None, &path).unwrap();
    let rows = sheet(&path, 1);
    // Empty cells are not in the file.
    let row = |name: &str| rows.iter().find(|r| r[0] == name).unwrap().join("|");
    assert_eq!(row("Ali"), "Ali|5-A|B|C|2");
    assert_eq!(row("PC-02"), "PC-02|A|0");
    let mut book = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut texts = String::new();
    let mut strings = book.by_name("xl/sharedStrings.xml").unwrap();
    strings.read_to_string(&mut texts).unwrap();
    assert!(texts.contains("Ali") && texts.contains("PC-02") && texts.contains("C) c"));

    quiz::close(app);
    assert_eq!(room.snapshot().quiz, None);
    assert_eq!(quiz::results(app, None).unwrap_err().code, "not_found");
    // Stored: a closed application does not lose it.
    let past = quiz::past(app).unwrap();
    assert_eq!((past.len(), past[0].title.as_str()), (1, "Kasrlar"));
    let id = past[0].run_id;
    assert_eq!(quiz::results(app, Some(id)).unwrap(), results);
    quiz::delete(app, id).unwrap();
    assert_eq!(quiz::past(app).unwrap(), []);
}

#[tokio::test(flavor = "multi_thread")]
async fn another_student_does_not_get_the_answers() {
    let room = Room::new().await;
    let app = &room.app;
    let ali = students::add(app, "Ali", "5-A").unwrap();
    let vali = students::add(app, "Vali", "5-A").unwrap();
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    pupil(&pc, vec![Some(0), Some(1)]);
    roster::publish(app).unwrap();
    roster::sync(app).await.unwrap();
    lesson::start(app, room.room_id, None).await.unwrap();
    let come = async |id| {
        lesson::student_assign(app, &pc.pk, id).await.unwrap();
        pc.app.login_confirm(true);
        let there =
            |s: &crate::engine::RoomSnapshot| s.pcs[0].student.as_ref().is_some_and(|s| s.id == id);
        room.wait("the student", there).await;
    };
    come(ali).await;
    let mut slow = question("2?", Some(1));
    slow.duration_s = 10;
    let test = Quiz {
        title: String::new(),
        questions: vec![question("1?", Some(1)), slow],
    };
    quiz::start(app, ALL, test).await.unwrap();
    wait(&room, "the end", |q| !q.running).await;
    let one = quiz::results(app, None).unwrap().rows;
    assert_eq!(
        (one.len(), one[0].name.as_str(), one[0].score),
        (1, "Ali", 1)
    );

    // He leaves, and the next answer from the same computer is of somebody else.
    quiz::close(app);
    let pupil_of = |name: &'static str| move |r: &&Row| r.name == name;
    pupil(&pc, vec![Some(0), None]);
    let test = Quiz {
        title: String::new(),
        questions: vec![question("1?", Some(1)), question("2?", Some(1))],
    };
    quiz::start(app, ALL, test).await.unwrap();
    wait(&room, "second question", |q| q.at == 1).await;
    come(vali).await;
    let poll_id = quiz::present_poll(app);
    quiz::answer(app, &pc.pk, &PollAnswer { poll_id, option: 1 });
    wait(&room, "the end", |q| !q.running).await;
    let rows = quiz::results(app, None).unwrap().rows;
    let of = |name| rows.iter().find(pupil_of(name)).unwrap();
    assert_eq!(of("Ali").answers, [Some(0), None]);
    assert_eq!(
        (of("Vali").answers.as_slice(), of("Vali").score),
        (&[None, Some(1)][..], 1)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_test_ends_with_the_lesson() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    pupil(&pc, vec![None]);
    lesson::start(app, room.room_id, None).await.unwrap();
    let test = Quiz {
        title: String::new(),
        questions: vec![question("1?", None), question("2?", None)],
    };
    quiz::start(app, ALL, test).await.unwrap();
    lesson::end(app).await.unwrap();
    wait(&room, "the end", |q| !q.running && q.at == 0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_waits_for_the_network() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    pupil(&pc, vec![None]);
    lesson::start(app, room.room_id, None).await.unwrap();
    let mut second = question("2?", Some(1));
    second.duration_s = 60;
    let test = Quiz {
        title: String::new(),
        questions: vec![question("1?", None), second],
    };
    quiz::start(app, ALL, test).await.unwrap();
    let dir = pc.stop().await;
    room.wait("gone", |s| !s.pcs[0].connected).await;
    quiz::next(app, 0);
    wait(&room, "nobody", |q| q.at == 1 && q.waiting).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    wait(&room, "still the same", |q| q.at == 1 && q.running).await;

    let pc = Pc::start(&dir).await;
    pupil(&pc, vec![Some(1)]);
    room.see(&pc);
    wait(&room, "the end", |q| !q.running).await;
    let rows = quiz::results(app, None).unwrap().rows;
    assert_eq!(rows[0].answers, [None, Some(1)]);
}

#[test]
fn files_of_the_tests() {
    let dir = TempDir::new();
    let tests = dir.path().join("Tests");
    assert_eq!(quiz::list(&tests), []);
    let mut test = Quiz {
        title: "5-A: kasrlar?".into(),
        questions: vec![question("1/2 + 1/2", Some(0)), question("Fikringiz", None)],
    };
    let name = quiz::save(&tests, None, &test).unwrap();
    assert_eq!(quiz::load(&tests, &name).unwrap(), test);
    let taken = quiz::save(&tests, None, &test).unwrap_err();
    assert_eq!(taken.code, "quiz_exists");
    // A new title moves the test.
    test.title = "Kasrlar".into();
    assert_eq!(quiz::save(&tests, Some(&name), &test).unwrap(), "Kasrlar");
    assert_eq!(
        quiz::save(&tests, Some("Kasrlar"), &test).unwrap(),
        "Kasrlar"
    );

    // Written by hand, with the mark of Notepad.
    let own = "\u{feff}{\"title\": \"A\", \"questions\": [
        {\"text\": \"?\", \"options\": [\"x\", \"y\"], \"correct\": 1, \"duration_s\": 30}]}";
    std::fs::write(tests.join("own.json"), own).unwrap();
    std::fs::write(tests.join("bad.json"), own.replace(": 1,", ": 2,")).unwrap();
    std::fs::write(tests.join("empty.json"), "{}").unwrap();
    let names: Vec<_> = quiz::list(&tests).into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["own", "Kasrlar"]);
    let error = |name: &str| quiz::load(&tests, name).unwrap_err().code;
    assert_eq!(error("bad"), "quiz_file");
    assert_eq!(error("empty"), "quiz_file");
    assert_eq!(error("..\\own"), "file_name");
    assert_eq!(error("none"), "file");

    let wrong = |change: &dyn Fn(&mut Quiz)| {
        let mut bad = test.clone();
        change(&mut bad);
        quiz::save(&tests, Some("Kasrlar"), &bad).unwrap_err().code
    };
    assert_eq!(wrong(&|q| q.questions.clear()), "bad_request");
    assert_eq!(wrong(&|q| q.title.clear()), "bad_request");
    assert_eq!(wrong(&|q| q.questions[0].correct = Some(3)), "bad_request");
    assert_eq!(wrong(&|q| q.questions[0].duration_s = 9), "bad_request");
}
