//! The room and the cat who works in it. Ten ticks a second.
use crate::art::*;

pub const W: i32 = 200;
/// The scene hangs on this line; `draw` paints from SKY to a few pixels below it.
pub const FLOOR: i32 = 124;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Focus {
    Code,
    Maths,
    Nothing,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Type,
    Think,
    Write,
    Ponder,
    Sip,
    Read,
    Groom,
    Stretch,
    Gaze,
    Cheer,
    Love,
    Walk,
    /// On the armchair.
    Nap,
    /// With its head on the desk.
    Doze,
}

/// What the cat can sense about its human.
#[derive(Clone, Copy)]
pub struct World {
    pub focus: Focus,
    /// Seconds since the last key, mouse or pen input.
    pub idle: f32,
    pub hour: u32,
    pub winter: bool,
    pub paused: bool,
    /// Only the desk is visible, so there is no armchair to go to.
    pub small: bool,
}

pub struct Scene {
    pub act: Act,
    pub bubble: Option<String>,
    bubble_left: u32,
    left: u32,
    tick: u32,
    x: f32,
    /// Where the cat is or is heading: its stool, or the armchair.
    home: bool,
    bored: u32,
    blink: u32,
    rng: u32,
}

const STOOL: f32 = 107.0;
const SOFA: f32 = 182.0;
const SEAT: i32 = FLOOR - 15;
const DESK: i32 = FLOOR - 22;

impl Default for Scene {
    fn default() -> Self {
        Scene { act: Act::Gaze, bubble: None, bubble_left: 0, left: 40, tick: 0, x: STOOL, home: true, bored: 0, blink: 25, rng: 0x9E37_79B9 }
    }
}

