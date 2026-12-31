//! Search and download of programs by their name with `winget` (10.6).
//!
//! `winget` prints a table and no JSON, in the language of Windows: only the places of the columns
//! are used, never the words of its heading.

use crate::app::App;
use crate::error::{AppError, Result};
use crate::soft::{self, About, Item};
use linor_core::consts::{SOFT_ARGS_MAX, SOFT_STEPS_MAX};
use linor_core::soft::{quiet_install, valid_args, valid_sha256, InstallerKind};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;
use uuid::Uuid;
use yaml_rust2::{Yaml, YamlLoader};

/// The first search also loads the list of all programs.
const SEARCH_WAIT: Duration = Duration::from_secs(90);
const SOURCE_WAIT: Duration = Duration::from_secs(180);
const DOWNLOAD_WAIT: Duration = Duration::from_secs(60 * 60);
const FOUND_MAX: &str = "20";
const QUERY_MAX: usize = 100;
/// Packages that need packages that need packages.
const DEPTH_MAX: usize = 3;
const MANIFEST_MAX: u64 = 4 << 20;
const NOT_FOUND: i32 = -1_978_335_212;
const NO_INSTALLER: i32 = -1_978_335_216;
/// The only repository: its packages are looked at by people of Microsoft.
const SOURCE: [&str; 4] = [
    "--source",
    "winget",
    "--accept-source-agreements",
    "--disable-interactivity",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    pub name: String,
    pub winget_id: String,
    pub version: String,
}

/// Identifiers go into a command line, so they have only the letters that `winget` allows.
pub fn valid_id(id: &str) -> bool {
    let good = |c: char| c.is_alphanumeric() || "._-+".contains(c);
    !id.is_empty() && id.len() <= 128 && !id.starts_with('-') && id.chars().all(good)
}

// ---- the table ----

/// Letters of East Asia and pictures take two places.
fn width(c: char) -> usize {
    let wide = [
        '\u{1100}'..='\u{115f}',
        '\u{2e80}'..='\u{a4cf}',
        '\u{ac00}'..='\u{d7a3}',
        '\u{f900}'..='\u{faff}',
        '\u{fe30}'..='\u{fe6f}',
        '\u{ff00}'..='\u{ff60}',
        '\u{ffe0}'..='\u{ffe6}',
        '\u{1f300}'..='\u{1faff}',
        '\u{20000}'..='\u{3fffd}',
    ];
    1 + usize::from(wide.iter().any(|range| range.contains(&c)))
}

/// The line on its places; the second place of a wide letter is empty.
fn places(line: &str) -> Vec<Option<char>> {
    let mut places = Vec::new();
    for c in line.chars() {
        places.push(Some(c));
        places.resize(places.len() + width(c) - 1, None);
    }
    places
}

