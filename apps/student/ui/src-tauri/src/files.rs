//! Files of the teacher and works of the student (7.4). Everything here runs with the rights of
//! the user, so a link that the student made leads nowhere new; it is still not followed.

use crate::link::SHORT_S;
use crate::state::UiState;
use crate::windows;
use linor_core::consts::{
    COLLECT_MAX_BYTES, COLLECT_MAX_FILES, COLLECT_MAX_LEFT, COMMON_DIR, FILE_WINDOW,
    LINOR_DATA_DIR, STUDENTS_DIR, SUBMIT_DIR, SUBMIT_MAX_BYTES,
};
use linor_core::files::{free_path, is_link, numbered, valid_name, valid_rel_path};
use linor_core::proto::{LeftFile, LeftWhy, UiMsg, WorksOf};
use std::collections::HashMap;
use std::fs::{symlink_metadata, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::mpsc::Sender;
use uuid::Uuid;

const FRAME: usize = 1 << 20;

/// The code of the reason for the agent.
type Result<T> = std::result::Result<T, &'static str>;

/// For the writer of the pipe.
pub enum Out {
    Msg(UiMsg),
    /// `file.chunk` and its binary frame.
    Chunk(Uuid, Vec<u8>),
}

/// The folder of the present student, or the common one. `None`: it does not exist.
fn folder(root: &Path, student: Option<Uuid>, name: &str, create: bool) -> Result<Option<PathBuf>> {
    let base = match student {
        Some(id) => vec![STUDENTS_DIR.to_owned(), id.to_string()],
        None => vec![COMMON_DIR.to_owned()],
    };
    if !valid_name(name) {
        return Err("name");
    }
    let mut path = root.to_owned();
    for part in base.iter().map(String::as_str).chain([name]) {
        path.push(part);
        match symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() && !is_link(&meta) => {}
            Ok(_) => return Err("unsafe_path"),
            Err(e) if e.kind() == ErrorKind::NotFound && !create => return Ok(None),
            Err(_) => std::fs::create_dir_all(&path).map_err(|_| "disk")?,
        }
    }
    Ok(Some(path))
}

/// A file that is being received. The part is deleted unless it is renamed.
struct Saving {
    /// `None` after a failed write.
    file: Option<File>,
    part: PathBuf,
    dir: PathBuf,
    name: String,
}

impl Drop for Saving {
    fn drop(&mut self) {
        self.file = None;
        let _ = std::fs::remove_file(&self.part);
    }
}

fn same_content(a: &Path, b: &Path) -> bool {
    let open = |path: &Path| -> std::io::Result<(File, u64)> {
        let meta = symlink_metadata(path)?;
        if !meta.is_file() || is_link(&meta) {
            return Err(ErrorKind::InvalidInput.into());
        }
        Ok((File::open(path)?, meta.len()))
    };
    let same = || -> std::io::Result<bool> {
        let ((a, size), (b, other)) = (open(a)?, open(b)?);
        if size != other {
            return Ok(false);
        }
        let (mut a, mut b) = (a.take(size), b.take(size));
        let (mut left, mut right) = (Vec::new(), Vec::new());
        loop {
            left.clear();
            right.clear();
            a.by_ref().take(FRAME as u64).read_to_end(&mut left)?;
            b.by_ref().take(FRAME as u64).read_to_end(&mut right)?;
            if left != right || left.is_empty() {
                return Ok(left == right);
            }
        }
    };
    same().unwrap_or(false)
}

/// The transfers of one connection to the agent.
pub struct Files {
    root: PathBuf,
    saving: HashMap<Uuid, Saving>,
    out: Sender<Out>,
    /// Held while the files of one folder are sent.
    turn: Arc<Mutex<()>>,
    /// `file.next` for the collections and the installers.
    next: HashMap<Uuid, mpsc::Sender<()>>,
}

impl Files {
    pub fn new(root: &Path, out: Sender<Out>) -> Self {
        Self {
            root: root.to_owned(),
            saving: HashMap::new(),
            out,
            turn: Arc::default(),
            next: HashMap::new(),
        }
    }

    /// `file.next`.
    pub fn next(&mut self, rid: Uuid) {
        if self.next.get(&rid).is_some_and(|n| n.send(()).is_err()) {
            self.next.remove(&rid);
        }
    }

