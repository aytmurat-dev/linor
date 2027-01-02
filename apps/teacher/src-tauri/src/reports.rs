//! Reports about the copied logs (Stage 5.8).

use crate::app::App;
use crate::db::M_LANG;
use crate::engine::natural_cmp;
use crate::error::{AppError, Result};
use crate::rooms;
use linor_core::consts::DEFAULT_LANG;
use linor_core::crypto::Pk;
use linor_core::i18n;
use rusqlite::{params, Row};
use rust_xlsxwriter::{Format, Workbook, Worksheet, XlsxError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use uuid::Uuid;

/// Rows that a page shows; a file holds up to `FILE_ROWS`.
const PAGE_ROWS: usize = 200;
const FILE_ROWS: usize = 100_000;
const LESSON_SITES: usize = 5;
/// Longer pauses between two windows count as this much (5.8.4).
const APP_MAX_MS: i64 = 300_000;
const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 86_400_000;
/// Sittings of a whole room in one day have to fit.
const SITTINGS: usize = 1_000;
/// What a page shows of one sitting.
const SITTING_ACTS: usize = 500;
/// The same attempt after a longer pause is another one.
const ATTEMPT_MS: i64 = 3 * MINUTE_MS;
/// Without anything new for so long somebody has gone. With a name it is said when they do;
/// the pause is for a computer that was just switched off.
const UNSIGNED_PAUSE_MS: i64 = 30 * MINUTE_MS;
const SIGNED_PAUSE_MS: i64 = 180 * MINUTE_MS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportFilter {
    pub room_id: Uuid,
    pub agent_pk: Option<Pk>,
    /// One student, or [`NOBODY`].
    #[serde(default)]
    pub student: Option<String>,
    /// First moment of the period.
    pub from_ms: Option<i64>,
    /// First moment after the period.
    pub to_ms: Option<i64>,
}

/// Instead of a student: what was done without a name.
pub const NOBODY: &str = "";

impl ReportFilter {
    /// Values of `?1`–`?5` in `ROWS` and `OF_STUDENT`.
    fn values(&self) -> (String, Option<&str>, i64, i64, Option<&str>) {
        (
            self.room_id.to_string(),
            self.agent_pk.as_ref().map(Pk::as_str),
            self.from_ms.unwrap_or(i64::MIN),
            self.to_ms.unwrap_or(i64::MAX),
            self.student.as_deref(),
        )
    }
}

/// The rows of a filter; the kind is added to it.
const ROWS: &str = "FROM events e JOIN agents a ON a.agent_pk = e.agent_pk
    WHERE e.room_id = ?1 AND (?2 IS NULL OR e.agent_pk = ?2)
    AND e.ts_ms >= ?3 AND e.ts_ms < ?4";
const OF_STUDENT: &str = "(?5 IS NULL OR COALESCE(student_id, '') = ?5)";

/// A field of the detail; rows of a computer may hold anything.
fn field(name: &str) -> String {
    format!("CASE WHEN json_valid(e.detail) THEN json_extract(e.detail, '$.{name}') END")
}

/// The part of a host name that its owner registers (5.8.3).
pub fn base_domain(host: &str) -> &str {
    const SECOND: [&str; 7] = ["co", "com", "net", "org", "gov", "edu", "ac"];
    if host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[') {
        return host;
    }
    let mut dots = host.rmatch_indices('.').map(|(at, _)| at);
    let (Some(last), Some(second)) = (dots.next(), dots.next()) else {
        return host;
    };
    let three = host.len() - last - 1 == 2 && SECOND.contains(&&host[second + 1..last]);
    let cut = if three { dots.next() } else { Some(second) };
    cut.map_or(host, |at| &host[at + 1..])
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SiteRow {
    pub site: String,
    pub count: i64,
}

/// What one student has of a number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Who {
    /// `None`: nobody has said a name there.
    pub student_id: Option<String>,
    /// `None` with an id: the student was deleted.
    pub name: Option<String>,
    pub class: Option<String>,
    pub pcs: Vec<String>,
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Day {
    /// Its beginning in local time.
    pub day_ms: i64,
    pub value: i64,
}

/// A site or a program with its number: openings, milliseconds or attempts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Top {
    pub name: String,
    pub app: bool,
    /// Why a site is closed (F.4), or the folder of a forbidden program.
    pub note: Option<String>,
    pub value: i64,
    /// Students with a name.
    pub students: usize,
    /// Largest first; empty when one student was asked for.
    pub who: Vec<Who>,
    /// Newest first; only for one student.
    pub days: Vec<Day>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sites {
    /// Computers whose browser does not tell about pages: their numbers come from DNS questions.
    pub no_pages: Vec<String>,
    pub rows: Vec<Top>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LessonRow {
    pub lesson_id: Uuid,
    pub started_ms: i64,
    /// `None` while the lesson runs or when nobody knows its end.
    pub ended_ms: Option<i64>,
    pub running: bool,
    pub class: Option<String>,
    /// Who sat where, also the computers without a name.
    pub who: Vec<Who>,
    pub sites: Vec<SiteRow>,
    pub blocked: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PcCount {
    pub agent_pk: Pk,
    pub pc_name: String,
    pub blocked: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StudentCount {
    pub student_id: Uuid,
    pub name: String,
    pub class: String,
    pub blocked: i64,
}

/// Everybody whose history can be opened, with the number of the blocked attempts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct People {
    pub pcs: Vec<PcCount>,
    pub students: Vec<StudentCount>,
}

/// Something that was done; the same thing again right after it only counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Act {
    pub ts_ms: i64,
    /// The last one of `count`.
    pub last_ms: i64,
    /// Kind of the event; `app_end` is a pause without a name.
    pub kind: String,
    pub name: String,
    /// The path of a page, the title of a window, the rule or the folder of an attempt.
    pub note: String,
    pub count: i64,
}

/// Everything that was open from this moment until the next list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Opened {
    pub ts_ms: i64,
    pub apps: Vec<String>,
    pub sites: Vec<String>,
}

/// One stay of somebody at one computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sitting {
    pub agent_pk: Pk,
    pub pc_name: String,
    pub student_id: Option<String>,
    pub name: Option<String>,
    pub class: Option<String>,
    pub start_ms: i64,
    /// The last thing that is known.
    pub end_ms: i64,
    /// Nobody has said that it is over.
    pub open: bool,
    /// Different sites and programs.
    pub sites: usize,
    pub apps: usize,
    pub blocked: i64,
    /// The first ones, oldest first.
    pub acts: Vec<Act>,
    pub more: bool,
    /// Oldest first; empty from a computer with an older program.
    pub opened: Vec<Opened>,
}

/// Names of the students, also of those who have left.
struct Names(HashMap<String, (String, String)>);

impl Names {
    fn load(app: &App) -> Result<Self> {
        let list = app.db.students()?.into_iter();
        let list = list.map(|s| (s.student_id.to_string(), (s.name, s.class)));
        Ok(Self(list.collect()))
    }

    fn of(&self, id: Option<&String>) -> (Option<String>, Option<String>) {
        let known = id.and_then(|id| self.0.get(id)).cloned();
        known.map_or((None, None), |(name, class)| (Some(name), Some(class)))
    }
}

/// A part of a number: what, where, whose and on which day.
struct Part {
    name: String,
    pk: String,
    pc: String,
    student: Option<String>,
    day: i64,
    value: i64,
    note: Option<String>,
}

fn part(r: &Row) -> rusqlite::Result<Part> {
    Ok(Part {
        name: r.get(0)?,
        pk: r.get(1)?,
        pc: r.get(2)?,
        student: r.get(3)?,
        day: r.get(4)?,
        value: r.get(5)?,
        note: r.get(6)?,
    })
}

/// Counts the rows of one kind by `name`, a column or an expression.
fn parts(
    app: &App,
    filter: &ReportFilter,
    tz_offset_min: i32,
    what: (&str, &str, &str),
) -> Result<Vec<Part>> {
    parts_without(app, filter, tz_offset_min, what, &HashSet::new())
}

/// The same without some computers.
fn parts_without(
    app: &App,
    filter: &ReportFilter,
    tz_offset_min: i32,
    (name, kind, note): (&str, &str, &str),
    skip: &HashSet<String>,
) -> Result<Vec<Part>> {
    let (room, pc, from, to, student) = filter.values();
    let conn = app.db.read();
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {name} AS what, e.agent_pk, a.pc_name, e.student_id,
         (e.ts_ms + ?6) / {DAY_MS} AS day, COUNT(*), MAX({note})
         {ROWS} AND e.kind = '{kind}' AND {OF_STUDENT} AND what <> ''
         AND e.agent_pk NOT IN (SELECT value FROM json_each(?7))
         GROUP BY what, e.agent_pk, e.student_id, day"
    ))?;
    let shift = i64::from(tz_offset_min) * MINUTE_MS;
    let skip = serde_json::to_string(skip)?;
    let rows = stmt.query_map(params![room, pc, from, to, student, shift, skip], part)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Puts the parts together: by name, and inside of it by student or by day.