/// Rows of the answer to `winget search`.
fn read_table(text: &str) -> Vec<Found> {
    // What came before the last return of the carriage was a sign of waiting.
    let line = |l: &str| {
        l.trim_end()
            .rsplit('\r')
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    let lines: Vec<String> = text.split('\n').map(line).collect();
    let is_rule = |l: &String| l.len() > 10 && l.chars().all(|c| c == '-');
    let Some(rule) = lines.iter().position(is_rule).filter(|at| *at > 0) else {
        return Vec::new();
    };
    let heading = places(&lines[rule - 1]);
    // The line about more results has no row before it that ends the table.
    let rows = lines[rule + 1..]
        .iter()
        .take_while(|l| !l.is_empty() && !l.starts_with('<'));
    let rows: Vec<_> = rows.map(|l| places(l)).collect();
    let free = |row: &[Option<char>], at: usize| row.get(at).is_none_or(|c| *c == Some(' '));
    // A column begins at a word of the heading, where every row has a gap before.
    let begins = (0..heading.len()).filter(|&at| {
        !free(&heading, at)
            && (at == 0 || (free(&heading, at - 1) && rows.iter().all(|row| free(row, at - 1))))
    });
    let mut begins: Vec<usize> = begins.collect();
    begins.push(usize::MAX);
    if begins.len() < 4 {
        return Vec::new();
    }
    let cell = |row: &[Option<char>], n: usize| -> String {
        let (from, to) = (begins[n].min(row.len()), begins[n + 1].min(row.len()));
        let text: String = row[from..to].iter().flatten().collect();
        text.trim().to_owned()
    };
    let found = rows.iter().map(|row| Found {
        name: cell(row, 0),
        winget_id: cell(row, 1),
        version: cell(row, 2),
    });
    // A long name is cut with a sign that no identifier has.
    found.filter(|f| valid_id(&f.winget_id)).collect()
}

// ---- the manifest ----

#[derive(Debug, Clone, PartialEq, Eq)]
struct Manifest {
    winget_id: String,
    name: String,
    version: String,
    publisher: String,
    sha256: String,
    /// `None`: nobody knows the parameters.
    args: Option<String>,
    ok_codes: Vec<i32>,
    needs: Vec<String>,
}

fn read_manifest(text: &str) -> Result<Manifest> {
    let bad = |why: &str| {
        tracing::warn!("manifest: {why}");
        AppError::new("soft_manifest")
    };
    let docs = YamlLoader::load_from_str(text).map_err(|e| bad(&e.to_string()))?;
    let doc = docs.first().ok_or_else(|| bad("empty"))?;
    let installer = &doc["Installers"][0];
    // Both places are allowed; the one of the installer is stronger.
    let of = |key: &str| match &installer[key] {
        Yaml::BadValue => &doc[key],
        value => value,
    };
    let string = |value: &Yaml| -> String {
        match value {
            Yaml::String(s) | Yaml::Real(s) => s.trim().to_owned(),
            Yaml::Integer(n) => n.to_string(),
            _ => String::new(),
        }
    };
    let kind = match string(of("InstallerType")).as_str() {
        "msi" | "wix" => InstallerKind::Msi,
        "nullsoft" => InstallerKind::Nsis,
        "inno" => InstallerKind::Inno,
        "burn" => InstallerKind::Burn,
        "exe" => InstallerKind::Unknown,
        // Packages of the store, archives and programs without an installer.
        other => {
            tracing::info!("installer type {other:?}");
            return Err(AppError::new("soft_type"));
        }
    };
    if string(of("Scope")) == "user" {
        return Err(AppError::new("soft_user_only"));
    }
    let sha256 = string(of("InstallerSha256")).to_lowercase();
    if !valid_sha256(&sha256) {
        return Err(bad("hash"));
    }
    let switches = of("InstallerSwitches");
    let (silent, custom) = (string(&switches["Silent"]), string(&switches["Custom"]));
    let silent = match kind {
        // Linor starts Windows Installer quietly by itself; only the properties are needed.
        InstallerKind::Msi => {
            let properties = silent
                .split(' ')
                .filter(|w| w.contains('=') && !w.starts_with('/'));
            Some(properties.collect::<Vec<_>>().join(" "))
        }
        _ if !silent.is_empty() => Some(silent),
        _ => quiet_install(kind).map(Into::into),
    };
    let args = silent.map(|silent| format!("{silent} {custom}").trim().to_owned());
    if args
        .as_ref()
        .is_some_and(|a| a.len() > SOFT_ARGS_MAX || !valid_args(a))
    {
        return Err(bad("parameters"));
    }
    let list = |value: &Yaml| value.as_vec().cloned().unwrap_or_default();
    let codes = list(of("InstallerSuccessCodes")).into_iter();
    // Some are written without their sign.
    let codes = codes.filter_map(|c| c.as_i64()).filter_map(|c| {
        i32::try_from(c)
            .ok()
            .or_else(|| u32::try_from(c).ok().map(u32::cast_signed))
    });
    let needs = list(&of("Dependencies")["PackageDependencies"]).into_iter();
    let needs: Vec<String> = needs.map(|n| string(&n["PackageIdentifier"])).collect();
    let winget_id = string(&doc["PackageIdentifier"]);
    if !valid_id(&winget_id) || !needs.iter().all(|id| valid_id(id)) {
        return Err(bad("identifier"));
    }
    // What Windows will show, when it is another number.
    let shown = string(&of("AppsAndFeaturesEntries")[0]["DisplayVersion"]);
    let version = string(&doc["PackageVersion"]);
    Ok(Manifest {
        winget_id,
        name: string(&doc["PackageName"]),
        version: if shown.is_empty() { version } else { shown },
        publisher: string(&doc["Publisher"]),
        sha256,
        args,
        ok_codes: codes.collect(),
        needs,
    })
}

// ---- the program ----

#[cfg(windows)]
fn winget(args: &[&str], wait: Duration) -> Result<(i32, String)> {
    // The tests do not depend on the internet; `the_real_one` is started by hand.
    let off = cfg!(test) && std::env::var_os("LINOR_WINGET").is_none();
    let exe = program().filter(|_| !off);
    let exe = exe.ok_or_else(|| AppError::new("soft_no_winget"))?;
    let out = linor_win::proc::run_hidden(&exe, args, wait).map_err(|e| {
        tracing::warn!("winget: {e}");
        AppError::new("soft_winget")
    })?;
    Ok((out.code, out.stdout))
}

#[cfg(not(windows))]
fn winget(_: &[&str], _: Duration) -> Result<(i32, String)> {
    Err(AppError::new("soft_no_winget"))
}

/// Windows puts it into the profile of every user; older ones and LTSC do not have it.
#[cfg(windows)]
fn program() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let exe = dir.join(r"Microsoft\WindowsApps\winget.exe");
    // It is a link that only starting follows.
    exe.symlink_metadata().is_ok().then_some(exe)
}

