//! Questions to the class: one, or a prepared test (7.6). A single question is a test without
//! a title.

use crate::app::App;
use crate::db::{text, M_LANG};
use crate::engine::natural_cmp;
use crate::error::{AppError, Result};
use crate::lesson::{checked, each, ActionResult, Targets};
use crate::reports::{number, sheet, Cell};
use linor_core::consts::DEFAULT_LANG;
use linor_core::crypto::Pk;
use linor_core::files::{safe_name, valid_name};
use linor_core::i18n;
use linor_core::proto::{PollAnswer, PollStartArgs, PollStopArgs};
use linor_core::state::atomic_write;
use linor_core::time::now_ms;
use rusqlite::params;
use rust_xlsxwriter::Workbook;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use uuid::Uuid;

const MAX_QUESTIONS: usize = 100;
const MAX_TITLE: usize = 100;
/// Stored tests in the list of the window.
const PAST_RUNS: u32 = 100;
/// The last answers are still on the way when the time is over.
const GRACE: Duration = Duration::from_secs(1);
const TURN: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub text: String,
    pub options: Vec<String>,
    /// Number of the right option, from 0.
    #[serde(default)]
    pub correct: Option<u32>,
    pub duration_s: u32,
}

/// The file of a test.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quiz {
    pub title: String,
    pub questions: Vec<Question>,
}

impl Question {
    fn args(&self, poll_id: Uuid) -> PollStartArgs {
        PollStartArgs {
            poll_id,
            question: self.text.clone(),
            options: self.options.clone(),
            duration_s: self.duration_s,
        }
    }

    fn check(&self) -> std::result::Result<(), &'static str> {
        self.args(Uuid::nil()).check()?;
        let known = |n: u32| usize::try_from(n).is_ok_and(|n| n < self.options.len());
        if self.correct.is_none_or(known) {
            Ok(())
        } else {
            Err("correct")
        }
    }
}

impl Quiz {
    fn check(&self) -> std::result::Result<(), &'static str> {
        if self.title.chars().count() > MAX_TITLE {
            return Err("title");
        }
        if !(1..=MAX_QUESTIONS).contains(&self.questions.len()) {
            return Err("questions");
        }
        self.questions.iter().try_for_each(Question::check)
    }
}

/// A row of the results: one student at one computer. Another student there gets another row.
struct Person {
    pk: Pk,
    /// Empty until somebody logs in; the answers before belong to the first one who does.
    student: Option<Uuid>,
    name: String,
    class: String,
    /// By the number of the question.
    answers: BTreeMap<usize, u32>,
}

/// The student at a computer now.
struct Who {
    id: Uuid,
    name: String,
    class: String,
}

struct Run {
    id: Uuid,
    lesson_id: Uuid,
    started_ms: i64,
    pc_names: BTreeMap<Pk, String>,
    quiz: Quiz,
    targets: Targets,
    /// Number of the present question.
    at: usize,
    poll_id: Uuid,
    ends: Instant,
    ends_ms: i64,
    /// Every computer has got the question or refused it.
    asked: bool,
    sent: BTreeSet<Pk>,
    /// Were asked since they are connected; one that comes back is asked again.
    tried: BTreeSet<Pk>,
    /// One map for every question that was asked.
    answers: Vec<BTreeMap<Pk, u32>>,
    people: Vec<Person>,
    running: bool,
    /// The teacher does not wait for the rest of the answers.
    skip: bool,
}

impl Run {
    fn person(&mut self, pk: &Pk, who: Option<Who>) -> &mut Person {
        let id = who.as_ref().map(|w| w.id);
        let find = |id| move |p: &Person| p.pk == *pk && p.student == id;
        let at = self.people.iter().position(find(id));
        let at = at.or_else(|| self.people.iter().position(find(None)));
        let at = at.unwrap_or_else(|| {
            self.people.push(Person {
                pk: pk.clone(),
                student: None,
                name: self.pc_names.get(pk).cloned().unwrap_or_default(),
                class: String::new(),
                answers: BTreeMap::new(),
            });
            self.people.len() - 1
        });
        let person = &mut self.people[at];
        if let Some(who) = who {
            person.student = Some(who.id);
            (person.name, person.class) = (who.name, who.class);
        }
        person
    }

