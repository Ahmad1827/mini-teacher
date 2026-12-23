//! The room and the cat who works in it.
//!
//! Everything has its own place, and a test checks that the cat, its things and what floats off them
//! never cover each other. The cat eases towards where it wants to be, so it never snaps into a pose.
use crate::art::*;
use std::f32::consts::PI;

/// Steps per second.
pub const TICKS: u32 = 20;
const S: u32 = TICKS;
pub const W: i32 = 200;
/// The scene hangs on this line; `draw` paints from below the chalkboard to a few pixels under it.
pub const FLOOR: i32 = 133;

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
    /// Nodding off on the stool.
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

type P = (f32, f32);

#[derive(Clone, Copy)]
struct Pose {
    /// How far the head is from its place on the shoulders.
    head: P,
    look: P,
    /// The paws: the one on our side, and the one behind the body.
    near: P,
    far: P,
    /// The tip of the tail.
    tail: P,
    hop: f32,
    /// How much it leans on its elbow, from 0 to 1.
    lean: f32,
}

pub struct Scene {
    pub act: Act,
    pub bubble: Option<String>,
    bubble_left: u32,
    left: u32,
    age: u32,
    tick: u32,
    /// Where the cat is or is heading: its stool, or the armchair.
    home: bool,
    /// How far it is on its way there, from 0 to `END`.
    way: f32,
    /// From standing on the armchair (0) to lying down (1).
    curl: f32,
    pose: Pose,
    mug: P,
    holding: bool,
    /// How far the book is up, and what lies on the desk: from the keyboard (-1) to the notebook (1).
    book: f32,
    pad: f32,
    bored: u32,
    blink: u32,
    rng: u32,
}

// The cat's body when it sits, its seat, and the desk top.
const L: i32 = 82;
const T: i32 = FLOOR - 31;
const SEAT: i32 = FLOOR - 15;
const DESK: i32 = FLOOR - 22;
const SOFA: i32 = 144;
const CUSHION: i32 = FLOOR - 13;
const MUG_HOME: P = (53.0, DESK as f32 - 6.0);
const REST: Pose = Pose { head: (0.0, 0.0), look: (0.0, 0.0), near: (73.0, DESK as f32 - 5.0), far: HIDDEN, tail: (106.0, T as f32 + 3.0), hop: 0.0, lean: 0.0 };
/// Behind the body.
const HIDDEN: P = (L as f32 + 10.0, T as f32 + 6.0);

// The way to the armchair: down from the stool, a few steps, and a leap.
const DOWN: f32 = 8.0;
const STEPS: f32 = 8.0;
const END: f32 = DOWN + STEPS + 11.0;

/// The middle of the cat, the height of its feet, and whether they are in the air.
fn path(way: f32) -> (f32, f32, bool) {
    let floor = FLOOR as f32;
    if way < DOWN {
        let p = way / DOWN;
        (103.0 + 8.0 * p, floor - 15.0 * (1.0 - p * p), true)
    } else if way <= DOWN + STEPS {
        (111.0 + (way - DOWN) * 1.2, floor, false)
    } else {
        let p = (way - DOWN - STEPS) / (END - DOWN - STEPS);
        (120.6 + 49.4 * p, floor - 13.0 * p - 20.0 * p * (1.0 - p), true)
    }
}

impl Default for Scene {
    fn default() -> Self {
        Scene {
            act: Act::Gaze, bubble: None, bubble_left: 0, left: 4 * S, age: 0, tick: 0, home: true, way: 0.0, curl: 0.0,
            pose: REST, mug: MUG_HOME, holding: false, book: 0.0, pad: -1.0, bored: 0, blink: 50, rng: 0x9E37_79B9,
        }
    }
}

