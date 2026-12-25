//! Update packages of the student programs (F.8).

use crate::consts::{
    AGENT_EXE, HELPER_EXE, MAX_JSON_FRAME, NMH_EXE, STUDENT_UI_EXE, UPDATE_MAX_BYTES,
    UPDATE_PRODUCT,
};
use crate::crypto::KeyPair;
use crate::doc::{sign_doc, DocKind, SignedDoc};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::Path;
use thiserror::Error;
use ts_rs::TS;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const MANIFEST: &str = "manifest.json";
const FILES: &str = "files/";
/// Programs that every package holds (rule 8).
pub const REQUIRED: [&str; 4] = [AGENT_EXE, HELPER_EXE, STUDENT_UI_EXE, NMH_EXE];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct UpdateFile {
    pub name: String,
    #[ts(type = "number")]
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct UpdateManifest {
    pub product: String,
    pub version: String,
    #[ts(type = "number")]
    pub created_ms: i64,
    pub min_launcher: String,
    pub files: Vec<UpdateFile>,
}

/// The first rule of F.8 that a package breaks.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("rule {rule}: {detail}")]
pub struct UpdateError {
    pub rule: u8,
    pub detail: String,
}

type Result<T> = std::result::Result<T, UpdateError>;

/// Makes an error of the given rule.
fn broken(rule: u8) -> impl Fn(&dyn std::fmt::Display) -> UpdateError {
    move |detail| UpdateError {
        rule,
        detail: detail.to_string(),
    }
}

/// `a` is a later version than `b`. Texts that are not versions are never later.
pub fn is_newer(a: &str, b: &str) -> bool {
    matches!((Version::parse(a), Version::parse(b)), (Ok(a), Ok(b)) if a > b)
}

fn valid_name(name: &str) -> bool {
    let stem = name.strip_suffix(".exe").unwrap_or_default();
    !stem.is_empty()
        && stem
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Rule 3: the manifest was signed with a release key. The version is checked as well,
/// because it becomes the name of a directory.
pub fn check_manifest(doc: &SignedDoc, release_pks: &[impl AsRef<str>]) -> Result<UpdateManifest> {
    let broken = broken(3);
    if doc.kind != DocKind::UpdateManifest {
        return Err(broken(&"kind"));
    }
    if !release_pks
        .iter()
        .any(|pk| pk.as_ref() == doc.signer.as_str())
        || !doc.verify_sig()
    {
        return Err(broken(&"signature"));
    }
    let manifest: UpdateManifest = doc.payload().map_err(|e| broken(&e))?;
    let version = Version::parse(&manifest.version).map_err(|e| broken(&e))?;
    // Windows ignores the case of file names.
    if !version.build.is_empty() || manifest.version.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(broken(&"version"));
    }
    Ok(manifest)
}

/// The signed manifest inside a package. Nothing is checked.
pub fn read_manifest(reader: impl Read + Seek) -> Result<SignedDoc> {
    let broken = broken(2);
    let mut zip = ZipArchive::new(reader).map_err(|e| broken(&e))?;
    manifest_of(&mut zip)
}

fn manifest_of(zip: &mut ZipArchive<impl Read + Seek>) -> Result<SignedDoc> {
    let broken = broken(2);
    let entry = zip.by_name(MANIFEST).map_err(|e| broken(&e))?;
    let mut bytes = Vec::new();
    entry
        .take(MAX_JSON_FRAME as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| broken(&e))?;
    serde_json::from_slice(&bytes).map_err(|e| broken(&e))
}

/// Copies one file of the package and checks its size and hash (rule 7).
fn copy(
    zip: &mut ZipArchive<impl Read + Seek>,
    file: &UpdateFile,
    to: &mut dyn Write,
) -> Result<()> {
    let broken = broken(7);
    let entry = zip.by_name(&format!("{FILES}{}", file.name));
    // One byte more than expected is enough to see that the file is too long.
    let mut entry = entry
        .map_err(|e| broken(&format!("{}: {e}", file.name)))?
        .take(file.size.saturating_add(1));
    let mut hash = Sha256::new();
    let mut size = 0u64;
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = entry.read(&mut buffer).map_err(|e| broken(&e))?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
        to.write_all(&buffer[..read]).map_err(|e| broken(&e))?;
        size += read as u64;
    }
    if size != file.size || hex::encode(hash.finalize()) != file.sha256 {
        return Err(broken(&format!("{} is damaged", file.name)));
    }
    Ok(())
}