fn tops(
    app: &App,
    filter: &ReportFilter,
    tz_offset_min: i32,
    parts: impl IntoIterator<Item = (Part, bool)>,
    limit: usize,
) -> Result<Vec<Top>> {
    #[derive(Default)]
    struct Sum {
        value: i64,
        note: Option<String>,
        who: HashMap<Option<String>, (i64, BTreeSet<String>)>,
        days: BTreeMap<i64, i64>,
    }
    let one = filter.student.is_some();
    let mut sums: HashMap<(String, bool), Sum> = HashMap::new();
    for (part, app) in parts {
        let sum = sums.entry((part.name, app)).or_default();
        sum.value += part.value;
        sum.note = part.note.or(sum.note.take());
        if one {
            *sum.days.entry(part.day).or_default() += part.value;
        } else {
            let who = sum.who.entry(part.student).or_default();
            who.0 += part.value;
            who.1.insert(part.pc);
        }
    }
    let mut sums: Vec<_> = sums.into_iter().collect();
    sums.sort_by(|((a, _), x), ((b, _), y)| (y.value, a).cmp(&(x.value, b)));
    sums.truncate(limit);
    let names = Names::load(app)?;
    let shift = i64::from(tz_offset_min) * MINUTE_MS;
    let rows = sums.into_iter().map(|((name, app), sum)| {
        let who = sum.who.into_iter().map(|(student_id, (value, pcs))| {
            let (name, class) = names.of(student_id.as_ref());
            Who {
                student_id,
                name,
                class,
                pcs: pcs.into_iter().collect(),
                value,
            }
        });
        let mut who: Vec<Who> = who.collect();
        who.sort_by(|a, b| (b.value, &a.name).cmp(&(a.value, &b.name)));
        let days = sum.days.into_iter().rev().map(|(day, value)| Day {
            day_ms: day * DAY_MS - shift,
            value,
        });
        Top {
            name,
            app,
            note: sum.note,
            value: sum.value,
            students: who.iter().filter(|w| w.student_id.is_some()).count(),
            who,
            days: days.collect(),
        }
    });
    Ok(rows.collect())
}

