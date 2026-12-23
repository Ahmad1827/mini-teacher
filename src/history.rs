//! VS Code keeps a copy of every file you save ("Local History"), on Windows and inside WSL.
//! Comparing each new copy with the one before shows what was saved, from now on: older copies are
//! only there to compare with.
//!
//! Layout: History/<one folder per file>/<random>.<ext>, plus entries.json naming the real file.
use crate::{
    lines::{is_code, split, Text},
    typing::{shows, Typing},
};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};

/// VS Code may rewrite the newest copy for a while without its folder looking changed.
const WARM: Duration = Duration::from_secs(120);
/// How long one scan may spend on finding out which folder belongs to which file.
const LOOKUP: Duration = Duration::from_millis(100);
/// A copy shows up within a second or so of the save. An open file that is still different after this
/// long was not changed by VS Code.
const PATIENCE: Duration = Duration::from_secs(2);
const MAX_BYTES: u64 = 1_000_000;

pub struct Save {
    pub file: String,
    /// Typed by hand.
    pub lines: u32,
    /// Everything else: pasted, or written by a program.
    pub pasted: u32,
}

pub struct Shelf {
    root: PathBuf,
    /// What to put before a path in entries.json to open that file from here.
    disk: String,
    /// When each folder last got a new copy. None until the first look.
    stamps: Option<HashMap<String, SystemTime>>,
    warm: HashMap<String, Instant>,
    texts: HashMap<String, Text>,
    /// The newest copy that was read of each file, so that it is not read again for nothing.
    read: HashMap<String, (SystemTime, PathBuf)>,
    /// The real file of each folder, and the folders still to be looked up.
    files: HashMap<String, PathBuf>,
    unknown: Vec<(SystemTime, String)>,
    /// Open files that are not what VS Code saved last.
    odd: HashMap<String, Vec<String>>,
    /// When the open files were last looked at, and how long to wait in between.
    looked: Option<Instant>,
    patience: Duration,
}

impl Shelf {
    pub fn new(root: PathBuf, disk: impl Into<String>) -> Self {
        let (warm, texts, read, files) = Default::default();
        Shelf { root, disk: disk.into(), stamps: None, warm, texts, read, files, unknown: Vec::new(), odd: HashMap::new(), looked: None, patience: PATIENCE }
    }

    /// What was saved since the last scan. The first one finds nothing: it is where counting starts.
    pub fn scan(&mut self, typing: &Mutex<Typing>) -> io::Result<Vec<Save>> {
        let mut now = HashMap::new();
        for entry in fs::read_dir(&self.root)?.flatten() {
            if let Some(at) = entry.metadata().ok().filter(|m| m.is_dir()).and_then(|m| m.modified().ok()) {
                now.insert(entry.file_name().to_string_lossy().into_owned(), at);
            }
        }
        self.warm.retain(|_, t| t.elapsed() < WARM);
        let mut saves = Vec::new();
        let changed: Vec<String> = match &self.stamps {
            None => {
                self.unknown = now.iter().map(|(name, at)| (*at, name.clone())).collect();
                self.unknown.sort();
                Vec::new()
            }
            Some(before) => now.keys().filter(|n| before.get(*n) != now.get(*n) || self.warm.contains_key(*n)).cloned().collect(),
        };
        for name in changed {
            match self.folder(&name, typing) {
                Ok(save) => saves.extend(save),
                // As if it had not changed yet, so it is tried again.
                Err(_) => {
                    let before = self.stamps.as_ref().and_then(|s| s.get(&name)).copied();
                    match before {
                        Some(at) => now.insert(name, at),
                        None => now.remove(&name),
                    };
                }
            }
        }
        self.stamps = Some(now);
        self.look_up();
        if self.looked.is_none_or(|t| t.elapsed() >= self.patience) {
            let title = typing.lock().unwrap().title().to_string();
            self.set_aside(&title);
            self.looked = Some(Instant::now());
        }
        Ok(saves)
    }