impl Scene {
    pub fn say(&mut self, text: impl Into<String>, seconds: u32) {
        self.bubble = Some(text.into());
        self.bubble_left = seconds * S;
    }
    pub fn cheer(&mut self) {
        self.play(Act::Cheer, 3 * S);
    }
    pub fn pet(&mut self) {
        self.bored = 0;
        self.play(Act::Love, 5 * S / 2);
    }
    pub fn play(&mut self, act: Act, ticks: u32) {
        (self.act, self.left, self.age) = (act, ticks, 0);
    }
    /// Start something, or go on with it.
    fn keep(&mut self, act: Act) {
        if self.act != act {
            self.play(act, 0);
        }
    }
    fn chance(&mut self, n: u32) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng % n
    }

    pub fn step(&mut self, w: &World) {
        self.tick = self.tick.wrapping_add(1);
        self.age = self.age.wrapping_add(1);
        self.left = self.left.saturating_sub(1);
        if self.bubble_left > 0 {
            self.bubble_left -= 1;
            if self.bubble_left == 0 {
                self.bubble = None;
            }
        }
        if self.tick > self.blink + 3 {
            self.blink = self.tick + 2 * S + self.chance(5 * S);
        }
        self.decide(w);
        self.ease();
    }

    fn decide(&mut self, w: &World) {
        let working = w.focus != Focus::Nothing && w.idle < 90.0 && !w.paused;
        self.bored = if working { 0 } else { self.bored + 1 };
        let sleepy = w.idle > 90.0 || self.bored > 240 * S;
        let tired = !w.small && (w.idle > 180.0 || self.bored > 300 * S);
        if w.small && !self.home {
            (self.home, self.way, self.curl) = (true, 0.0, 0.0);
        }

        // Walking comes before anything else, and a cheer or a cuddle happens wherever it is.
        let goal = if self.home { 0.0 } else { END };
        if self.way != goal {
            if self.curl > 0.0 {
                self.curl = (self.curl - 0.12).max(0.0); // gets up first
                return;
            }
            self.keep(Act::Walk);
            let pace = if working { 1.5 } else { 1.0 };
            self.way += (goal - self.way).clamp(-pace, pace);
            if self.way == 0.0 {
                self.pose = Pose { head: (0.0, 4.0), ..REST };
            }
            return;
        }
        if matches!(self.act, Act::Cheer | Act::Love) && self.left > 0 {
            return;
        }
        if !self.home {
            if working || !tired {
                self.home = true;
            } else {
                self.keep(Act::Nap);
            }
            return;
        }
        if tired && !self.holding {
            self.home = false;
            return;
        }
        if sleepy && !working {
            return self.keep(Act::Doze);
        }
        if working {
            let (busy, still) = if w.focus == Focus::Code { (Act::Type, Act::Think) } else { (Act::Write, Act::Ponder) };
            if w.idle < 2.5 {
                self.keep(busy);
            } else if self.act == busy || self.left == 0 {
                let sip = self.act == still && self.chance(3) == 0;
                let time = if sip { 7 * S } else { 5 * S + self.chance(4 * S) };
                self.play(if sip { Act::Sip } else { still }, time);
            }
        } else if self.left == 0 {
            let next = [Act::Read, Act::Sip, Act::Gaze, Act::Groom, Act::Stretch, Act::Read, Act::Gaze][self.chance(7) as usize];
            let time = match next {
                Act::Stretch => 5 * S / 2,
                Act::Read => 15 * S,
                Act::Sip => 7 * S,
                _ => 5 * S + self.chance(5 * S),
            };
            self.play(next, time);
        }
    }

    /// Where everything wants to be right now.
    fn wish(&self) -> Pose {
        let (t, age) = (self.tick, self.age);
        let wave = |every: f32| (t as f32 * 2.0 * PI / every).sin();
        let (x, y) = (L as f32, T as f32);
        let rest = Pose { head: (0.0, 0.5 + 0.6 * wave(70.0)), tail: (REST.tail.0 + 2.0 * wave(50.0), REST.tail.1 + wave(35.0)), ..REST };
        let up = Pose { near: (x - 7.0, y - 12.0), far: (x + 27.0, y - 12.0), tail: (109.0, y + 24.0), ..rest };
        match self.act {
            Act::Type => {
                let (beat, key) = ((t / 2 % 2) as f32, [0.0, 1.0, -1.0, 0.0, 1.0, 0.0, -1.0, 1.0][(t / 6 % 8) as usize]);
                let glance = (t / 10 % 8 == 0) as i32 as f32; // down at the keys, now and then
                Pose { head: (-1.0, 0.4 + 0.7 * wave(16.0)), look: (-1.0, glance), near: (74.5 + key, REST.near.1 + 1.0 - 2.5 * beat), far: (65.5 + key, REST.near.1 + 1.0 - 2.5 * (1.0 - beat)), ..rest }
            }
            Act::Write => {
                // along the line, and back for the next one
                let p = (age % 52) as f32;
                let along = if p < 42.0 { p / 42.0 } else { (52.0 - p) / 10.0 };
                let bump = if p < 42.0 { (p * 1.3).sin().abs() } else { 2.0 };
                Pose { head: (-1.0, 0.8), look: (-1.0, 1.0), near: (66.0 + 5.0 * along, DESK as f32 - 6.0 - bump), ..rest }
            }
            Act::Think | Act::Ponder => {
                let look = if t / 40 % 3 == 0 { (0.0, -1.0) } else { (-1.0, -1.0) };
                Pose { head: (0.0, -0.4 + 0.6 * wave(60.0)), look, near: (x - 3.0, y + 2.0), lean: 1.0, ..rest }
            }
            Act::Sip => {
                let drinks = self.holding && age / 26 % 2 == 1;
                Pose { head: (0.0, if drinks { -1.0 } else { 0.0 }), look: (0.0, 1.0), near: grip(self.mug), ..rest }
            }
            Act::Read => {
                let line = age % 32;
                let look = (if line < 26 { line as f32 / 13.0 - 1.0 } else { -1.0 }, 1.0);
                Pose { head: (0.0, 0.6 + 0.5 * wave(70.0)), look, near: (x + 1.0, y + 10.0), far: (x + 19.0, y + 10.0), ..rest }
            }
            Act::Groom => Pose { head: (1.0, 0.5 + 0.8 * wave(14.0)), near: (x - 7.0, y - 10.0 + 4.5 * wave(14.0)), ..rest },
            Act::Stretch => Pose { head: (0.0, -1.0), ..up },
            Act::Cheer => {
                let (hop, sway) = ((age as f32 * 0.32).sin().abs() * 5.0, 2.0 * wave(9.0));
                Pose { near: (up.near.0, up.near.1 + sway), far: (up.far.0, up.far.1 - sway), hop, ..up }
            }
            Act::Love => Pose { head: (1.2 * wave(18.0), 0.0), ..rest },
            // the head sinks, and comes up with a start
            Act::Doze => Pose { head: (0.0, ((age % 90) as f32 / 18.0).min(4.0) * (age % 90 < 78) as i32 as f32), ..rest },
            _ => Pose { look: ([0.0, 1.0, 1.0, 0.0, -1.0, -1.0][(t / 30 % 6) as usize], 0.0), ..rest },
        }
    }

    fn ease(&mut self) {
        let to = |a: &mut P, b: P, k: f32| *a = (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
        let wish = self.wish();
        let quick = if matches!(self.act, Act::Type | Act::Write) { 0.6 } else { 0.28 };
        let p = &mut self.pose;
        to(&mut p.head, wish.head, 0.3);
        to(&mut p.look, wish.look, 0.5);
        to(&mut p.far, wish.far, quick);
        to(&mut p.tail, wish.tail, 0.15);
        p.hop = wish.hop;
        p.lean += (wish.lean - p.lean) * 0.28;

        // The mug is fetched, held, and put back before that paw does anything else.
        let near = |a: P, b: P| (a.0 - b.0).abs() + (a.1 - b.1).abs() < 1.5;
        let sip = self.act == Act::Sip;
        if self.holding {
            let (x, y) = (L as f32 + 2.0, T as f32);
            let over = (62.0, DESK as f32 - 14.0); // lifted clear of the keyboard
            let goal = match self.mug.0 {
                m if sip && m < 60.0 => over,
                _ if sip => (x, if self.age / 26 % 2 == 1 { y - 3.0 } else { y + 4.0 }),
                m if m > 65.0 => over,
                _ => MUG_HOME,
            };
            to(&mut self.mug, goal, 0.3);
            p.near = grip(self.mug);
            if !sip && near(self.mug, MUG_HOME) {
                (self.mug, self.holding) = (MUG_HOME, false);
            }
        } else {
            to(&mut p.near, wish.near, quick);
            self.holding = sip && self.home && near(p.near, grip(MUG_HOME));
        }
        self.book += ((self.act == Act::Read) as i32 as f32 - self.book) * 0.25;
        let pad = match self.act {
            Act::Write | Act::Ponder => 1.0,
            Act::Type | Act::Think => -1.0,
            _ => self.pad.signum(),
        };
        self.pad += (pad - self.pad).clamp(-0.25, 0.25);
        if self.act == Act::Nap && !self.home {
            self.curl = (self.curl + 0.08).min(1.0);
        }
    }

    /// The whole room, on a transparent background.
    pub fn draw(&self, w: &World) -> Canvas {
        let mut c = Canvas::new(W, FLOOR + 6);
        let night = w.hour >= 19 || w.hour < 7;
        if night {
            // a dim room, except where the lamp shines
            for y in 66..FLOOR {
                let below = (y - 89).min(DESK - 89);
                let (mid, half) = (33 + below * 6 / 5, 7 + below * 3 / 2);
                for x in 1..W - 1 {
                    if y < 91 || (x - mid).abs() > half {
                        c.dot(x, y, ((y - 62) / 8).min(3));
                    }
                }
            }
        }
        self.window(&mut c, night, w.winter);
        c.fill(0, FLOOR, W, 1, BLACK);
        sofa(&mut c);
        self.desk(&mut c);
        self.cat(&mut c);
        self.floats(&mut c);
        c
    }

    /// Just the cat at its desk, for the small version.
    pub fn draw_small(&self) -> Canvas {
        let mut all = Canvas::new(W, FLOOR + 6);
        all.fill(22, FLOOR, 88, 1, BLACK);
        self.desk(&mut all);
        self.cat(&mut all);
        self.floats(&mut all);
        let mut c = Canvas::new(SMALL.0, SMALL.1);
        for y in 0..SMALL.1 {
            for x in 0..SMALL.0 {
                c.set(x, y, all.get(x + SMALL_X, y + FLOOR + 2 - SMALL.1));
            }
        }
        c
    }

    pub fn at_desk(&self) -> bool {
        self.way == 0.0
    }

    fn desk(&self, c: &mut Canvas) {
        // stool
        c.fill(L + 1, SEAT, 21, 3, BLACK);
        c.fill(L + 2, SEAT + 1, 19, 1, WHITE);
        c.fill(L + 10, SEAT + 3, 3, 9, BLACK);
        c.fill(L + 11, SEAT + 3, 1, 9, WHITE);
        c.fill(L + 4, FLOOR - 3, 15, 3, BLACK);
        c.fill(L + 5, FLOOR - 2, 13, 1, WHITE);
        // lamp
        c.sprite(6, FLOOR - 4, &["....#######....", "..###ooooo###..", ".#ooooooooooo#.", "###############"]);
        let y = FLOOR as f32;
        c.curve((12.0, y - 5.0), (0.0, y - 52.0), (20.0, y - 49.0), 2, BLACK);
        c.sprite(18, FLOOR - 53, &LAMP);
        // desk
        c.fill(30, DESK, 50, 4, BLACK);
        c.fill(31, DESK + 1, 48, 1, WHITE);
        for x in [33, 74] {
            c.fill(x, DESK + 4, 3, 18, BLACK);
            c.fill(x + 1, DESK + 4, 1, 17, WHITE);
        }
        c.fill(36, DESK + 4, 15, 12, WHITE);
        c.frame(36, DESK + 4, 15, 7, BLACK);
        c.frame(36, DESK + 10, 15, 6, BLACK);
        c.fill(42, DESK + 7, 3, 1, BLACK);
        c.fill(42, DESK + 13, 3, 1, BLACK);
        self.things(c);
        // the keyboard goes down before the notebook comes up
        if self.pad < 0.0 {
            let h = (-2.0 * self.pad).round() as i32;
            c.fill(62, DESK - h, 14, h, BLACK);
            for i in 0..6 {
                c.set(63 + i * 2 + (i > 2) as i32, DESK - h, if h > 0 { WHITE } else { BLACK });
            }
        } else {
            let h = (3.0 * self.pad).round() as i32;
            c.fill(61, DESK - h, 16, h, BLACK);
            c.fill(62, DESK - h + 1, 14, h - 1, WHITE);
        }
    }

    /// The computer, seen from the side with its screen turned to the cat, and the mug in its place.
    fn things(&self, c: &mut Canvas) {
        computer(c);
        if !self.holding {
            c.sprite(MUG_HOME.0 as i32, MUG_HOME.1 as i32, &MUG);
        }
    }

    fn window(&self, c: &mut Canvas, night: bool, winter: bool) {
        let (x, y, w, h) = (157, 66, 28, 24);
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
                c.dot(x + i, y + j, if night { 19 - j / 3 } else { 7 - j / 2 });
            }
        }
        if night {
            for (sx, sy, k) in [(8, 8, 0), (13, 4, 2), (5, 13, 4), (12, 12, 1), (22, 13, 3)] {
                if (self.tick / 20 + k) % 6 != 0 {
                    c.set(x + sx, y + sy, WHITE);
                }
            }
            c.sprite(x + 15, y + 4, &[".ooo..", "ooo...", "oo....", "oo....", "ooo..o", ".oooo."]);
        } else {
            let drift = (self.tick / 30 % 44) as i32 - 12;
            for (j, row) in ["...ooo....", ".ooooooo..", "oooooooooo"].iter().enumerate() {
                for (i, b) in row.bytes().enumerate() {
                    let px = drift + i as i32;
                    if b == b'o' && px > 1 && px < w - 2 {
                        c.set(x + px, y + 8 + j as i32, WHITE);
                    }
                }
            }
        }
        // hills and pines
        for i in 1..w - 1 {
            let top = h - 6 - (((i as f32) * 0.22).sin() * 2.0) as i32;
            for j in top..h - 1 {
                c.set(x + i, y + j, BLACK);
            }
        }
        for (tx, tall) in [(6, 8), (12, 5), (21, 9)] {
            for j in 0..tall {
                let half = j % 4 / 2 + j / 3;
                c.fill(x + tx - half, y + h - 5 - tall + j, half * 2 + 1, 1, BLACK);
                if winter && j % 4 == 3 {
                    c.set(x + tx - half, y + h - 5 - tall + j, WHITE);
                }
            }
        }
        if winter {
            for i in 0..8 {
                let fall = (self.tick as i32 / 4 + i * 13) % (h - 4);
                let sway = [0, 1, 1, 0][(fall / 3 % 4) as usize];
                let (fx, fy) = ((i * 11 + 5) % 22 + 3 + sway, fall + 1);
                if fx > 15 - half(fy) && fx < 12 + half(fy) {
                    c.set(x + fx, y + fy, WHITE);
                }
            }
        }
        c.fill(x - 2, y + h - 1, w + 4, 3, BLACK);
        c.fill(x - 1, y + h, w + 2, 1, WHITE);
    }

    pub(crate) fn cat(&self, c: &mut Canvas) {
        if self.at_desk() {
            self.sitting(c);
        } else if self.way == END {
            self.lying(c);
        } else {
            self.walking(c);
        }
    }

    fn eyes(&self) -> Eyes {
        let blink = self.tick.wrapping_sub(self.blink);
        match self.act {
            Act::Cheer | Act::Love => Eyes::Happy,
            Act::Groom | Act::Nap => Eyes::Closed,
            Act::Doze if self.age % 90 < 82 => Eyes::Closed,
            Act::Doze => Eyes::Half,
            Act::Stretch if self.age > 4 => Eyes::Closed,
            Act::Sip if self.holding && self.mug.1 < T as f32 && self.mug.0 > L as f32 => Eyes::Closed,
            _ if blink == 0 || blink == 3 => Eyes::Half,
            _ if blink < 3 => Eyes::Closed,
            _ => Eyes::Open,
        }
    }

    fn sitting(&self, c: &mut Canvas) {
        let p = &self.pose;
        let hop = p.hop.round();
        let up = |q: P| (q.0, q.1 - hop);
        let (l, t) = (L as f32, T as f32 - hop);
        let (x, y) = (L, T - hop as i32);
        part(c, |c| c.curve((l + 17.0, t + 12.0), (l + 29.0, t + 19.0), up(p.tail), 3, BLACK));
        part(c, |c| c.sprite(x, y, &BODY));
        // Arms grow out of the shoulders, so they never cross the chest or the face.
        let (near, far) = (up(p.near), up(p.far));
        let near_arm = {
            let bend = if near.1 < t { (near.0.min(l - 4.0) - 3.0, t + 8.0) } else { ((l + near.0) / 2.0, near.1.max(t + 6.0) + 2.0) };
            let elbow = (l - 14.0, t + 8.0);
            let bend = (bend.0 + (elbow.0 - bend.0) * p.lean, bend.1 + (elbow.1 - bend.1) * p.lean);
            [(l + 5.0, t + 7.0), bend, near]
        };
        let mut arms = Vec::new();
        if far.0 < l {
            arms.push([(l + 5.0, t + 6.0), ((l + far.0) / 2.0 + 2.0, t + 1.0), far]);
        } else if far.0 > l + 21.0 {
            arms.push([(l + 18.0, t + 6.0), (far.0.max(l + 24.0) + 1.0, t + 8.0), far]);
        }
        if near.0 < l && !self.holding {
            arms.push(near_arm);
        }
        limbs(c, (x, y), &arms);
        let pencil = (self.act == Act::Write && !self.holding).then(|| (near.0.round() as i32 - 4, near.1.round() as i32 + 2));
        c.sprite(x + 5, y + 2, &["oo...oo", "ooo#ooo", "oo...oo"]);
        if let Some((x, y)) = pencil {
            part(c, |c| {
                c.set(x, y, BLACK);
                (0..6).for_each(|i| c.fill(x + 1 + i, y - 2 - i, 2, 2, BLACK));
            });
        }
        let flick = self.act != Act::Type && matches!(self.tick % 130, 0..=2 | 6..=8);
        let look = (p.look.0.round() as i32, p.look.1.round() as i32);
        let yawn = self.act == Act::Stretch && self.age > 6;
        head(c, x - 3 + p.head.0.round() as i32, y - 17 + p.head.1.round() as i32, self.eyes(), look, yawn, flick);

        if self.book > 0.1 {
            let tall = (10.0 * self.book).round() as i32;
            let top = y + 15 - tall;
            c.sprite(x + 2, top, &BOOK[..tall as usize]);
            // a page goes over
            let turn = self.age % 96;
            if turn > 80 && self.book > 0.9 {
                let a = (turn - 80) as f32 / 16.0 * PI;
                let edge = (x as f32 + 10.0 + 7.0 * a.cos(), top as f32 - 2.0 * a.sin());
                c.line((x + 10, top), (edge.0.round() as i32, edge.1.round() as i32), BLACK);
            }
        }
        if self.holding {
            if near.0 < l {
                limbs(c, (x, y), &[near_arm]);
            }
            part(c, |c| {
                let (mx, my) = (self.mug.0.round() as i32, self.mug.1.round() as i32);
                c.sprite(mx, my, &MUG);
            });
        }
        if near.0 >= l {
            paw(c, near);
        }
        if self.act == Act::Read && self.book > 0.5 {
            paw(c, far);
        }
    }

    fn walking(&self, c: &mut Canvas) {
        let right = !self.home;
        let (x, feet, air) = path(self.way);
        let gone = if right { x } else { -x };
        let bob = !air && (gone / 3.5).rem_euclid(2.0) < 1.0;
        // drawn facing left, mirrored when it goes to the armchair
        let mut p = Canvas::new(48, 40);
        let sway = (self.tick as f32 * 0.4).sin() * 1.5;
        part(&mut p, |q| q.curve((35.0, 24.0), (45.0, 23.0), (41.0 + sway, 12.0), 3, BLACK));
        let long = if air { 5 } else { 10 };
        let leg = |q: &mut Canvas, x: i32, front: bool, shift: f32| {
            let u = (gone / 14.0 + shift).rem_euclid(1.0);
            let (off, lift) = match (air, u < 0.5) {
                (true, _) => (if front { -3.0 } else { 3.0 }, 0.0),
                (_, true) => (12.0 * u - 3.0, 0.0),
                _ => (9.0 - 12.0 * u, 2.5 * ((u - 0.5) * 2.0 * PI).sin()),
            };
            let (x, h) = (x + off.round() as i32, long - lift.round() as i32);
            q.fill(x, 29, 4, h, BLACK);
            q.fill(x, 29 + h - 2, 2, 1, WHITE);
        };
        part(&mut p, |q| {
            leg(q, 19, true, 0.5);
            leg(q, 33, false, 0.0);
        });
        part(&mut p, |q| {
            q.fill(13, 22, 23, 1, BLACK);
            q.fill(12, 23, 26, 8, BLACK);
            q.fill(13, 31, 24, 2, BLACK);
            leg(q, 14, true, 0.0);
            leg(q, 29, false, 0.5);
        });
        head(&mut p, 1, 8 + bob as i32, self.eyes(), (-1, 0), false, false);
        let (left, top) = (x.round() as i32 - 24, feet.round() as i32 - 29 - long);
        for j in 0..p.h {
            for i in 0..p.w {
                let v = p.get(if right { p.w - 1 - i } else { i }, j);
                if v != CLEAR && top + j < FLOOR {
                    c.set(left + i, top + j, v);
                }
            }
        }
    }

    fn lying(&self, c: &mut Canvas) {
        let t = self.tick as f32;
        let breath = (t * 2.0 * PI / 70.0).sin();
        let down = 1.0 - (1.0 - self.curl) * (1.0 - self.curl);
        let rise = ((1.0 - down) * 6.0).round() as i32;
        part(c, |c| {
            let tall = 13.0 + 0.6 * breath + rise as f32 / 2.0;
            for j in 0..tall.round() as i32 {
                let half = 13.0 * (1.0 - (j as f32 / tall).powi(3)).sqrt();
                c.fill(173 - half as i32, CUSHION - 1 - j, half as i32 * 2, 1, BLACK);
            }
        });
        // the tail hangs over the edge
        let tip = 183.0 + 1.6 * (t * 2.0 * PI / 60.0).sin();
        part(c, |c| c.curve((181.0, CUSHION as f32 - 4.0), (187.0, CUSHION as f32), (tip, CUSHION as f32 + 6.0), 3, BLACK));
        let awake = matches!(self.act, Act::Love | Act::Cheer);
        let nod = (self.act == Act::Nap && breath < -0.3) as i32;
        head(c, 156, CUSHION - 19 - rise + nod, if awake { Eyes::Happy } else { self.eyes() }, (0, 0), false, false);
    }

    /// Whatever hangs in the air. Each kind has its own free piece of wall.
    fn floats(&self, c: &mut Canvas) {
        let t = self.tick;
        let quiet = self.bubble.is_none();
        let wall = if self.at_desk() { (107.0, 92.0) } else { (138.0, 100.0) }; // next to its head
        if !self.holding {
            // steam
            for i in 0..3 {
                let up = (t as i32 / 3 + i * 3) % 9;
                let sway = [0, 1, 1, 0, -1, -1][((up + t as i32 / 6) % 6) as usize];
                if up < 8 {
                    c.set(56 + sway, DESK - 8 - up, BLACK);
                }
            }
        }
        // what it is working on rises from the desk, each in its own column
        let signs: &[&str] = match self.act {
            Act::Type => &["{", ";", "}", "<", "=", ">", "0", "1", "("],
            Act::Write => &["π", "x", "√", "+", "²", "=", "∫", "Σ", "7"],
            _ => &[],
        };
        if !signs.is_empty() && quiet {
            for i in 0..3 {
                let since = self.age as i32 - i * 18;
                if since < 0 {
                    continue;
                }
                let (life, which) = (since % 54, (since / 54 * 4 + i * 5) as usize % signs.len());
                let y = 84.0 - 18.0 * (life as f32 / 54.0 * PI / 2.0).sin();
                let sway = (life as f32 / 9.0 + i as f32).sin();
                float(c, !(4..=44).contains(&life), |c| {
                    c.text(42 + i * 10 + sway.round() as i32, y as i32, signs[which], BLACK);
                });
            }
        }
        match self.act {
            Act::Think | Act::Ponder if quiet => {
                let n = self.age / 9 % 9;
                if n > 0 { c.fill(74, 88, 2, 2, BLACK) }
                if n > 1 { c.sprite(69, 81, &[".##.", "#oo#", "#oo#", ".##."]) }
                if n > 2 {
                    c.sprite(54, 67, &THOUGHT);
                    for i in 0..(n as i32 - 2).min(3) {
                        c.fill(58 + i * 4, 72, 2, 2, BLACK);
                    }
                }
            }
            Act::Doze | Act::Nap if self.age > S => {
                for i in 0..3 {
                    let life = (self.age as i32 + i * 24) % 72;
                    let p = life as f32 / 72.0;
                    let x = if self.at_desk() { wall.0 + 3.0 * (p * 7.0).sin() } else { wall.0 - 16.0 * p + 1.5 * (p * 9.0).sin() };
                    float(c, !(5..=62).contains(&life), |c| {
                        c.text(x as i32, (wall.1 - 24.0 * p) as i32, if p > 0.6 { "Z" } else { "z" }, BLACK);
                    });
                }
            }
            Act::Love => {
                for i in 0..2 {
                    let life = self.age as i32 - i * 20;
                    if (0..32).contains(&life) {
                        let x = wall.0 + 2.0 * (life as f32 / 5.0 + i as f32 * 2.0).sin();
                        float(c, life > 26, |c| c.sprite(x as i32, wall.1 as i32 - 4 - life / 2, &HEART));
                    }
                }
            }
            Act::Cheer => {
                // stars open, shine and go out, over the desk
                for (i, (x, y)) in [(60, 98), (52, 90), (66, 88), (108, 78)].into_iter().enumerate() {
                    let life = (self.age + i as u32 * 7) % 28;
                    let size = [0, 1, 2, 2, 2, 1, 0][(life / 4) as usize];
                    match size {
                        0 => c.set(x, y, BLACK),
                        1 => c.sprite(x - 1, y - 1, &[".#.", "#o#", ".#."]),
                        _ if i % 2 == 0 => c.sprite(x - 3, y - 3, &STAR),
                        _ => c.sprite(x - 2, y - 2, &SPARK),
                    }
                }
            }
            _ => {}
        }
    }
}

