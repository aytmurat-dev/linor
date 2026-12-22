//! Programs packed into the installer.

use crate::fail::{Fail, OrFail, Result, NO_PAYLOAD};
use linor_core::consts::{AGENT_EXE, HELPER_EXE, LAUNCHER_EXE, STUDENT_UI_EXE};
use semver::Version;
use std::io::{Cursor, Read};
use zip::ZipArchive;

static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.zip"));
const VERSION_FILE: &str = "version.txt";

pub struct Payload {
    pub version: String,
    pub launcher: Vec<u8>,
    /// Files of `bin\<version>\`.
    pub programs: Vec<(&'static str, Vec<u8>)>,
}

pub fn embedded() -> Result<Payload> {
    if PAYLOAD.is_empty() {
        return Err(Fail::new(NO_PAYLOAD, "setup.no_payload", &[]));
    }
    read(PAYLOAD)
}

/// Only the expected names are read, so a path inside the archive is never used.
fn read(bytes: &[u8]) -> Result<Payload> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).or_fail("payload")?;
    let mut file = |name: &str| -> Result<Vec<u8>> {
        let mut out = Vec::new();
        zip.by_name(name)
            .or_fail(name)?
            .read_to_end(&mut out)
            .or_fail(name)?;
        Ok(out)
    };
    let version = String::from_utf8(file(VERSION_FILE)?).or_fail(VERSION_FILE)?;
    let version = version.trim().to_owned();
    // The version becomes a directory name.
    Version::parse(&version).or_fail(VERSION_FILE)?;
    let mut programs = Vec::new();
    for name in [AGENT_EXE, HELPER_EXE, STUDENT_UI_EXE] {
        programs.push((name, file(name)?));
    }
    Ok(Payload {
        version,
        launcher: file(LAUNCHER_EXE)?,
        programs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn pack(version: &str, names: &[&str]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let mut add = |name: &str, data: &str| {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        };
        add(VERSION_FILE, version);
        for name in names {
            add(name, name);
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn payload_contents() {
        let all = [LAUNCHER_EXE, AGENT_EXE, HELPER_EXE, STUDENT_UI_EXE];
        let p = read(&pack("0.1.0\n", &all)).unwrap();
        assert_eq!(p.version, "0.1.0");
        assert_eq!(p.launcher, LAUNCHER_EXE.as_bytes());
        assert_eq!(p.programs.len(), 3);
        assert!(read(&pack("0.1.0", &all[..3])).is_err());
        assert!(read(&pack("..\\x", &all)).is_err());
        assert!(read(b"not a zip").is_err());
    }
}