    fn folder(&mut self, name: &str, typing: &Mutex<Typing>) -> io::Result<Option<Save>> {
        let mut copies = copies(&self.root.join(name))?;
        let Some(newest) = copies.pop() else { return Ok(None) };
        if self.read.get(name) == Some(&newest) {
            return Ok(None);
        }
        let lines = split(&fs::read(&newest.1)?);
        let known = self.texts.contains_key(name);
        if !known {
            // Compare with the copy before. A new folder with many copies is a file that was renamed.
            let new = self.stamps.as_ref().is_none_or(|s| !s.contains_key(name));
            let text = match copies.pop() {
                Some(_) if new => Text::new(lines.clone()),
                Some(c) => Text::new(split(&fs::read(c.1)?)),
                None => Text::default(),
            };
            self.texts.insert(name.into(), text);
            self.warm.insert(name.into(), Instant::now());
        }
        if !self.files.contains_key(name) {
            self.files.extend(real_file(&self.root.join(name), &self.disk).map(|f| (name.into(), f)));
        }
        self.read.insert(name.into(), newest.clone());
        let text = self.texts.get_mut(name).unwrap();
        if text.is(&lines) {
            return Ok(None);
        }
        self.warm.insert(name.into(), Instant::now());
        // New files have no name for the first minutes, but their copies do have the right ending.
        let label = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
        let file = self.files.get(name).and_then(|f| label(f));
        let ending = newest.1.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
        let first = !known && copies.is_empty() && text.is(&[]);
        let (mut all, mut typed) = (0, 0);
        text.update(&lines, |letters| {
            all = letters.len();
            typed = typing.lock().unwrap().claim(file.as_ref().unwrap_or(&ending), letters, first);
            typed * 2 > all
        });
        // Whatever else is in a first save may be older than today.
        let pasted = if first { 0 } else { all - typed };
        Ok((all > 0).then(|| Save { file: file.unwrap_or("a new file".into()), lines: typed as u32, pasted: pasted as u32 }))
    }

    fn look_up(&mut self) {
        let began = Instant::now();
        while began.elapsed() < LOOKUP {
            let Some((_, name)) = self.unknown.pop() else { return };
            self.files.extend(real_file(&self.root.join(&name), &self.disk).map(|f| (name, f)));
        }
    }

    /// If the file that is open in VS Code changes without VS Code saving it, another program did that.
    /// Take it as it is now, so that your next save only shows what you add.
    fn set_aside(&mut self, title: &str) {
        let mut odd = HashMap::new();
        let open = |f: &Path| {
            let mut parts = f.iter().rev().map(|p| p.to_string_lossy());
            parts.next().is_some_and(|name| shows(title, &name)) && parts.any(|dir| shows(title, &dir))
        };
        for (name, file) in self.files.iter().filter(|(_, f)| open(f)) {
            let small = fs::metadata(file).is_ok_and(|m| m.len() <= MAX_BYTES);
            let Some(now) = fs::read(file).ok().filter(|_| small).map(|t| split(&t)) else { continue };
            if !self.texts.contains_key(name) {
                let Some(copy) = copies(&self.root.join(name)).ok().and_then(|mut c| c.pop()) else { continue };
                let Ok(saved) = fs::read(copy.1) else { continue };
                self.texts.insert(name.clone(), Text::new(split(&saved)));
            }
            let text = self.texts.get_mut(name).unwrap();
            if text.is(&now) {
                continue;
            }
            // VS Code may be saving it right now. If so, its copy is here by the next look.
            if self.odd.get(name) == Some(&now) {
                text.update(&now, |_| false);
            } else {
                odd.insert(name.clone(), now);
            }
        }
        self.odd = odd;
    }
}

/// The saved copies of one file that are code, oldest first.
fn copies(dir: &Path) -> io::Result<Vec<(SystemTime, PathBuf)>> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir)? {
        let e = e?;
        let meta = e.metadata()?;
        if is_code(&e.file_name().to_string_lossy()) && meta.len() <= MAX_BYTES {
            out.push((meta.modified()?, e.path()));
        }
    }
    out.sort();
    Ok(out)
}