/// Checks rules 2–9 in this order. Without `current` rule 5 is skipped and without
/// `launcher` rule 6: a teacher looks at a package before any computer is chosen.
pub fn verify_package(
    reader: impl Read + Seek,
    release_pks: &[impl AsRef<str>],
    current: Option<&str>,
    launcher: Option<&str>,
) -> Result<UpdateManifest> {
    verify(reader, release_pks, current, launcher, UPDATE_MAX_BYTES)
}

fn verify(
    reader: impl Read + Seek,
    release_pks: &[impl AsRef<str>],
    current: Option<&str>,
    launcher: Option<&str>,
    max_bytes: u64,
) -> Result<UpdateManifest> {
    let mut zip = ZipArchive::new(reader).map_err(|e| broken(2)(&e))?;
    let mut names = BTreeSet::new();
    for name in zip.file_names() {
        let name = name.map_err(|e| broken(2)(&e))?;
        if name == MANIFEST {
            continue;
        }
        let file = name.strip_prefix(FILES).filter(|file| valid_name(file));
        names.insert(file.ok_or_else(|| broken(2)(&name))?.to_owned());
    }
    let manifest = check_manifest(&manifest_of(&mut zip)?, release_pks)?;
    if manifest.product != UPDATE_PRODUCT {
        return Err(broken(4)(&manifest.product));
    }
    if current.is_some_and(|current| !is_newer(&manifest.version, current)) {
        return Err(broken(5)(&manifest.version));
    }
    if let Some(launcher) = launcher {
        let need = Version::parse(&manifest.min_launcher);
        let have = Version::parse(launcher);
        if !matches!((need, have), (Ok(need), Ok(have)) if need <= have) {
            return Err(broken(6)(&format!("launcher {launcher}")));
        }
    }
    let listed: BTreeSet<String> = manifest.files.iter().map(|f| f.name.clone()).collect();
    if listed != names || listed.len() != manifest.files.len() {
        return Err(broken(7)(&"other files than listed"));
    }
    for file in &manifest.files {
        copy(&mut zip, file, &mut std::io::sink())?;
    }
    if let Some(name) = REQUIRED.iter().find(|name| !listed.contains(**name)) {
        return Err(broken(8)(name));
    }
    let total = manifest
        .files
        .iter()
        .fold(0u64, |sum, f| sum.saturating_add(f.size));
    if total > max_bytes {
        return Err(broken(9)(&total));
    }
    Ok(manifest)
}

/// Writes the files of a verified package into an existing directory.
pub fn extract(reader: impl Read + Seek, manifest: &UpdateManifest, dir: &Path) -> Result<()> {
    let broken = broken(7);
    let mut zip = ZipArchive::new(reader).map_err(|e| broken(&e))?;
    for file in &manifest.files {
        if !valid_name(&file.name) {
            return Err(broken(&file.name));
        }
        let mut out = File::create(dir.join(&file.name)).map_err(|e| broken(&e))?;
        copy(&mut zip, file, &mut out)?;
        // The computer may be switched off right after the update.
        out.sync_all().map_err(|e| broken(&e))?;
    }
    Ok(())
}

/// Entry of a manifest for a program.
pub fn describe(name: &str, bytes: &[u8]) -> UpdateFile {
    UpdateFile {
        name: name.to_owned(),
        size: bytes.len() as u64,
        sha256: crate::crypto::sha256_hex(bytes),
    }
}