fn grouped(hosts: impl IntoIterator<Item = (String, i64)>, limit: usize) -> Vec<SiteRow> {
    let mut sites: HashMap<String, i64> = HashMap::new();
    for (host, count) in hosts {
        *sites.entry(base_domain(&host).to_owned()).or_default() += count;
    }
    let mut rows: Vec<_> = sites
        .into_iter()
        .map(|(site, count)| SiteRow { site, count })
        .collect();
    rows.sort_by(|a, b| (b.count, &a.site).cmp(&(a.count, &b.site)));
    rows.truncate(limit);
    rows
}

/// Runs `SELECT <columns> <ROWS> <kind> <tail>`.
fn select<T>(
    app: &App,
    filter: &ReportFilter,
    (columns, kind, tail): (&str, &str, &str),
    read: impl FnMut(&Row) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let (room, pc, from, to, student) = filter.values();
    let conn = app.db.read();
    let sql = format!("SELECT {columns} {ROWS} AND e.kind {kind} AND {OF_STUDENT} {tail}");
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params![room, pc, from, to, student], read)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Computers whose browser has told about pages. Only the extension does that, so the source is
/// chosen for every computer, whoever sits there.
fn with_pages(app: &App, filter: &ReportFilter) -> Result<HashSet<String>> {
    let anybody = ReportFilter {
        student: None,
        ..filter.clone()
    };
    let list = select(
        app,
        &anybody,
        ("DISTINCT e.agent_pk", "= 'page'", ""),
        |r| r.get(0),
    )?;
    Ok(list.into_iter().collect())
}

/// Pages say more than questions of the DNS.
fn visits(
    app: &App,
    filter: &ReportFilter,
    tz_offset_min: i32,
) -> Result<(Vec<String>, Vec<Part>)> {
    let told = with_pages(app, filter)?;
    let mut found = parts(app, filter, tz_offset_min, ("e.host", "page", "NULL"))?;
    let what = ("e.host", "dns_ok", "NULL");
    let mut asked = parts_without(app, filter, tz_offset_min, what, &told)?;
    let mut no_pages: Vec<String> = asked.iter().map(|p| p.pc.clone()).collect();
    no_pages.sort_by(|a, b| natural_cmp(a, b));
    no_pages.dedup();
    found.append(&mut asked);
    Ok((no_pages, found))
}

fn sites(app: &App, filter: &ReportFilter, tz_offset_min: i32, limit: usize) -> Result<Sites> {
    let (no_pages, found) = visits(app, filter, tz_offset_min)?;
    let found = found.into_iter().map(|p| (by_domain(p), false));
    Ok(Sites {
        no_pages,
        rows: tops(app, filter, tz_offset_min, found, limit)?,
    })
}

fn by_domain(part: Part) -> Part {
    Part {
        name: base_domain(&part.name).to_owned(),
        ..part
    }
}

/// Closed sites, and programs that were not let run or were ended.
fn blocked(app: &App, filter: &ReportFilter, tz_offset_min: i32, limit: usize) -> Result<Vec<Top>> {
    let (exe, rule) = (format!("lower({})", field("exe")), field("rule"));
    let sites = parts(app, filter, tz_offset_min, ("e.host", "dns_block", &rule))?.into_iter();
    let programs = parts(app, filter, tz_offset_min, (&exe, "app_block", "NULL"))?.into_iter();
    let programs = programs.map(|p| {
        let (folder, name) = split_path(&p.name);
        let (note, name) = (folder.map(str::to_owned), name.to_owned());
        (Part { name, note, ..p }, true)
    });
    let found = sites.map(|p| (by_domain(p), false)).chain(programs);
    tops(app, filter, tz_offset_min, found, limit)
}

