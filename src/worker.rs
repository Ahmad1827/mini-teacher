//! The background thread that does all the counting, so the cat never freezes.
use crate::{onenote::OneNote, win};
use chrono::Local;
use mini_teacher::{
    history::{self, Shelf},
    ink::{self, Ink},
    store::{Data, Days},
};
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

pub const VS_CODE: &[&str] = &["code.exe", "code - insiders.exe"];
pub const ONENOTE: &[&str] = &["onenote.exe"];
/// Older than this when found is catching up, not something that just happened.
const JUST_NOW: i64 = 5 * 60 * 1000;

pub enum Cmd {
    Pause(bool),
    /// Save everything, then answer.
    Quit(Sender<()>),
}

#[derive(Default)]
pub struct News {
    pub days: Days,
    pub paused: bool,
    /// Written just now, and in which file.
    pub lines: u32,
    pub file: Option<String>,
    pub scribbles: u32,
    /// What it is catching up on.
    pub busy: Option<String>,
    pub note: Option<String>,
}

pub fn spawn(dir: PathBuf) -> (Sender<Cmd>, Receiver<News>) {
    let (tx, commands) = channel();
    let (news, rx) = channel();
    thread::spawn(move || {
        win::com_init();
        let (data, ink) = Data::open(&dir);
        Worker { dir, data, ink, news, shelves: Vec::new(), distros: Vec::new(), dirty: false, reading: false, pages: None, failures: 0 }.run(commands);
    });
    (tx, rx)
}

struct Worker {
    dir: PathBuf,
    data: Data,
    ink: Ink,
    news: Sender<News>,
    shelves: Vec<(String, Shelf)>,
    distros: Vec<String>,
    dirty: bool,
    /// Still going through the save history.
    reading: bool,
    /// Old OneNote pages still to read, if there are any.
    pages: Option<usize>,
    failures: u32,
}

