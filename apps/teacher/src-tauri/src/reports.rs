//! Reports about the copied logs (Stage 5.8).

use crate::app::App;
use crate::db::M_LANG;
use crate::error::{AppError, Result};
use linor_core::consts::DEFAULT_LANG;
use linor_core::crypto::Pk;
use linor_core::i18n;
use rusqlite::{params, Row};
use rust_xlsxwriter::{Format, Workbook, Worksheet, XlsxError};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use uuid::Uuid;

/// Rows that a page shows; a file holds up to `FILE_ROWS`.
const PAGE_ROWS: usize = 200;
const FILE_ROWS: usize = 100_000;
const LESSON_SITES: usize = 5;
/// Longer pauses between two windows count as this much (5.8.4).
const APP_MAX_MS: i64 = 300_000;
const MINUTE_MS: i64 = 60_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportFilter {
    pub room_id: Uuid,
    pub agent_pk: Option<Pk>,
    /// First moment of the period.
    pub from_ms: Option<i64>,
    /// First moment after the period.
    pub to_ms: Option<i64>,
}

impl ReportFilter {
    /// Values of `?1`–`?4` in `ROWS`.
    fn values(&self) -> (String, Option<&str>, i64, i64) {
        (
            self.room_id.to_string(),
            self.agent_pk.as_ref().map(Pk::as_str),
            self.from_ms.unwrap_or(i64::MIN),
            self.to_ms.unwrap_or(i64::MAX),
        )
    }
}

