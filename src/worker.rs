//! The background thread that does all the counting, so the cat never freezes.
use crate::{onenote::OneNote, win};
use chrono::Local;
use mini_teacher::{
    history::Shelf,
    ink::{self, Ink},
    store::{Data, Days},
    typing::Typing,
};
use std::{
    path::PathBuf,
    sync::{
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

pub const VS_CODE: &[&str] = &["code.exe", "code - insiders.exe"];
pub const ONENOTE: &[&str] = &["onenote.exe"];
/// A stroke older than this is catching up, not something that just happened.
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

/// How often to look for new code while VS Code is open. One look takes a few milliseconds.
const LOOK: Duration = Duration::from_millis(250);
/// The pen has to rest this long. Reading a full page holds OneNote up for a moment.
const REST: Duration = Duration::from_secs(1);

pub fn spawn(dir: PathBuf, typing: Arc<Mutex<Typing>>) -> (Sender<Cmd>, Receiver<News>) {
    let (tx, commands) = channel();
    let (news, rx) = channel();
    thread::spawn(move || {
        let (data, ink) = Data::open(&dir, Local::now().timestamp_millis());
        let book = Arc::new(Mutex::new(Book { dir, data, ink, news, dirty: true, pages: None }));
        // On their own, so that a slow OneNote never holds up the code.
        let maths = Maths { book: book.clone(), failures: 0 };
        thread::spawn(move || {
            win::com_init();
            maths.run();
        });
        Code { book, typing, shelves: Vec::new(), running: Vec::new() }.run(commands);
    });
    (tx, rx)
}

/// What was counted. Both threads write in it.
struct Book {
    dir: PathBuf,
    data: Data,
    ink: Ink,
    news: Sender<News>,
    dirty: bool,
    /// Old OneNote pages still to read, if there are any.
    pages: Option<usize>,
}

impl Book {
    fn tell(&self, news: News) {
        let busy = self.pages.map(|n| format!("skipping old maths: {n} left"));
        let _ = self.news.send(News { days: self.data.days.clone(), paused: self.data.paused(), busy, ..news });
    }
    fn save(&mut self) -> std::io::Result<()> {
        self.data.save(&self.dir, &mut self.ink)
    }
}

struct Code {
    book: Arc<Mutex<Book>>,
    typing: Arc<Mutex<Typing>>,
    /// VS Code's save histories, and the Linux system that each one is in.
    shelves: Vec<(Option<String>, Shelf)>,
    /// Linux systems that are awake. Reading from one that is not would wake it up.
    running: Vec<String>,
}

impl Code {
    fn book(&self) -> MutexGuard<'_, Book> {
        self.book.lock().unwrap()
    }

    fn run(mut self, commands: Receiver<Cmd>) {
        self.book().tell(News::default());
        self.windows_shelves();
        self.wsl_shelves();
        self.look(); // counting starts here

        let now = Instant::now();
        let (mut check_at, mut wsl_at, mut look_at, mut save_at) = (now, now, now, now);
        let mut open = false;
        loop {
            match commands.recv_timeout(Duration::from_millis(50)) {
                Ok(Cmd::Pause(on)) => {
                    let mut book = self.book();
                    book.data.pause(on, Local::now().timestamp_millis());
                    book.dirty = true;
                    book.tell(News::default());
                }
                Ok(Cmd::Quit(done)) => {
                    if open {
                        self.look();
                    }
                    let _ = self.book().save();
                    let _ = done.send(());
                    return;
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let now = Instant::now();
            if now >= check_at {
                let was_open = std::mem::replace(&mut open, win::is_running(VS_CODE));
                if was_open && !open {
                    self.look(); // once more, for the last save
                }
                if open && now >= wsl_at {
                    self.wsl_shelves();
                    wsl_at = now + Duration::from_secs(10);
                }
                check_at = now + Duration::from_secs(2);
            }
            if open && now >= look_at {
                self.look();
                look_at = Instant::now() + LOOK;
            }
            if now >= save_at {
                let mut book = self.book();
                if book.dirty && book.save().is_ok() {
                    book.dirty = false;
                    save_at = now + Duration::from_secs(10);
                }
            }
        }
    }

    fn windows_shelves(&mut self) {
        let Some(home) = std::env::var_os("APPDATA").map(PathBuf::from) else { return };
        for app in ["Code", "Code - Insiders"] {
            let root = home.join(app).join(r"User\History");
            if root.is_dir() {
                self.shelves.push((None, Shelf::new(root, "")));
            }
        }
    }

    fn wsl_shelves(&mut self) {
        self.running = win::wsl_running();
        for distro in &self.running {
            if self.shelves.iter().any(|s| s.0.as_ref() == Some(distro)) {
                continue;
            }
            if let Some(home) = win::wsl_home(distro) {
                let root = home.join(r".vscode-server\data\User\History");
                if root.is_dir() {
                    self.shelves.push((Some(distro.clone()), Shelf::new(root, win::wsl_disk(distro))));
                }
            }
        }
    }

    fn look(&mut self) {
        let mut found = Vec::new();
        for (distro, shelf) in &mut self.shelves {
            if distro.as_ref().is_none_or(|d| self.running.contains(d)) {
                // Unreachable for a moment is not an error: the next scan finds the same.
                found.extend(shelf.scan(&self.typing).unwrap_or_default());
            }
        }
        let (mut news, mut changed) = (News::default(), false);
        let mut book = self.book();
        for s in found {
            if book.data.wrote(Local::now().timestamp_millis(), s.lines, s.pasted) {
                changed = true;
                if s.lines > 0 {
                    (news.lines, news.file) = (news.lines + s.lines, Some(s.file));
                }
            }
        }
        if changed {
            book.dirty = true;
            book.tell(news);
        }
    }
}

struct Maths {
    book: Arc<Mutex<Book>>,
    failures: u32,
}

impl Maths {
    fn book(&self) -> MutexGuard<'_, Book> {
        self.book.lock().unwrap()
    }

    fn run(mut self) {
        let mut next = Instant::now();
        // How often to look again soon: OneNote may need a moment to tell what was just written.
        let mut tries = 0;
        loop {
            thread::sleep(Duration::from_millis(200));
            if ONENOTE.contains(&win::in_front().as_str()) && win::idle() < REST {
                (tries, next) = (3, Instant::now());
                continue;
            }
            if Instant::now() < next {
                continue;
            }
            if !win::is_running(ONENOTE) {
                if self.book().pages.take().is_some() {
                    self.book().tell(News::default());
                }
                next = Instant::now() + Duration::from_secs(3);
                continue;
            }
            let began = Instant::now();
            let result = self.next_page();
            let took = began.elapsed();
            next = Instant::now() + match result {
                Err(_) => {
                    self.failures += 1;
                    if self.failures == 5 {
                        self.book().tell(News { note: Some("OneNote isn't answering me. I'll keep trying.".into()), ..Default::default() });
                    }
                    Duration::from_secs(10)
                }
                Ok((live, left)) => {
                    self.failures = 0;
                    tries = if live > 0 { 0 } else { tries };
                    if left > 0 {
                        (took * 3).max(Duration::from_millis(500))
                    } else if tries > 0 {
                        tries -= 1;
                        (took * 3).max(Duration::from_millis(1500))
                    } else {
                        (took * 20).clamp(Duration::from_secs(5), Duration::from_secs(30))
                    }
                }
            };
        }
    }

    /// Reads at most one changed page. Returns how many strokes on it are new, and how many pages are
    /// still waiting. The book stays free while OneNote thinks.
    fn next_page(&mut self) -> windows::core::Result<(u32, usize)> {
        let app = OneNote::connect()?;
        let mut stale = ink::pages(&app.hierarchy()?).unwrap_or_default();
        {
            let book = self.book();
            stale.retain(|p| book.data.pages.get(&p.id) != Some(&p.modified));
        }
        stale.sort_by(|a, b| a.modified.cmp(&b.modified));
        let Some(page) = stale.pop() else {
            let mut book = self.book();
            if book.pages.take().is_some() {
                book.tell(News::default());
            }
            return Ok((0, 0));
        };
        let xml = app.page(&page.id)?;
        let mut guard = self.book();
        let book = &mut *guard;
        let was_busy = book.pages.is_some();
        let strokes = book.ink.fresh(&xml).unwrap_or_default();
        book.data.pages.insert(page.id, page.modified);
        book.dirty = true;
        let recent = Local::now().timestamp_millis() - JUST_NOW;
        let live = strokes.iter().filter(|s| book.data.scribbled(s.at, s.metres) && s.at > recent).count() as u32;
        book.pages = (stale.len() > 1).then_some(stale.len());
        if !strokes.is_empty() || was_busy {
            book.tell(News { scribbles: live, ..Default::default() });
        }
        Ok((live, stale.len()))
    }
}