impl Worker {
    fn run(mut self, commands: Receiver<Cmd>) {
        self.tell(News::default());
        self.windows_shelves();
        self.reading = self.data.shelves.is_empty(); // only the first time takes long enough to mention
        self.tell(News::default());
        self.wsl_shelves();

        let now = Instant::now();
        let (mut code_at, mut wsl_at, mut ink_at, mut save_at) = (now, now + Duration::from_secs(30), now, now);
        let mut was_open = true; // look once at the start, for what was saved meanwhile
        loop {
            match commands.recv_timeout(Duration::from_millis(if self.reading { 10 } else { 300 })) {
                Ok(Cmd::Pause(on)) => {
                    self.data.pause(on, Local::now().timestamp_millis());
                    self.dirty = true;
                    self.tell(News::default());
                }
                Ok(Cmd::Quit(done)) => {
                    if was_open {
                        self.code();
                    }
                    let _ = self.data.save(&self.dir, &mut self.ink);
                    let _ = done.send(());
                    return;
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let now = Instant::now();
            if now >= code_at {
                // One more look after VS Code closes, for the last save.
                let open = win::is_running(VS_CODE);
                if open && now >= wsl_at {
                    self.wsl_shelves();
                    wsl_at = now + Duration::from_secs(30);
                }
                let more = (open || was_open) && self.code();
                was_open = open || self.reading || more;
                code_at = Instant::now() + if more { Duration::ZERO } else { Duration::from_secs(2) };
            }
            if now >= ink_at {
                ink_at = Instant::now() + self.maths();
            }
            if self.dirty && now >= save_at && self.data.save(&self.dir, &mut self.ink).is_ok() {
                self.dirty = false;
                save_at = now + Duration::from_secs(10);
            }
        }
    }

    fn tell(&self, news: News) {
        let busy = match self.pages {
            _ if self.reading => Some("reading your old code...".into()),
            Some(n) => Some(format!("reading old maths: {n} pages left")),
            None => None,
        };
        let _ = self.news.send(News { days: self.data.days.clone(), paused: self.data.paused(), busy, ..news });
    }

    fn windows_shelves(&mut self) {
        let Some(home) = std::env::var_os("APPDATA").map(PathBuf::from) else { return };
        for app in ["Code", "Code - Insiders"] {
            let root = home.join(app).join(r"User\History");
            if root.is_dir() {
                self.shelves.push((app.into(), Shelf::new(root)));
            }
        }
    }

    fn wsl_shelves(&mut self) {
        for distro in win::wsl_running() {
            if self.distros.contains(&distro) {
                continue;
            }
            if let Some(home) = win::wsl_home(&distro) {
                let root = home.join(r".vscode-server\data\User\History");
                if root.is_dir() {
                    let (name, mut shelf) = (format!("WSL {distro}"), Shelf::new(root));
                    if self.data.shelves.get(&name).is_none_or(|m| m.is_new()) {
                        shelf.unpack(&win::wsl_history(&distro));
                    }
                    self.shelves.push((name, shelf));
                    self.distros.push(distro);
                }
            }
        }
    }

    /// Returns true if there is more to read right away.
    fn code(&mut self) -> bool {
        let recent = Local::now().timestamp_millis() - JUST_NOW;
        let mut news = News::default();
        let (mut changed, mut more) = (false, false);
        for (name, shelf) in &mut self.shelves {
            // Unreachable for a moment (WSL shutting down) is not an error: nothing is lost.
            let Ok(found) = shelf.scan(self.data.shelves.entry(name.clone()).or_default(), Duration::from_millis(400)) else { continue };
            more |= found.more;
            for s in found.saves {
                changed = true;
                if self.data.wrote(s.at, s.lines, s.pasted) && s.at > recent && s.lines > 0 {
                    news.lines += s.lines;
                    news.file = Some(history::file_name(&s.folder).unwrap_or_else(|| "a new file".into()));
                }
            }
        }
        let done = self.reading && !more;
        if changed || done {
            self.dirty = true;
            self.reading &= more;
            self.tell(news);
        }
        more
    }

    /// Reads at most one changed page, and says how long to leave OneNote alone afterwards.
    fn maths(&mut self) -> Duration {
        let pause = Duration::from_secs(3);
        if !win::is_running(ONENOTE) {
            if self.pages.take().is_some() {
                self.tell(News::default());
            }
            return pause;
        }
        // Reading a full page holds OneNote up for a moment, so never while the pen is moving.
        if win::idle() < Duration::from_secs(3) && ONENOTE.contains(&win::in_front().as_str()) {
            return Duration::from_millis(500);
        }
        let began = Instant::now();
        let left = match self.next_page() {
            Ok(n) => {
                self.failures = 0;
                n
            }
            Err(_) => {
                self.failures += 1;
                if self.failures == 5 {
                    self.tell(News { note: Some("OneNote isn't answering me. I'll keep trying.".into()), ..Default::default() });
                }
                return Duration::from_secs(10);
            }
        };
        let took = began.elapsed();
        if left > 0 { (took * 3).max(Duration::from_millis(500)) } else { (took * 20).clamp(Duration::from_secs(5), Duration::from_secs(30)) }
    }

    /// Returns how many pages are still waiting.
    fn next_page(&mut self) -> windows::core::Result<usize> {
        let app = OneNote::connect()?;
        let mut stale = ink::pages(&app.hierarchy()?).unwrap_or_default();
        stale.retain(|p| self.data.pages.get(&p.id) != Some(&p.modified));
        stale.sort_by(|a, b| a.modified.cmp(&b.modified));
        let was_busy = self.pages.is_some();
        let Some(page) = stale.pop() else {
            if self.pages.take().is_some() {
                self.tell(News::default());
            }
            return Ok(0);
        };
        let strokes = self.ink.fresh(&app.page(&page.id)?).unwrap_or_default();
        self.data.pages.insert(page.id, page.modified);
        self.dirty = true;
        let recent = Local::now().timestamp_millis() - JUST_NOW;
        let mut live = 0;
        for s in &strokes {
            if self.data.scribbled(s.at, s.metres) && s.at > recent {
                live += 1;
            }
        }
        self.pages = (stale.len() > 1).then_some(stale.len());
        if !strokes.is_empty() || was_busy {
            self.tell(News { scribbles: live, ..Default::default() });
        }
        Ok(stale.len())
    }
}