/// Folder and file name.
fn split_path(path: &str) -> (Option<&str>, &str) {
    match path.rsplit_once('\\') {
        Some((folder, name)) => (Some(folder), name),
        None => (None, path),
    }
}

/// The time from a window to the next one belongs to the program of the first (5.8.4), and to
/// the student who sat there then.
fn apps(app: &App, filter: &ReportFilter, tz_offset_min: i32, limit: usize) -> Result<Vec<Top>> {
    let (room, pc, from, to, student) = filter.values();
    let shift = i64::from(tz_offset_min) * MINUTE_MS;
    let found: Vec<Part> = {
        let conn = app.db.read();
        let exe = field("exe");
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT exe, agent_pk, pc_name, student_id, (ts + ?6) / {DAY_MS} AS day,
             SUM(MIN(next - ts, {APP_MAX_MS})) AS ms, NULL FROM (
                 SELECT lower({exe}) AS exe, e.agent_pk, a.pc_name, e.student_id, e.ts_ms AS ts,
                 LEAD(e.ts_ms) OVER (PARTITION BY e.agent_pk ORDER BY e.ts_ms, e.src_id) AS next
                 {ROWS} AND e.kind IN ('app', 'app_end'))
             WHERE next IS NOT NULL AND exe <> '' AND {OF_STUDENT}
             GROUP BY exe, agent_pk, student_id, day HAVING ms > 0"
        ))?;
        let rows = stmt.query_map(params![room, pc, from, to, student, shift], part)?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let found = found.into_iter().map(|p| (p, true));
    tops(app, filter, tz_offset_min, found, limit)
}

/// The students of the room and everybody who was there in the period.
fn people(app: &App, filter: &ReportFilter) -> Result<People> {
    let everybody = ReportFilter {
        agent_pk: None,
        student: None,
        ..filter.clone()
    };
    let columns = "e.agent_pk, e.student_id, SUM(e.kind IN ('dns_block', 'app_block'))";
    let groups = "GROUP BY e.agent_pk, e.student_id";
    let found = select(app, &everybody, (columns, "<> ''", groups), |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })?;
    let (mut pcs, mut students) = (HashMap::new(), HashMap::new());
    for (pk, student, n) in found {
        let (pk, student, n): (String, Option<String>, i64) = (pk, student, n);
        *pcs.entry(pk).or_insert(0) += n;
        if let Some(id) = student {
            *students.entry(id).or_insert(0) += n;
        }
    }
    let classes = rooms::classes(app, filter.room_id)?;
    let here = |class: &String| classes.is_empty() || classes.contains(class);
    let list = app.db.students()?.into_iter().filter_map(|s| {
        let seen = students.get(&s.student_id.to_string()).copied();
        let shown = seen.is_some() || (s.active && here(&s.class));
        shown.then(|| StudentCount {
            student_id: s.student_id,
            name: s.name,
            class: s.class,
            blocked: seen.unwrap_or(0),
        })
    });
    let students = list.collect();
    let all = app.db.journal_pcs(filter.room_id)?.into_iter();
    let pcs = all.map(|pc| PcCount {
        blocked: pcs.get(pc.agent_pk.as_str()).copied().unwrap_or(0),
        agent_pk: pc.agent_pk,
        pc_name: pc.pc_name,
    });
    Ok(People {
        pcs: pcs.collect(),
        students,
    })
}

/// What the detail of an event may hold.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Detail {
    exe: String,
    title: String,
    path: String,
    rule: String,
    /// The page loaded in a tab that was not in front.
    behind: bool,
    apps: Vec<String>,
    sites: Vec<String>,
}

/// A sitting that is being read.
struct Reading {
    pk: String,
    sitting: Sitting,
    sites: HashSet<String>,
    apps: HashSet<String>,
}

