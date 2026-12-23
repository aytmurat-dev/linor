//! Files of the student (7.4). This process does the work with the rights of the student, so a
//! link that the student makes never leads further than the student could go.
//!
//! All students use one Windows account, so Windows does not keep their folders apart: one of
//! them can read and change the files of another (`docs/SECURITY.md`, section 13).

use linor_core::tools::{
    chunks, valid_file_name, CollectDone, COLLECT_MAX_BYTES, COLLECT_MAX_FILES, FILE_CHUNK,
};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

const STUDENTS_DIR: &str = "Students";
const SHARED_DIR: &str = "Umumiy";
#[cfg(windows)]
const LINK_NAME: &str = "Mening papkam";
/// Folder of the works that the teacher collects.
const SUBMIT_DIR: &str = "Topshiriq";
/// Largest file of the menu item "submit".
const SUBMIT_MAX_BYTES: u64 = 100 * 1024 * 1024;

/// Reason of a refusal, sent to the agent.
pub type Refusal = String;

const UNSAFE: &str = "unsafe_path";

fn io(e: std::io::Error) -> Refusal {
    e.to_string()
}

/// A junction, a symbolic link or anything else that is not what it seems.
fn is_link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

/// Opens for reading; nobody can change the file meanwhile.
fn open_unchanging(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const SHARE_READ: u32 = 1;
        const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.share_mode(SHARE_READ);
        options.custom_flags(OPEN_REPARSE_POINT);
    }
    options.open(path)
}

/// `Ok(false)`: it does not exist.
fn plain_dir(path: &Path) -> Result<bool, Refusal> {
    match fs::symlink_metadata(path) {
        Ok(meta) if is_link(&meta) || !meta.is_dir() => Err(UNSAFE.into()),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(io(e)),
    }
}

/// `name.ext`, `name (2).ext`, `name (3).ext` …
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let path = Path::new(name);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()));
    let ext = ext.unwrap_or_default();
    let numbered = (2..).map(|n| format!("{stem} ({n}){ext}"));
    let mut names = std::iter::once(name.to_owned()).chain(numbered);
    let free = names.find(|n| fs::symlink_metadata(dir.join(n)).is_err());
    dir.join(free.unwrap_or_default())
}

/// A file that is being received. Without `commit` its part is deleted.
struct Receiving {
    rid: Uuid,
    file: Option<File>,
    part: PathBuf,
    dir: PathBuf,
    name: String,
}

impl Drop for Receiving {
    fn drop(&mut self) {
        // Closed first: Windows does not delete an open file.
        self.file = None;
        let _ = fs::remove_file(&self.part);
    }
}

pub struct Files {
    root: PathBuf,
    student: Option<Uuid>,
    receiving: Option<Receiving>,
}

impl Files {
    pub fn new(root: &str) -> Self {
        Self {
            root: root.into(),
            student: None,
            receiving: None,
        }
    }

    /// Folders between the root and the files of the student.
    fn base(&self) -> Vec<String> {
        self.student.map_or_else(
            || vec![SHARED_DIR.into()],
            |id| vec![STUDENTS_DIR.into(), id.to_string()],
        )
    }

    /// Path of a folder of the student; every step on the way must be an ordinary folder.
    fn folder(&self, folder: &str, create: bool) -> Result<Option<PathBuf>, Refusal> {
        if !valid_file_name(folder) {
            return Err(UNSAFE.into());
        }
        let mut path = self.root.clone();
        for step in self.base().iter().map(String::as_str).chain([folder]) {
            path.push(step);
            if plain_dir(&path)? {
                continue;
            }
            if !create {
                return Ok(None);
            }
            fs::create_dir(&path).map_err(io)?;
        }
        Ok(Some(path))
    }

    /// Drops a file that has not come to its end.
    pub fn cancel(&mut self) {
        self.receiving = None;
    }