    /// The bytes of an installer (12.1): one `file.chunk` for every `file.next`.
    pub fn send(&mut self, rid: Uuid, mut file: File) {
        let (ready, next) = mpsc::channel::<()>();
        self.next.insert(rid, ready);
        let out = self.out.clone();
        std::thread::spawn(move || {
            while next.recv().is_ok() {
                let mut bytes = Vec::with_capacity(FRAME);
                let read = (&mut file).take(FRAME as u64).read_to_end(&mut bytes);
                // The agent counts: a file that ends too early is refused.
                if read.is_err() || bytes.is_empty() {
                    return;
                }
                if out.blocking_send(Out::Chunk(rid, bytes)).is_err() {
                    return;
                }
            }
        });
    }

    /// The agent has all of it, or does not want it.
    pub fn sent(&mut self, rid: Uuid) {
        self.next.remove(&rid);
    }

    /// `file.save`.
    pub fn save(&mut self, student: Option<Uuid>, rid: Uuid, dir: &str, name: &str) -> Result<()> {
        if !valid_name(name) {
            return Err("name");
        }
        let dir = folder(&self.root, student, dir, true)?.ok_or("disk")?;
        let part = format!("{name}.part");
        let old = dir.join(&part);
        if !self.saving.values().any(|s| s.part == old) {
            // Left by a computer that was switched off.
            let _ = std::fs::remove_file(&old);
        }
        let part = free_path(&dir, &part);
        let file = File::create_new(&part).map_err(|_| "disk")?;
        let saving = Saving {
            file: Some(file),
            part,
            dir,
            name: name.to_owned(),
        };
        self.saving.insert(rid, saving);
        Ok(())
    }

    /// `file.chunk`. A failure is told at the end.
    pub fn chunk(&mut self, rid: Uuid, bytes: &[u8]) {
        if let Some(saving) = self.saving.get_mut(&rid) {
            let written = saving.file.as_mut().map(|f| f.write_all(bytes));
            if !matches!(written, Some(Ok(()))) {
                saving.file = None;
            }
        }
    }

    /// `file.end`. Returns the new file, or `None` after a refusal of the agent.
    pub fn end(&mut self, rid: Uuid, commit: bool) -> Result<Option<PathBuf>> {
        let mut saving = self.saving.remove(&rid).ok_or("disk")?;
        if !commit {
            return Ok(None);
        }
        // Windows does not rename an open file.
        drop(saving.file.take().ok_or("disk")?);
        for path in numbered(&saving.dir, &saving.name) {
            if symlink_metadata(&path).is_err() {
                std::fs::rename(&saving.part, &path).map_err(|_| "disk")?;
                return Ok(Some(path));
            }
            // The teacher sends everything again after a failure; the same file is not needed
            // twice.
            if same_content(&saving.part, &path) {
                return Ok(Some(path));
            }
        }
        Err("disk")
    }

    /// `file.collect`, in a thread of its own.
    pub fn collect(&mut self, student: Option<Uuid>, rid: Uuid, name: String, more: Vec<WorksOf>) {
        let (ready, next) = mpsc::channel();
        for _ in 0..FILE_WINDOW {
            let _ = ready.send(());
        }
        self.next.insert(rid, ready);
        let (root, out, turn) = (self.root.clone(), self.out.clone(), self.turn.clone());
        std::thread::spawn(move || {
            let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
            // The end of the connection ends `next`.
            let mut send = |item| next.recv().is_ok() && out.blocking_send(item).is_ok();
            let mut sums = Sums::default();
            let mut one = |student, prefix: &str| match folder(&root, student, &name, false)? {
                Some(dir) => send_files(&dir, prefix, rid, &mut send, &mut sums),
                None => Ok(()),
            };
            let mut sent = one(student, "");
            let mut lost = 0;
            for place in more {
                // The work of the present student matters most; a place that cannot be read is
                // told as one file that stayed.
                match sent.and_then(|()| one(place.student, &format!("{}/", place.dir))) {
                    Err(e) if sent.is_ok() && ["disk", "unsafe_path"].contains(&e) => lost += 1,
                    result => sent = result,
                }
            }
            for file in std::mem::take(&mut sums.left) {
                let _ = out.blocking_send(Out::Msg(UiMsg::FileLeft { rid, file }));
            }
            let _ = out.blocking_send(Out::Msg(UiMsg::Re {
                rid,
                ok: sent.is_ok(),
                msg: sent.err().unwrap_or_default().into(),
                count: u32::try_from(sums.count).unwrap_or(u32::MAX),
                skipped: sums.skipped + lost,
            }));
        });
    }
}