    fn results(&self) -> Results {
        let asked = &self.quiz.questions[..self.answers.len().min(self.quiz.questions.len())];
        let mut rows: Vec<Row> = self
            .people
            .iter()
            .map(|person| {
                let answers = (0..asked.len()).map(|n| person.answers.get(&n).copied());
                let answers: Vec<_> = answers.collect();
                let right = asked.iter().zip(&answers);
                let right = right.filter(|(q, a)| q.correct.is_some() && q.correct == **a);
                Row {
                    name: person.name.clone(),
                    class: person.class.clone(),
                    score: right.count(),
                    answers,
                }
            })
            .collect();
        rows.sort_by(|a, b| {
            natural_cmp(&a.class, &b.class).then_with(|| natural_cmp(&a.name, &b.name))
        });
        Results {
            title: self.quiz.title.clone(),
            questions: asked.to_vec(),
            rows,
        }
    }

    /// Written after every answer: neither a closed window nor a power cut loses the work of
    /// the class.
    fn store(&self, app: &App) {
        let write = || -> Result<()> {
            app.db.conn().execute(
                "INSERT OR REPLACE INTO quiz_runs (run_id, lesson_id, title, started_ms, doc)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    self.id.to_string(),
                    self.lesson_id.to_string(),
                    self.quiz.title,
                    self.started_ms,
                    serde_json::to_string(&self.results())?
                ],
            )?;
            Ok(())
        };
        if let Err(e) = write() {
            tracing::error!("results of a test: {e}");
        }
    }
}

#[derive(Default)]
pub struct Quizzes(Mutex<Option<Run>>);

impl Quizzes {
    fn lock(&self) -> MutexGuard<'_, Option<Run>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the run with this number, if it is still the present one.
    fn with<T>(&self, id: Uuid, f: impl FnOnce(&mut Run) -> T) -> Option<T> {
        self.lock().as_mut().filter(|r| r.id == id).map(f)
    }
}

/// What the room page shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuizInfo {
    pub title: String,
    pub at: usize,
    pub count: usize,
    pub question: Question,
    pub ends_ms: i64,
    pub running: bool,
    pub sent: usize,
    /// No computer has the question: the test waits for them.
    pub waiting: bool,
    /// To the present question.
    pub answers: BTreeMap<Pk, u32>,
}

pub fn info(app: &App) -> Option<QuizInfo> {
    let run = app.quizzes.lock();
    let run = run.as_ref()?;
    Some(QuizInfo {
        title: run.quiz.title.clone(),
        at: run.at,
        count: run.quiz.questions.len(),
        question: run.quiz.questions.get(run.at)?.clone(),
        ends_ms: run.ends_ms,
        running: run.running,
        sent: run.sent.len(),
        waiting: run.running && run.asked && run.sent.is_empty(),
        answers: run.answers.get(run.at).cloned().unwrap_or_default(),
    })
}

fn who(app: &App, pk: &Pk) -> Option<Who> {
    let student = app.engine.state().links.get(pk)?.student.clone()?;
    let class = app.db.conn().query_row(
        "SELECT class FROM students WHERE student_id = ?1",
        [student.id.to_string()],
        |row| row.get(0),
    );
    Some(Who {
        id: student.id,
        name: student.name,
        // The application of a usual teacher does not know the students.
        class: class.unwrap_or_default(),
    })
}

/// Asks the first question; the rest follows by itself.
pub async fn start(app: &Arc<App>, targets: Targets, quiz: Quiz) -> Result<Vec<ActionResult>> {
    checked(quiz.check())?;
    let pc_names = app.db.agents()?.into_iter();
    let pc_names = pc_names.map(|r| (r.agent_pk, r.pc_name)).collect();
    let id = Uuid::new_v4();
    let lesson_id = app.engine.state().lesson.as_ref().map(|l| l.lesson_id);
    let lesson_id = lesson_id.ok_or_else(|| AppError::new("no_lesson"))?;
    {
        let mut run = app.quizzes.lock();
        if run.as_ref().is_some_and(|r| r.running) {
            return Err(AppError::new("quiz_running"));
        }
        *run = Some(Run {
            id,
            lesson_id,
            started_ms: now_ms(),
            pc_names,
            quiz,
            targets,
            at: 0,
            poll_id: Uuid::nil(),
            ends: Instant::now(),
            ends_ms: 0,
            asked: false,
            sent: BTreeSet::new(),
            tried: BTreeSet::new(),
            answers: Vec::new(),
            people: Vec::new(),
            running: true,
            skip: false,
        });
    }
    let result = ask(app, id, 0).await;
    let nobody = app.quizzes.with(id, |r| r.sent.is_empty()).unwrap_or(true);
    if nobody {
        app.quizzes.lock().take_if(|r| r.id == id);
        app.engine.changed.send_replace(());
        return result;
    }
    let app = app.clone();
    tokio::spawn(async move { drive(&app, id).await });
    result
}