/// Who sat at the computers and what they did there, newest first. A sitting begins when somebody
/// says a name or, without a name, uses the computer.
fn sittings(app: &App, filter: &ReportFilter, limit: usize) -> Result<Vec<Sitting>> {
    let told = serde_json::to_string(&with_pages(app, filter)?)?;
    let names = Names::load(app)?;
    let mut done: Vec<Sitting> = Vec::new();
    let mut now: Option<Reading> = None;
    let mut read = |r: &Row| -> rusqlite::Result<()> {
        let (pk, kind): (String, String) = (r.get(0)?, r.get(4)?);
        let (student, ts): (Option<String>, i64) = (r.get(2)?, r.get(3)?);
        let student_known = student.is_some();
        let pause = match &student {
            Some(_) => SIGNED_PAUSE_MS,
            None => UNSIGNED_PAUSE_MS,
        };
        let goes_on = now.as_ref().is_some_and(|n| {
            let s = &n.sitting;
            let same = n.pk == pk && s.student_id == student;
            same && s.open && ts - s.end_ms <= pause && kind != "login"
        });
        if !goes_on {
            let begins = match kind.as_str() {
                "logout" | "app_end" | "open" => false,
                "login" | "page" | "app" | "app_block" => true,
                _ => student.is_some(),
            };
            if !begins {
                return Ok(());
            }
            let Ok(agent_pk) = Pk::new(&pk) else {
                return Ok(());
            };
            let (name, class) = names.of(student.as_ref());
            let next = Reading {
                pk,
                sitting: Sitting {
                    agent_pk,
                    pc_name: r.get(1)?,
                    student_id: student,
                    name,
                    class,
                    start_ms: ts,
                    end_ms: ts,
                    open: true,
                    sites: 0,
                    apps: 0,
                    blocked: 0,
                    acts: Vec::new(),
                    more: false,
                    opened: Vec::new(),
                },
                sites: HashSet::new(),
                apps: HashSet::new(),
            };
            done.extend(now.replace(next).and_then(finished));
        }
        let Some(Reading {
            sitting,
            sites,
            apps,
            ..
        }) = now.as_mut()
        else {
            return Ok(());
        };
        // Nor do these questions keep a nameless sitting alive, or what is left open.
        if student_known || !(kind.starts_with("dns_") || kind == "open") {
            sitting.end_ms = ts;
        }
        let host: String = r.get::<_, Option<String>>(5)?.unwrap_or_default();
        let detail: Option<String> = r.get(6)?;
        let detail: Detail = detail
            .and_then(|d| serde_json::from_str(&d).ok())
            .unwrap_or_default();
        let (name, note) = match kind.as_str() {
            "logout" => {
                sitting.open = false;
                return Ok(());
            }
            "open" => {
                let last = sitting.opened.last();
                let same = |o: &Opened| o.apps == detail.apps && o.sites == detail.sites;
                if !last.is_some_and(same) && sitting.opened.len() < SITTING_ACTS {
                    sitting.opened.push(Opened {
                        ts_ms: ts,
                        apps: detail.apps,
                        sites: detail.sites,
                    });
                }
                return Ok(());
            }
            "page" => {
                sites.insert(base_domain(&host).to_owned());
                if detail.behind {
                    return Ok(());
                }
                (host, detail.path.trim_end_matches('/').to_owned())
            }
            "dns_ok" => {
                let site = base_domain(&host).to_owned();
                sites.insert(site.clone());
                (site, String::new())
            }
            "app" => {
                apps.insert(detail.exe.to_lowercase());
                (detail.exe, detail.title)
            }
            "app_end" => Default::default(),
            "dns_block" => (host, detail.rule),
            "app_block" => {
                let (folder, name) = split_path(&detail.exe);
                (name.to_owned(), folder.unwrap_or_default().to_owned())
            }
            _ => return Ok(()),
        };
        let attempt = kind.ends_with("_block");
        if attempt {
            sitting.blocked += 1;
        }
        let full = sitting.acts.len() == SITTING_ACTS;
        let again = |last: &Act| {
            let same = last.kind == kind && last.name == name && last.note == note;
            same && (!attempt || ts - last.last_ms < ATTEMPT_MS)
        };
        match sitting.acts.last_mut() {
            Some(last) if again(last) => {
                last.count += 1;
                last.last_ms = ts;
            }
            _ if full => sitting.more = true,
            _ => sitting.acts.push(Act {
                ts_ms: ts,
                last_ms: ts,
                kind,
                name,
                note,
                count: 1,
            }),
        }
        Ok(())
    };
    {
        let (room, pc, from, to, student) = filter.values();
        let conn = app.db.read();
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT e.agent_pk, a.pc_name, e.student_id, e.ts_ms, e.kind, e.host, e.detail
             {ROWS} AND e.kind IN ('login', 'logout', 'page', 'dns_ok', 'dns_block', 'app',
             'app_end', 'app_block', 'open') AND {OF_STUDENT}
             AND (e.kind <> 'dns_ok' OR e.agent_pk NOT IN (SELECT value FROM json_each(?6)))
             ORDER BY e.agent_pk, e.ts_ms, e.src_id"
        ))?;
        let mut rows = stmt.query(params![room, pc, from, to, student, told])?;
        while let Some(row) = rows.next()? {
            read(row)?;
        }
    }
    done.extend(now.and_then(finished));
    done.sort_by(|a, b| (b.start_ms, &a.pc_name).cmp(&(a.start_ms, &b.pc_name)));
    done.truncate(limit);
    Ok(done)
}