/// "vscode-remote://wsl%2Bubuntu/home/me/a.cpp" and "file:///c%3A/me/a.cpp" as paths that open from here.
fn real_file(folder: &Path, disk: &str) -> Option<PathBuf> {
    let index: serde_json::Value = serde_json::from_slice(&fs::read(folder.join("entries.json")).ok()?).ok()?;
    let (_, rest) = index["resource"].as_str()?.split_once("://")?;
    let path = rest[rest.find('/')?..].as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < path.len() {
        let hex = path.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (path[i], hex) {
            (b'%', Some(b)) => (out.push(b), i += 3).1,
            (b, _) => (out.push(b), i += 1).1,
        }
    }
    let mut path = String::from_utf8(out).ok()?;
    if path.as_bytes().get(2) == Some(&b':') {
        path.remove(0);
    }
    path.insert_str(0, disk);
    Some(PathBuf::from(if cfg!(windows) { path.replace('/', "\\") } else { path }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A VS Code with a project called "lesson", and someone at the keyboard.
    struct Fake {
        dir: PathBuf,
        shelf: Shelf,
        typing: Mutex<Typing>,
        clock: u64,
    }
    impl Fake {
        fn new() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!("mini-teacher-history-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir_all(dir.join("History")).unwrap();
            fs::create_dir_all(dir.join("disk/lesson")).unwrap();
            let shelf = Shelf { patience: Duration::ZERO, ..Shelf::new(dir.join("History"), dir.join("disk").to_string_lossy()) };
            Fake { dir, shelf, typing: Mutex::default(), clock: 1000 }
        }
        /// VS Code puts a copy in a folder. Its time only has to be later than the others'.
        fn copy(&mut self, folder: &str, id: &str, text: &str) {
            let p = self.dir.join("History").join(folder);
            fs::create_dir_all(&p).unwrap();
            fs::write(p.join(id), text).unwrap();
            self.clock += 60;
            let at = SystemTime::UNIX_EPOCH + Duration::from_secs(self.clock);
            // Windows sets a folder's time itself
            for x in [p.join(id), p].into_iter().take(if cfg!(windows) { 1 } else { 2 }) {
                fs::File::options().read(true).write(x.is_file()).open(&x).unwrap().set_modified(at).unwrap();
            }
        }
        /// lesson/main.cpp is saved in VS Code.
        fn save(&mut self, id: &str, text: &str) {
            self.disk(text);
            self.copy("m", id, text);
            fs::write(self.dir.join("History/m/entries.json"), r#"{"resource":"vscode-remote://wsl%2Bubuntu/lesson/main.cpp"}"#).unwrap();
        }
        /// Another program writes lesson/main.cpp.
        fn disk(&self, text: &str) {
            fs::write(self.dir.join("disk/lesson/main.cpp"), text).unwrap();
        }
        fn press(&self, keys: usize) {
            let mut t = self.typing.lock().unwrap();
            t.look("● main.cpp - lesson [WSL: Ubuntu] - Visual Studio Code");
            (0..keys).for_each(|_| t.press());
        }
        fn scan(&mut self) -> (u32, u32) {
            self.shelf.scan(&self.typing).unwrap().iter().fold((0, 0), |t, s| (t.0 + s.lines, t.1 + s.pasted))
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
    fn numbered(n: usize) -> String {
        (0..n).map(|i| format!("line {i};\n")).collect()
    }

    #[test]
    fn it_starts_from_zero() {
        let mut f = Fake::new();
        f.save("1.cpp", &numbered(50));
        f.save("2.cpp", &(numbered(50) + "new\n"));
        f.press(5000);
        assert_eq!((f.scan(), f.scan()), ((0, 0), (0, 0)));
    }

    #[test]
    fn typed_lines_count_once_even_when_the_same_copy_is_rewritten() {
        let mut f = Fake::new();
        f.save("1.cpp", &numbered(50));
        f.scan();
        f.press(12);
        f.save("2.cpp", &(numbered(50) + "int a = 1;\n"));
        assert_eq!((f.scan(), f.scan()), ((1, 0), (0, 0)));
        f.press(12);
        f.save("2.cpp", &(numbered(50) + "int a = 1;\nint b = 2;\n"));
        assert_eq!((f.scan(), f.scan()), ((1, 0), (0, 0)));
    }

    #[test]
    fn pasted_lines_are_kept_apart() {
        let mut f = Fake::new();
        f.save("1.cpp", "x\n");
        f.scan();
        f.press(1);
        f.save("2.cpp", &numbered(8));
        assert_eq!(f.scan(), (0, 8));
    }

    #[test]
    fn what_an_ai_writes_into_the_open_file_is_not_mine() {
        let mut f = Fake::new();
        f.save("1.cpp", "one\n");
        f.scan();
        f.press(60); // a question to the AI, in VS Code's own terminal
        f.disk("one\nAI wrote this\nand this\n");
        assert_eq!((f.scan(), f.scan()), ((0, 0), (0, 0)));
        f.press(9);
        f.save("2.cpp", "one\nAI wrote this\nand this\nmy line!\n");
        assert_eq!(f.scan(), (1, 0));
    }

    #[test]
    fn what_an_ai_wrote_while_the_file_was_closed_is_not_mine() {
        let mut f = Fake::new();
        f.save("1.cpp", "one\n");
        f.disk("one\nAI wrote this\n");
        f.scan();
        f.press(0); // opened
        assert_eq!((f.scan(), f.scan()), ((0, 0), (0, 0)));
        f.press(9);
        f.save("2.cpp", "one\nAI wrote this\nmy line!\n");
        assert_eq!(f.scan(), (1, 0));
    }

    #[test]
    fn a_save_that_is_only_half_noticed_is_still_mine() {
        let mut f = Fake::new();
        f.save("1.cpp", "one\n");
        f.scan();
        f.press(8);
        f.disk("one\nmy line\n"); // on disk already, the copy comes a moment later
        assert_eq!(f.scan(), (0, 0));
        f.save("2.cpp", "one\nmy line\n");
        assert_eq!(f.scan(), (1, 0));
    }

    #[test]
    fn a_save_whose_copy_takes_a_while_is_still_mine() {
        let mut f = Fake::new();
        f.shelf.patience = Duration::from_secs(60);
        f.save("1.cpp", "one\n");
        f.scan();
        f.press(8);
        f.disk("one\nmy line\n");
        // many quick looks before the copy comes
        assert!((0..20).all(|_| f.scan() == (0, 0)));
        f.save("2.cpp", "one\nmy line\n");
        assert_eq!(f.scan(), (1, 0));
    }

    #[test]
    fn a_new_file_counts_what_was_typed() {
        let mut f = Fake::new();
        f.scan();
        f.press(14);
        f.copy("new", "1.py", "a = 1\nprint(a)\n"); // no name yet
        assert_eq!(f.scan(), (2, 0));
        f.press(10);
        f.copy("old", "1.py", &numbered(300)); // somebody's old code, saved here for the first time
        assert_eq!(f.scan(), (1, 0));
        f.copy("notes", "1.md", "not code\n");
        assert_eq!(f.scan(), (0, 0));
    }

    #[test]
    fn a_renamed_file_is_not_counted_again() {
        let mut f = Fake::new();
        f.scan();
        f.press(500);
        f.copy("b", "1.c", "one\n");
        f.copy("b", "2.c", "one\ntwo\n");
        assert_eq!(f.scan(), (0, 0));
        f.press(5);
        f.copy("b", "3.c", "one\ntwo\nthree\n");
        assert_eq!(f.scan(), (1, 0));
    }

    #[test]
    #[cfg(unix)]
    fn a_copy_that_cannot_be_read_yet_is_not_lost() {
        use std::os::unix::fs::PermissionsExt;
        let mut f = Fake::new();
        f.save("1.cpp", "one\n");
        f.save("2.cpp", "one\ntwo\n");
        f.scan();
        f.press(9);
        f.save("3.cpp", "one\ntwo\nmy line!\n");
        let allow = |mode| fs::set_permissions(f.dir.join("History/m/3.cpp"), fs::Permissions::from_mode(mode)).unwrap();
        allow(0o000);
        let blocked = f.shelf.scan(&f.typing).unwrap().len();
        allow(0o644);
        assert_eq!((blocked, f.scan()), (0, (1, 0)));
    }

    #[test]
    fn a_missing_shelf_is_an_error_and_starts_nothing() {
        let mut f = Fake::new();
        f.save("1.cpp", &numbered(9));
        let there = f.shelf.root.clone();
        f.shelf.root = "/nope/not/here".into();
        assert!(f.shelf.scan(&f.typing).is_err());
        f.shelf.root = there;
        assert_eq!(f.scan(), (0, 0));
    }

    #[test]
    fn real_files_come_from_the_index() {
        let f = Fake::new();
        let dir = f.dir.join("History");
        let path = |resource: &str, disk: &str| {
            fs::write(dir.join("entries.json"), format!(r#"{{"resource":"{resource}"}}"#)).unwrap();
            real_file(&dir, disk).map(|p| p.to_string_lossy().replace('\\', "/"))
        };
        assert_eq!(path("vscode-remote://wsl%2Bubuntu/home/x/tem%C4%83%201.cpp", "/mnt").as_deref(), Some("/mnt/home/x/temă 1.cpp"));
        assert_eq!(path("file:///c%3A/Users/x/a.cpp", "").as_deref(), Some("c:/Users/x/a.cpp"));
        assert_eq!(real_file(&f.dir, ""), None);
    }
}