impl Scene {
    pub fn say(&mut self, text: impl Into<String>, seconds: u32) {
        self.bubble = Some(text.into());
        self.bubble_left = seconds * 10;
    }
    pub fn cheer(&mut self) {
        self.play(Act::Cheer, 30);
    }
    pub fn pet(&mut self) {
        self.bored = 0;
        self.play(Act::Love, 25);
    }
    pub fn play(&mut self, act: Act, ticks: u32) {
        self.act = act;
        self.left = ticks;
    }
    fn chance(&mut self, n: u32) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng % n
    }

    pub fn step(&mut self, w: &World) {
        self.tick = self.tick.wrapping_add(1);
        self.left = self.left.saturating_sub(1);
        if self.bubble_left > 0 {
            self.bubble_left -= 1;
            if self.bubble_left == 0 {
                self.bubble = None;
            }
        }
        if self.tick > self.blink + 1 {
            self.blink = self.tick + 20 + self.chance(50);
        }
        let working = w.focus != Focus::Nothing && w.idle < 90.0 && !w.paused;
        self.bored = if working { 0 } else { self.bored + 1 };
        let sleepy = w.idle > 90.0 || self.bored > 2400;
        let tired = !w.small && (w.idle > 180.0 || self.bored > 3000);
        if w.small && !self.home {
            (self.home, self.x) = (true, STOOL);
        }

        // Walking comes before anything else, and a cheer or a cuddle happens wherever it is.
        let goal = if self.home { STOOL } else { SOFA };
        if (self.x - goal).abs() > 0.1 {
            self.act = Act::Walk;
            let pace = if working { 3.0 } else { 1.5 };
            self.x += (goal - self.x).clamp(-pace, pace);
            return;
        }
        if matches!(self.act, Act::Cheer | Act::Love) && self.left > 0 {
            return;
        }
        if !self.home {
            if working || !tired {
                self.home = true;
            } else {
                self.act = Act::Nap;
            }
            return;
        }
        if tired {
            self.home = false;
            return;
        }
        if sleepy && !working {
            self.act = Act::Doze;
            self.left = 0;
            return;
        }
        if working {
            let (busy, still) = if w.focus == Focus::Code { (Act::Type, Act::Think) } else { (Act::Write, Act::Ponder) };
            if w.idle < 2.5 {
                self.act = busy;
                self.left = 0;
            } else if self.left == 0 {
                let sip = self.act == still && self.chance(3) == 0;
                let time = 50 + self.chance(40);
                self.play(if sip { Act::Sip } else { still }, time);
            }
        } else if self.left == 0 || matches!(self.act, Act::Type | Act::Write | Act::Think | Act::Ponder | Act::Walk | Act::Doze) {
            let next = [Act::Read, Act::Sip, Act::Gaze, Act::Groom, Act::Stretch, Act::Read, Act::Gaze][self.chance(7) as usize];
            let time = match next {
                Act::Stretch => 24,
                Act::Read => 150,
                _ => 60 + self.chance(50),
            };
            self.play(next, time);
        }
    }

    /// The whole room, on a transparent background.
    pub fn draw(&self, w: &World) -> Canvas {
        let mut c = Canvas::new(W, FLOOR + 6);
        let night = w.hour >= 19 || w.hour < 7;
        if night {
            // a dim room, except where the lamp shines
            for y in 64..FLOOR {
                let (mid, half) = (53 + (y - 80) / 2, 5 + (y - 80) * 3 / 4);
                for x in 1..W - 1 {
                    if y < 82 || (x - mid).abs() > half {
                        c.dot(x, y, ((y - 60) / 8).min(3));
                    }
                }
            }
        }
        self.window(&mut c, 127, 64, night, w.winter);
        c.fill(0, FLOOR, W, 1, BLACK);
        sofa(&mut c, 160);
        self.furniture(&mut c);
        self.cat(&mut c);
        c
    }

    /// Just the cat at its desk, for the small version.
    pub fn draw_small(&self) -> Canvas {
        let mut all = Canvas::new(W, FLOOR + 6);
        all.fill(44, FLOOR, 88, 1, BLACK);
        self.furniture(&mut all);
        self.cat(&mut all);
        let mut c = Canvas::new(112, 62);
        for y in 0..62 {
            for x in 0..112 {
                c.set(x, y, all.get(x + 26, y + FLOOR - 60));
            }
        }
        c
    }

    pub fn at_desk(&self) -> bool {
        self.home && (self.x - STOOL).abs() < 0.1
    }

    fn furniture(&self, c: &mut Canvas) {
        // stool
        c.fill(97, SEAT, 21, 3, BLACK);
        c.fill(98, SEAT + 1, 19, 1, WHITE);
        c.fill(106, SEAT + 3, 3, 9, BLACK);
        c.fill(107, SEAT + 3, 1, 9, WHITE);
        c.fill(100, FLOOR - 3, 15, 3, BLACK);
        c.fill(101, FLOOR - 2, 13, 1, WHITE);
        // lamp
        c.sprite(28, FLOOR - 4, &["....#######....", "..###ooooo###..", ".#ooooooooooo#.", "###############"]);
        c.curve((34.0, 119.0), (22.0, 72.0), (42.0, 75.0), 2, BLACK);
        c.sprite(40, 71, &LAMP);
        // desk
        c.fill(48, DESK, 46, 4, BLACK);
        c.fill(49, DESK + 1, 44, 1, WHITE);
        for x in [51, 88] {
            c.fill(x, DESK + 4, 3, 18, BLACK);
            c.fill(x + 1, DESK + 4, 1, 17, WHITE);
        }
        c.fill(54, DESK + 4, 15, 12, WHITE);
        c.frame(54, DESK + 4, 15, 7, BLACK);
        c.frame(54, DESK + 10, 15, 6, BLACK);
        c.fill(60, DESK + 7, 3, 1, BLACK);
        c.fill(60, DESK + 13, 3, 1, BLACK);
        // computer, seen from the side, its screen turned to the cat
        c.sprite(51, DESK - 18, &COMPUTER);
        if self.act == Act::Type {
            for i in 0..4 {
                let y = DESK - 14 + i * 3;
                c.fill(72, y, 2 + ((self.tick / 2 + i as u32) % 3) as i32, 1, BLACK);
            }
        }
        // on the desk: a mug (unless it is being drunk from), and a keyboard or a notebook
        if self.act != Act::Sip {
            c.sprite(72, DESK - 6, &MUG);
            let s = self.tick / 5 % 3;
            c.set(74 + (s == 1) as i32, DESK - 8, BLACK);
            c.set(74 + (s != 1) as i32, DESK - 10, BLACK);
            c.set(75 - (s == 2) as i32, DESK - 12, BLACK);
        }
        match self.act {
            Act::Write | Act::Ponder => {
                c.fill(79, DESK - 2, 14, 2, WHITE);
                c.frame(79, DESK - 3, 14, 3, BLACK);
            }
            _ => {
                c.fill(80, DESK - 2, 13, 2, BLACK);
                for i in 0..6 {
                    c.set(81 + i * 2, DESK - 2, WHITE);
                }
            }
        }
        // what it is working on floats up from the desk
        let signs: &[&str] = match self.act {
            Act::Type => &["{", ";", "}", "<", "=", ">", "0", "1", "("],
            Act::Write => &["π", "x", "√", "+", "²", "=", "∫", "Σ", "7"],
            _ => &[],
        };
        if !signs.is_empty() {
            for i in 0..3u32 {
                let age = (self.tick + i * 9) % 27;
                let which = ((self.tick + i * 9) / 27 * 3 + i) as usize % signs.len();
                let base = if self.act == Act::Type { 64 } else { 80 };
                let x = base + (i as i32 * 7) % 15 - 4 + [0, 1, 1, 0][(age / 4 % 4) as usize];
                c.text(x, DESK - 28 - age as i32 / 2, signs[which], BLACK);
            }
        }
    }

    fn window(&self, c: &mut Canvas, x: i32, y: i32, night: bool, winter: bool) {
        let (w, h) = (28, 38);
        // half the width of the arch at each row
        let half = |j: i32| if j < 14 { (196.0 - ((14 - j) * (14 - j)) as f32).sqrt().round() as i32 } else { 14 };
        for j in 0..h {
            for i in 14 - half(j)..14 + half(j) {
                let edge = i < 15 - half(j) || i > 12 + half(j) || j == h - 1 || i < 14 - half(j - 1) || i >= 14 + half(j - 1);
                if edge {
                    c.set(x + i, y + j, BLACK);
                    continue;
                }
                c.set(x + i, y + j, WHITE);
                c.dot(x + i, y + j, if night { 19 - j / 4 } else { 9 - j / 2 });
            }
        }
        if night {
            for (sx, sy, k) in [(8, 9, 0), (13, 5, 2), (6, 16, 4), (17, 13, 1), (22, 20, 3), (11, 20, 5)] {
                if (self.tick / 10 + k) % 6 != 0 {
                    c.set(x + sx, y + sy, WHITE);
                }
            }
            c.sprite(x + 15, y + 6, &[".ooo..", "ooo...", "oo....", "oo....", "ooo..o", ".oooo."]);
            if winter {
                for i in 0..9 {
                    let fall = (self.tick as i32 / 2 + i * 13) % 34;
                    let sway = [0, 1, 1, 0][(fall / 3 % 4) as usize];
                    let (fx, fy) = ((i * 11 + 5) % 22 + 3 + sway, fall + 2);
                    if fx > 15 - half(fy) && fx < 12 + half(fy) {
                        c.set(x + fx, y + fy, WHITE);
                    }
                }
            }
        } else {
            let drift = (self.tick / 20 % 40) as i32 - 9;
            for (j, row) in ["...ooo....", ".ooooooo..", "oooooooooo"].iter().enumerate() {
                for (i, b) in row.bytes().enumerate() {
                    let px = drift + i as i32;
                    if b == b'o' && px > 1 && px < w - 2 {
                        c.set(x + px, y + 13 + j as i32, WHITE);
                    }
                }
            }
        }
        // hills and pines
        for i in 1..w - 1 {
            let top = 31 - (((i as f32) * 0.22).sin() * 2.5) as i32;
            for j in top..h - 1 {
                c.set(x + i, y + j, BLACK);
            }
        }
        for (tx, tall) in [(6, 9), (12, 6), (21, 11)] {
            for j in 0..tall {
                let half = j % 4 / 2 + j / 3;
                c.fill(x + tx - half, y + 31 - tall + j, half * 2 + 1, 1, BLACK);
                if winter && j % 4 == 3 {
                    c.set(x + tx - half, y + 31 - tall + j, WHITE);
                }
            }
        }
        c.fill(x - 2, y + h - 1, w + 4, 3, BLACK);
        c.fill(x - 1, y + h, w + 2, 1, WHITE);
    }

    fn cat(&self, c: &mut Canvas) {
        let t = self.tick;
        let x = self.x.round() as i32;
        if !self.at_desk() || self.act == Act::Walk {
            if self.act == Act::Walk {
                return self.walking(c, x);
            }
            return self.on_sofa(c, x);
        }
        let slow = (t / 9 % 2) as i32;
        let hop = if self.act == Act::Cheer { [0, 3, 6, 7, 6, 3][(t % 6) as usize] } else { 0 };
        let left = x - 11;
        let top = SEAT - 16 - hop;

        part(c, |p| {
            let sway = [0.0, 1.0, 2.0, 3.0, 3.0, 2.0, 1.0, 0.0][(t / 4 % 8) as usize];
            p.curve((left as f32 + 17.0, top as f32 + 12.0), (left as f32 + 30.0, top as f32 + 19.0), (left as f32 + 24.0 + sway, top as f32 + 2.0 + sway), 3, BLACK);
        });
        part(c, |p| p.sprite(left, top, &BODY));

        // head: (x, y) from its place on the shoulders, eyes, where the pupils go
        let bob = |every: u32| (t / every % 2) as i32;
        let blink = t >= self.blink;
        let (dx, dy, eyes, look) = match self.act {
            Act::Type => (-1, bob(4), Eyes::Open, (-1, 0)),
            Act::Write => (-2, 2 + bob(5), Eyes::Open, (-1, 1)),
            Act::Think | Act::Ponder => (0, slow, Eyes::Open, if t / 25 % 2 == 0 { (0, -1) } else { (-1, -1) }),
            Act::Sip => if t / 12 % 3 == 0 { (0, slow, Eyes::Open, (-1, 0)) } else { (0, -1, Eyes::Closed, (0, 0)) },
            Act::Read => (-1, 1 + slow, Eyes::Open, ([-1, 0, 1][(t / 6 % 3) as usize], 1)),
            Act::Groom => (-1, 2 + bob(3), Eyes::Closed, (0, 0)),
            Act::Stretch => (0, -2, Eyes::Closed, (0, 0)),
            Act::Doze => (-8, 8 + (t / 14 % 2) as i32, Eyes::Closed, (0, 0)),
            Act::Cheer | Act::Love => (0, 0, Eyes::Happy, (0, 0)),
            _ => (0, slow, Eyes::Open, ([1, 1, 0, -1][(t / 30 % 4) as usize], 0)),
        };
        let eyes = if blink && eyes == Eyes::Open { Eyes::Closed } else { eyes };
        let (hx, hy) = (left - 3 + dx, top - 17 + dy);
        head(c, hx, hy, eyes, look, self.act == Act::Stretch);
        c.sprite(left + 5, top + 2 + dy.clamp(-1, 1), &["oo...oo", "ooo#ooo", "oo...oo"]);

        let arm = |c: &mut Canvas, from: (i32, i32), to: (i32, i32)| {
            part(c, |p| {
                let mid = ((from.0 + to.0) as f32 / 2.0, from.1.max(to.1) as f32 + 1.0);
                p.curve((from.0 as f32, from.1 as f32), mid, (to.0 as f32, to.1 as f32), 3, BLACK);
                p.sprite(to.0 - 2, to.1 - 1, &["####.", "#oo##", "#oo##", "####."]);
            });
        };
        let shoulder = (left + 6, top + 7);
        match self.act {
            Act::Type => {
                let beat = bob(1);
                arm(c, (left + 9, top + 6), (left - 6, DESK - 5 - beat * 2));
                arm(c, shoulder, (left - 10, DESK - 5 - (1 - beat) * 2));
            }
            Act::Write => {
                let slide = (t / 2 % 6) as i32;
                let lift = [0, 1, 0, 0][(t % 4) as usize];
                arm(c, shoulder, (left - 9 + slide, DESK - 5 - lift));
                c.sprite(left - 13 + slide, DESK - 9 - lift, &PENCIL);
            }
            Act::Think | Act::Ponder => {
                arm(c, (left + 9, top + 6), (left - 6, DESK - 4));
                arm(c, shoulder, (left + 1, top - 1 + slow));
                for i in 0..(t / 6 % 4) as i32 {
                    c.fill(hx - 5 - i * 4, hy - 1 - i * 2, 2, 2, BLACK);
                }
            }
            Act::Sip => {
                let up = if t / 12 % 3 == 0 { 0 } else { 5 };
                c.sprite(left - 6 + up / 3, top + 1 - up, &MUG);
                arm(c, shoulder, (left - 1 + up / 3, top + 3 - up));
            }
            Act::Read => {
                c.sprite(left - 13, top - 2, if t % 50 < 4 { &BOOK_TURN } else { &BOOK });
                arm(c, shoulder, (left - 2, top + 5));
            }
            Act::Doze => {
                for i in 0..(t / 8 % 4) as i32 {
                    c.text(hx + 6 - i * 5, hy - 4 - i * 7, if i == 2 { "Z" } else { "z" }, BLACK);
                }
            }
            Act::Groom => arm(c, shoulder, (left, top - 3 + bob(3) * 2)),
            Act::Stretch => {
                arm(c, (left + 8, top + 4), (left - 7, top - 12));
                arm(c, (left + 14, top + 4), (left + 23, top - 12));
            }
            Act::Cheer => {
                arm(c, (left + 5, top + 4), (left - 5, top - 9 + bob(2) * 2));
                arm(c, (left + 15, top + 4), (left + 23, top - 9 + bob(2) * 2));
                for (i, (sx, sy)) in [(-16, -14), (30, -12), (-10, -24), (24, -25), (-22, -4), (34, -1)].iter().enumerate() {
                    if (t / 3 + i as u32) % 3 != 0 {
                        c.sprite(left + sx, SEAT - 18 + sy, if i % 2 == 0 { &STAR } else { &SPARK });
                    }
                }
            }
            _ => arm(c, shoulder, (left - 5, DESK - 4)),
        }
        if self.act == Act::Love {
            let up = (25 - self.left.min(25)) as i32 / 3;
            c.sprite(left + 24, top - 15 - up, &HEART);
        }
    }

    fn walking(&self, c: &mut Canvas, x: i32) {
        let right = !self.home;
        let step = self.tick / 2 % 4;
        let mut p = Canvas::new(48, 40);
        // drawn facing left, mirrored when it goes to the armchair
        part(&mut p, |q| q.curve((35.0, 26.0), (45.0, 24.0), (41.0 + (step % 2) as f32, 11.0), 3, BLACK));
        let legs = [[0, 3, 1, -2], [2, 0, -1, 2], [3, -2, 0, 3], [1, 2, 2, 0]][step as usize];
        let leg = |q: &mut Canvas, i: usize, x: i32| {
            let up = (legs[i] == 0) as i32;
            q.fill(x + legs[i] - 1, 29, 4, 10 - up, BLACK);
            q.fill(x + legs[i] - 1, 37 - up, 2, 1, WHITE);
        };
        part(&mut p, |q| {
            leg(q, 1, 19);
            leg(q, 3, 34);
        });
        part(&mut p, |q| {
            q.fill(13, 22, 23, 1, BLACK);
            q.fill(12, 23, 26, 8, BLACK);
            q.fill(13, 31, 24, 2, BLACK);
            leg(q, 0, 14);
            leg(q, 2, 30);
        });
        head(&mut p, 1, 8 + (step % 2) as i32, Eyes::Open, (-1, 0), false);
        p.outline();
        for j in 0..p.h {
            for i in 0..p.w {
                let v = p.get(if right { p.w - 1 - i } else { i }, j);
                if v != CLEAR {
                    c.set(x - 24 + i, FLOOR - 39 + j, v);
                }
            }
        }
    }

    fn on_sofa(&self, c: &mut Canvas, x: i32) {
        let t = self.tick;
        let breathe = (t / 14 % 2) as i32;
        let base = FLOOR - 13;
        part(c, |p| {
            p.sprite(x - 13, base - 10 - breathe, &CURLED);
            p.fill(x - 12, base - 2, 24, 2, BLACK);
        });
        let awake = matches!(self.act, Act::Love | Act::Cheer);
        head(c, x - 15, base - 16, if awake { Eyes::Happy } else { Eyes::Closed }, (0, 0), false);
        part(c, |p| p.curve((x as f32 + 10.0, base as f32 - 3.0), (x as f32 + 6.0, base as f32 + 1.0), (x as f32 - 7.0, base as f32 - 2.0), 3, BLACK));
        if awake {
            c.sprite(x + 8, base - 22 - (25 - self.left.min(25)) as i32 / 3, &HEART);
        } else {
            for i in 0..(t / 8 % 4) as i32 {
                c.text(x + 5 + i * 5, base - 22 - i * 7, if i == 2 { "Z" } else { "z" }, BLACK);
            }
        }
    }
}

