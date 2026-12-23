//! VS Code keeps a copy of every file you save ("Local History"), on Windows and inside WSL.
//! Reading those copies counts what was saved in VS Code, and nothing that other programs write.
//!
//! Layout: History/<one folder per file>/<random>.<ext>, plus entries.json naming the real file.
use crate::lines::{fingerprint, is_code, Text};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// More new lines than this in one save were pasted or written by an AI. Someone who types saves far
/// less at a time: autosave is on by default, and VS Code starts a new copy after a 10 second pause.
const LUMP: usize = 30;
/// A file's first save may hold old code. Only a tiny one is surely new.
const NEW_FILE: usize = 10;
/// VS Code may rewrite the newest copy for a while without its folder looking changed.
const WARM: Duration = Duration::from_secs(120);
const SLACK_MS: i64 = 120_000;
const MAX_BYTES: u64 = 1_000_000;

/// How far a shelf has been read: file times, in milliseconds.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    upto: i64,
    files: BTreeMap<String, Seen>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct Seen {
    /// The newest copy that was read; 0 if the folder holds no code.
    last: i64,
    /// The folder's own time back then. It changes when a copy is added.
    stamp: i64,
}

impl Mark {
    pub fn is_new(&self) -> bool {
        self.upto == 0
    }
}

struct Saved {
    at: i64,
    id: String,
    /// Already here if it came in a bundle.
    text: Option<Vec<u8>>,
}

pub struct Save {
    pub at: i64,
    pub lines: u32,
    pub pasted: u32,
    pub folder: PathBuf,
}

pub struct Shelf {
    root: PathBuf,
    /// Copies fetched in one go, by folder. Reading thousands of small files from WSL is slow.
    bundle: HashMap<String, Vec<Saved>>,
    settled: bool,
    /// Folders that had to be read one by one.
    listed: usize,
    warm: HashMap<String, Instant>,
    texts: HashMap<String, Text>,
    /// The newest save seen in a sweep that is not finished yet.
    newest: i64,
}

pub struct Found {
    pub saves: Vec<Save>,
    /// Time ran out; scan again for the rest.
    pub more: bool,
}

impl Shelf {
    pub fn new(root: PathBuf) -> Self {
        Shelf { root, bundle: HashMap::new(), settled: false, listed: 0, warm: HashMap::new(), texts: HashMap::new(), newest: 0 }
    }

    /// Use a tar file of the whole shelf instead of reading it bit by bit.
    pub fn unpack(&mut self, tar: &[u8]) {
        self.bundle = untar(tar);
    }

    /// What was saved since the mark, latest files first. Stops early when it has taken too long.
    pub fn scan(&mut self, mark: &mut Mark, budget: Duration) -> io::Result<Found> {
        let began = Instant::now();
        let mut found = Found { saves: Vec::new(), more: false };
        self.warm.retain(|_, t| t.elapsed() < WARM);
        let mut changed = Vec::new();
        for entry in fs::read_dir(&self.root)?.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let name = entry.file_name().to_string_lossy().into_owned();
            let stamp = millis(meta.modified());
            let seen = mark.files.get(&name);
            // The newest copies may have been rewritten since the last run.
            let fresh = !self.settled && !mark.is_new() && seen.is_some_and(|s| s.last > 0 && s.last > mark.upto - 5 * SLACK_MS);
            if meta.is_dir() && (seen.is_none_or(|s| s.stamp != stamp) || fresh || self.warm.contains_key(&name)) {
                changed.push((stamp, name));
            }
        }
        changed.sort_by(|a, b| b.cmp(a));
        for (stamp, name) in changed {
            if began.elapsed() > budget {
                found.more = true;
                return Ok(found);
            }
            // Not remembered on failure, so it is tried again.
            if let Ok(last) = self.file(&self.root.join(&name), &name, mark, &mut found.saves) {
                mark.files.insert(name, Seen { last, stamp });
                self.newest = self.newest.max(last);
            }
        }
        // Only now: until everything was seen once, an unknown file is just one not reached yet.
        mark.upto = mark.upto.max(self.newest);
        self.settled = true;
        self.bundle.clear();
        Ok(found)
    }

    fn file(&mut self, dir: &Path, name: &str, mark: &mut Mark, out: &mut Vec<Save>) -> io::Result<i64> {
        let mut copies = match self.bundle.remove(name) {
            Some(b) => b,
            None => {
                self.listed += 1;
                list(dir)?
            }
        };
        copies.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
        let seen = mark.files.get(name).map(|s| s.last);
        let (old, new): (Vec<_>, Vec<_>) = copies.into_iter().partition(|c| seen.is_some_and(|s| c.at <= s));
        if new.is_empty() {
            return Ok(seen.unwrap_or(0));
        }
        let mut text = match (self.texts.remove(name), old.last()) {
            (Some(t), _) => Some(t),
            (None, Some(c)) => Some(Text::new(fingerprint(&c.read(dir)?), false)),
            (None, None) => None,
        };
        let mut last = 0;
        for copy in new {
            let at = copy.at;
            let lines = fingerprint(&copy.read(dir)?);
            // A folder we never saw, full of old saves: the file was renamed, and those were counted.
            let stale = seen.is_none() && at <= mark.upto - SLACK_MS;
            let written = match &mut text {
                Some(t) => t.update(&lines),
                None => {
                    let n = if lines.len() <= NEW_FILE && !stale { lines.len() } else { 0 };
                    text = Some(Text::new(lines, n > 0));
                    n
                }
            };
            if written > 0 && !stale {
                let lump = written > LUMP;
                out.push(Save { at, lines: if lump { 0 } else { written as u32 }, pasted: if lump { written as u32 } else { 0 }, folder: dir.into() });
            }
            mark.files.entry(name.into()).or_default().last = at;
            last = at;
        }
        self.texts.extend(text.map(|t| (name.to_string(), t)));
        // Old saves are final. Watching them all would mean reading everything again and again.
        if last > millis(Ok(SystemTime::now())) - WARM.as_millis() as i64 {
            self.warm.insert(name.into(), Instant::now());
        }
        Ok(last)
    }
}

