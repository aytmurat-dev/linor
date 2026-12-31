//! Exam: only the chosen sites and programs. The computers keep the rules also when this
//! application is gone (7.9).

use crate::app::App;
use crate::db::M_LANG;
use crate::engine::{rights, Link};
use crate::error::{AppError, Result};
use crate::journal::{EventGroup, LogFilter};
use crate::layer::{self, changed, LayerChange, LayerList, WantedLayer};
use crate::lesson::{self, ActionResult, AllWord, Targets};
use crate::policy::normalize_exe;
use crate::reports::{local_time, sheet, Cell};
use crate::templates;
use crate::way::Path as Way;
use linor_core::consts::{DEFAULT_LANG, LAYER_MIN_MS, LESSON_LAYER_MAX_MS};
use linor_core::crypto::Pk;
use linor_core::i18n;
use linor_core::policy::layer::LayerMode;
use linor_core::policy::Layer;
use linor_core::proto::ActiveApp;
use linor_core::time::now_ms;
use rust_xlsxwriter::Workbook;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use uuid::Uuid;

/// Nobody reads more, and the memory stays small.
const MAX_VIOLATIONS: usize = 10_000;
/// The room page shows the newest ones.
const SHOWN: usize = 50;
const TURN: Duration = Duration::from_millis(500);
const SHORT_GAP_MS: i64 = 10_000;
/// The run is written to the disk when it changes, so this time moves in steps.
const WATCHED_STEP_MS: i64 = 10_000;
/// Programs of Windows and of Linor that a student cannot avoid.
const SYSTEM: [&str; 6] = [
    "explorer.exe",
    "linor-student-ui.exe",
    "searchhost.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "applicationframehost.exe",
];

/// The form of the teacher.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ExamArgs {
    pub allow: Vec<String>,
    /// Programs that are not a violation.
    pub apps: Vec<String>,
    pub block_exe: Vec<String>,
    pub minutes: u32,
    pub mute: bool,
}