fn refused(code: i32, text: &str) -> AppError {
    // The last lines tell the reason in the language of Windows.
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let end = lines[lines.len().saturating_sub(3)..].join(" | ");
    tracing::warn!("winget {code}: {end}");
    AppError::new(match code {
        NOT_FOUND => "soft_not_found",
        NO_INSTALLER => "soft_user_only",
        _ => "soft_winget",
    })
}

/// The version of `winget`; `None`: this computer does not have it. Slow at first: the list of
/// the programs is renewed after it.
pub fn version() -> Option<String> {
    let (code, text) = winget(&["--version"], SEARCH_WAIT).ok()?;
    (code == 0).then(|| text.trim().to_owned())
}

pub fn update_source() {
    let args = [
        "source",
        "update",
        "--name",
        "winget",
        "--disable-interactivity",
    ];
    match winget(&args, SOURCE_WAIT) {
        Ok((0, _)) => {}
        Ok((code, text)) => drop(refused(code, &text)),
        Err(e) => tracing::warn!("winget source: {e}"),
    }
}

pub fn search(app: &App, query: &str) -> Result<Vec<Found>> {
    app.admin.key()?;
    let query = query.trim();
    let bad = query.is_empty() || query.starts_with('-') || query.chars().any(char::is_control);
    if bad || query.chars().count() > QUERY_MAX {
        return Err(AppError::new("bad_request"));
    }
    let mut args = vec!["search", "--query", query, "--count", FOUND_MAX];
    args.extend(SOURCE);
    match winget(&args, SEARCH_WAIT)? {
        (0, text) => Ok(read_table(&text)),
        (NOT_FOUND, _) => Ok(Vec::new()),
        (code, text) => Err(refused(code, &text)),
    }
}

/// The last version of one package.
pub fn latest(id: &str) -> Result<Option<String>> {
    let mut args = vec!["search", "--id", id, "--exact"];
    args.extend(SOURCE);
    match winget(&args, SEARCH_WAIT)? {
        (0, text) => {
            let found = read_table(&text).into_iter().find(|f| f.winget_id == id);
            Ok(found.map(|f| f.version))
        }
        (NOT_FOUND, _) => Ok(None),
        (code, text) => Err(refused(code, &text)),
    }
}

/// Downloads a package and what it needs into the store. Slow.
pub fn fetch(app: &App, id: &str) -> Result<Item> {
    app.admin.key()?;
    fetch_one(app, id, 0)
}

fn fetch_one(app: &App, id: &str, depth: usize) -> Result<Item> {
    if !valid_id(id) || depth > DEPTH_MAX {
        return Err(AppError::new("soft_manifest"));
    }
    let dir = std::env::temp_dir().join(format!("linor-soft-{}", Uuid::new_v4()));
    std::fs::create_dir(&dir).map_err(AppError::internal)?;
    let result = download(app, id, &dir, depth);
    if let Err(e) = std::fs::remove_dir_all(&dir) {
        tracing::warn!("{}: {e}", dir.display());
    }
    result
}