/// Somebody without a name who only touched the mouse has not sat there.
fn finished(read: Reading) -> Option<Sitting> {
    let sitting = Sitting {
        sites: read.sites.len(),
        apps: read.apps.len(),
        ..read.sitting
    };
    let long = sitting.end_ms - sitting.start_ms >= MINUTE_MS;
    let shown = sitting.student_id.is_some() || long || sitting.sites > 0 || sitting.blocked > 0;
    shown.then_some(sitting)
}

/// Lessons that began in the period, newest first.
pub fn lessons(app: &App, filter: &ReportFilter, limit: usize) -> Result<Vec<LessonRow>> {
    // A computer may tell about the lesson a little later than the teacher began it. The events
    // of the lesson have a student only when somebody sat there before it.
    let wide = ReportFilter {
        to_ms: None,
        student: None,
        ..filter.clone()
    };
    let lesson_id = field("lesson_id");
    let columns = format!("{lesson_id}, e.agent_pk, a.pc_name");
    let pairs = select(app, &wide, (&columns, "= 'lesson_start'", ""), |r| {
        Ok((r.get::<_, Option<String>>(0)?, (r.get(1)?, r.get(2)?)))
    })?;
    let mut taken: HashMap<String, BTreeMap<String, String>> = HashMap::new();
    for (lesson, (pk, pc)) in pairs {
        if let Some(lesson) = lesson {
            taken.entry(lesson).or_default().insert(pk, pc);
        }
    }
    let (room, _, from, to, _) = filter.values();
    let period = "l.room_id = ?1 AND l.started_ms >= ?2 AND l.started_ms < ?3";
    let found: Vec<(String, i64, Option<i64>, Option<String>)> = {
        let conn = app.db.read();
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT lesson_id, started_ms, ended_ms, class FROM lessons l
             WHERE {period} ORDER BY started_ms DESC"
        ))?;
        let rows = stmt.query_map(params![room, from, to], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    // Students at a computer; those whom the teacher has only marked sat nowhere.
    let mut sat: HashMap<String, Vec<(String, String)>> = HashMap::new();
    {
        let conn = app.db.read();
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT t.lesson_id, t.student_id, t.agent_pk FROM attendance t
             JOIN lessons l ON l.lesson_id = t.lesson_id
             WHERE {period} AND t.present = 1 AND t.agent_pk <> ''"
        ))?;
        let rows = stmt.query_map(params![room, from, to], |r| {
            Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?)))
        })?;
        for row in rows {
            let (lesson, who) = row?;
            sat.entry(lesson).or_default().push(who);
        }
    }
    // The application may have ended without a word; the computers know when the lesson was over.
    let columns = format!("{lesson_id} AS id, MAX(e.ts_ms)");
    let groups = "AND id IS NOT NULL GROUP BY id";
    let ends = select(app, &wide, (&columns, "= 'lesson_end'", groups), |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    let ends: HashMap<String, i64> = ends.into_iter().collect();
    let running = app.engine.state().lesson.as_ref().map(|l| l.lesson_id);
    let running = running.map(|id| id.to_string());
    let names = Names::load(app)?;
    let mut out = Vec::new();
    for (id, started_ms, ended_ms, class) in found {
        let runs = running.as_ref() == Some(&id);
        let known = ends.get(&id).filter(|end| **end > started_ms && !runs);
        let ended_ms = ended_ms.or(known.copied());
        let pcs = taken.remove(&id).unwrap_or_default();
        let mut who: Vec<Who> = Vec::new();
        let mut named = HashSet::new();
        for (student, pk) in sat.remove(&id).unwrap_or_default() {
            let Some(pc) = pcs.get(&pk) else {
                continue;
            };
            named.insert(pk);
            let (name, class) = names.of(Some(&student));
            who.push(Who {
                student_id: Some(student),
                name,
                class,
                pcs: vec![pc.clone()],
                value: 0,
            });
        }
        let nameless = pcs.iter().filter(|(pk, _)| !named.contains(*pk));
        who.extend(nameless.map(|(_, pc)| Who {
            student_id: None,
            name: None,
            class: None,
            pcs: vec![pc.clone()],
            value: 0,
        }));
        who.sort_by(|a, b| natural_cmp(&a.pcs[0], &b.pcs[0]));
        if let Some(one) = &filter.student {
            who.retain(|w| w.student_id.as_deref().unwrap_or(NOBODY) == one);
        }
        // With a chosen computer or student only their lessons count.
        let chosen = filter.agent_pk.is_some() || filter.student.is_some();
        if chosen && who.is_empty() {
            continue;
        }
        if out.len() == limit {
            break;
        }
        let period = ReportFilter {
            from_ms: Some(started_ms),
            to_ms: ended_ms,
            ..filter.clone()
        };
        // Computers of the room that were not in the lesson do not count.
        let own = |rows: Vec<Part>| -> Vec<(String, i64)> {
            let own = rows.into_iter().filter(|p| pcs.contains_key(&p.pk));
            own.map(|p| (p.name, p.value)).collect()
        };
        // Without an end nobody knows how long the lesson was.
        let (mut sites, mut blocks) = (Vec::new(), Vec::new());
        if ended_ms.is_some() || runs {
            let exe = field("exe");
            sites = own(visits(app, &period, 0)?.1);
            blocks = own(parts(app, &period, 0, ("e.host", "dns_block", "NULL"))?);
            blocks.append(&mut own(parts(
                app,
                &period,
                0,
                (&exe, "app_block", "NULL"),
            )?));
        }
        out.push(LessonRow {
            lesson_id: Uuid::parse_str(&id).map_err(AppError::internal)?,
            started_ms,
            ended_ms,
            running: runs,
            class,
            who,
            sites: grouped(sites, LESSON_SITES),
            blocked: blocks.iter().map(|(_, count)| count).sum(),
        });
    }
    Ok(out)
}