/// Computers of the lesson that can be asked now.
fn online(app: &App) -> BTreeSet<Pk> {
    let state = app.engine.state();
    let links = state.links.iter();
    // Behind a lock nobody sees a question; it comes after the lock.
    let links = links.filter(|(_, l)| l.rpc.is_some() && l.claimed.is_some() && !l.locked);
    links.map(|(pk, _)| pk.clone()).collect()
}

/// Asks the question `at`, also once more when nobody has got it.
async fn ask(app: &App, id: Uuid, at: usize) -> Result<Vec<ActionResult>> {
    let poll_id = Uuid::new_v4();
    let online = online(app);
    let begun = app.quizzes.with(id, |run| {
        let args = run.quiz.questions.get(at)?.args(poll_id);
        let time = Duration::from_secs(args.duration_s.into());
        run.at = at;
        run.poll_id = poll_id;
        run.ends = Instant::now() + time;
        run.ends_ms = now_ms() + i64::from(args.duration_s) * 1000;
        run.asked = false;
        run.skip = false;
        run.sent.clear();
        run.tried = online;
        run.answers.truncate(at);
        run.answers.push(BTreeMap::new());
        Some((args, run.targets.clone()))
    });
    let (args, targets) = begun.flatten().ok_or_else(|| AppError::new("not_found"))?;
    app.engine.changed.send_replace(());
    let results = send(app, id, &targets, &args).await;
    app.quizzes.with(id, |run| run.asked = true);
    app.engine.changed.send_replace(());
    results
}

/// The present question for the computers that were away when it was asked.
async fn ask_late(app: &App, id: Uuid) {
    let online = online(app);
    let late = app.quizzes.with(id, |run| {
        run.tried.retain(|pk| online.contains(pk));
        let wanted = |pk: &&Pk| match &run.targets {
            Targets::All(_) => true,
            Targets::Some(pks) => pks.contains(pk),
        };
        let late = online.difference(&run.tried).filter(wanted);
        let late: Vec<Pk> = late.cloned().collect();
        let mut args = run.quiz.questions.get(run.at)?.args(run.poll_id);
        let left = run.ends.saturating_duration_since(Instant::now());
        args.duration_s = u32::try_from(left.as_secs()).unwrap_or(0);
        if !run.running || !run.asked || late.is_empty() || args.check().is_err() {
            return None;
        }
        run.tried.extend(late.iter().cloned());
        Some((Targets::Some(late), args))
    });
    if let Some((targets, args)) = late.flatten() {
        if let Err(e) = send(app, id, &targets, &args).await {
            tracing::info!("poll.start: {e}");
        }
        app.engine.changed.send_replace(());
    }
}

async fn send(
    app: &App,
    id: Uuid,
    targets: &Targets,
    args: &PollStartArgs,
) -> Result<Vec<ActionResult>> {
    each(app, targets, |pk, rpc| async move {
        rpc.call::<Value>("poll.start", args).await?;
        let who = who(app, &pk);
        app.quizzes.with(id, |run| {
            if run.poll_id != args.poll_id {
                return;
            }
            if who.is_some() || !run.people.iter().any(|p| p.pk == pk) {
                run.person(&pk, who);
            }
            run.sent.insert(pk);
        });
        Ok(())
    })
    .await
}

/// Waits for the end of every question and asks the next one.
async fn drive(app: &App, id: Uuid) {
    loop {
        tokio::time::sleep(TURN).await;
        ask_late(app, id).await;
        let lesson = app.engine.state().lesson.is_some();
        let next = app.quizzes.with(id, |run| {
            let nobody = run.sent.is_empty();
            let all = run.asked && !nobody && run.answers[run.at].len() >= run.sent.len();
            let over = all || run.skip || Instant::now() >= run.ends + GRACE;
            if run.running && lesson && !over {
                return None;
            }
            // The network was away: the class must not lose the question (V11C-09).
            let at = run.at + usize::from(run.skip || !nobody);
            let more = run.running && lesson && at < run.quiz.questions.len();
            Some((more, at, run.poll_id, run.targets.clone()))
        });
        // Closed by the teacher.
        let Some(next) = next else { return };
        let Some((more, at, poll_id, targets)) = next else {
            continue;
        };
        if more {
            if let Err(e) = ask(app, id, at).await {
                tracing::info!("poll.start: {e}");
            }
            continue;
        }
        app.quizzes.with(id, |run| {
            run.running = false;
            run.store(app);
        });
        app.engine.changed.send_replace(());
        let args = &PollStopArgs { poll_id };
        // Without a lesson the computers have closed the question themselves.
        let _ = each(app, &targets, |_, rpc| async move {
            rpc.call::<Value>("poll.stop", args).await?;
            Ok(())
        })
        .await;
        return;
    }
}