impl ExamArgs {
    pub fn layer(&self) -> Result<Layer> {
        let mut layer = Layer {
            mode: LayerMode::Allowlist,
            sticky: true,
            duration_ms: i64::from(self.minutes) * 60_000,
            ..Layer::default()
        };
        for text in &self.allow {
            let (list, text) = (LayerList::Allow, text.clone());
            layer = changed(layer, LayerChange::Add { list, text })?;
        }
        for name in &self.block_exe {
            let (name, block) = (name.clone(), true);
            layer = changed(layer, LayerChange::Exe { name, block })?;
        }
        match layer.validate() {
            Ok(()) => Ok(layer),
            Err(_) => Err(AppError::new("bad_request")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Violation {
    pub ts_ms: i64,
    /// `None`: written by a version that did not keep it.
    #[serde(default)]
    pub agent_pk: Option<Pk>,
    /// Name of the student, or else of the computer.
    pub name: String,
    pub exe: String,
    pub title: String,
}

/// A computer that was not watched for a time: the programs of that time are unknown here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap {
    pub agent_pk: Pk,
    /// Name of the student, or else of the computer.
    pub name: String,
    pub from_ms: i64,
    /// `None` while it lasts.
    pub to_ms: Option<i64>,
}

/// What an exam needs besides the rules: kept with the template in this application.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExamExtra {
    pub apps: Vec<String>,
    pub mute: bool,
}

/// `saved` keeps it on the disk while its lesson runs.
#[derive(Clone, Serialize, Deserialize)]
pub struct Run {
    id: Uuid,
    lesson_id: Uuid,
    started_ms: i64,
    ends_ms: i64,
    ended_ms: Option<i64>,
    /// Only the lesson has ended: the computers keep the rules until `ends_ms`.
    kept: bool,
    apps: Vec<String>,
    mute: bool,
    /// The rules and the sound of the lesson before the exam; they come back after it.
    before: (WantedLayer, bool),
    pc_names: BTreeMap<Pk, String>,
    /// Computers with a forbidden program in front, and that program.
    wrong: BTreeMap<Pk, String>,
    violations: Vec<Violation>,
    /// Every computer that has been in the exam, with the last known name.
    #[serde(default)]
    names: BTreeMap<Pk, String>,
    #[serde(default)]
    gaps: Vec<Gap>,
    /// Roughly the last look at the computers; after a crash of this application the gap
    /// begins here.
    #[serde(default)]
    watched_ms: i64,
}

impl Run {
    /// Notes who is here and who is gone.
    fn look(&mut self, here: BTreeMap<Pk, Option<String>>, now: i64) {
        let slept = now - self.watched_ms > 2 * WATCHED_STEP_MS;
        let from_ms = if slept { self.watched_ms } else { now };
        for (pk, name) in &self.names {
            let open = self
                .gaps
                .iter()
                .any(|g| g.agent_pk == *pk && g.to_ms.is_none());
            if (slept || !here.contains_key(pk)) && !open && self.gaps.len() < MAX_VIOLATIONS {
                self.gaps.push(Gap {
                    agent_pk: pk.clone(),
                    name: name.clone(),
                    from_ms,
                    to_ms: None,
                });
            }
        }
        for (pk, student) in here {
            for gap in self.gaps.iter_mut().filter(|g| g.agent_pk == pk) {
                gap.to_ms = gap.to_ms.or(Some(now));
            }
            let name = student.or_else(|| self.pc_names.get(&pk).cloned());
            self.names.insert(pk, name.unwrap_or_default());
        }
        // The change of the network path takes a moment.
        self.gaps
            .retain(|g| g.to_ms.is_none_or(|to| to - g.from_ms >= SHORT_GAP_MS));
        self.watched_ms = now - now % WATCHED_STEP_MS;
    }

    fn finish(&mut self) {
        let now = now_ms();
        self.ended_ms = Some(now);
        self.wrong.clear();
        for gap in &mut self.gaps {
            gap.to_ms = gap.to_ms.or(Some(now));
        }
    }
}

#[derive(Default)]
pub struct Exams(Mutex<Option<Run>>);

impl Exams {
    fn lock(&self) -> MutexGuard<'_, Option<Run>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The exam of this lesson.
    pub fn of(&self, lesson_id: Uuid) -> Option<Run> {
        self.lock().clone().filter(|run| run.lesson_id == lesson_id)
    }

    /// The rules of an exam are changed only by its end.
    pub fn check_free(&self) -> Result<()> {
        if self.lock().as_ref().is_some_and(|r| r.ended_ms.is_none()) {
            return Err(AppError::new("exam_running"));
        }
        Ok(())
    }

    /// The rest of the exam: a computer that comes back must not get the whole time again.
    pub fn left_ms(&self, lesson_id: Uuid) -> Option<i64> {
        let run = self.lock();
        let run = run.as_ref()?;
        (run.lesson_id == lesson_id && run.ended_ms.is_none())
            .then(|| (run.ends_ms - now_ms()).clamp(LAYER_MIN_MS, LESSON_LAYER_MAX_MS))
    }
}

/// What the room page shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExamInfo {
    pub started_ms: i64,
    pub ends_ms: i64,
    pub ended_ms: Option<i64>,
    pub kept: bool,
    pub wrong: Vec<Pk>,
    pub count: usize,
    /// Newest first.
    pub violations: Vec<Violation>,
    /// Newest first.
    pub gaps: Vec<Gap>,
}

pub fn info(app: &App) -> Option<ExamInfo> {
    let run = app.exams.lock();
    let run = run.as_ref()?;
    Some(ExamInfo {
        started_ms: run.started_ms,
        ends_ms: run.ends_ms,
        ended_ms: run.ended_ms,
        kept: run.kept,
        wrong: run.wrong.keys().cloned().collect(),
        count: run.violations.len(),
        violations: run.violations.iter().rev().take(SHOWN).cloned().collect(),
        gaps: run.gaps.iter().rev().take(SHOWN).cloned().collect(),
    })
}

/// Goes on with the exam of a saved lesson.
pub fn restore(app: &Arc<App>, run: Run) {
    let (id, runs) = (run.id, run.ended_ms.is_none());
    *app.exams.lock() = Some(run);
    if runs {
        let app = app.clone();
        tokio::spawn(async move { drive(&app, id).await });
    }
}

pub async fn start(app: &Arc<App>, args: ExamArgs) -> Result<Vec<ActionResult>> {
    let layer = args.layer()?;
    let apps = args.apps.iter().map(|name| program(name));
    let apps = apps.collect::<Result<_>>()?;
    let (lesson_id, room_id, internet, before) = {
        let state = app.engine.state();
        let lesson = state.lesson.as_ref().zip(state.selected);
        let (lesson, room_id) = lesson.ok_or_else(|| AppError::new("no_lesson"))?;
        let internet = state.links.values().any(|l| l.path() == Way::Net);
        let desired = &lesson.desired;
        let before = (desired.layer.clone(), desired.muted);
        (lesson.lesson_id, room_id, internet, before)
    };
    if rights(app, room_id)?.is_some_and(|r| !r.may_allowlist) {
        return Err(AppError::new("exam_not_allowed"));
    }
    // Over the internet a computer takes only templates.
    let templates = if internet {
        app.db.templates()?
    } else {
        Vec::new()
    };
    let want = match templates.into_iter().find(|t| t.layer == layer) {
        Some(t) => WantedLayer::Template(t.template_id, layer),
        None => WantedLayer::Inline(layer),
    };
    let pc_names = app.db.agents()?.into_iter();
    let pc_names = pc_names.map(|r| (r.agent_pk, r.pc_name)).collect();
    let id = Uuid::new_v4();
    let started_ms = now_ms();
    {
        app.exams.check_free()?;
        *app.exams.lock() = Some(Run {
            id,
            lesson_id,
            started_ms,
            ends_ms: started_ms + i64::from(args.minutes) * 60_000,
            ended_ms: None,
            kept: false,
            apps,
            mute: args.mute,
            before,
            pc_names,
            wrong: BTreeMap::new(),
            violations: Vec::new(),
            names: BTreeMap::new(),
            gaps: Vec::new(),
            watched_ms: started_ms,
        });
    }
    let results = layer::change(app, |_| Ok(want)).await;
    if results.is_err() {
        app.exams.lock().take_if(|r| r.id == id);
        return results;
    }
    if args.mute {
        silence(app, true).await;
    }
    let pks: Vec<Pk> = app.engine.state().links.keys().cloned().collect();
    for pk in pks {
        watch(app, &pk);
    }
    app.engine.changed.send_replace(());
    let app = app.clone();
    tokio::spawn(async move { drive(&app, id).await });
    results
}

async fn silence(app: &App, on: bool) {
    if let Err(e) = lesson::sound_mute(app, &Targets::All(AllWord::All), on).await {
        tracing::info!("sound.mute: {e}");
    }
}

/// Ends the exam at its time, or together with the lesson.
async fn drive(app: &App, id: Uuid) {
    loop {
        tokio::time::sleep(TURN).await;
        let (lesson, here) = {
            let state = app.engine.state();
            let lesson = state.lesson.as_ref().map(|l| l.lesson_id);
            let links = state.links.iter();
            let links = links.filter(|(_, l)| l.claimed.is_some_and(|(id, _)| Some(id) == lesson));
            let name = |l: &Link| l.student.as_ref().map(|s| s.name.clone());
            let here = links.map(|(pk, l)| (pk.clone(), name(l)));
            (lesson, here.collect::<BTreeMap<_, _>>())
        };
        let (over, news) = {
            let mut run = app.exams.lock();
            let run = run.as_mut();
            let Some(run) = run.filter(|r| r.id == id && r.ended_ms.is_none()) else {
                return;
            };
            if lesson != Some(run.lesson_id) {
                // The rules stay on the computers until their own end.
                run.finish();
                run.kept = true;
                break;
            }
            let before = run.gaps.clone();
            run.look(here, now_ms());
            (now_ms() >= run.ends_ms, run.gaps != before)
        };
        if news {
            app.engine.changed.send_replace(());
        }
        if over {
            if let Err(e) = end(app).await {
                tracing::info!("the end of the exam: {e}");
            }
            return;
        }
    }
    app.engine.changed.send_replace(());
}

/// Gives the students more time; the rules on the computers last as long.
pub async fn extend(app: &App, minutes: u32) -> Result<Vec<ActionResult>> {
    let left_ms = {
        let state = app.engine.state();
        let lesson = state.lesson.as_ref();
        let lesson = lesson.ok_or_else(|| AppError::new("no_lesson"))?;
        let mut run = app.exams.lock();
        let run = run.as_mut();
        let run = run.filter(|r| r.lesson_id == lesson.lesson_id && r.ended_ms.is_none());
        let run = run.ok_or_else(|| AppError::new("not_found"))?;
        let ends_ms = run.ends_ms + i64::from(minutes) * 60_000;
        let left_ms = ends_ms - now_ms();
        // Over the internet the computers take only the time of the template.
        let most = match &lesson.desired.layer {
            WantedLayer::Template(_, layer) => layer.duration_ms,
            _ => LESSON_LAYER_MAX_MS,
        };
        if left_ms > most {
            return Err(AppError::new("exam_too_long"));
        }
        run.ends_ms = ends_ms;
        left_ms.max(LAYER_MIN_MS)
    };
    app.engine.changed.send_replace(());
    layer::put(app, true, |want| {
        let mut want = want.clone();
        if let WantedLayer::Inline(layer) = &mut want {
            layer.duration_ms = left_ms;
        }
        Ok(want)
    })
    .await
}

pub async fn end(app: &App) -> Result<Vec<ActionResult>> {
    let (mute, (layer, muted)) = {
        let mut run = app.exams.lock();
        let run = run.as_mut().filter(|r| r.ended_ms.is_none());
        let run = run.ok_or_else(|| AppError::new("not_found"))?;
        run.finish();
        (run.mute, run.before.clone())
    };
    app.engine.changed.send_replace(());
    if mute {
        silence(app, muted).await;
    }
    layer::change(app, |_| Ok(layer)).await
}

#[cfg(test)]
pub fn forget(app: &App) {
    *app.exams.lock() = None;
}

/// Forgets the results.
pub fn close(app: &App) {
    app.exams.lock().take_if(|r| r.ended_ms.is_some());
    app.engine.changed.send_replace(());
}

// ---- violations ----

/// Name of an allowed program; also one that a lesson may not block.
fn program(text: &str) -> Result<String> {
    let name = text.trim().to_lowercase();
    if SYSTEM.contains(&name.as_str()) {
        return Ok(name);
    }
    normalize_exe(&name)
}

pub fn is_violation(exe: &str, apps: &[String]) -> bool {
    let exe = exe.to_lowercase();
    !apps.contains(&exe) && !SYSTEM.contains(&exe.as_str())
}

/// Called after every status: looks at the program in front.
pub fn watch(app: &App, pk: &Pk) {
    let (active, student) = {
        let state = app.engine.state();
        let Some(link) = state.links.get(pk) else {
            return;
        };
        // Behind the lock the student uses nothing.
        let active = link.active.clone().filter(|_| !link.locked);
        (active, link.student.as_ref().map(|s| s.name.clone()))
    };
    let mut run = app.exams.lock();
    let Some(run) = run.as_mut().filter(|r| r.ended_ms.is_none()) else {
        return;
    };
    let Some(active) = active.filter(|a| is_violation(&a.exe, &run.apps)) else {
        run.wrong.remove(pk);
        return;
    };
    let before = run.wrong.insert(pk.clone(), active.exe.clone());
    if before.as_ref() == Some(&active.exe) || run.violations.len() >= MAX_VIOLATIONS {
        return;
    }
    let name = student.or_else(|| run.pc_names.get(pk).cloned());
    run.violations.push(Violation {
        ts_ms: now_ms(),
        agent_pk: Some(pk.clone()),
        name: name.unwrap_or_default(),
        exe: active.exe,
        title: active.title,
    });
}

/// Forbidden programs in the gaps, from the log that the computer has kept meanwhile.
fn unseen(app: &App, run: &Run) -> Result<Vec<Violation>> {
    let mut found = Vec::new();
    for gap in &run.gaps {
        let Ok(agent) = app.db.agent(&gap.agent_pk) else {
            continue;
        };
        let filter = LogFilter {
            room_id: agent.room_id,
            agent_pk: Some(gap.agent_pk.clone()),
            student: None,
            from_ms: Some(gap.from_ms),
            to_ms: gap.to_ms,
            group: Some(EventGroup::Apps),
            host: String::new(),
            offset: 0,
            max_id: None,
        };
        let mut last = String::new();
        // Oldest first: a program that stays in front is written again and again.
        for row in app.db.events(&filter, MAX_VIOLATIONS)?.into_iter().rev() {
            let detail = row.detail.as_deref().unwrap_or_default();
            let Ok(app) = serde_json::from_str::<ActiveApp>(detail) else {
                last.clear();
                continue;
            };
            if app.exe != last && is_violation(&app.exe, &run.apps) {
                found.push(Violation {
                    ts_ms: row.ts_ms,
                    agent_pk: Some(gap.agent_pk.clone()),
                    name: row.student.unwrap_or_else(|| gap.name.clone()),
                    exe: app.exe.clone(),
                    title: app.title,
                });
            }
            last = app.exe;
        }
    }
    Ok(found)
}

pub fn export(app: &App, path: &Path, tz_offset_min: i32) -> Result<()> {
    let run = app.exams.lock().clone();
    let run = run.ok_or_else(|| AppError::new("not_found"))?;
    let mut rows = run.violations.clone();
    rows.extend(unseen(app, &run)?);
    rows.sort_by_key(|v| v.ts_ms);
    app.db.audit("exam_export", None, None)?;
    let lang = app.db.meta(M_LANG)?;
    let lang = lang.as_deref().unwrap_or(DEFAULT_LANG);
    let t = |key: &str| i18n::t(lang, &format!("exam.{key}"), &[]);
    let head = [t("time"), t("student"), t("program"), t("window")];
    let rows = rows.into_iter().map(|v| {
        [
            local_time(v.ts_ms, tz_offset_min),
            Cell::Text(v.name),
            Cell::Text(v.exe),
            Cell::Text(v.title),
        ]
    });
    let mut book = Workbook::new();
    let widths = [20.0, 30.0, 25.0, 60.0];
    sheet(&mut book, &t("violations"), head, widths, rows)?;
    let head = [t("student"), t("gap_from"), t("gap_to")];
    let rows = run.gaps.into_iter().map(|g| {
        [
            Cell::Text(g.name),
            local_time(g.from_ms, tz_offset_min),
            local_time(g.to_ms.unwrap_or_else(now_ms), tz_offset_min),
        ]
    });
    sheet(&mut book, &t("gaps"), head, [30.0, 20.0, 20.0], rows)?;
    book.save(path)?;
    Ok(())
}

// ---- templates ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExamTemplate {
    pub template_id: Uuid,
    pub name: String,
    pub allow: Vec<String>,
    pub block_exe: Vec<String>,
    pub minutes: i64,
    pub apps: Vec<String>,
    pub mute: bool,
}