/// One collection: files that were sent, files that were not, and bytes.
#[derive(Default)]
struct Sums {
    count: usize,
    skipped: u32,
    /// The first of the files that were not sent.
    left: Vec<LeftFile>,
    total: u64,
}

impl Sums {
    fn leave(&mut self, name: &str, size: u64, why: LeftWhy) {
        self.skipped += 1;
        if self.left.len() < COLLECT_MAX_LEFT {
            let name = name.to_owned();
            self.left.push(LeftFile { name, size, why });
        }
    }
}

/// Sends the files of the folder; `top` comes before their names.
fn send_files(
    dir: &Path,
    top: &str,
    rid: Uuid,
    out: &mut dyn FnMut(Out) -> bool,
    sums: &mut Sums,
) -> Result<()> {
    let mut dirs = vec![(dir.to_owned(), top.to_owned())];
    while let Some((dir, prefix)) = dirs.pop() {
        // Silence would mean that the student has handed in nothing.
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) if prefix == top => return Err("disk"),
            Err(_) => {
                sums.skipped += 1;
                continue;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else {
                sums.skipped += 1;
                continue;
            };
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_str().filter(|n| valid_name(n));
            let meta = symlink_metadata(&path).ok().filter(|m| !is_link(m));
            let (Some(name), Some(meta)) = (name, meta) else {
                sums.leave(&entry.file_name().to_string_lossy(), 0, LeftWhy::Other);
                continue;
            };
            let rel_path = format!("{prefix}{name}");
            if !valid_rel_path(&rel_path) {
                sums.leave(name, meta.len(), LeftWhy::Other);
                continue;
            }
            if meta.is_dir() {
                dirs.push((path, format!("{rel_path}/")));
                continue;
            }
            let file = File::open(&path).and_then(|f| f.metadata().map(|m| (f, m.len())));
            let fits = |size: u64| sums.total.saturating_add(size) <= COLLECT_MAX_BYTES;
            let (file, size) = match file {
                Ok((file, size)) if sums.count < COLLECT_MAX_FILES && fits(size) => (file, size),
                Ok((_, size)) => {
                    let many = sums.count >= COLLECT_MAX_FILES;
                    let why = if many {
                        LeftWhy::TooMany
                    } else {
                        LeftWhy::TooLarge
                    };
                    sums.leave(&rel_path, size, why);
                    continue;
                }
                Err(_) => {
                    sums.leave(&rel_path, meta.len(), LeftWhy::InUse);
                    continue;
                }
            };
            // A small file is read before its size is told: it may change meanwhile.
            let mut small = Vec::new();
            let is_small = size <= FRAME as u64;
            if is_small && (&file).take(FRAME as u64).read_to_end(&mut small).is_err() {
                sums.leave(&rel_path, size, LeftWhy::InUse);
                continue;
            }
            let (mut file, mut small) = (file, small.as_slice());
            let (source, size): (&mut dyn Read, u64) = if is_small {
                let size = small.len() as u64;
                (&mut small, size)
            } else {
                (&mut file, size)
            };
            sums.count += 1;
            sums.total += size;
            send_file(source, rid, rel_path, size, out)?;
        }
    }
    Ok(())
}

/// Sends exactly `size` bytes: the agent counts them.
fn send_file(
    file: &mut dyn Read,
    rid: Uuid,
    rel_path: String,
    size: u64,
    out: &mut dyn FnMut(Out) -> bool,
) -> Result<()> {
    if !out(Out::Msg(UiMsg::FileData {
        rid,
        rel_path,
        size,
    })) {
        return Err("closed");
    }
    let (mut left, mut whole) = (size, true);
    while left > 0 {
        let frame = left.min(FRAME as u64);
        let mut bytes = vec![0; usize::try_from(frame).unwrap_or(FRAME)];
        // A file that became shorter is filled up with zeros and the collection fails.
        whole = whole && file.read_exact(&mut bytes).is_ok();
        if !out(Out::Chunk(rid, bytes)) {
            return Err("closed");
        }
        left -= frame;
    }
    if whole {
        Ok(())
    } else {
        Err("the file has changed")
    }
}