/// Draw something with a white edge, so black fur stays readable on black fur.
fn part(c: &mut Canvas, f: impl FnOnce(&mut Canvas)) {
    let mut p = Canvas::new(c.w, c.h);
    f(&mut p);
    p.outline();
    c.paste(0, 0, &p);
}

#[derive(Clone, Copy, PartialEq)]
enum Eyes {
    Open,
    Closed,
    Happy,
}

fn head(c: &mut Canvas, x: i32, y: i32, eyes: Eyes, look: (i32, i32), yawn: bool) {
    part(c, |p| p.sprite(x, y, &HEAD));
    c.fill(x + 9, y + 9, 6, 1, WHITE);
    for lens in [x + 2, x + 13] {
        c.sprite(lens, y + 6, &LENS);
        match eyes {
            Eyes::Open => c.sprite(lens + 3 + look.0, y + 8 + look.1, &["o##", "###", "###", ".#."]),
            Eyes::Closed => c.sprite(lens + 1, y + 10, &["#....#", ".####."]),
            Eyes::Happy => c.sprite(lens + 1, y + 8, &["..##..", ".#..#.", "#....#"]),
        }
    }
    if yawn {
        c.sprite(x + 9, y + 13, &[".oooo.", "o####o", "o####o", ".oooo."]);
    } else {
        c.sprite(x + 9, y + 13, &["..oo..", "......", "o....o", ".oooo."]);
    }
}