// ---- commands ----

/// Every look is written to the audit (5.8.1).
fn audited(app: &App, action: &str, report: &str, filter: &ReportFilter) -> Result<()> {
    let student = filter.student.as_ref().filter(|s| *s != NOBODY);
    let target = match (student, &filter.agent_pk) {
        (Some(student), _) => student.clone(),
        (None, Some(pk)) => pk.to_string(),
        (None, None) => filter.room_id.to_string(),
    };
    let mut detail = serde_json::to_value(filter)?;
    detail["report"] = report.into();
    app.db
        .audit(action, Some(&target), Some(&detail.to_string()))?;
    Ok(())
}

pub fn report_people(app: &App, filter: &ReportFilter) -> Result<People> {
    audited(app, "logs_view", "people", filter)?;
    people(app, filter)
}

pub fn report_sittings(app: &App, filter: &ReportFilter) -> Result<Vec<Sitting>> {
    audited(app, "logs_view", "sittings", filter)?;
    sittings(app, filter, SITTINGS)
}

pub fn report_sites(app: &App, filter: &ReportFilter, tz_offset_min: i32) -> Result<Sites> {
    audited(app, "logs_view", "top_sites", filter)?;
    sites(app, filter, tz_offset_min, PAGE_ROWS)
}

pub fn report_blocked(app: &App, filter: &ReportFilter, tz_offset_min: i32) -> Result<Vec<Top>> {
    audited(app, "logs_view", "blocked", filter)?;
    blocked(app, filter, tz_offset_min, PAGE_ROWS)
}

pub fn report_apps(app: &App, filter: &ReportFilter, tz_offset_min: i32) -> Result<Vec<Top>> {
    audited(app, "logs_view", "apps", filter)?;
    apps(app, filter, tz_offset_min, PAGE_ROWS)
}

// ---- export ----

impl From<XlsxError> for AppError {
    fn from(e: XlsxError) -> Self {
        match e {
            XlsxError::IoError(e) => Self::file(e),
            e => Self::internal(e),
        }
    }
}

pub enum Cell {
    Text(String),
    Number(f64),
    /// Local time as Excel counts it: days since the end of 1899.
    Time(f64),
    Empty,
}

#[allow(clippy::cast_precision_loss)]
pub fn number(n: i64) -> Cell {
    Cell::Number(n as f64)
}

#[allow(clippy::cast_precision_loss)]
pub fn local_time(ms: i64, tz_offset_min: i32) -> Cell {
    let local = ms + i64::from(tz_offset_min) * MINUTE_MS;
    Cell::Time(local as f64 / 86_400_000.0 + 25_569.0)
}

#[allow(clippy::cast_precision_loss)]
fn minutes(ms: i64) -> Cell {
    Cell::Number((ms as f64 / MINUTE_MS as f64 * 10.0).round() / 10.0)
}

/// `head`, `widths` and every row have the same length.
pub fn sheet(
    book: &mut Workbook,
    name: &str,
    head: impl IntoIterator<Item = String>,
    widths: impl IntoIterator<Item = f64>,
    rows: impl IntoIterator<Item = impl IntoIterator<Item = Cell>>,
) -> Result<()> {
    let bold = Format::new().set_bold();
    let time = Format::new().set_num_format("dd.mm.yyyy hh:mm");
    let page: &mut Worksheet = book.add_worksheet();
    page.set_name(name)?;
    page.set_freeze_panes(1, 0)?;
    for (col, (text, width)) in (0u16..).zip(head.into_iter().zip(widths)) {
        page.write_string_with_format(0, col, text, &bold)?;
        page.set_column_width(col, width)?;
    }
    for (row, cells) in (1u32..).zip(rows) {
        for (col, cell) in (0u16..).zip(cells) {
            match cell {
                Cell::Text(text) => page.write_string(row, col, text)?,
                Cell::Number(n) => page.write_number(row, col, n)?,
                Cell::Time(t) => page.write_number_with_format(row, col, t, &time)?,
                Cell::Empty => continue,
            };
        }
    }
    Ok(())
}