/// An answer of a computer; it may come twice.
pub fn answer(app: &App, pk: &Pk, answer: &PollAnswer) {
    let who = who(app, pk);
    {
        let mut run = app.quizzes.lock();
        let Some(run) = run.as_mut().filter(|r| r.poll_id == answer.poll_id) else {
            return;
        };
        let options = run.quiz.questions[run.at].options.len();
        if !run.running || usize::try_from(answer.option).is_ok_and(|n| n >= options) {
            return;
        }
        let at = run.at;
        if run.answers[at].contains_key(pk) {
            return;
        }
        run.answers[at].insert(pk.clone(), answer.option);
        run.person(pk, who).answers.insert(at, answer.option);
        run.store(app);
    }
    app.engine.changed.send_replace(());
}

#[cfg(test)]
pub fn present_poll(app: &App) -> Uuid {
    app.quizzes.lock().as_ref().unwrap().poll_id
}

/// Goes on without the missing answers. `at`: the question that the teacher saw; a second click
/// must not pass over the next one.
pub fn next(app: &App, at: usize) {
    if let Some(run) = app.quizzes.lock().as_mut().filter(|r| r.at == at) {
        run.skip = true;
    }
}

/// Ends the whole test; the results stay.
pub fn stop(app: &App) {
    if let Some(run) = app.quizzes.lock().as_mut() {
        run.running = false;
    }
}

/// Makes room for another test; the results are stored.
pub fn close(app: &App) {
    app.quizzes.lock().take_if(|r| !r.running);
    app.engine.changed.send_replace(());
}

// ---- results ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub name: String,
    /// Empty without a student.
    pub class: String,
    pub answers: Vec<Option<u32>>,
    /// Right answers.
    pub score: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Results {
    pub title: String,
    /// Only those that were asked.
    pub questions: Vec<Question>,
    pub rows: Vec<Row>,
}

/// A test that has been held.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PastRun {
    pub run_id: Uuid,
    pub title: String,
    pub started_ms: i64,
}

