//! Questions to the class: one, or a prepared test (7.6). A single question is a test without
//! a title.

use crate::app::App;
use crate::db::M_LANG;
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

struct Run {
    id: Uuid,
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
    /// One map for every question that was asked.
    answers: Vec<BTreeMap<Pk, u32>>,
    /// Name of the student, or else of the computer.
    people: BTreeMap<Pk, String>,
    running: bool,
    /// The teacher does not wait for the rest of the answers.
    skip: bool,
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
        answers: run.answers.get(run.at).cloned().unwrap_or_default(),
    })
}

fn person(app: &App, pk: &Pk) -> Option<String> {
    let state = app.engine.state();
    Some(state.links.get(pk)?.student.as_ref()?.name.clone())
}

/// Asks the first question; the rest follows by itself.
pub async fn start(app: &Arc<App>, targets: Targets, quiz: Quiz) -> Result<Vec<ActionResult>> {
    checked(quiz.check())?;
    let pc_names = app.db.agents()?.into_iter();
    let pc_names = pc_names.map(|r| (r.agent_pk, r.pc_name)).collect();
    let id = Uuid::new_v4();
    {
        let mut run = app.quizzes.lock();
        if run.as_ref().is_some_and(|r| r.running) {
            return Err(AppError::new("quiz_running"));
        }
        *run = Some(Run {
            id,
            quiz,
            targets,
            at: 0,
            poll_id: Uuid::nil(),
            ends: Instant::now(),
            ends_ms: 0,
            asked: false,
            sent: BTreeSet::new(),
            answers: Vec::new(),
            people: BTreeMap::new(),
            running: true,
            skip: false,
        });
    }
    let result = ask(app, id, 0, &pc_names).await;
    let nobody = app.quizzes.with(id, |r| r.sent.is_empty()).unwrap_or(true);
    if nobody {
        app.quizzes.lock().take_if(|r| r.id == id);
        app.engine.changed.send_replace(());
        return result;
    }
    let app = app.clone();
    tokio::spawn(async move { drive(&app, id, &pc_names).await });
    result
}

async fn ask(
    app: &App,
    id: Uuid,
    at: usize,
    pc_names: &BTreeMap<Pk, String>,
) -> Result<Vec<ActionResult>> {
    let poll_id = Uuid::new_v4();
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
        run.answers.push(BTreeMap::new());
        Some((args, run.targets.clone()))
    });
    let (args, targets) = begun.flatten().ok_or_else(|| AppError::new("not_found"))?;
    app.engine.changed.send_replace(());
    let args = &args;
    let results = each(app, &targets, |pk, rpc| async move {
        rpc.call::<Value>("poll.start", args).await?;
        let name = person(app, &pk).or_else(|| pc_names.get(&pk).cloned());
        app.quizzes.with(id, |run| {
            run.people
                .entry(pk.clone())
                .or_insert(name.unwrap_or_default());
            run.sent.insert(pk);
        });
        Ok(())
    })
    .await;
    app.quizzes.with(id, |run| run.asked = true);
    app.engine.changed.send_replace(());
    results
}

/// Waits for the end of every question and asks the next one.
async fn drive(app: &App, id: Uuid, pc_names: &BTreeMap<Pk, String>) {
    loop {
        tokio::time::sleep(TURN).await;
        let lesson = app.engine.state().lesson.is_some();
        let next = app.quizzes.with(id, |run| {
            let all = run.asked && run.answers[run.at].len() >= run.sent.len();
            let over = all || run.skip || Instant::now() >= run.ends + GRACE;
            if run.running && lesson && !over {
                return None;
            }
            let more = run.running && lesson && run.at + 1 < run.quiz.questions.len();
            Some((more, run.at + 1, run.poll_id, run.targets.clone()))
        });
        // Closed by the teacher.
        let Some(next) = next else { return };
        let Some((more, at, poll_id, targets)) = next else {
            continue;
        };
        if more {
            if let Err(e) = ask(app, id, at, pc_names).await {
                tracing::info!("poll.start: {e}");
            }
            continue;
        }
        app.quizzes.with(id, |run| run.running = false);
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
    let name = person(app, pk);
    {
        let mut run = app.quizzes.lock();
        let Some(run) = run.as_mut().filter(|r| r.poll_id == answer.poll_id) else {
            return;
        };
        let options = run.quiz.questions[run.at].options.len();
        if !run.running || usize::try_from(answer.option).is_ok_and(|n| n >= options) {
            return;
        }
        run.answers[run.at]
            .entry(pk.clone())
            .or_insert(answer.option);
        if let Some(name) = name {
            // The student may have logged in after the question.
            run.people.insert(pk.clone(), name);
        }
    }
    app.engine.changed.send_replace(());
}

/// Goes on without the missing answers.
pub fn next(app: &App) {
    if let Some(run) = app.quizzes.lock().as_mut() {
        run.skip = true;
    }
}

/// Ends the whole test; the results stay.
pub fn stop(app: &App) {
    if let Some(run) = app.quizzes.lock().as_mut() {
        run.running = false;
    }
}

/// Forgets the results.
pub fn close(app: &App) {
    app.quizzes.lock().take_if(|r| !r.running);
    app.engine.changed.send_replace(());
}

// ---- results ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub name: String,
    pub answers: Vec<Option<u32>>,
    /// Right answers.
    pub score: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Results {
    pub title: String,
    /// Only those that were asked.
    pub questions: Vec<Question>,
    pub rows: Vec<Row>,
}

pub fn results(app: &App) -> Result<Results> {
    let run = app.quizzes.lock();
    let run = run.as_ref().ok_or_else(|| AppError::new("not_found"))?;
    let asked = run.quiz.questions.iter().zip(&run.answers);
    let mut rows: Vec<Row> = run
        .people
        .iter()
        .map(|(pk, name)| {
            let answers: Vec<_> = asked.clone().map(|(_, a)| a.get(pk).copied()).collect();
            let right = asked.clone().zip(&answers);
            let right = right.filter(|((q, _), a)| q.correct.is_some() && q.correct == **a);
            Row {
                name: name.clone(),
                score: right.count(),
                answers,
            }
        })
        .collect();
    rows.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok(Results {
        title: run.quiz.title.clone(),
        questions: asked.map(|(q, _)| q.clone()).collect(),
        rows,
    })
}

/// `A`, `B` and so on.
fn letter(option: u32) -> String {
    char::from_u32(u32::from(b'A') + option).map_or_else(String::new, String::from)
}

fn count(n: usize) -> Cell {
    number(i64::try_from(n).unwrap_or(i64::MAX))
}

pub fn export(app: &App, path: &Path) -> Result<()> {
    let results = results(app)?;
    let lang = app.db.meta(M_LANG)?;
    let lang = lang.as_deref().unwrap_or(DEFAULT_LANG);
    let t = |key: &str| i18n::t(lang, &format!("quiz.{key}"), &[]);
    let mut book = Workbook::new();

    let numbers = (1..=results.questions.len()).map(|n| n.to_string());
    let head = std::iter::once(t("student"))
        .chain(numbers)
        .chain([t("score")]);
    let widths = std::iter::once(30.0)
        .chain(results.questions.iter().map(|_| 6.0))
        .chain([10.0]);
    let rows = results.rows.iter().map(|row| {
        let answers = row.answers.iter().map(|a| match a {
            Some(option) => Cell::Text(letter(*option)),
            None => Cell::Empty,
        });
        std::iter::once(Cell::Text(row.name.clone()))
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