/// The saved exams. The document of a template holds the rules; the allowed programs and the
/// sound belong to this application.
pub fn saved(app: &App) -> Result<Vec<ExamTemplate>> {
    let rows = app.db.templates()?.into_iter();
    let exams = rows.filter(|t| t.layer.sticky && t.layer.mode == LayerMode::Allowlist);
    Ok(exams
        .map(|t| ExamTemplate {
            template_id: t.template_id,
            name: t.name,
            allow: t.layer.allow.iter().map(ToString::to_string).collect(),
            block_exe: t.layer.block_exe,
            minutes: t.layer.duration_ms / 60_000,
            apps: t.extra.apps,
            mute: t.extra.mute,
        })
        .collect())
}

pub fn save(app: &App, name: &str, args: &ExamArgs) -> Result<Uuid> {
    let apps = args.apps.iter().map(|name| program(name));
    let extra = ExamExtra {
        apps: apps.collect::<Result<_>>()?,
        mute: args.mute,
    };
    templates::store(app, name, &args.layer()?, &extra)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::ACTIVE;
    use crate::testing::TempDir;
    use crate::{org, rooms};
    use linor_core::crypto::KeyPair;
    use linor_core::proto::EventRow;

    fn run(apps: Vec<String>) -> Run {
        Run {
            id: Uuid::new_v4(),
            lesson_id: Uuid::new_v4(),
            started_ms: 0,
            ends_ms: 1_000_000,
            ended_ms: None,
            kept: false,
            apps,
            mute: false,
            before: (WantedLayer::None, false),
            pc_names: BTreeMap::new(),
            wrong: BTreeMap::new(),
            violations: Vec::new(),
            names: BTreeMap::new(),
            gaps: Vec::new(),
            watched_ms: 0,
        }
    }

    #[test]
    fn a_computer_that_is_not_watched_is_noted() {
        let pk = KeyPair::generate().unwrap().public();
        let mut run = run(Vec::new());
        run.pc_names.insert(pk.clone(), "PC-01".into());
        let here = |name: Option<&str>| BTreeMap::from([(pk.clone(), name.map(String::from))]);
        let times = |run: &Run| -> Vec<(i64, Option<i64>)> {
            run.gaps.iter().map(|g| (g.from_ms, g.to_ms)).collect()
        };
        run.look(BTreeMap::new(), 1_000);
        assert_eq!(times(&run), []);
        run.look(here(None), 2_000);
        run.look(here(Some("Ali")), 3_000);
        // The other path of the network.
        run.look(BTreeMap::new(), 4_000);
        run.look(here(Some("Ali")), 9_000);
        assert_eq!(times(&run), []);
        for now in [12_000, 20_000, 30_000, 40_000] {
            run.look(BTreeMap::new(), now);
        }
        assert_eq!(times(&run), [(12_000, None)]);
        assert_eq!(run.gaps[0].name, "Ali");
        run.look(here(None), 50_000);
        assert_eq!(times(&run), [(12_000, Some(50_000))]);
        // This application was gone.
        run.look(BTreeMap::new(), 300_000);
        assert_eq!(times(&run)[1], (50_000, None));
        run.finish();
        assert!(run.gaps[1].to_ms.is_some());
    }

    #[test]
    fn the_log_of_the_computer_fills_the_gap() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
        let room = rooms::create(&app, "R").unwrap();
        let pk = KeyPair::generate().unwrap().public();
        app.db.insert_agent(&pk, room, "PC-01", ACTIVE).unwrap();
        let programs = [
            (500, "early.exe"),
            (1_100, "chrome.exe"),
            (1_200, "Telegram.exe"),
            (1_300, "Telegram.exe"),
            (1_400, "chrome.exe"),
            (2_500, "late.exe"),
        ];
        let events: Vec<EventRow> = (1..)
            .zip(programs)
            .map(|(id, (ts_ms, exe))| EventRow {
                id,
                ts_ms,
                kind: "app".into(),
                host: None,
                detail: Some(serde_json::json!({"exe": exe, "title": "T"}).to_string()),
                student_id: None,
            })
            .collect();
        app.db.add_events(&pk, &events, 6).unwrap();
        let mut run = run(vec!["chrome.exe".into()]);
        run.gaps.push(Gap {
            agent_pk: pk,
            name: "Ali".into(),
            from_ms: 1_000,
            to_ms: Some(2_000),
        });
        let found = unseen(&app, &run).unwrap();
        let found: Vec<_> = found.iter().map(|v| (v.ts_ms, &*v.name, &*v.exe)).collect();
        assert_eq!(found, [(1_200, "Ali", "Telegram.exe")]);
    }
}