    /// Another student, or nobody. The link `Mening papkam` follows.
    pub fn set_student(&mut self, student: Option<Uuid>) {
        self.student = student;
        let mut own = self.root.clone();
        for step in self.base() {
            own.push(step);
            let ready = plain_dir(&own).and_then(|exists| {
                if exists {
                    Ok(())
                } else {
                    fs::create_dir(&own).map_err(io)
                }
            });
            if let Err(e) = ready {
                tracing::error!("{}: {e}", own.display());
                return;
            }
        }
        #[cfg(windows)]
        {
            use linor_win::fs::{remove_junction, set_junction};
            let link = self.root.join(LINK_NAME);
            let done = match student {
                Some(_) => set_junction(&link, &own),
                None => remove_junction(&link),
            };
            if let Err(e) = done {
                tracing::error!("{}: {e}", link.display());
            }
        }
    }

    // ---- from the teacher ----

    pub fn save(&mut self, rid: Uuid, folder: &str, name: &str) -> Result<(), Refusal> {
        self.receiving = None;
        if !valid_file_name(name) {
            return Err(UNSAFE.into());
        }
        let dir = self.folder(folder, true)?.ok_or(UNSAFE)?;
        let part = dir.join(format!("{name}.part"));
        match fs::remove_file(&part) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(io(e)),
            _ => {}
        }
        // A new file: an existing one could be a link.
        let file = File::create_new(&part).map_err(io)?;
        self.receiving = Some(Receiving {
            rid,
            file: Some(file),
            part,
            dir,
            name: name.into(),
        });
        Ok(())
    }

    pub fn chunk(&mut self, rid: Uuid, bytes: &[u8]) {
        let Some(receiving) = self.receiving.as_mut().filter(|r| r.rid == rid) else {
            return;
        };
        if let Some(file) = &mut receiving.file {
            if let Err(e) = file.write_all(bytes) {
                tracing::error!("{}: {e}", receiving.part.display());
                // `end` finds no file and reports it.
                receiving.file = None;
            }
        }
    }

    /// The complete file, or `None` when it was not wanted.
    pub fn end(&mut self, rid: Uuid, commit: bool) -> Result<Option<PathBuf>, Refusal> {
        let Some(mut receiving) = self.receiving.take_if(|r| r.rid == rid) else {
            return Err("no such file".into());
        };
        if !commit {
            return Ok(None);
        }
        let file = receiving.file.take().ok_or("write error")?;
        file.sync_all().map_err(io)?;
        drop(file);
        let path = free_name(&receiving.dir, &receiving.name);
        fs::rename(&receiving.part, &path).map_err(io)?;
        Ok(Some(path))
    }

    // ---- to the teacher ----

    pub fn collect(&self, folder: &str) -> Result<Works, Refusal> {
        let mut works = Works::default();
        if let Some(dir) = self.folder(folder, false)? {
            works.walk(&dir, "");
        }
        Ok(works)
    }

    /// Copies a file of the student to the works. Returns its new name.
    pub fn submit(&self, from: &Path) -> Result<String, Refusal> {
        let name = from.file_name().unwrap_or_default().to_string_lossy();
        if !valid_file_name(&name) {
            return Err("name".into());
        }
        let mut source = File::open(from).map_err(io)?;
        if source.metadata().map_err(io)?.len() > SUBMIT_MAX_BYTES {
            return Err("too_large".into());
        }
        let dir = self.folder(SUBMIT_DIR, true)?.ok_or(UNSAFE)?;
        let path = free_name(&dir, &name);
        let mut copy = File::create_new(&path).map_err(io)?;
        if let Err(e) = std::io::copy(&mut source, &mut copy) {
            drop(copy);
            let _ = fs::remove_file(&path);
            return Err(io(e));
        }
        Ok(path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into())
    }
}

/// Files that the teacher will get.
#[derive(Default)]
pub struct Works {
    files: Vec<(String, PathBuf)>,
    total: u64,
    skipped: u32,
}

/// One opened file. It cannot change until all its bytes are read.
pub struct Work {
    pub rel_path: String,
    pub size: u64,
    file: File,
}

impl Work {
    pub fn chunks(&self) -> u64 {
        chunks(self.size)
    }