/// The desk alone: its size, and where it starts in the room.
pub const SMALL: (i32, i32) = (112, 90);
pub const SMALL_X: i32 = 4;

fn computer(c: &mut Canvas) {
    c.sprite(32, DESK - 18, &COMPUTER);
}

/// Where a paw is when it holds the mug by its ear.
fn grip(mug: P) -> P {
    (mug.0 + 8.0, mug.1 + 1.0)
}

/// Draw something with a white edge, so black fur stays readable on black fur.
fn part(c: &mut Canvas, f: impl FnOnce(&mut Canvas)) {
    let mut p = Canvas::new(c.w, c.h);
    f(&mut p);
    p.outline();
    c.paste(0, 0, &p);
}

/// Like `part`, for things in the air. They come and go thinly, every other pixel.
fn float(c: &mut Canvas, thin: bool, f: impl FnOnce(&mut Canvas)) {
    part(c, |p| {
        f(p);
        for i in 0..p.px.len() as i32 {
            if thin && (i % p.w + i / p.w) % 2 == 0 {
                p.px[i as usize] = CLEAR;
            }
        }
    });
}

/// Arms with their paws, each from a shoulder over a bend. They are one shape, thick at the shoulder,
/// and its white edge stops at the body, so that they grow out of it.
fn limbs(c: &mut Canvas, body: (i32, i32), arms: &[[P; 3]]) {
    let mut p = Canvas::new(c.w, c.h);
    for [from, bend, to] in arms {
        for i in 0..=40 {
            let t = i as f32 / 40.0;
            let at = |p: f32, q: f32, r: f32| (1.0 - t) * (1.0 - t) * p + 2.0 * t * (1.0 - t) * q + t * t * r;
            let size = (5.0 - 2.4 * t).round();
            let (x, y) = (at(from.0, bend.0, to.0) - size / 2.0 + 0.5, at(from.1, bend.1, to.1) - size / 2.0 + 0.5);
            p.fill(x.round() as i32, y.round() as i32, size as i32, size as i32, BLACK);
        }
    }
    arms.iter().for_each(|a| paw(&mut p, a[2]));
    let bare = p.clone();
    p.outline();
    for i in 0..p.px.len() {
        let (x, y) = (i as i32 % p.w, i as i32 / p.w);
        let inside = |x: i32, y: i32| usize::try_from(y - body.1).ok().and_then(|j| BODY.get(j)?.as_bytes().get(usize::try_from(x - body.0).ok()?)).is_some_and(|b| *b != b'.');
        if bare.px[i] == CLEAR && inside(x, y) {
            p.px[i] = CLEAR;
        }
    }
    c.paste(0, 0, &p);
}