/// The rows of a filter; the kind is added to it.
const ROWS: &str = "FROM events e JOIN agents a ON a.agent_pk = e.agent_pk
    WHERE e.room_id = ?1 AND (?2 IS NULL OR e.agent_pk = ?2)
    AND e.ts_ms >= ?3 AND e.ts_ms < ?4 AND e.kind";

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sites {
    /// The browsers of all computers have told about pages; otherwise some rows come from DNS
    /// questions.
    pub pages: bool,
    pub rows: Vec<SiteRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlockedRow {
    pub host: String,
    pub pc_name: String,
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppRow {
    pub exe: String,
    pub ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LessonRow {
    pub lesson_id: Uuid,
    pub started_ms: i64,
    /// `None` while the lesson runs or when nobody knows its end.
    pub ended_ms: Option<i64>,
    pub pcs: usize,
    pub sites: Vec<SiteRow>,
    pub blocked: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApplockerRow {
    pub exe: String,
    pub pcs: i64,
    pub count: i64,
    pub last_ms: i64,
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
    limit: usize,
    read: impl FnMut(&Row) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let (room, pc, from, to) = filter.values();
    let limit = i64::try_from(limit).map_err(AppError::internal)?;
    let conn = app.db.read();
    let sql = format!("SELECT {columns} {ROWS} = '{kind}' {tail} LIMIT ?5");
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params![room, pc, from, to, limit], read)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Computer, host and count.
type Hosts = Vec<(String, String, i64)>;

fn hosts(app: &App, filter: &ReportFilter, kind: &str) -> Result<Hosts> {
    let parts = (
        "e.agent_pk, e.host, COUNT(*)",
        kind,
        "AND e.host <> '' GROUP BY e.agent_pk, e.host",
    );
    // Every host counts, only the sites are cut.
    select(app, filter, parts, i32::MAX as usize, |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })
}

/// Pages say more than questions of the DNS, but only a browser with the extension tells them:
/// the source is chosen for every computer. `true`: only pages.
fn visits(app: &App, filter: &ReportFilter) -> Result<(bool, Hosts)> {
    let mut found = hosts(app, filter, "page")?;
    let told: HashSet<String> = found.iter().map(|(pk, ..)| pk.clone()).collect();
    let mut asked = hosts(app, filter, "dns_ok")?;
    asked.retain(|(pk, ..)| !told.contains(pk));
    let pages = asked.is_empty();
    found.append(&mut asked);
    Ok((pages, found))
}

fn top_sites(app: &App, filter: &ReportFilter, limit: usize) -> Result<Sites> {
    let (pages, found) = visits(app, filter)?;
    let found = found.into_iter().map(|(_, host, count)| (host, count));
    Ok(Sites {
        pages,
        rows: grouped(found, limit),
    })
}

fn blocked(app: &App, filter: &ReportFilter, limit: usize) -> Result<Vec<BlockedRow>> {
    let parts = (
        "e.host, a.pc_name, COUNT(*) AS n",
        "dns_block",
        "AND e.host <> '' GROUP BY e.host, e.agent_pk ORDER BY n DESC, e.host, a.pc_name",
    );
    select(app, filter, parts, limit, |r| {
        Ok(BlockedRow {
            host: r.get(0)?,
            pc_name: r.get(1)?,
            count: r.get(2)?,
        })
    })
}

/// The time from a window to the next one belongs to the program of the first (5.8.4).
fn apps(app: &App, filter: &ReportFilter, limit: usize) -> Result<Vec<AppRow>> {
    let (room, pc, from, to) = filter.values();
    let conn = app.db.read();
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT exe, SUM(MIN(next - ts, ?6)) AS ms FROM (
             SELECT lower(CASE WHEN json_valid(e.detail) THEN json_extract(e.detail, '$.exe') END) AS exe, e.ts_ms AS ts,
             LEAD(e.ts_ms) OVER (PARTITION BY e.agent_pk ORDER BY e.ts_ms, e.src_id) AS next
             {ROWS} IN ('app', 'app_end'))
         WHERE next IS NOT NULL AND exe <> ''
         GROUP BY exe HAVING ms > 0 ORDER BY ms DESC, exe LIMIT ?5"
    ))?;
    let limit = i64::try_from(limit).map_err(AppError::internal)?;
    let rows = stmt.query_map(params![room, pc, from, to, limit, APP_MAX_MS], |r| {
        Ok(AppRow {
            exe: r.get(0)?,
            ms: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn applocker(app: &App, filter: &ReportFilter, limit: usize) -> Result<Vec<ApplockerRow>> {
    let parts = (
        "lower(CASE WHEN json_valid(e.detail) THEN json_extract(e.detail, '$.exe') END) AS exe, COUNT(DISTINCT e.agent_pk),
         COUNT(*) AS n, MAX(e.ts_ms)",
        "app_block",
        "AND CASE WHEN json_valid(e.detail) THEN json_extract(e.detail, '$.source') END = 'applocker' AND exe IS NOT NULL
         GROUP BY exe ORDER BY n DESC, exe",
    );
    select(app, filter, parts, limit, |r| {
        Ok(ApplockerRow {
            exe: r.get(0)?,
            pcs: r.get(1)?,
            count: r.get(2)?,
            last_ms: r.get(3)?,
        })
    })
}

/// Lessons that began in the period, newest first.
fn lessons(app: &App, filter: &ReportFilter, limit: usize) -> Result<Vec<LessonRow>> {
    let everything = i32::MAX as usize;
    let mut taken: HashMap<String, HashSet<String>> = HashMap::new();
    let parts = (
        "CASE WHEN json_valid(e.detail) THEN json_extract(e.detail, '$.lesson_id') END, e.agent_pk",
        "lesson_start",
        "",
    );
    // A computer may tell about the lesson a little later than the teacher began it.
    let wide = ReportFilter {
        to_ms: None,
        ..filter.clone()
    };
    let pairs = select(app, &wide, parts, everything, |r| {
        Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?))
    })?;
    for (lesson, pk) in pairs {
        if let Some(lesson) = lesson {
            taken.entry(lesson).or_default().insert(pk);
        }
    }
    let (room, _, from, to) = filter.values();
    let found: Vec<(String, i64, Option<i64>)> = {
        let conn = app.db.read();
        let mut stmt = conn.prepare_cached(
            "SELECT lesson_id, started_ms, ended_ms FROM lessons
             WHERE room_id = ?1 AND started_ms >= ?2 AND started_ms < ?3
             ORDER BY started_ms DESC",
        )?;
        let rows = stmt.query_map(params![room, from, to], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    // The application may have ended without a word; the computers know when the lesson was over.
    let parts = (
        "CASE WHEN json_valid(e.detail) THEN json_extract(e.detail, '$.lesson_id') END AS id, MAX(e.ts_ms)",
        "lesson_end",
        "AND id IS NOT NULL GROUP BY id",
    );
    let ends = select(app, &wide, parts, everything, |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    let ends: HashMap<String, i64> = ends.into_iter().collect();
    let running = app.engine.state().lesson.as_ref().map(|l| l.lesson_id);
    let running = running.map(|id| id.to_string());
    let nobody = HashSet::new();
    let mut out = Vec::new();
    for (id, started_ms, ended_ms) in found {
        let runs = running.as_ref() == Some(&id);
        let known = ends.get(&id).filter(|end| **end > started_ms && !runs);
        let ended_ms = ended_ms.or(known.copied());
        let pcs = taken.get(&id).unwrap_or(&nobody);
        // With a chosen computer only its lessons count.
        if filter.agent_pk.is_some() && pcs.is_empty() {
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
        let own = |rows: Hosts| -> Vec<(String, i64)> {
            let own = rows.into_iter().filter(|(pk, ..)| pcs.contains(pk));
            own.map(|(_, host, count)| (host, count)).collect()
        };
        // Without an end nobody knows how long the lesson was.
        let (mut sites, mut blocks) = (Vec::new(), Vec::new());
        if ended_ms.is_some() || runs {
            sites = own(visits(app, &period)?.1);
            blocks = own(hosts(app, &period, "dns_block")?);
        }
        out.push(LessonRow {
            lesson_id: Uuid::parse_str(&id).map_err(AppError::internal)?,
            started_ms,
            ended_ms,
            pcs: pcs.len(),
            sites: grouped(sites, LESSON_SITES),
            blocked: blocks.iter().map(|(_, count)| count).sum(),
        });
    }
    Ok(out)
}

// ---- commands ----

/// Every look is written to the audit (5.8.1).
fn audited(app: &App, action: &str, report: &str, filter: &ReportFilter) -> Result<()> {
    let target = match &filter.agent_pk {
        Some(pk) => pk.to_string(),
        None => filter.room_id.to_string(),
    };
    let mut detail = serde_json::to_value(filter)?;
    detail["report"] = report.into();
    app.db
        .audit(action, Some(&target), Some(&detail.to_string()))?;
    Ok(())
}

macro_rules! report {
    ($command:ident, $name:literal, $make:ident, $row:ty) => {
        pub fn $command(app: &App, filter: &ReportFilter) -> Result<$row> {
            audited(app, "logs_view", $name, filter)?;
            $make(app, filter, PAGE_ROWS)
        }
    };
}
report!(report_top_sites, "top_sites", top_sites, Sites);
report!(report_blocked, "blocked", blocked, Vec<BlockedRow>);
report!(report_apps, "apps", apps, Vec<AppRow>);
report!(report_lessons, "lessons", lessons, Vec<LessonRow>);
report!(report_applocker, "applocker", applocker, Vec<ApplockerRow>);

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

/// Writes all reports to one file. `tz_offset_min`: minutes from UTC to the local time.
pub fn export(app: &App, filter: &ReportFilter, tz_offset_min: i32, path: &Path) -> Result<()> {
    audited(app, "report_export", "all", filter)?;
    let lang = app.db.meta(M_LANG)?;
    let lang = lang.as_deref().unwrap_or(DEFAULT_LANG);
    let t = |key: &str| i18n::t(lang, &format!("report.{key}"), &[]);
    let time = |ms: i64| local_time(ms, tz_offset_min);
    let mut book = Workbook::new();

    let sites = top_sites(app, filter, FILE_ROWS)?;
    let rows = sites.rows.into_iter();
    let rows = rows.map(|r| [Cell::Text(r.site), number(r.count)]);
    let head = [t("site"), t("visits")];
    sheet(&mut book, &t("top_sites"), head, [40.0, 14.0], rows)?;

    let rows = blocked(app, filter, FILE_ROWS)?.into_iter();
    let rows = rows.map(|r| [Cell::Text(r.host), Cell::Text(r.pc_name), number(r.count)]);
    let head = [t("site"), t("pc"), t("attempts")];
    sheet(&mut book, &t("blocked"), head, [40.0, 20.0, 14.0], rows)?;

    let rows = apps(app, filter, FILE_ROWS)?.into_iter();
    let rows = rows.map(|r| [Cell::Text(r.exe), minutes(r.ms)]);
    let head = [t("program"), t("minutes")];
    sheet(&mut book, &t("apps"), head, [40.0, 14.0], rows)?;

    let mut list = lessons(app, filter, FILE_ROWS)?;
    list.reverse();
    let rows = list.into_iter().map(|r| {
        let sites: Vec<String> = r
            .sites
            .into_iter()
            .map(|s| format!("{} ({})", s.site, s.count))
            .collect();
        [
            time(r.started_ms),
            r.ended_ms
                .map_or(Cell::Empty, |end| minutes(end - r.started_ms)),
            number(i64::try_from(r.pcs).unwrap_or(i64::MAX)),
            Cell::Text(sites.join(", ")),
            number(r.blocked),
        ]
    });
    let head = [
        t("began"),
        t("minutes"),
        t("pcs"),
        t("top_sites"),
        t("blocks"),
    ];
    let widths = [18.0, 14.0, 14.0, 70.0, 14.0];
    sheet(&mut book, &t("lessons"), head, widths, rows)?;

    let rows = applocker(app, filter, FILE_ROWS)?.into_iter();
    let rows = rows.map(|r| {
        [
            Cell::Text(r.exe),
            number(r.pcs),
            number(r.count),
            time(r.last_ms),
        ]
    });
    let head = [t("program"), t("pcs"), t("attempts"), t("last")];
    let widths = [60.0, 14.0, 14.0, 18.0];
    sheet(&mut book, &t("applocker"), head, widths, rows)?;

    book.save(path)?;
    Ok(())
}