/// Why a site is closed, as the page says it (`reasonText`).
fn reason(lang: &str, rule: &str) -> String {
    let (code, name) = rule.split_once(':').unwrap_or((rule, ""));
    let key = format!("reason.{code}");
    match i18n::t(lang, &key, &[("name", name)]) {
        text if text == key => rule.to_owned(),
        text => text,
    }
}

/// Writes all reports to one file. `tz_offset_min`: minutes from UTC to the local time.
pub fn export(app: &App, filter: &ReportFilter, tz_offset_min: i32, path: &Path) -> Result<()> {
    audited(app, "report_export", "all", filter)?;
    let lang = app.db.meta(M_LANG)?;
    let lang = lang.as_deref().unwrap_or(DEFAULT_LANG);
    let t = |key: &str| i18n::t(lang, &format!("history.{key}"), &[]);
    let time = |ms: i64| local_time(ms, tz_offset_min);
    let count = |n: usize| number(i64::try_from(n).unwrap_or(i64::MAX));
    let name = |id: &Option<String>, name: Option<String>| {
        let nobody = if id.is_some() { "gone" } else { "unsigned" };
        Cell::Text(name.unwrap_or_else(|| t(nobody)))
    };
    let class = |class: Option<String>| class.map_or(Cell::Empty, Cell::Text);
    let mut book = Workbook::new();

    let rows = sittings(app, filter, FILE_ROWS)?.into_iter().map(|s| {
        [
            Cell::Text(s.pc_name),
            name(&s.student_id, s.name),
            class(s.class),
            time(s.start_ms),
            minutes(s.end_ms - s.start_ms),
            count(s.sites),
            count(s.apps),
            number(s.blocked),
        ]
    });
    let head = [
        "pc", "student", "class", "began", "minutes", "sites", "apps", "blocked",
    ];
    let widths = [20.0, 32.0, 10.0, 18.0, 12.0, 12.0, 12.0, 14.0];
    sheet(&mut book, &t("sittings"), head.map(t), widths, rows)?;

    // With one student there is nobody to count.
    let rows = sites(app, filter, tz_offset_min, FILE_ROWS)?.rows;
    let rows = rows.into_iter();
    let rows = rows.map(|r| [Cell::Text(r.name), number(r.value), count(r.students)]);
    let head = ["site", "opened", "students"];
    sheet(
        &mut book,
        &t("sites"),
        head.map(t),
        [40.0, 14.0, 14.0],
        rows,
    )?;

    let rows = apps(app, filter, tz_offset_min, FILE_ROWS)?.into_iter();
    let rows = rows.map(|r| [Cell::Text(r.name), minutes(r.value), count(r.students)]);
    let head = ["program", "minutes", "students"];
    sheet(&mut book, &t("apps"), head.map(t), [40.0, 14.0, 14.0], rows)?;

    // A row for everybody who tried.
    let mut rows = Vec::new();
    for top in blocked(app, filter, tz_offset_min, FILE_ROWS)? {
        let why = match top.note {
            Some(rule) if !top.app => reason(lang, &rule),
            note => note.unwrap_or_default(),
        };
        let what = || [Cell::Text(top.name.clone()), Cell::Text(why.clone())];
        if filter.student.is_some() {
            let [name, why] = what();
            rows.push([name, why, Cell::Empty, Cell::Empty, number(top.value)]);
        }
        for who in top.who {
            let [item, why] = what();
            let pcs = Cell::Text(who.pcs.join(", "));
            let student = name(&who.student_id, who.name);
            rows.push([item, why, student, pcs, number(who.value)]);
        }
    }
    let head = ["item", "why", "student", "pc", "attempts"];
    let widths = [40.0, 40.0, 32.0, 20.0, 14.0];
    sheet(&mut book, &t("blocked_all"), head.map(t), widths, rows)?;

    let rows = lessons(app, filter, FILE_ROWS)?.into_iter().map(|r| {
        let sites = r.sites.iter();
        let sites: Vec<String> = sites.map(|s| format!("{} ({})", s.site, s.count)).collect();
        [
            time(r.started_ms),
            class(r.class),
            r.ended_ms
                .map_or(Cell::Empty, |end| minutes(end - r.started_ms)),
            count(r.who.iter().filter(|w| w.student_id.is_some()).count()),
            Cell::Text(sites.join(", ")),
            number(r.blocked),
        ]
    });
    let head = [
        "began",
        "class",
        "minutes",
        "students",
        "top_sites",
        "blocked",
    ];
    let widths = [18.0, 10.0, 12.0, 14.0, 70.0, 14.0];
    sheet(&mut book, &t("lessons"), head.map(t), widths, rows)?;

    book.save(path)?;
    Ok(())
}