/// Signs the manifest and writes a package with these files.
pub fn write_package(
    to: impl Write + Seek,
    key: &KeyPair,
    manifest: &UpdateManifest,
    files: &[(String, Vec<u8>)],
) -> crate::error::Result<()> {
    let doc = sign_doc(DocKind::UpdateManifest, manifest, key, None)?;
    let zip_error = |e: zip::result::ZipError| std::io::Error::other(e);
    let mut zip = ZipWriter::new(to);
    let options = SimpleFileOptions::default();
    zip.start_file(MANIFEST, options).map_err(zip_error)?;
    zip.write_all(&serde_json::to_vec(&doc)?)?;
    for (name, bytes) in files {
        zip.start_file(format!("{FILES}{name}"), options)
            .map_err(zip_error)?;
        zip.write_all(bytes)?;
    }
    zip.finish().map_err(zip_error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct Package {
        key: KeyPair,
        manifest: UpdateManifest,
        files: Vec<(String, Vec<u8>)>,
    }

    impl Package {
        fn new() -> Self {
            let files: Vec<_> = REQUIRED
                .iter()
                .map(|n| ((*n).to_owned(), n.repeat(10_000).into_bytes()))
                .collect();
            let manifest = UpdateManifest {
                product: UPDATE_PRODUCT.into(),
                version: "0.3.1".into(),
                created_ms: 1,
                min_launcher: "0.1.0".into(),
                files: files.iter().map(|(n, b)| describe(n, b)).collect(),
            };
            Self {
                key: KeyPair::generate().unwrap(),
                manifest,
                files,
            }
        }

        fn bytes(&self) -> Vec<u8> {
            let mut out = Cursor::new(Vec::new());
            write_package(&mut out, &self.key, &self.manifest, &self.files).unwrap();
            out.into_inner()
        }

        fn check(&self) -> Result<UpdateManifest> {
            let pk = self.key.public();
            let versions = (Some("0.3.0"), Some("0.1.0"));
            verify(
                Cursor::new(self.bytes()),
                &[pk.as_str()],
                versions.0,
                versions.1,
                1_000_000,
            )
        }

        fn rule(&self) -> u8 {
            self.check().unwrap_err().rule
        }
    }

    #[test]
    fn good_package_is_unpacked() {
        let p = Package::new();
        assert_eq!(p.check().unwrap(), p.manifest);
        let doc = read_manifest(Cursor::new(p.bytes())).unwrap();
        assert_eq!(check_manifest(&doc, &[p.key.public()]).unwrap(), p.manifest);
        let dir = std::env::temp_dir().join(format!("linor-update-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        extract(Cursor::new(p.bytes()), &p.manifest, &dir).unwrap();
        for (name, bytes) in &p.files {
            assert_eq!(std::fs::read(dir.join(name)).unwrap(), *bytes);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rule_2_other_entries() {
        for name in ["../a.exe", "a.dll", "A.exe", ".exe", "sub/a.exe"] {
            let mut p = Package::new();
            p.files.push((name.into(), vec![1]));
            assert_eq!(p.rule(), 2, "{name}");
        }
        let pk = KeyPair::generate().unwrap().public();
        let error = verify_package(Cursor::new(b"no zip"), &[pk], None, None);
        assert_eq!(error.unwrap_err().rule, 2);
    }

    #[test]
    fn rule_3_signature() {
        let p = Package::new();
        let other = KeyPair::generate().unwrap().public();
        for pks in [&[other.as_str(), ""][..], &[]] {
            let error = verify_package(Cursor::new(p.bytes()), pks, None, None);
            assert_eq!(error.unwrap_err().rule, 3);
        }
        let doc = sign_doc(DocKind::Template, &p.manifest, &p.key, None).unwrap();
        let error = check_manifest(&doc, &[p.key.public()]);
        assert_eq!(error.unwrap_err().rule, 3);
        // The version is a directory name.
        for version in ["../x", "1.0", "1.0.0+a", "1.0.0-RC"] {
            let mut p = Package::new();
            p.manifest.version = version.into();
            assert_eq!(p.rule(), 3, "{version}");
        }
    }

    #[test]
    fn rule_4_product() {
        let mut p = Package::new();
        p.manifest.product = "linor-teacher".into();
        assert_eq!(p.rule(), 4);
    }

    #[test]
    fn rule_5_version() {
        for version in ["0.3.0", "0.2.9", "0.3.0-a"] {
            let mut p = Package::new();
            p.manifest.version = version.into();
            assert_eq!(p.rule(), 5, "{version}");
        }
        assert!(is_newer("0.10.0", "0.9.9") && !is_newer("x", "0.1.0"));
    }

    #[test]
    fn rule_6_launcher() {
        let mut p = Package::new();
        p.manifest.min_launcher = "0.1.1".into();
        assert_eq!(p.rule(), 6);
        let pk = p.key.public();
        assert!(verify_package(Cursor::new(p.bytes()), &[pk], None, None).is_ok());
    }

    #[test]
    fn rule_7_files() {
        let mut changed = Package::new();
        changed.files[0].1[0] ^= 1;
        let mut longer = Package::new();
        longer.files[1].1.push(0);
        let mut missing = Package::new();
        missing.files.pop();
        let mut extra = Package::new();
        extra.files.push(("extra.exe".into(), vec![1]));
        let mut twice = Package::new();
        twice.manifest.files.push(twice.manifest.files[0].clone());
        for p in [changed, longer, missing, extra, twice] {
            assert_eq!(p.rule(), 7);
        }
    }

    #[test]
    fn rule_8_required_programs() {
        let mut p = Package::new();
        p.files.pop();
        p.manifest.files.pop();
        assert_eq!(p.rule(), 8);
    }

    #[test]
    fn rule_9_size() {
        let mut p = Package::new();
        let big = vec![0; 1_000_000];
        p.manifest.files.push(describe("big.exe", &big));
        p.files.push(("big.exe".into(), big));
        assert_eq!(p.rule(), 9);
    }
}