/// Tells about a file of the teacher.
pub fn received(app: &AppHandle, file: &Path) {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let folder = file.parent().unwrap_or(file);
    let state = app.state::<UiState>();
    state.lock().file_received(&name, folder, SHORT_S);
    windows::update_notice(app);
    let _ = app.emit("changed", ());
}

/// "Topshirish" of the tray menu (7.4.5).
pub fn submit(app: &AppHandle) {
    let here = app.clone();
    app.dialog().file().pick_file(move |path| {
        let Some(source) = path.and_then(|p| p.into_path().ok()) else {
            return;
        };
        // The answer comes on the thread of the windows.
        std::thread::spawn(move || {
            let student = here
                .state::<UiState>()
                .lock()
                .student
                .as_ref()
                .map(|s| s.id);
            let copied = copy_in(Path::new(LINOR_DATA_DIR), student, &source);
            let (file, code) = match &copied {
                Ok(file) => (file, "submitted"),
                Err("too_large") => (&source, "submit_too_large"),
                Err("name") => (&source, "submit_bad_name"),
                Err(_) => (&source, "submit_failed"),
            };
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let params = [("name".to_owned(), name.into_owned())].into();
            let state = here.state::<UiState>();
            state.lock().add_notice(code, params, SHORT_S);
            windows::update_notice(&here);
            let _ = here.emit("changed", ());
        });
    });
}

fn copy_in(root: &Path, student: Option<Uuid>, source: &Path) -> Result<PathBuf> {
    let name = source.file_name().and_then(|n| n.to_str());
    let name = name.filter(|n| valid_name(n)).ok_or("name")?;
    let meta = std::fs::metadata(source).map_err(|_| "disk")?;
    if !meta.is_file() {
        return Err("disk");
    }
    if meta.len() > SUBMIT_MAX_BYTES {
        return Err("too_large");
    }
    let dir = folder(root, student, SUBMIT_DIR, true)?.ok_or("disk")?;
    let target = free_path(&dir, name);
    if std::fs::copy(source, &target).is_err() {
        let _ = std::fs::remove_file(&target);
        return Err("disk");
    }
    Ok(target)
}