/// Newest first.
pub fn past(app: &App) -> Result<Vec<PastRun>> {
    let conn = app.db.conn();
    let mut stmt = conn.prepare(
        "SELECT run_id, title, started_ms FROM quiz_runs ORDER BY started_ms DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([PAST_RUNS], |row| {
        Ok(PastRun {
            run_id: text(row, 0, Uuid::parse_str)?,
            title: row.get(1)?,
            started_ms: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The results without the rows of a student who is deleted. `None`: the student was not there.
pub fn without(doc: &str, name: &str, class: &str) -> Result<Option<String>> {
    let mut results: Results = serde_json::from_str(doc)?;
    let all = results.rows.len();
    results
        .rows
        .retain(|r| (r.name.as_str(), r.class.as_str()) != (name, class));
    let changed = results.rows.len() < all;
    Ok(changed
        .then(|| serde_json::to_string(&results))
        .transpose()?)
}

/// Without a number: of the test on the room page. Every look at a past one is audited.
pub fn results(app: &App, run_id: Option<Uuid>) -> Result<Results> {
    if let Some(id) = run_id {
        app.db.audit("quiz_view", Some(&id.to_string()), None)?;
    }
    stored(app, run_id)
}

fn stored(app: &App, run_id: Option<Uuid>) -> Result<Results> {
    let Some(run_id) = run_id else {
        let run = app.quizzes.lock();
        let run = run.as_ref().ok_or_else(|| AppError::new("not_found"))?;
        return Ok(run.results());
    };
    let conn = app.db.conn();
    let mut stmt = conn.prepare("SELECT doc FROM quiz_runs WHERE run_id = ?1")?;
    let mut docs = stmt.query_map([run_id.to_string()], |row| row.get::<_, String>(0))?;
    let doc = docs.next().ok_or_else(|| AppError::new("not_found"))??;
    Ok(serde_json::from_str(&doc)?)
}

/// Deletes a stored test for good.
pub fn delete(app: &App, run_id: Uuid) -> Result<()> {
    let sql = "DELETE FROM quiz_runs WHERE run_id = ?1";
    app.db.conn().execute(sql, [run_id.to_string()])?;
    app.db.audit("quiz_delete", None, None)
}

/// `A`, `B` and so on.
fn letter(option: u32) -> String {
    char::from_u32(u32::from(b'A') + option).map_or_else(String::new, String::from)
}

fn count(n: usize) -> Cell {
    number(i64::try_from(n).unwrap_or(i64::MAX))
}

pub fn export(app: &App, run_id: Option<Uuid>, path: &Path) -> Result<()> {
    let results = stored(app, run_id)?;
    app.db.audit("quiz_export", None, Some(&results.title))?;
    let lang = app.db.meta(M_LANG)?;
    let lang = lang.as_deref().unwrap_or(DEFAULT_LANG);
    let t = |key: &str| i18n::t(lang, &format!("quiz.{key}"), &[]);
    let mut book = Workbook::new();

    let numbers = (1..=results.questions.len()).map(|n| n.to_string());
    let head = [t("student"), t("class")]
        .into_iter()
        .chain(numbers)
        .chain([t("score")]);
    let widths = [30.0, 10.0]
        .into_iter()
        .chain(results.questions.iter().map(|_| 6.0))
        .chain([10.0]);
    let rows = results.rows.iter().map(|row| {
        let answers = row.answers.iter().map(|a| match a {
            Some(option) => Cell::Text(letter(*option)),
            None => Cell::Empty,
        });
        [&row.name, &row.class]
            .map(|text| Cell::Text(text.clone()))
            .into_iter()
            .chain(answers)
            .chain([count(row.score)])
            .collect::<Vec<_>>()
    });
    sheet(&mut book, &t("results"), head, widths, rows)?;

    let head = [t("number"), t("question"), t("correct"), t("right_answers")];
    let rows = results.questions.iter().enumerate().map(|(n, q)| {
        let option = |o: u32| Some((o, q.options.get(usize::try_from(o).ok()?)?));
        let correct = match q.correct.and_then(option) {
            Some((o, text)) => Cell::Text(format!("{}) {text}", letter(o))),
            None => Cell::Empty,
        };
        let right = |r: &&Row| q.correct.is_some() && r.answers[n] == q.correct;
        [
            count(n + 1),
            Cell::Text(q.text.clone()),
            correct,
            count(results.rows.iter().filter(right).count()),
        ]
    });
    let widths = [6.0, 70.0, 40.0, 18.0];
    sheet(&mut book, &t("questions"), head, widths, rows)?;
    book.save(path)?;
    Ok(())
}

// ---- files of the tests ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuizFile {
    /// Without `.json`.
    pub name: String,
    pub title: String,
    pub count: usize,
}

fn file(dir: &Path, name: &str) -> Result<PathBuf> {
    if valid_name(name) {
        Ok(dir.join(format!("{name}.json")))
    } else {
        Err(AppError::new("file_name"))
    }
}

fn read(path: &Path) -> Result<Quiz> {
    let text = std::fs::read_to_string(path).map_err(AppError::file)?;
    // Editors of Windows may put a mark at the beginning.
    let text = text.trim_start_matches('\u{feff}');
    let bad = |e: &dyn std::fmt::Display| {
        tracing::info!("{}: {e}", path.display());
        AppError::new("quiz_file")
    };
    let quiz: Quiz = serde_json::from_str(text).map_err(|e| bad(&e))?;
    quiz.check().map_err(|e| bad(&e))?;
    Ok(quiz)
}

/// The readable tests of the teacher.
pub fn list(dir: &Path) -> Vec<QuizFile> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut list: Vec<QuizFile> = entries
        .filter_map(|entry| {
            let path = entry.path();
            if !path.extension()?.eq_ignore_ascii_case("json") {
                return None;
            }
            let quiz = read(&path).ok()?;
            Some(QuizFile {
                name: path.file_stem()?.to_str()?.to_owned(),
                title: quiz.title,
                count: quiz.questions.len(),
            })
        })
        .collect();
    list.sort_by(|a, b| natural_cmp(&a.title, &b.title));
    list
}

pub fn load(dir: &Path, name: &str) -> Result<Quiz> {
    read(&file(dir, name)?)
}

/// Stores the test under its title. `name`: the file it was read from; another test with the
/// same title is not replaced.
pub fn save(dir: &Path, name: Option<&str>, quiz: &Quiz) -> Result<String> {
    checked(quiz.check())?;
    let title = quiz.title.trim();
    if title.is_empty() {
        return Err(AppError::new("bad_request"));
    }
    let new = safe_name(title);
    let path = file(dir, &new)?;
    if name != Some(new.as_str()) && path.exists() {
        return Err(AppError::new("quiz_exists"));
    }
    std::fs::create_dir_all(dir).map_err(AppError::file)?;
    let text = serde_json::to_vec_pretty(quiz)?;
    atomic_write(&path, &text).map_err(AppError::file)?;
    if let Some(old) = name.filter(|old| *old != new) {
        // The title has changed: the test moves to the new name.
        std::fs::remove_file(file(dir, old)?).map_err(AppError::file)?;
    }
    Ok(new)
}