impl Saved {
    fn read(&self, dir: &Path) -> io::Result<Vec<u8>> {
        self.text.clone().map_or_else(|| fs::read(dir.join(&self.id)), Ok)
    }
}

fn list(dir: &Path) -> io::Result<Vec<Saved>> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir)? {
        let e = e?;
        let id = e.file_name().to_string_lossy().into_owned();
        let meta = e.metadata()?;
        if is_code(&id) && meta.len() <= MAX_BYTES {
            out.push(Saved { at: millis(meta.modified()), id, text: None });
        }
    }
    Ok(out)
}

/// Reads a tar file in the POSIX format, which has file times finer than a second.
fn untar(tar: &[u8]) -> HashMap<String, Vec<Saved>> {
    let mut out: HashMap<String, Vec<Saved>> = HashMap::new();
    let (mut i, mut at) = (0, None);
    while let Some(head) = tar.get(i..i + 512).filter(|h| h[0] != 0) {
        let text = |r: std::ops::Range<usize>| String::from_utf8_lossy(&head[r]).trim_end_matches(['\0', ' ']).to_string();
        let octal = |r| i64::from_str_radix(text(r).trim(), 8).unwrap_or(0);
        let size = octal(124..136) as usize;
        let Some(body) = tar.get(i + 512..i + 512 + size) else { break }; // cut short
        match head[156] {
            b'x' => {
                // "30 mtime=1766448300.123456789\n"
                at = String::from_utf8_lossy(body).lines().find_map(|l| {
                    let (s, ns) = l.split_once(" mtime=")?.1.split_once('.').unwrap_or((l.split_once(" mtime=")?.1, "0"));
                    Some(s.parse::<i64>().ok()? * 1000 + format!("{ns:0<3}").get(..3)?.parse::<i64>().ok()?)
                });
            }
            kind => {
                let path = text(0..100);
                let when = at.take().unwrap_or(octal(136..148) * 1000);
                if let (b'0', Some((dir, id))) = (kind, path.trim_start_matches("./").split_once('/')) {
                    let copies = out.entry(dir.into()).or_default();
                    if is_code(id) && size as u64 <= MAX_BYTES {
                        copies.push(Saved { at: when, id: id.into(), text: Some(body.to_vec()) });
                    }
                }
            }
        }
        i += 512 + size.div_ceil(512) * 512;
    }
    out
}

fn millis(t: io::Result<SystemTime>) -> i64 {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64)
}