    /// The bytes of the next frame.
    pub fn read(&mut self) -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(FILE_CHUNK);
        let limit = FILE_CHUNK as u64;
        Read::by_ref(&mut self.file)
            .take(limit)
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

impl Works {
    /// Deeper than any real folder; it keeps the stack small.
    const MAX_DEPTH: usize = 32;

    fn walk(&mut self, dir: &Path, prefix: &str) {
        let Ok(entries) = fs::read_dir(dir) else {
            self.skipped += 1;
            return;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            // `metadata` of an entry does not follow links.
            let meta = entry.metadata().ok().filter(|m| !is_link(m));
            let Some(meta) = meta.filter(|_| valid_file_name(&name)) else {
                self.skipped += 1;
                continue;
            };
            let rel_path = format!("{prefix}{name}");
            if meta.is_dir() {
                if rel_path.matches('/').count() < Self::MAX_DEPTH {
                    self.walk(&entry.path(), &format!("{rel_path}/"));
                } else {
                    self.skipped += 1;
                }
            } else if self.files.len() >= COLLECT_MAX_FILES {
                self.skipped += 1;
            } else {
                self.files.push((rel_path, entry.path()));
            }
        }
        // The rest is opened one by one; `next` takes from the end.
        if prefix.is_empty() {
            self.files.reverse();
        }
    }

    /// Opens the next file; the ones that cannot be sent are only counted.
    pub fn next(&mut self) -> Option<Work> {
        while let Some((rel_path, path)) = self.files.pop() {
            let opened = open_unchanging(&path).and_then(|file| Ok((file.metadata()?, file)));
            if let Ok((meta, file)) = opened {
                let size = meta.len();
                let fits = self.total.saturating_add(size) <= COLLECT_MAX_BYTES;
                if meta.is_file() && !is_link(&meta) && fits {
                    self.total += size;
                    return Some(Work {
                        rel_path,
                        size,
                        file,
                    });
                }
            }
            self.skipped += 1;
        }
        None
    }