fn sofa(c: &mut Canvas, x: i32) {
    c.sprite(x, FLOOR - 34, &SOFA_BACK);
    c.fill(x + 1, FLOOR - 13, 42, 10, WHITE);
    c.frame(x + 8, FLOOR - 13, 28, 6, BLACK);
    c.fill(x + 8, FLOOR - 8, 28, 5, BLACK);
    c.fill(x + 9, FLOOR - 7, 26, 3, WHITE);
    c.shade(x + 9, FLOOR - 7, 26, 3, 5);
    for a in [x, x + 34] {
        c.fill(a + 1, FLOOR - 20, 8, 17, WHITE);
        c.frame(a, FLOOR - 19, 10, 17, BLACK);
        c.fill(a + 1, FLOOR - 20, 8, 1, BLACK);
        c.set(a, FLOOR - 19, CLEAR);
        c.set(a + 9, FLOOR - 19, CLEAR);
        c.shade(a + 6, FLOOR - 17, 3, 14, 5);
        c.fill(a + 2, FLOOR - 2, 3, 2, BLACK);
    }
}

#[rustfmt::skip]
const HEAD: [&str; 19] = [
    "...##..............##...",
    "...###............###...",
    "..##o##..........##o##..",
    "..##oo##........##oo##..",
    "..####################..",
    ".######################.",
    ".######################.",
    "########################",
    "########################",
    "o######################o",
    "########################",
    "########################",
    "########################",
    "########################",
    ".######################.",
    ".######################.",
    "..####################..",
    "...##################...",
    ".....##############.....",
];
#[rustfmt::skip]
const LENS: [&str; 8] = [
    "..ooooo..",
    ".ooooooo.",
    "ooooooooo",
    "ooooooooo",
    "ooooooooo",
    "ooooooooo",
    ".ooooooo.",
    "..ooooo..",
];
#[rustfmt::skip]
const BODY: [&str; 16] = [
    "...###############....",
    "...###############....",
    "..##################..",
    "..###################.",
    "..###################.",
    "..###################.",
    "..###################.",
    "..###########oooo####.",
    "..#########oo####o####",
    "..########o###########",
    "..#######o############",
    "..#######o############",
    ".########o############",
    "#ooo#####o############",
    "#oooo####o############",
    "######################",
];
#[rustfmt::skip]
const CURLED: [&str; 10] = [
    ".........############.....",
    "......##################..",
    "....#####################.",
    "...######################.",
    "..########################",
    "..########################",
    ".#########################",
    ".#########################",
    ".########################.",
    "..######################..",
];
#[rustfmt::skip]
const LAMP: [&str; 12] = [
    "...##.......",
    "..####......",
    ".##oo##.....",
    ".#oooo##....",
    "##ooooo##...",
    ".##ooooo##..",
    "..##ooooo##.",
    "...##oooo###",
    "....##ooo##.",
    ".....####oo.",
    "......##oo..",
    "............",
];
#[rustfmt::skip]
const COMPUTER: [&str; 18] = [
    ".............#####",
    ".......#######ooo#",
    "...#####ooooo#ooo#",
    "..##ooooooooo#oo##",
    ".##oooo#o#o#o#oo##",
    ".#ooooooooooo#oo##",
    ".#ooooo#o#o#o#oo##",
    ".#ooooooooooo#oo##",
    ".#ooooo#o#o#o#oo##",
    ".#ooooooooooo#oo##",
    ".##oooooooooo#oo##",
    "..####ooooooo#ooo#",
    ".....########ooo#.",
    "........##o#####..",
    ".......##ooo##....",
    "...##############.",
    "...#oooooooooo#o#.",
    "...##############.",
];
const MUG: [&str; 6] = ["######.", "#oooo##", "#oooo.#", "#oooo##", "#oooo#.", "######."];
const BOOK: [&str; 11] = ["##.........", "#o###......", "#oooo###...", "#o##oooo##.", "#oooo##oo#.", "#o##oooo#..", "#oooo##o#..", "#o##oooo#..", "####ooo#...", "....####...", "..........."];
const BOOK_TURN: [&str; 11] = ["##..###....", "#o##oo#....", "#ooo#oo#...", "#o##o#o##..", "#oooo#oo#..", "#o##oo#o#..", "#oooo#oo#..", "#o##oooo#..", "####ooo#...", "....####...", "..........."];
#[rustfmt::skip]
const PENCIL: [&str; 7] = [
    ".....##",
    "....#o#",
    "...#o#.",
    "..#o#..",
    ".#o#...",
    ".##....",
    "#......",
];
#[rustfmt::skip]
const SOFA_BACK: [&str; 22] = [
    ".........##########################.........",
    ".......##oooooooooooooooooooooooooo##.......",
    "......#oooooooooooooooooooooooooooooo#......",
    ".....#oooooooooooooooooooooooooooooooo#.....",
    ".....#oooooooooooooooooooooooooooooooo#.....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#ooooooooo#oooooooooooooo#ooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#oooooooooooooooo#ooooooooooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#ooooooooo#oooooooooooooo#ooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
    "....#oooooooooooooooooooooooooooooooooo#....",
];
const STAR: [&str; 7] = ["...#...", "..#o#..", "##ooo##", ".#ooo#.", "..ooo..", ".#o#o#.", ".#...#."];
const SPARK: [&str; 5] = ["..#..", ".#o#.", "#ooo#", ".#o#.", "..#.."];
const HEART: [&str; 7] = [".##.##.", "#oo#oo#", "#ooooo#", "#ooooo#", ".#ooo#.", "..#o#..", "...#..."];