/// The name of the file a history folder belongs to. New files have none for the first minutes.
pub fn file_name(folder: &Path) -> Option<String> {
    let index: serde_json::Value = serde_json::from_slice(&fs::read(folder.join("entries.json")).ok()?).ok()?;
    let name = index["resource"].as_str()?.rsplit('/').next()?.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < name.len() {
        let hex = name.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (name[i], hex) {
            (b'%', Some(b)) => (out.push(b), i += 3).1,
            (b, _) => (out.push(b), i += 1).1,
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    const LONG: Duration = Duration::from_secs(60);
    struct Fake(PathBuf);
    impl Fake {
        fn new() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let d = std::env::temp_dir().join(format!("mini-teacher-history-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir_all(&d).unwrap();
            Fake(d)
        }
        /// A copy saved at a given second.
        fn save(&self, file: &str, id: &str, second: u64, text: &str) {
            let p = self.0.join(file).join(id);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, text).unwrap();
            fs::File::options().write(true).open(p).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(second)).unwrap();
        }
        fn shelf(&self) -> Shelf {
            Shelf::new(self.0.clone())
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn total(s: Vec<Save>) -> (u32, u32) {
        s.iter().fold((0, 0), |t, x| (t.0 + x.lines, t.1 + x.pasted))
    }
    fn numbered(n: usize) -> String {
        (0..n).map(|i| format!("line {i};\n")).collect()
    }

    #[test]
    fn past_saves_count_at_their_own_time() {
        let f = Fake::new();
        f.save("a", "1.cpp", 1000, &numbered(50)); // was there before VS Code first saved it
        f.save("a", "2.cpp", 90_000, &(numbered(50) + "new\n"));
        f.save("a", "3.cpp", 180_000, &(numbered(50) + "new\nnewer\nnewest\n"));
        f.save("b", "1.md", 1000, "not code\n");
        let saves = f.shelf().scan(&mut Mark::default(), LONG).unwrap().saves;
        assert_eq!(saves.iter().map(|s| (s.at, s.lines)).collect::<Vec<_>>(), [(90_000_000, 1), (180_000_000, 2)]);
    }

    #[test]
    fn live_typing_counts_once_even_when_the_same_copy_is_rewritten() {
        let f = Fake::new();
        let (mut shelf, mut mark) = (f.shelf(), Mark::default());
        assert_eq!(total(shelf.scan(&mut mark, LONG).unwrap().saves), (0, 0));
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        f.save("a", "1.py", now - 5, "print(1)\n");
        assert_eq!(total(shelf.scan(&mut mark, LONG).unwrap().saves), (1, 0));
        f.save("a", "1.py", now - 1, "print(1)\nprint(2)\n");
        assert_eq!(total(shelf.scan(&mut mark, LONG).unwrap().saves), (1, 0));
        assert_eq!(total(shelf.scan(&mut mark, LONG).unwrap().saves), (0, 0));
    }

    #[test]
    fn old_saves_are_not_watched() {
        let f = Fake::new();
        let mut shelf = f.shelf();
        f.save("a", "1.py", 5000, "print(1)\n");
        shelf.scan(&mut Mark::default(), LONG).unwrap();
        assert!(shelf.warm.is_empty());
    }

    #[test]
    fn a_restart_picks_up_where_it_stopped() {
        let f = Fake::new();
        let mut mark = Mark::default();
        f.save("a", "1.c", 5000, "one\n");
        assert_eq!(total(f.shelf().scan(&mut mark, LONG).unwrap().saves), (1, 0));
        f.save("a", "2.c", 6000, "one\ntwo\n"); // saved while the cat was off
        assert_eq!(total(f.shelf().scan(&mut mark, LONG).unwrap().saves), (1, 0));
        assert_eq!(total(f.shelf().scan(&mut mark, LONG).unwrap().saves), (0, 0));
    }

    #[test]
    fn a_renamed_file_is_not_counted_again() {
        let f = Fake::new();
        let (mut shelf, mut mark) = (f.shelf(), Mark::default());
        f.save("a", "1.c", 5000, "one\n");
        f.save("a", "2.c", 9000, "one\ntwo\n");
        assert_eq!(total(shelf.scan(&mut mark, LONG).unwrap().saves), (2, 0));
        fs::rename(f.0.join("a"), f.0.join("b")).unwrap();
        f.save("b", "3.c", 9500, "one\ntwo\nthree\n");
        // the copy from second 9000 is too close to tell, so it may count: at most a minute or two of work
        assert!(total(shelf.scan(&mut mark, LONG).unwrap().saves).0 <= 2);
    }

    #[test]
    fn a_big_lump_is_kept_apart() {
        let f = Fake::new();
        f.save("a", "1.c", 1000, "x\n");
        f.save("a", "2.c", 2000, &numbered(500));
        assert_eq!(total(f.shelf().scan(&mut Mark::default(), LONG).unwrap().saves), (1, 499));
    }

    #[test]
    fn stopping_halfway_loses_nothing_even_across_a_restart() {
        let f = Fake::new();
        for i in 0..20 {
            f.save(&format!("f{i}"), "1.c", 1_000_000 * (i + 1), "one\ntwo\n");
        }
        let (mut mark, mut lines, mut rounds) = (Mark::default(), 0, 0);
        loop {
            let found = f.shelf().scan(&mut mark, Duration::from_micros(1)).unwrap(); // a new shelf each time
            lines += total(found.saves).0;
            rounds += 1;
            if !found.more || rounds > 500 {
                break;
            }
            // force some progress even on a slow machine
            lines += total(f.shelf().scan(&mut mark, Duration::from_micros(400)).unwrap().saves).0;
        }
        assert_eq!(lines, 40, "after {rounds} rounds");
    }

    #[test]
    fn a_bundle_gives_the_same_answer_as_reading_the_files() {
        let f = Fake::new();
        f.save("-a1", "1.c", 5000, "one\n");
        f.save("-a1", "2.c", 9000, "one\ntwo\n");
        f.save("b", "1.py", 7000, &numbered(100));
        f.save("b", "2.py", 8000, &(numbered(100) + "x\ny\n"));
        f.save("b", "entries.json", 8000, "{}");
        let ms = UNIX_EPOCH + Duration::from_millis(9_000_123);
        fs::File::options().write(true).open(f.0.join("-a1/2.c")).unwrap().set_modified(ms).unwrap();
        let tar = std::process::Command::new("tar").args(["--format=posix", "-cf", "-", "."]).current_dir(&f.0).output().unwrap().stdout;
        let (mut plain, mut packed) = (f.shelf(), f.shelf());
        packed.unpack(&tar);
        assert_eq!(packed.bundle["-a1"].iter().map(|c| c.at).max(), Some(9_000_123));
        let mut mark = Mark::default();
        let all = |s: Vec<Save>| { let mut v: Vec<_> = s.iter().map(|s| (s.at, s.lines, s.pasted)).collect(); v.sort(); v };
        let got = all(packed.scan(&mut mark, LONG).unwrap().saves);
        assert_eq!(got, all(plain.scan(&mut Mark::default(), LONG).unwrap().saves));
        assert_eq!(got, [(5_000_000, 1, 0), (8_000_000, 2, 0), (9_000_123, 1, 0)]);
        // the files themselves hold nothing newer
        assert_eq!(total(f.shelf().scan(&mut mark, LONG).unwrap().saves), (0, 0));
        assert!(untar(&tar[..700]).len() <= 1 && untar(b"").is_empty());
    }

    #[test]
    fn a_bundle_read_in_steps_never_goes_back_to_the_files() {
        let f = Fake::new();
        for i in 0..40 {
            f.save(&format!("f{i}"), "1.c", 1_000_000 + i, "one\ntwo\n");
        }
        let tar = std::process::Command::new("tar").args(["--format=posix", "-cf", "-", "."]).current_dir(&f.0).output().unwrap().stdout;
        let (mut shelf, mut mark, mut lines, mut more) = (f.shelf(), Mark::default(), 0, true);
        shelf.unpack(&tar);
        while more {
            let found = shelf.scan(&mut mark, Duration::from_micros(300)).unwrap();
            more = found.more;
            lines += total(found.saves).0;
        }
        assert_eq!((lines, shelf.listed), (80, 0));
    }

    #[test]
    fn a_missing_shelf_is_an_error_not_zero_lines() {
        assert!(Shelf::new("/nope/not/here".into()).scan(&mut Mark::default(), LONG).is_err());
    }

    #[test]
    fn names_come_from_the_index() {
        let f = Fake::new();
        f.save("a", "entries.json", 1, r#"{"version":1,"resource":"vscode-remote://wsl%2Bubuntu/home/x/tem%C4%83%201.cpp","entries":[]}"#);
        assert_eq!(file_name(&f.0.join("a")).as_deref(), Some("temă 1.cpp"));
        assert_eq!(file_name(&f.0.join("b")), None);
    }
}
