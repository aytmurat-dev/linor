//! `cargo xtask licenses`: makes `THIRD_PARTY.md` (8.9.5).

use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

/// Programs that are given to schools.
const ROOTS: [&str; 7] = [
    "linor-agent",
    "linor-helper",
    "linor-launcher",
    "linor-nmh",
    "linor-student-setup",
    "linor-student-ui",
    "linor-teacher",
];
const TARGET: &str = "x86_64-pc-windows-msvc";

/// One line per program part: name, version, license, address.
type Rows = BTreeSet<[String; 4]>;

fn json(command: &mut Command) -> Result<Value> {
    let output = command.output().with_context(|| format!("{command:?}"))?;
    let error = String::from_utf8_lossy(&output.stderr);
    ensure!(output.status.success(), "{command:?}: {error}");
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// Everything that the programs are built from, without what only the tests need.
fn crates(metadata: &Value) -> Result<Rows> {
    let packages: BTreeMap<&str, &Value> = list(&metadata["packages"])
        .iter()
        .filter_map(|p| Some((p["id"].as_str()?, p)))
        .collect();
    let nodes: BTreeMap<&str, &Value> = list(&metadata["resolve"]["nodes"])
        .iter()
        .filter_map(|n| Some((n["id"].as_str()?, n)))
        .collect();
    let mut open: Vec<&str> = packages
        .iter()
        .filter(|(_, p)| p["source"].is_null() && ROOTS.contains(&p["name"].as_str().unwrap_or("")))
        .map(|(id, _)| *id)
        .collect();
    ensure!(open.len() == ROOTS.len(), "a program is missing");
    let mut seen = BTreeSet::new();
    while let Some(id) = open.pop() {
        if !seen.insert(id) {
            continue;
        }
        let node = nodes.get(id).context("a package is not resolved")?;
        for dep in list(&node["deps"]) {
            if list(&dep["dep_kinds"]).iter().any(|k| k["kind"] != "dev") {
                open.extend(dep["pkg"].as_str());
            }
        }
    }
    let mut rows = Rows::new();
    for package in seen.iter().map(|id| packages[id]) {
        // Without a source it is a part of Linor.
        if package["source"].is_null() {
            continue;
        }
        let name = text(&package["name"]);
        let mut license = text(&package["license"]);
        if license.is_empty() {
            license = text(&package["license_file"]);
        }
        ensure!(!license.is_empty(), "{name}: no license");
        let mut address = text(&package["repository"]);
        if address.is_empty() {
            address = format!("https://crates.io/crates/{name}");
        }
        rows.insert([name, text(&package["version"]), license, address]);
    }
    Ok(rows)
}

fn npm(licenses: &Value) -> Rows {
    let mut rows = Rows::new();
    for (license, packages) in licenses.as_object().into_iter().flatten() {
        for package in list(packages) {
            let name = text(&package["name"]);
            for version in list(&package["versions"]) {
                let address = format!("https://www.npmjs.com/package/{name}");
                rows.insert([name.clone(), text(version), license.clone(), address]);
            }
        }
    }
    rows
}

fn table(rows: &Rows) -> String {
    let mut out =
        String::from("| Nomi | Versiya | Litsenziya | Manzil |\n| --- | --- | --- | --- |\n");
    for row in rows {
        out += &format!("| {} |\n", row.join(" | "));
    }
    out
}

pub fn run(root: &Path) -> Result<()> {
    let metadata = json(
        Command::new("cargo")
            .args(["metadata", "--locked", "--format-version", "1"])
            .args(["--filter-platform", TARGET])
            .current_dir(root),
    )?;
    let args = ["licenses", "list", "--prod", "--recursive", "--json"];
    // pnpm is a script on Windows, so it needs the command interpreter.
    let mut pnpm = if cfg!(windows) {
        let mut cmd = Command::new("cmd");
        cmd.args(["/c", "pnpm"]);
        cmd
    } else {
        Command::new("pnpm")
    };
    let licenses = json(pnpm.args(args).current_dir(root))?;
    let (rust, js) = (crates(&metadata)?, npm(&licenses));
    ensure!(!js.is_empty(), "no packages from pnpm");
    // shortcut: names and addresses only, add the full license texts when a lawyer asks for them.
    let page = format!(
        "# Uchinchi tomon dasturlari\n\nLinor quyidagi ochiq kodli qismlardan foydalanadi. Bu fayl \
         `cargo xtask licenses` buyrug'i bilan yaratiladi.\n\n## Rust\n\n{}\n## JavaScript\n\n{}",
        table(&rust),
        table(&js)
    );
    let path = root.join("THIRD_PARTY.md");
    std::fs::write(&path, page)?;
    println!("{}: {} + {}", path.display(), rust.len(), js.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_what_is_given_to_schools() {
        let package = |name: &str, own: bool| {
            json!({
                "id": name, "name": name, "version": "1.0.0", "license": "MIT", "repository": null,
                "source": if own { Value::Null } else { json!("registry") },
            })
        };
        let dep = |name: &str, kind: Value| json!({"pkg": name, "dep_kinds": [{"kind": kind}]});
        let mut packages: Vec<_> = ROOTS.iter().map(|name| package(name, true)).collect();
        packages.extend(["used", "deep", "build", "test"].map(|name| package(name, false)));
        let mut nodes: Vec<_> = ROOTS
            .iter()
            .skip(1)
            .chain(&["deep", "build", "test"])
            .map(|name| json!({"id": name, "deps": []}))
            .collect();
        let deps = [dep("used", Value::Null), dep("test", json!("dev"))];
        nodes.push(json!({"id": ROOTS[0], "deps": deps}));
        let deps = [dep("deep", Value::Null), dep("build", json!("build"))];
        nodes.push(json!({"id": "used", "deps": deps}));
        let mut metadata = json!({"packages": packages, "resolve": {"nodes": nodes}});
        let rows = crates(&metadata).unwrap();
        let names: Vec<_> = rows.iter().map(|r| r[0].as_str()).collect();
        assert_eq!(names, ["build", "deep", "used"]);

        metadata["packages"][ROOTS.len()]["license"] = Value::Null;
        assert!(crates(&metadata).is_err(), "a part without a license");
    }
}