fn download(app: &App, id: &str, dir: &Path, depth: usize) -> Result<Item> {
    let folder = dir.display().to_string();
    let mut args = vec![
        "download",
        "--id",
        id,
        "--exact",
        "--download-directory",
        &folder,
    ];
    args.extend(["--scope", "machine", "--architecture", "x64"]);
    // They are asked for below, so each one is checked in the same way.
    args.extend(["--skip-dependencies", "--accept-package-agreements"]);
    args.extend(SOURCE);
    let (code, text) = winget(&args, DOWNLOAD_WAIT)?;
    if code != 0 {
        return Err(refused(code, &text));
    }
    let (manifest, installer) = files(dir)?;
    let size = std::fs::metadata(&manifest)
        .map_err(AppError::internal)?
        .len();
    if size > MANIFEST_MAX {
        return Err(AppError::new("soft_manifest"));
    }
    let text = std::fs::read_to_string(&manifest).map_err(AppError::internal)?;
    let manifest = read_manifest(&text)?;
    let mut needs: Vec<Uuid> = Vec::new();
    for id in &manifest.needs {
        let item = fetch_one(app, id, depth + 1)?;
        // What it needs comes before it.
        needs.extend(item.needs.iter().chain([&item.item_id]));
    }
    let mut seen = std::collections::HashSet::new();
    needs.retain(|id| seen.insert(*id));
    if needs.len() >= SOFT_STEPS_MAX {
        return Err(AppError::new("soft_manifest"));
    }
    let about = About {
        name: Some(manifest.name).filter(|n| !n.is_empty()),
        version: Some(manifest.version),
        publisher: Some(manifest.publisher),
        winget_id: Some(manifest.winget_id),
        args: manifest.args,
        ok_codes: manifest.ok_codes,
        needs,
        sha256: Some(manifest.sha256),
    };
    soft::add_file(app, &installer, about)
}