    pub fn done(&self, count: u32) -> CollectDone {
        CollectDone {
            count,
            skipped: self.skipped,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);

    impl Dir {
        fn new() -> (Self, Files) {
            let dir = std::env::temp_dir().join(format!("linor-files-{}", Uuid::new_v4()));
            fs::create_dir(&dir).unwrap();
            let files = Files::new(&dir.to_string_lossy());
            (Self(dir), files)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// `false`: links cannot be made here.
    fn link(link: &Path, target: &Path) -> bool {
        #[cfg(windows)]
        let made = linor_win::fs::set_junction(link, target).is_ok();
        #[cfg(not(windows))]
        let made = std::os::unix::fs::symlink(target, link).is_ok();
        made
    }

    fn receive(files: &mut Files, bytes: &[u8]) -> PathBuf {
        let rid = Uuid::new_v4();
        files.save(rid, "Dars", "a.b.txt").unwrap();
        for part in bytes.chunks(3) {
            files.chunk(rid, part);
        }
        files.end(rid, true).unwrap().unwrap()
    }

    #[test]
    fn received_files_get_free_names() {
        let (dir, mut files) = Dir::new();
        let shared = dir.0.join("Umumiy").join("Dars");
        assert_eq!(receive(&mut files, b"12345"), shared.join("a.b.txt"));
        assert_eq!(receive(&mut files, b"2"), shared.join("a.b (2).txt"));
        assert_eq!(receive(&mut files, b""), shared.join("a.b (3).txt"));
        assert_eq!(fs::read(shared.join("a.b.txt")).unwrap(), b"12345");
        files.set_student(Some(Uuid::nil()));
        let own = dir.0.join("Students").join(Uuid::nil().to_string());
        assert_eq!(receive(&mut files, b"1"), own.join("Dars").join("a.b.txt"));
    }

    #[test]
    fn an_unwanted_part_is_deleted() {
        let (dir, mut files) = Dir::new();
        let shared = dir.0.join("Umumiy").join("Dars");
        let empty = || fs::read_dir(&shared).unwrap().count() == 0;
        let rid = Uuid::new_v4();
        files.save(rid, "Dars", "a").unwrap();
        files.chunk(rid, b"1");
        assert!(!empty());
        assert!(files.end(Uuid::nil(), true).is_err());
        assert_eq!(files.end(rid, false), Ok(None));
        assert!(empty());
        // The pipe broke in the middle.
        files.save(rid, "Dars", "a").unwrap();
        drop(files);
        assert!(empty());
    }

    #[test]
    fn ways_out_are_refused() {
        let (dir, mut files) = Dir::new();
        for (folder, name) in [("..", "a"), ("a/b", "a"), ("Dars", "../a"), ("Dars", "C:a")] {
            let result = files.save(Uuid::nil(), folder, name);
            assert_eq!(result, Err(UNSAFE.into()), "{folder} {name}");
        }
        let outside = dir.0.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("secret"), "1").unwrap();
        fs::create_dir(dir.0.join("Umumiy")).unwrap();
        if !link(&dir.0.join("Umumiy").join("Dars"), &outside) {
            eprintln!("skipped: no links here");
            return;
        }
        assert_eq!(files.save(Uuid::nil(), "Dars", "a"), Err(UNSAFE.into()));
        assert_eq!(files.collect("Dars").err(), Some(UNSAFE.into()));
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
        // The folder of the student itself is a link.
        link(&dir.0.join("Students"), &outside);
        files.set_student(Some(Uuid::nil()));
        assert_eq!(files.save(Uuid::nil(), "Ish", "a"), Err(UNSAFE.into()));
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
    }

    fn all(files: &Files) -> (Vec<String>, u32) {
        let mut works = files.collect("Topshiriq").unwrap();
        let mut names = Vec::new();
        while let Some(mut work) = works.next() {
            let mut size = 0;
            for _ in 0..work.chunks() {
                size += work.read().unwrap().len() as u64;
            }
            assert_eq!(size, work.size);
            names.push(work.rel_path);
        }
        (names, works.done(0).skipped)
    }

    #[test]
    fn works_are_listed_with_their_folders() {
        let (dir, files) = Dir::new();
        assert_eq!(all(&files), (vec![], 0));
        let base = dir.0.join("Umumiy").join("Topshiriq");
        fs::create_dir_all(base.join("b").join("c")).unwrap();
        fs::write(base.join("a.txt"), vec![1; FILE_CHUNK + 5]).unwrap();
        fs::write(base.join("b").join("c").join("d"), "").unwrap();
        fs::write(base.join("z"), "1").unwrap();
        let names = |list: &[&str]| list.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        assert_eq!(all(&files), (names(&["a.txt", "b/c/d", "z"]), 0));
        let outside = dir.0.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("secret"), "1").unwrap();
        if link(&base.join("link"), &outside) {
            assert_eq!(all(&files), (names(&["a.txt", "b/c/d", "z"]), 1));
        }
    }

    #[test]
    fn too_many_works() {
        let (dir, files) = Dir::new();
        let base = dir.0.join("Umumiy").join("Topshiriq");
        fs::create_dir_all(&base).unwrap();
        for i in 0..COLLECT_MAX_FILES + 3 {
            fs::write(base.join(i.to_string()), "").unwrap();
        }
        let (names, skipped) = all(&files);
        assert_eq!((names.len(), skipped), (COLLECT_MAX_FILES, 3));
    }

    #[test]
    fn submitted_file_is_a_copy() {
        let (dir, files) = Dir::new();
        let own = dir.0.join("ish.docx");
        fs::write(&own, "1").unwrap();
        assert_eq!(files.submit(&own), Ok("ish.docx".into()));
        assert_eq!(files.submit(&own), Ok("ish (2).docx".into()));
        assert!(own.exists());
        assert_eq!(all(&files).0, ["ish (2).docx", "ish.docx"]);
        let big = File::create(dir.0.join("big")).unwrap();
        big.set_len(SUBMIT_MAX_BYTES + 1).unwrap();
        assert_eq!(files.submit(&dir.0.join("big")), Err("too_large".into()));
    }
}
