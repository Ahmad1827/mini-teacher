//! The desktop window and everything the cat reacts to.
use crate::{
    win,
    worker::{self, Cmd, News},
};
use chrono::{Datelike, Local, Timelike};
use mini_teacher::{
    art::Canvas,
    scene::{self, Focus, Scene, World},
    store::{self, Day, Days, Settings},
    typing::Typing,
    ui::{group, plural, Act, Facts, Page, Ui},
};
use std::{
    cell::RefCell,
    path::PathBuf,
    sync::{
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::{BeginPaint, EndPaint, GetDC, ReleaseDC, PAINTSTRUCT},
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{
            HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
};

const MOUSE_GONE: u32 = 0x02A3; // WM_MOUSELEAVE
/// (name, paper, ink)
const COLOURS: [(&str, u32, u32); 4] =
    [("paper", 0xEDEDE8, 0x1C1B1A), ("sage", 0xB0BAAE, 0x3A322F), ("night", 0x17181B, 0xE9E8E2), ("pure", 0xFFFFFF, 0x000000)];

struct App {
    window: HWND,
    dir: PathBuf,
    set: Settings,
    days: Days,
    scene: Scene,
    world: World,
    ui: Ui,
    facts: Facts,
    /// What is on screen: picture, corner, scale, colours.
    shown: Option<(Canvas, (i32, i32), i32, usize)>,
    pos: (i32, i32),
    drag: Option<((i32, i32), bool)>,
    tx: Sender<Cmd>,
    rx: Receiver<News>,
    typing: Arc<Mutex<Typing>>,
    /// The key that is down, because holding one repeats it.
    held: u16,
    busy: Option<String>,
    file: Option<(String, u32, Instant)>,
    /// Something was just counted, so there is work going on, whatever window is in front.
    working: Option<(Focus, Instant)>,
    greeted: bool,
    ticks: u32,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

/// None when the app is already busy: Windows calls back into us from our own calls.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn run() {
    // --data <folder> keeps everything somewhere else, for trying things out.
    let trial = std::env::args().skip_while(|a| a != "--data").nth(1).map(PathBuf::from);
    let dir = trial.clone().or_else(|| Some(PathBuf::from(std::env::var_os("APPDATA")?).join("MiniTeacher")));
    let Some(dir) = dir else { return };
    unsafe {
        if trial.is_none() {
            let lock = CreateMutexW(None, false, w!("MiniTeacherCat"));
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return;
            }
            // It starts with Windows from the first time on, until that is switched off in the menu.
            let first = !dir.join("settings.json").exists();
            if first {
                let _ = win::set_autostart(true);
            }
            if first || win::autostart() {
                let _ = lock.map(|l| CloseHandle(l));
                if win::move_in() {
                    return;
                }
                let _ = CreateMutexW(None, false, w!("MiniTeacherCat"));
            }
        }
        let _ = std::fs::create_dir_all(&dir);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let module: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(events),
            hInstance: module,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("MiniTeacher"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(window) = CreateWindowExW(style, w!("MiniTeacher"), w!("Mini Teacher"), WS_POPUP, 0, 0, 1, 1, None, None, Some(module), None) else { return };
        win::see_through(window);
        win::hear_keys(window);
        let typing = Arc::new(Mutex::new(Typing::default()));
        let (tx, rx) = worker::spawn(dir.clone(), typing.clone());
        let set: Settings = store::load(&dir.join("settings.json"));
        let page = if set.small { Page::Small } else { Page::Room };
        let mut app = App {
            window, dir, set, days: Days::new(), scene: Scene::default(),
            world: World { focus: Focus::Nothing, idle: 0.0, hour: 12, winter: false, paused: false, small: page == Page::Small },
            ui: Ui { page, weekly: false, hot: None, column: None },
            facts: Facts { today: Day::default(), total: Day::default(), status: String::new(), buckets: Vec::new(), since: String::new(), menu: Vec::new() },
            shown: None, pos: (0, 0), drag: None, tx, rx, typing, held: 0, busy: None, file: None, working: None, greeted: false, ticks: 0,
        };
        app.start();
        APP.with(|a| *a.borrow_mut() = Some(app));
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        SetTimer(Some(window), 1, 1000 / scene::TICKS, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

unsafe extern "system" fn events(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16 & 0xFFFF) as i16 as i32);
    let handled = with(|a| {
        match msg {
            WM_TIMER => a.tick(),
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = unsafe { BeginPaint(hwnd, &mut p) };
                if let Some((canvas, _, scale, colours)) = &a.shown {
                    win::paint(dc, canvas, *scale, (COLOURS[*colours].1, COLOURS[*colours].2));
                }
                let _ = unsafe { EndPaint(hwnd, &p) };
            }
            WM_INPUT => {
                a.key(l);
                return None; // Windows wants to clean up after it
            }
            WM_ERASEBKGND => return Some(1),
            WM_MOUSEACTIVATE => return Some(MA_NOACTIVATE as isize),
            WM_LBUTTONDOWN => a.grab(at),
            WM_MOUSEMOVE => a.mouse(at),
            WM_LBUTTONUP => a.release(at),
            MOUSE_GONE => a.hover((-1, -1)),
            WM_CAPTURECHANGED => a.drag = None,
            WM_RBUTTONUP => a.go(if a.ui.page == Page::Menu { Page::Room } else { Page::Menu }),
            WM_DISPLAYCHANGE => {
                a.settle();
                a.draw();
            }
            WM_ENDSESSION if w.0 != 0 => a.save_all(),
            _ => return None,
        }
        Some(0)
    });
    match (handled, msg) {
        (Some(Some(r)), _) => LRESULT(r),
        (_, WM_DESTROY) => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

impl App {
    fn start(&mut self) {
        self.set.scale = self.set.scale.clamp(1, 4);
        self.set.colours %= COLOURS.len();
        let (w, h) = self.size();
        let area = win::work_area(None);
        self.pos = self.set.pos.unwrap_or((area.right - w - 16, area.bottom - h - 16));
        self.settle();
        self.apply();
        self.save();
        self.sense();
        self.refresh();
        self.draw();
    }

    fn save(&self) {
        let _ = store::save(&self.dir.join("settings.json"), &self.set);
    }

    fn save_all(&self) {
        self.save();
        let (done, wait) = channel();
        if self.tx.send(Cmd::Quit(done)).is_ok() {
            let _ = wait.recv_timeout(Duration::from_secs(4));
        }
    }

    /// On top of everything, also of others that want to be on top, and back if something hid it.
    fn raise(&self) {
        let order = if self.set.on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = unsafe { SetWindowPos(self.window, Some(order), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
    }

    fn apply(&self) {
        self.raise();
        unsafe {
            let _ = SetWindowDisplayAffinity(self.window, if self.set.private { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
        }
    }

    fn sense(&mut self) {
        let now = Local::now();
        let front = win::in_front();
        self.world.focus = match front.as_str() {
            f if worker::VS_CODE.contains(&f) => Focus::Code,
            f if worker::ONENOTE.contains(&f) => Focus::Maths,
            _ => Focus::Nothing,
        };
        if self.world.focus == Focus::Code {
            self.typing.lock().unwrap().look(&win::title());
        }
        self.world.idle = win::idle().as_secs_f32();
        if let Some((focus, _)) = self.working.filter(|w| w.1.elapsed() < Duration::from_secs(15)) {
            (self.world.focus, self.world.idle) = (focus, 0.0);
        }
        self.world.small = self.ui.page == Page::Small;
        self.world.hour = now.hour();
        self.world.winter = matches!(now.month(), 12 | 1 | 2);
    }

    /// A key went down or up somewhere. Only a number is kept, and only for VS Code.
    fn key(&mut self, l: LPARAM) {
        let Some((key, down)) = win::key(l) else { return };
        let again = down && self.held == key;
        self.held = if down { key } else { 0 };
        if down && !again && win::writes(key) && worker::VS_CODE.contains(&win::in_front().as_str()) {
            let mut t = self.typing.lock().unwrap();
            t.look(&win::title());
            t.press();
        }
    }

    fn tick(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        let mut changed = self.ticks % scene::TICKS == 0;
        if changed && self.set.on_top && self.drag.is_none() {
            self.raise();
        }
        while let Ok(n) = self.rx.try_recv() {
            self.hear(n);
            changed = true;
        }
        if self.ticks % 6 == 0 {
            self.sense();
        }
        if changed {
            self.refresh();
        }
        self.scene.step(&self.world);
        self.draw();
    }

    fn hear(&mut self, n: News) {
        let before = self.today();
        self.days = n.days;
        let after = self.today();
        self.world.paused = n.paused;
        self.busy = n.busy;
        if !self.greeted {
            self.greeted = true;
            let (text, seconds) = if self.days.is_empty() { ("Hi! We start from zero.", 10) } else { ("Hello, teacher!", 4) };
            self.scene.say(text, seconds);
        }
        if n.lines + n.scribbles > 0 {
            self.working = Some((if n.lines > 0 { Focus::Code } else { Focus::Maths }, Instant::now()));
            self.sense();
        }
        if let Some(name) = n.file {
            let more = self.file.as_ref().filter(|f| f.0 == name && f.2.elapsed() < Duration::from_secs(60)).map_or(0, |f| f.1);
            self.file = Some((name, more + n.lines, Instant::now()));
        }
        if let Some(note) = n.note {
            self.scene.say(note, 10);
        } else if let Some(m) = milestone(before.lines, after.lines, &[10, 25], 50).filter(|_| n.lines > 0) {
            self.scene.say(format!("{} lines today!", group(m as u64)), 6);
            self.scene.cheer();
        } else if let Some(m) = milestone(before.scribbles, after.scribbles, &[100], 500).filter(|_| n.scribbles > 0) {
            self.scene.say(format!("{} scribbles!", group(m as u64)), 6);
            self.scene.cheer();
        }
    }

    fn today(&self) -> Day {
        self.days.get(&Local::now().date_naive()).copied().unwrap_or_default()
    }

    /// Everything on the card that is words and numbers.
    fn refresh(&mut self) {
        let mut total = Day::default();
        self.days.values().for_each(|d| total.add(d));
        let yes = |on| if on { "yes" } else { "no" };
        self.facts = Facts {
            today: self.today(),
            total,
            status: match (&self.busy, &self.file) {
                _ if self.world.paused => "paused, nothing counts".into(),
                (Some(b), _) => b.clone(),
                (_, Some((name, n, at))) if at.elapsed() < Duration::from_secs(60) => format!("{name}  +{} {}", group(*n as u64), plural(*n, "line")),
                _ => match self.world.focus {
                    Focus::Code => "watching VS Code".into(),
                    Focus::Maths => "watching OneNote".into(),
                    Focus::Nothing => "waiting for you".into(),
                },
            },
            buckets: store::buckets(&self.days, Local::now().date_naive(), self.ui.weekly),
            since: match self.days.keys().next() {
                Some(d) if total.pasted > 0 => format!("Since {}. Pasted: {}", d.format("%b %Y"), group(total.pasted as u64)),
                Some(d) => format!("Since {}", d.format("%-d %B %Y")),
                None => String::new(),
            },
            menu: vec![
                ("My teaching".into(), Act::Go(Page::Days)),
                (format!("Colours: {}", COLOURS[self.set.colours].0), Act::Colours),
                (format!("Size: {}", ["tiny", "medium", "large", "huge"][self.set.scale as usize - 1]), Act::Size),
                (format!("Stay on top: {}", yes(self.set.on_top)), Act::OnTop),
                (format!("Hide when sharing: {}", yes(self.set.private)), Act::Private),
                (format!("Start with Windows: {}", yes(win::autostart())), Act::Autostart),
                ("Quit".into(), Act::Quit),
            ],
        };
    }

    // ---- window ----

    fn size(&self) -> (i32, i32) {
        let (w, h) = self.ui.size();
        (w * self.set.scale, h * self.set.scale)
    }

    /// Keep all of it on one screen.
    fn settle(&mut self) {
        let (w, h) = self.size();
        let area = win::work_area(Some(POINT { x: self.pos.0 + w / 2, y: self.pos.1 + h / 2 }));
        self.pos.0 = self.pos.0.min(area.right - w).max(area.left);
        self.pos.1 = self.pos.1.min(area.bottom - h).max(area.top);
    }

    /// Change size around the middle of the bottom edge, so it stays where it stands.
    fn resize(&mut self, change: impl FnOnce(&mut Self)) {
        let old = self.size();
        change(self);
        let new = self.size();
        self.pos.0 += (old.0 - new.0) / 2;
        self.pos.1 += old.1 - new.1;
        self.settle();
    }

    fn draw(&mut self) {
        let next = (self.ui.draw(&self.facts, &self.scene, &self.world), self.pos, self.set.scale, self.set.colours);
        if self.shown.as_ref() == Some(&next) {
            return;
        }
        let (w, h) = (next.0.w * next.2, next.0.h * next.2);
        let moved = self.shown.as_ref().is_none_or(|s| s.1 != next.1 || (s.0.w * s.2, s.0.h * s.2) != (w, h));
        unsafe {
            if moved {
                let _ = SetWindowPos(self.window, None, next.1 .0, next.1 .1, w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS);
            }
            let dc = GetDC(Some(self.window));
            win::paint(dc, &next.0, next.2, (COLOURS[next.3].1, COLOURS[next.3].2));
            ReleaseDC(Some(self.window), dc);
        }
        self.shown = Some(next);
    }

    // ---- mouse ----

    fn hover(&mut self, at: (i32, i32)) {
        let s = self.set.scale;
        if self.ui.hover(at.0.div_euclid(s), at.1.div_euclid(s), &self.facts, &self.scene) {
            self.draw();
        }
    }

    fn grab(&mut self, at: (i32, i32)) {
        self.hover(at);
        let m = win::mouse();
        self.drag = Some(((m.x - self.pos.0, m.y - self.pos.1), false));
        unsafe { SetCapture(self.window) };
    }

    fn mouse(&mut self, at: (i32, i32)) {
        if let Some((grip, moved)) = &mut self.drag {
            let m = win::mouse();
            let to = (m.x - grip.0, m.y - grip.1);
            if *moved || (to.0 - self.pos.0).abs() + (to.1 - self.pos.1).abs() > 5 {
                *moved = true;
                self.pos = to;
                self.draw();
            }
            return;
        }
        self.hover(at);
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.window, dwHoverTime: 0 };
        let _ = unsafe { TrackMouseEvent(&mut t) };
    }

    fn release(&mut self, at: (i32, i32)) {
        let Some((_, moved)) = self.drag.take() else { return };
        let _ = unsafe { ReleaseCapture() };
        if moved {
            self.settle();
            self.set.pos = Some(self.pos);
            self.save();
            return self.draw();
        }
        self.hover(at);
        let act = self.ui.hot.and_then(|i| self.ui.buttons(&self.facts, &self.scene).get(i).map(|b| b.1));
        if let Some(act) = act {
            self.act(act);
        }
    }

    fn go(&mut self, page: Page) {
        self.resize(|a| a.ui.page = page);
        self.world.small = page == Page::Small;
        self.scene.step(&self.world);
        (self.ui.hot, self.ui.column) = (None, None);
        if matches!(page, Page::Room | Page::Small) {
            self.set.small = page == Page::Small;
            self.save();
        }
        self.refresh();
        self.draw();
    }

    fn act(&mut self, act: Act) {
        match act {
            Act::Go(page) => return self.go(page),
            Act::Pet => self.scene.pet(),
            Act::Pause => {
                let on = !self.world.paused;
                self.world.paused = on;
                let _ = self.tx.send(Cmd::Pause(on));
                self.scene.say(if on { "Break time! Nothing counts." } else { "Back to work!" }, 4);
            }
            Act::Weekly(on) => self.ui.weekly = on,
            Act::Colours => self.set.colours = (self.set.colours + 1) % COLOURS.len(),
            Act::Size => self.resize(|a| a.set.scale = a.set.scale % 4 + 1),
            Act::OnTop => self.set.on_top = !self.set.on_top,
            Act::Private => self.set.private = !self.set.private,
            Act::Autostart => {
                if let Err(why) = win::set_autostart(!win::autostart()) {
                    self.go(Page::Room);
                    self.scene.say(format!("Windows said no: {}", why.trim()), 10);
                }
            }
            Act::Excel => {
                let path = self.dir.join("my-teaching.csv");
                if std::fs::write(&path, store::csv(&self.days)).is_err() || !win::open_file(&path) {
                    self.go(Page::Room);
                    self.scene.say("Close the old one in Excel first.", 6);
                }
            }
            Act::Quit => {
                unsafe {
                    let _ = KillTimer(Some(self.window), 1); // or it would come back on top
                    let _ = ShowWindow(self.window, SW_HIDE);
                }
                self.save_all();
                let _ = unsafe { PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
                return;
            }
        }
        self.apply();
        self.save();
        self.refresh();
        self.draw();
    }
}

/// The highest mark passed on the way from `old` to `new`.
fn milestone(old: u32, new: u32, first: &[u32], every: u32) -> Option<u32> {
    let mark = |n: u32| if n >= every { n / every * every } else { first.iter().copied().filter(|m| *m <= n).max().unwrap_or(0) };
    (mark(new) > mark(old)).then(|| mark(new))
}