#[cfg(test)]
mod tests {
    use super::*;

    const AWAY: World = World { focus: Focus::Nothing, idle: 999.0, hour: 12, winter: false, paused: false, small: false };
    const CODING: World = World { focus: Focus::Code, idle: 0.0, ..AWAY };

    #[test]
    fn sprites_are_rectangles() {
        for s in [&HEAD[..], &LENS, &BODY, &CURLED, &LAMP, &COMPUTER, &MUG, &BOOK, &BOOK_TURN, &PENCIL, &SOFA_BACK, &STAR, &SPARK, &HEART] {
            assert!(s.iter().all(|r| r.len() == s[0].len()), "{s:?}");
        }
    }

    #[test]
    fn it_naps_when_you_leave_and_hurries_back_when_you_type() {
        let mut s = Scene::default();
        for _ in 0..100 {
            s.step(&AWAY);
        }
        assert_eq!(s.act, Act::Nap);
        s.step(&World { small: true, ..AWAY });
        assert!(s.at_desk() && s.act == Act::Doze);
        for _ in 0..100 {
            s.step(&AWAY);
        }
        for _ in 0..40 {
            s.step(&CODING);
        }
        assert_eq!(s.act, Act::Type);
        s.step(&World { focus: Focus::Maths, ..CODING });
        assert_eq!(s.act, Act::Write);
    }

    #[test]
    fn it_keeps_itself_busy_between_lessons() {
        let mut s = Scene::default();
        let mut seen = Vec::new();
        for _ in 0..2900 {
            s.step(&World { idle: 5.0, ..AWAY });
            if !seen.contains(&s.act) {
                seen.push(s.act);
            }
        }
        for a in [Act::Read, Act::Sip, Act::Gaze, Act::Groom, Act::Stretch] {
            assert!(seen.contains(&a), "never saw {a:?}");
        }
    }
}