/// The manifest and the installer beside it.
fn files(dir: &Path) -> Result<(PathBuf, PathBuf)> {
    let (mut manifest, mut installer) = (None, None);
    for entry in std::fs::read_dir(dir)
        .map_err(AppError::internal)?
        .flatten()
    {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if path.extension().is_some_and(|e| e == "yaml") {
            manifest = Some(path);
        } else {
            installer = Some(path);
        }
    }
    manifest.zip(installer).ok_or_else(|| {
        tracing::warn!("winget wrote no manifest");
        AppError::new("soft_manifest")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Vec<(String, String, String)> {
        let rows = read_table(text).into_iter();
        rows.map(|f| (f.name, f.winget_id, f.version)).collect()
    }

    fn row(name: &str, id: &str, version: &str) -> (String, String, String) {
        (name.into(), id.into(), version.into())
    }

    #[test]
    fn tables_in_any_language() {
        let english = include_str!("winget_samples/search.txt");
        let wanted = [
            row("7-Zip", "7zip.7zip", "26.07"),
            row(
                "Advanced Archive Password Recovery",
                "Elcomsoft.ArchivePassword",
                "4.66.266.6965",
            ),
            row("NanaZip", "M2Team.NanaZip", "7.0.1935.0"),
            row("NanaZip Preview", "M2Team.NanaZip.Preview", "7.0.1800.0"),
            row(
                "7-Zip ZS Non Darkmode",
                "mcmilk.7zip-zstd-ndm",
                "26.05-v1.5.7-R1",
            ),
        ];
        assert_eq!(rows(english), wanted);
        // The same places with other words, and the signs of waiting before them.
        let russian = english
            .replace("Name   ", "Имя    ")
            .replace("Id   ", "ИД   ")
            .replace("Version", "Версия ")
            .replace("Match", "Совпадение");
        let waiting = format!("\r   - \r   \\ \r{}", russian.replace('\n', "\r\n"));
        assert_eq!(rows(&waiting), wanted);

        let wide = rows(include_str!("winget_samples/search_wide.txt"));
        assert_eq!(wide.len(), 4);
        assert_eq!(wide[2], row("企业微信", "Tencent.WeCom", "5.0.16.6016"));

        let one = "Name  Id        Version\n-----------------------\n7-Zip 7zip.7zip 26.07\n";
        assert_eq!(rows(one), [row("7-Zip", "7zip.7zip", "26.07")]);
        for nothing in [
            "",
            "No package found matching input criteria.\n",
            "-----------\n",
        ] {
            assert!(rows(nothing).is_empty(), "{nothing}");
        }
    }

    #[test]
    fn manifests() {
        let text = include_str!("winget_samples/7zip.yaml");
        let zip = read_manifest(text).unwrap();
        let wanted = Manifest {
            winget_id: "7zip.7zip".into(),
            name: "7-Zip".into(),
            version: "26.07".into(),
            publisher: "Igor Pavlov".into(),
            sha256: "0b3eed0aafd44d1a22052d84f487ab563fc05ba46260c3181436f2b9f4c3b82b".into(),
            args: Some(String::new()),
            ok_codes: Vec::new(),
            needs: Vec::new(),
        };
        assert_eq!(zip, wanted);

        let of = |lines: &str| {
            let hash = "0B3EED0AAFD44D1A22052D84F487AB563FC05BA46260C3181436F2B9F4C3B82B";
            read_manifest(&format!(
                "PackageIdentifier: A.B\nPackageVersion: 1.10\nPackageName: B\nPublisher: A\n\
                 Installers:\n- InstallerSha256: {hash}\n{lines}"
            ))
        };
        let inno =
            of("  InstallerType: inno\n  InstallerSwitches:\n    Custom: /MERGETASKS=!run\n");
        let inno = inno.unwrap();
        // A number of a version is a text.
        assert_eq!(inno.version, "1.10");
        assert!(inno.args.unwrap().ends_with("/SP- /MERGETASKS=!run"));

        let exe = of(
            "  InstallerType: exe\n  InstallerSwitches:\n    Silent: -q\n    Custom: -n\n\
                      \x20 InstallerSuccessCodes:\n  - 1223\n  - 2147942405\n\
                      \x20 Dependencies:\n    PackageDependencies:\n\
                      \x20   - PackageIdentifier: Microsoft.VCRedist.2015+.x64\n\
                      \x20 AppsAndFeaturesEntries:\n  - DisplayVersion: '1.10.3'\n",
        );
        let exe = exe.unwrap();
        assert_eq!(
            (exe.args.as_deref(), exe.version.as_str()),
            (Some("-q -n"), "1.10.3")
        );
        assert_eq!(exe.ok_codes, [1223, -2_147_024_891]);
        assert_eq!(exe.needs, ["Microsoft.VCRedist.2015+.x64"]);

        let msi =
            "  InstallerType: msi\n  InstallerSwitches:\n    Silent: /qn ALLUSERS=1 REBOOT=R\n";
        assert_eq!(
            of(msi).unwrap().args.as_deref(),
            Some("ALLUSERS=1 REBOOT=R")
        );
        assert_eq!(of("  InstallerType: exe\n").unwrap().args, None);
        for (lines, code) in [
            ("  InstallerType: msix\n", "soft_type"),
            ("  InstallerType: zip\n", "soft_type"),
            ("  InstallerType: portable\n", "soft_type"),
            (
                "  InstallerType: nullsoft\n  Scope: user\n",
                "soft_user_only",
            ),
        ] {
            assert_eq!(of(lines).unwrap_err().code, code, "{lines}");
        }
        assert_eq!(read_manifest("a: [").unwrap_err().code, "soft_manifest");
        assert_eq!(read_manifest("").unwrap_err().code, "soft_manifest");
    }

    /// `LINOR_WINGET=1 cargo test -p linor-teacher the_real_one -- --ignored`: downloads 2 MB.
    #[test]
    #[ignore = "needs winget and the internet"]
    fn the_real_one() {
        let dir = crate::testing::TempDir::new();
        let app = App::open(dir.path()).unwrap();
        app.admin.unlock_for_test();
        assert!(version().unwrap().starts_with('v'));
        let found = search(&app, "7zip").unwrap();
        assert!(
            found.iter().any(|f| f.winget_id == "7zip.7zip"),
            "{found:?}"
        );
        assert!(search(&app, "zzqqxx nothing").unwrap().is_empty());
        let item = fetch(&app, "7zip.7zip").unwrap();
        assert_eq!(Some(&item.version), latest("7zip.7zip").unwrap().as_ref());
        assert_eq!(
            (item.kind, item.args.as_deref()),
            (InstallerKind::Msi, Some(""))
        );
        assert_eq!(
            fetch(&app, "Spotify.Spotify").unwrap_err().code,
            "soft_user_only"
        );
        println!("{item:#?}");
    }

    #[test]
    fn identifiers_are_no_parameters() {
        for good in [
            "7zip.7zip",
            "Microsoft.VCRedist.2015+.x64",
            "Notepad++.Notepad++",
        ] {
            assert!(valid_id(good), "{good}");
        }
        for bad in ["", "-d", "a b", "a…", "a\"b", "a/b"] {
            assert!(!valid_id(bad), "{bad}");
        }
    }
}