/// A round black mitten with a white tip.
fn paw(c: &mut Canvas, at: P) {
    c.sprite(at.0.round() as i32 - 2, at.1.round() as i32 - 2, &[".###.", "#ooo#", "#ooo#", ".###."]);
}

#[derive(Clone, Copy, PartialEq)]
enum Eyes {
    Open,
    Half,
    Closed,
    Happy,
}

fn head(c: &mut Canvas, x: i32, y: i32, eyes: Eyes, look: (i32, i32), yawn: bool, flick: bool) {
    part(c, |p| {
        p.sprite(x, y, &HEAD);
        if flick {
            p.fill(x + 18, y, 5, 1, CLEAR); // an ear goes down
            p.set(x + 18, y + 1, CLEAR);
            p.set(x + 21, y + 1, BLACK);
        }
    });
    c.fill(x + 9, y + 9, 6, 1, WHITE);
    for lens in [x + 2, x + 13] {
        c.sprite(lens, y + 6, &LENS);
        match eyes {
            Eyes::Open => c.sprite(lens + 3 + look.0, y + 8 + look.1, &["o##", "###", "###", ".#."]),
            Eyes::Half => c.sprite(lens + 1, y + 9, &["#######", "..###..", "...#..."]),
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

fn sofa(c: &mut Canvas) {
    let x = SOFA;
    // the back, with round shoulders
    for (j, cut) in [5, 3, 2, 1, 1].into_iter().chain([0; 17]).enumerate() {
        let (y, left, wide) = (FLOOR - 34 + j as i32, x + 4 + cut, 46 - 2 * cut);
        c.fill(left, y, wide, 1, if j == 0 { BLACK } else { WHITE });
        let edge = [1, 2, 1, 1, 1].get(j).copied().unwrap_or(1);
        c.fill(left, y, edge, 1, BLACK);
        c.fill(left + wide - edge, y, edge, 1, BLACK);
    }
    for (i, j) in [(14, 7), (39, 7), (27, 11), (14, 15), (39, 15)] {
        c.set(x + i, FLOOR - 34 + j, BLACK);
    }
    // the cushion and the front
    c.fill(x + 9, CUSHION, 36, 10, WHITE);
    c.frame(x + 9, CUSHION, 36, 6, BLACK);
    c.shade(x + 10, FLOOR - 7, 34, 3, 5);
    c.fill(x + 9, FLOOR - 4, 36, 1, BLACK);
    for a in [x, x + 44] {
        c.fill(a + 1, FLOOR - 20, 8, 17, WHITE);
        c.frame(a, FLOOR - 19, 10, 17, BLACK);
        c.fill(a + 1, FLOOR - 20, 8, 1, BLACK);
        c.fill(a + 1, FLOOR - 19, 8, 1, WHITE);
        c.shade(a + 6, FLOOR - 17, 3, 14, 5);
        c.fill(a + 2, FLOOR - 2, 3, 2, BLACK);
        c.fill(a + 5, FLOOR - 2, 3, 2, BLACK);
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
#[rustfmt::skip]
const BOOK: [&str; 10] = [
    "#################",
    "#ooooooo#ooooooo#",
    "#o#####o#ooooooo#",
    "#ooooooo#oo#o#oo#",
    "#o####oo#o#o#o#o#",
    "#ooooooo#o#ooo#o#",
    "#o#####o#oo#o#oo#",
    "#ooooooo#ooo#ooo#",
    "#ooooooo#ooooooo#",
    "#################",
];
#[rustfmt::skip]
const THOUGHT: [&str; 12] = [
    "....######....",
    "..##oooooo##..",
    ".#oooooooooo#.",
    "#oooooooooooo#",
    "#oooooooooooo#",
    "#oooooooooooo#",
    "#oooooooooooo#",
    "#oooooooooooo#",
    "#oooooooooooo#",
    ".#oooooooooo#.",
    "..##oooooo##..",
    "....######....",
];
const STAR: [&str; 7] = ["...#...", "..#o#..", "##ooo##", ".#ooo#.", "..ooo..", ".#o#o#.", ".#...#."];
const SPARK: [&str; 5] = ["..#..", ".#o#.", "#ooo#", ".#o#.", "..#.."];
const HEART: [&str; 7] = [".##.##.", "#oo#oo#", "#ooooo#", "#ooooo#", ".#ooo#.", "..#o#..", "...#..."];

#[cfg(test)]
mod tests {
    use super::*;

    const AWAY: World = World { focus: Focus::Nothing, idle: 999.0, hour: 12, winter: false, paused: false, small: false };
    const CODING: World = World { focus: Focus::Code, idle: 0.0, ..AWAY };
    const AROUND: World = World { idle: 5.0, ..AWAY };

    #[test]
    fn sprites_are_rectangles() {
        for s in [&HEAD[..], &LENS, &BODY, &LAMP, &COMPUTER, &MUG, &BOOK, &THOUGHT, &STAR, &SPARK, &HEART] {
            assert!(s.iter().all(|r| r.len() == s[0].len()), "{s:?}");
        }
    }

    #[test]
    fn it_naps_when_you_leave_and_hurries_back_when_you_type() {
        let mut s = Scene::default();
        let go = |s: &mut Scene, w: &World, n: u32| (0..n).for_each(|_| s.step(w));
        go(&mut s, &AWAY, 100);
        assert_eq!(s.act, Act::Nap);
        s.step(&World { small: true, ..AWAY });
        assert!(s.at_desk() && s.act == Act::Doze);
        go(&mut s, &AWAY, 100);
        go(&mut s, &CODING, 40);
        assert_eq!(s.act, Act::Type);
        s.step(&World { focus: Focus::Maths, ..CODING });
        assert_eq!(s.act, Act::Write);
    }

    #[test]
    fn it_keeps_itself_busy_between_lessons() {
        let mut s = Scene::default();
        let mut seen = Vec::new();
        for _ in 0..280 * S {
            s.step(&AROUND);
            if !seen.contains(&s.act) {
                seen.push(s.act);
            }
        }
        for a in [Act::Read, Act::Sip, Act::Gaze, Act::Groom, Act::Stretch] {
            assert!(seen.contains(&a), "never saw {a:?}");
        }
    }

    /// What one drawing step paints, on its own.
    fn layer(f: impl FnOnce(&mut Canvas)) -> Canvas {
        let mut c = Canvas::new(W, FLOOR + 6);
        f(&mut c);
        c
    }
    fn touch(a: &Canvas, b: &Canvas) -> Option<(i32, i32)> {
        let i = a.px.iter().zip(&b.px).position(|(a, b)| *a != CLEAR && *b != CLEAR)? as i32;
        Some((i % a.w, i / a.w))
    }

    /// Lives through the parts of a long day side by side, and calls `check` at every step.
    fn day<C: FnMut(&Scene, &World)>(check: impl Fn() -> C + Sync) {
        let maths = World { focus: Focus::Maths, ..CODING };
        let stuck = World { idle: 10.0, ..CODING };
        let small = World { small: true, idle: 100.0, ..AWAY };
        let parts: [&[(World, u32)]; 4] = [
            &[(CODING, 9), (stuck, 60), (maths, 9), (CODING, 3), (World { idle: 9.0, ..maths }, 40)],
            &[(AROUND, 140), (CODING, 3)],
            &[(maths, 2), (AROUND, 150)],
            &[(AWAY, 20), (CODING, 5), (AWAY, 12), (AROUND, 30), (small, 12), (AWAY, 3), (CODING, 4)],
        ];
        std::thread::scope(|threads| {
            for (n, part) in parts.into_iter().enumerate() {
                let check = &check;
                threads.spawn(move || {
                    let mut check = check();
                    let mut s = Scene { rng: 0x9E37_79B9 + n as u32 * 77, ..Scene::default() };
                    for (w, seconds) in part {
                        for i in 0..seconds * S {
                            match i {
                                30 => s.cheer(),
                                100 => s.pet(),
                                130 => s.say("Hi! We start from zero.", 2),
                                _ => {}
                            }
                            s.step(w);
                            check(&s, w);
                        }
                    }
                });
            }
        });
    }

    #[test]
    fn nothing_covers_anything_else() {
        let sofa_alone = layer(sofa);
        day(|| |s: &Scene, _: &World| {
            let window = layer(|c| s.window(c, false, true));
            let things = layer(|c| s.things(c));
            let lamp = layer(|c| c.sprite(18, FLOOR - 53, &LAMP));
            let cat = layer(|c| s.cat(c));
            let floats = layer(|c| s.floats(c));
            // a paw may touch the mug to take it
            let grabs = (s.pose.near.0 - grip(MUG_HOME).0).abs() < 3.0;
            let held = if grabs { layer(computer) } else { things.clone() };
            let at = (s.act, s.age, s.way, s.tick);
            for (name, a, b) in [
                ("cat on window", &cat, &window), ("cat on computer or mug", &cat, &held), ("cat on lamp", &cat, &lamp),
                ("float on cat", &floats, &cat), ("float on window", &floats, &window), ("float on computer or mug", &floats, &things),
                ("float on lamp", &floats, &lamp), ("float on armchair", &floats, &sofa_alone), ("window on armchair", &window, &sofa_alone),
            ] {
                assert_eq!(touch(a, b), None, "{name} at {at:?}");
            }
            if s.at_desk() {
                assert_eq!(touch(&cat, &sofa_alone), None, "cat on armchair at {at:?}");
            }
        });
    }

    #[test]
    fn it_never_snaps_into_a_pose() {
        day(|| {
            let mut last: Option<Scene> = None;
            move |s: &Scene, _: &World| {
            if let Some(l) = last.as_ref().filter(|l| l.at_desk() && s.at_desk()) {
                let far = |a: P, b: P| (a.0 - b.0).abs().max((a.1 - b.1).abs());
                let moved = [far(l.pose.head, s.pose.head), far(l.pose.near, s.pose.near) / 4.0, far(l.mug, s.mug) / 4.0, (l.pose.hop - s.pose.hop).abs() / 2.0];
                assert!(moved.iter().all(|m| *m <= 2.6), "{moved:?} at {:?}", (s.act, s.age));
            }
            last = Some(Scene { bubble: None, ..*s });
            }
        });
    }

    #[test]
    fn the_floor_stays_whole() {
        day(|| |s: &Scene, w: &World| {
            let c = s.draw(w);
            assert!((0..W).all(|x| c.get(x, FLOOR) == BLACK), "at {:?}", (s.act, s.way));
        });
    }
}