/// "Ochish" in the notice about files.
#[tauri::command]
pub fn open_folder(state: tauri::State<UiState>) {
    let folder = state.lock().notice_folder();
    #[cfg(windows)]
    if let Some(Err(e)) = folder.map(linor_win::shell::open) {
        tracing::warn!("open: {e}");
    }
    #[cfg(not(windows))]
    drop(folder);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    struct Root(PathBuf);

    impl Root {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("linor-ui-{}", Uuid::new_v4()));
            std::fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn files(&self) -> (Files, mpsc::Receiver<Out>) {
            let (tx, rx) = mpsc::channel(1000);
            (Files::new(&self.0, tx), rx)
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn link(link: &Path, target: &Path) {
        #[cfg(windows)]
        linor_win::fs::set_junction(link, target).unwrap();
        #[cfg(not(windows))]
        std::os::unix::fs::symlink(target, link).unwrap();
    }

    #[test]
    fn an_installer_goes_as_the_agent_asks() {
        let root = Root::new();
        let (mut files, mut rx) = root.files();
        let path = root.0.join("a.exe");
        let bytes = vec![7; FRAME + 3];
        std::fs::write(&path, &bytes).unwrap();
        let rid = Uuid::new_v4();
        files.send(rid, File::open(&path).unwrap());
        assert!(rx.try_recv().is_err());
        let mut got = Vec::new();
        for _ in 0..2 {
            files.next(rid);
            match rx.blocking_recv() {
                Some(Out::Chunk(id, part)) if id == rid => got.extend(part),
                _ => panic!("no chunk"),
            }
        }
        assert!(got == bytes);
        // The end of the file, and the answer of the agent.
        files.next(rid);
        files.sent(rid);
        assert!(files.next.is_empty());
        assert!(rx.try_recv().is_err());
    }

    fn names(dir: &Path) -> Vec<String> {
        let entries = std::fs::read_dir(dir).unwrap();
        let mut names: Vec<_> = entries
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// Collects until `re`: the files and the answer.
    fn collected(
        files: &mut Files,
        rx: &mut mpsc::Receiver<Out>,
        name: &str,
    ) -> (Vec<(String, Vec<u8>)>, UiMsg) {
        files.collect(None, Uuid::nil(), name.into(), Vec::new());
        answered(files, rx)
    }

    fn answered(
        files: &mut Files,
        rx: &mut mpsc::Receiver<Out>,
    ) -> (Vec<(String, Vec<u8>)>, UiMsg) {
        let mut list: Vec<(String, Vec<u8>)> = Vec::new();
        loop {
            match rx.blocking_recv().unwrap() {
                Out::Msg(UiMsg::FileData { rel_path, .. }) => {
                    list.push((rel_path, Vec::new()));
                    files.next(Uuid::nil());
                }
                Out::Chunk(_, bytes) => {
                    list.last_mut().unwrap().1.extend(bytes);
                    files.next(Uuid::nil());
                }
                Out::Msg(UiMsg::FileLeft { .. }) => {}
                Out::Msg(re) => {
                    list.sort();
                    return (list, re);
                }
            }
        }
    }

    fn re(ok: bool, msg: &str, count: u32, skipped: u32) -> UiMsg {
        UiMsg::Re {
            rid: Uuid::nil(),
            ok,
            msg: msg.into(),
            count,
            skipped,
        }
    }

    #[test]
    fn a_file_is_saved_or_forgotten() {
        let root = Root::new();
        let (mut files, _rx) = root.files();
        let student = Uuid::new_v4();
        let dars = root
            .0
            .join("Students")
            .join(student.to_string())
            .join("Dars");
        let mut save = |text: &str, commit| {
            let rid = Uuid::new_v4();
            files.save(Some(student), rid, "Dars", "a.txt").unwrap();
            assert!(dars.join("a.txt.part").exists());
            files.chunk(rid, text.as_bytes());
            files.end(rid, commit).unwrap()
        };
        assert_eq!(save("1", true), Some(dars.join("a.txt")));
        assert_eq!(save("bad", false), None);
        assert_eq!(save("2", true), Some(dars.join("a (2).txt")));
        // The teacher sends them again.
        assert_eq!(save("1", true), Some(dars.join("a.txt")));
        assert_eq!(save("2", true), Some(dars.join("a (2).txt")));
        assert_eq!(names(&dars), ["a (2).txt", "a.txt"]);
        // The agent goes away in the middle.
        files
            .save(Some(student), Uuid::new_v4(), "Dars", "b")
            .unwrap();
        drop(files);
        assert_eq!(names(&dars), ["a (2).txt", "a.txt"]);

        let (mut files, _rx) = root.files();
        for (dir, name) in [("..", "a"), ("a", "../a"), ("a", r"C:\a"), ("a/b", "a")] {
            assert_eq!(files.save(None, Uuid::new_v4(), dir, name), Err("name"));
        }
    }

    #[test]
    fn links_are_not_followed() {
        let root = Root::new();
        let secret = root.0.join("secret");
        std::fs::create_dir(&secret).unwrap();
        std::fs::write(secret.join("s.txt"), "s").unwrap();
        let common = root.0.join("Umumiy");
        std::fs::create_dir_all(common.join("Topshiriq")).unwrap();
        std::fs::write(common.join("Topshiriq").join("a.txt"), "a").unwrap();
        link(&common.join("Dars"), &secret);
        link(&common.join("Topshiriq").join("in"), &secret);
        let (mut files, mut rx) = root.files();
        let saved = files.save(None, Uuid::new_v4(), "Dars", "a");
        assert_eq!(saved, Err("unsafe_path"));
        let answer = collected(&mut files, &mut rx, "Dars");
        assert_eq!(answer, (Vec::new(), re(false, "unsafe_path", 0, 0)));
        let answer = collected(&mut files, &mut rx, "Topshiriq");
        let only = vec![("a.txt".to_owned(), b"a".to_vec())];
        assert_eq!(answer, (only, re(true, "", 1, 1)));
        assert_eq!(names(&secret), ["s.txt"]);
    }

    #[test]
    fn works_of_everybody_are_collected() {
        let root = Root::new();
        let (present, left) = (Uuid::new_v4(), Uuid::new_v4());
        let put = |parts: &[&str], text: &str| {
            let dir = parts
                .iter()
                .fold(root.0.clone(), |dir, part| dir.join(part));
            std::fs::create_dir_all(dir.join("Topshiriq")).unwrap();
            std::fs::write(dir.join("Topshiriq").join("ish.txt"), text).unwrap();
        };
        put(&["Students", &present.to_string()], "1");
        put(&["Students", &left.to_string()], "2");
        put(&["Umumiy"], "3");
        // A student without a folder, and one whose folder leads away.
        let away = Uuid::new_v4();
        let secret = root.0.join("Students").join(left.to_string());
        link(&root.0.join("Students").join(away.to_string()), &secret);
        let more = [
            (Some(left), "Vali"),
            (Some(Uuid::new_v4()), "Hech kim"),
            (Some(away), "Ali"),
            (None, "Umumiy"),
        ];
        let more = more.map(|(student, dir)| WorksOf {
            student,
            dir: dir.into(),
        });
        let (mut files, mut rx) = root.files();
        files.collect(Some(present), Uuid::nil(), "Topshiriq".into(), more.into());
        let list = [
            ("Umumiy/ish.txt".to_owned(), b"3".to_vec()),
            ("Vali/ish.txt".to_owned(), b"2".to_vec()),
            ("ish.txt".to_owned(), b"1".to_vec()),
        ];
        let answer = answered(&mut files, &mut rx);
        assert_eq!(answer, (list.into(), re(true, "", 3, 1)));
    }

    #[test]
    fn works_are_collected_within_the_limits() {
        let root = Root::new();
        let dir = root.0.join("Umumiy").join("Topshiriq");
        let (mut files, mut rx) = root.files();
        let empty = collected(&mut files, &mut rx, "Topshiriq");
        assert_eq!(empty, (Vec::new(), re(true, "", 0, 0)));

        std::fs::create_dir_all(dir.join("x").join("y")).unwrap();
        let big = vec![7; FRAME + 1];
        std::fs::write(dir.join("x").join("y").join("big"), &big).unwrap();
        std::fs::write(dir.join("empty"), "").unwrap();
        // The size counts, not the space on the disk.
        let huge = File::create(dir.join("huge")).unwrap();
        huge.set_len(COLLECT_MAX_BYTES + 1).unwrap();
        let (list, answer) = collected(&mut files, &mut rx, "Topshiriq");
        assert_eq!(
            list,
            [("empty".to_owned(), vec![]), ("x/y/big".to_owned(), big)]
        );
        assert_eq!(answer, re(true, "", 2, 1));
        files.collect(None, Uuid::nil(), "Topshiriq".into(), Vec::new());
        let left = loop {
            match rx.blocking_recv().unwrap() {
                Out::Msg(UiMsg::FileLeft { file, .. }) => break file,
                _ => files.next(Uuid::nil()),
            }
        };
        assert_eq!((left.name.as_str(), left.why), ("huge", LeftWhy::TooLarge));
        assert_eq!(left.size, COLLECT_MAX_BYTES + 1);
        assert!(matches!(
            rx.blocking_recv(),
            Some(Out::Msg(UiMsg::Re { .. }))
        ));

        for n in 0..COLLECT_MAX_FILES {
            std::fs::write(dir.join(format!("f{n}")), "").unwrap();
        }
        let (list, answer) = collected(&mut files, &mut rx, "Topshiriq");
        assert_eq!(list.len(), COLLECT_MAX_FILES);
        assert_eq!(answer, re(true, "", 200, 3));
    }

    #[test]
    fn a_work_is_copied() {
        let root = Root::new();
        let source = root.0.join("ish.txt");
        std::fs::write(&source, "1").unwrap();
        let dir = root.0.join("Umumiy").join("Topshiriq");
        assert_eq!(copy_in(&root.0, None, &source), Ok(dir.join("ish.txt")));
        assert_eq!(copy_in(&root.0, None, &source), Ok(dir.join("ish (2).txt")));
        let large = File::create(root.0.join("large")).unwrap();
        large.set_len(SUBMIT_MAX_BYTES + 1).unwrap();
        let refused = copy_in(&root.0, None, &root.0.join("large"));
        assert_eq!(refused, Err("too_large"));
        assert_eq!(names(&dir), ["ish (2).txt", "ish.txt"]);
    }
}
