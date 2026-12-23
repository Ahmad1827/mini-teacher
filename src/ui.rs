//! The card: the room with its numbers, the menu, and the history page. Pure drawing and hit-testing.
use crate::{art::*, scene::{self, Scene, World, FLOOR, W}, store::{Bucket, Day}};

pub const H: i32 = 160;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Room,
    Menu,
    Days,
    /// Just the cat and its desk, straight on the desktop.
    Small,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Go(Page),
    Pause,
    Pet,
    Weekly(bool),
    Colours,
    Size,
    OnTop,
    Autostart,
    Private,
    Excel,
    Quit,
}

pub struct Ui {
    pub page: Page,
    pub weekly: bool,
    /// The button under the mouse.
    pub hot: Option<usize>,
    /// The bar under the mouse, on the history page.
    pub column: Option<usize>,
}

/// Everything the card shows that is not the cat.
pub struct Facts {
    pub today: Day,
    pub total: Day,
    pub status: String,
    pub buckets: Vec<Bucket>,
    pub since: String,
    pub menu: Vec<(String, Act)>,
}

type Rect = (i32, i32, i32, i32);

const PLOT_X: i32 = 9;
const PLOT_W: i32 = 182;
const PLOT_H: i32 = 26;
const CHARTS: [i32; 2] = [36, 90];
/// The height of the numbers under the small version.
const PLATE: i32 = 24;
const SMALL: (i32, i32) = (scene::SMALL.0, scene::SMALL.1 + PLATE);
/// The buttons at the bottom.
const FOOT: i32 = FLOOR + 8;

impl Ui {
    pub fn size(&self) -> (i32, i32) {
        if self.page == Page::Small { SMALL } else { (W, H) }
    }

    pub fn buttons(&self, f: &Facts, scene: &Scene) -> Vec<(Rect, Act)> {
        match self.page {
            Page::Room => {
                let pet = if scene.at_desk() { (78, 84, 34, 34) } else { (154, 100, 36, 22) };
                vec![
                    ((180, 5, 14, 13), Act::Go(Page::Menu)),
                    ((8, FOOT, 15, 13), Act::Pause),
                    ((26, FOOT, 15, 13), Act::Go(Page::Small)),
                    ((106, 21, 88, 42), Act::Go(Page::Days)),
                    (pet, Act::Pet),
                ]
            }
            Page::Small => vec![((96, 90, 14, 13), Act::Go(Page::Room)), ((74, 39, 34, 34), Act::Pet)],
            Page::Menu => {
                let mut v = vec![((W - 15, 1, 14, 13), Act::Go(Page::Room))];
                v.extend(f.menu.iter().enumerate().map(|(i, m)| ((4, 18 + i as i32 * 14, W - 8, 14), m.1)));
                v
            }
            Page::Days => vec![
                ((W - 15, 1, 14, 13), Act::Go(Page::Room)),
                ((8, 17, 45, 13), Act::Weekly(false)),
                ((54, 17, 52, 13), Act::Weekly(true)),
                ((W - 54, 17, 46, 13), Act::Excel),
            ],
        }
    }

    /// Returns true if something looks different.
    pub fn hover(&mut self, x: i32, y: i32, f: &Facts, scene: &Scene) -> bool {
        let hot = self.buttons(f, scene).iter().position(|((bx, by, bw, bh), _)| x >= *bx && y >= *by && x < bx + bw && y < by + bh);
        let mut column = None;
        if self.page == Page::Days {
            let step = PLOT_W / f.buckets.len().max(1) as i32;
            let over = CHARTS.iter().any(|top| y >= *top && y < top + PLOT_H + 20);
            if over && x >= PLOT_X && x < PLOT_X + step * f.buckets.len() as i32 {
                column = Some(((x - PLOT_X) / step) as usize);
            }
        }
        let changed = (hot, column) != (self.hot, self.column);
        (self.hot, self.column) = (hot, column);
        changed
    }

    pub fn draw(&self, f: &Facts, scene: &Scene, world: &World) -> Canvas {
        if self.page == Page::Small {
            return self.small(f, scene, world);
        }
        let mut c = Canvas::new(W, H);
        c.fill(0, 0, W, H, WHITE);
        match self.page {
            Page::Menu => self.menu(&mut c, f),
            Page::Days => self.days(&mut c, f),
            _ => self.room(&mut c, f, scene, world),
        }
        c.frame(0, 0, W, H, BLACK);
        // rounded corners
        for (i, cut) in [4, 2, 1, 1].into_iter().enumerate() {
            for (y, x) in [(i as i32, 0), (H - 1 - i as i32, 0), (i as i32, W - cut), (H - 1 - i as i32, W - cut)] {
                c.fill(x, y, cut, 1, CLEAR);
            }
        }
        for (x, y) in [(2, 1), (3, 1), (1, 2), (1, 3)] {
            for (px, py) in [(x, y), (W - 1 - x, y), (x, H - 1 - y), (W - 1 - x, H - 1 - y)] {
                c.set(px, py, BLACK);
            }
        }
        c
    }

    fn room(&self, c: &mut Canvas, f: &Facts, scene: &Scene, world: &World) {
        c.paste(0, 0, &scene.draw(world));
        c.text(9, 7, "today", BLACK);
        for (y, n, what) in [(17, f.today.lines, "line"), (33, f.today.scribbles, "scribble")] {
            let x = c.big(9, y, &group(n as u64), BLACK);
            c.text(x + 3, y + 4, &fit(&plural(n, what), 103 - x), BLACK); // up to the chalkboard
        }
        // the chalkboard
        c.fill(106, 21, 88, 42, WHITE);
        c.frame(106, 21, 88, 42, BLACK);
        c.fill(108, 23, 84, 38, BLACK);
        if self.hot == Some(3) {
            c.frame(108, 23, 84, 38, WHITE);
        }
        let rows = [
            "TOTAL".to_string(),
            chalk(f.total.lines, "line"),
            chalk(f.total.scribbles, "scribble"),
            format!("~{} of ink", length(f.total.metres)),
        ];
        for (i, r) in rows.iter().enumerate() {
            let w = text_width(r);
            c.text(150 - w / 2, 24 + i as i32 * 9, r, WHITE);
        }
        c.fill(116, 63, 68, 1, BLACK);
        c.fill(122, 62, 5, 1, WHITE);

        let b = self.buttons(f, scene);
        for (i, icon) in [(0, "menu"), (1, if world.paused { "play" } else { "pause" }), (2, "less")] {
            self.button(c, b[i].0, icon, self.hot == Some(i));
        }
        c.text(47, FOOT + 4, &fit(&f.status, W - 55), BLACK);
        if let Some(text) = &scene.bubble {
            // between the numbers and the cat's ears, or on the free wall when it is not at its desk
            if scene.at_desk() { speech(c, text, 91, 78, 104) } else { speech(c, text, 137, 98, 152) }
        }
    }

    fn small(&self, f: &Facts, scene: &Scene, world: &World) -> Canvas {
        let mut c = Canvas::new(SMALL.0, SMALL.1);
        c.paste(0, 0, &scene.draw_small());
        c.outline();
        let rows = if world.paused { ["paused".to_string(), String::new()] } else { [(f.today.lines, "line"), (f.today.scribbles, "scribble")].map(|(n, what)| format!("{} {}", group(n as u64), plural(n, what))) };
        c.card(0, 90, 94, 23);
        for (i, r) in rows.iter().enumerate() {
            c.text(6, 93 + i as i32 * 9, &fit(r, 84), BLACK);
        }
        self.button(&mut c, (96, 90, 14, 13), "more", self.hot == Some(0));
        if let Some(text) = &scene.bubble {
            speech(&mut c, text, 91 - scene::SMALL_X, 78 - (FLOOR + 2 - scene::SMALL.1), 104 - scene::SMALL_X);
        }
        c
    }

    fn button(&self, c: &mut Canvas, (x, y, w, h): Rect, icon: &str, hot: bool) {
        c.card(x, y, w, h);
        if hot {
            c.fill(x + 1, y + 1, w - 2, h - 2, BLACK);
        }
        let ink = if hot { WHITE } else { BLACK };
        let (mx, my) = (x + w / 2, y + h / 2);
        match icon {
            "menu" => (-1..2).for_each(|i| c.fill(mx - 4, my + i * 3, 8, 1, ink)),
            "pause" => [-3, 1].iter().for_each(|i| c.fill(mx + i, my - 3, 2, 7, ink)),
            "play" => (0..4).for_each(|i| c.fill(mx - 2 + i, my - 3 + i, 1, 7 - i * 2, ink)),
            "less" => c.fill(mx - 3, my, 7, 1, ink),
            _ => {
                c.fill(mx - 3, my, 7, 1, ink);
                c.fill(mx, my - 3, 1, 7, ink);
            }
        }
    }

    fn title(&self, c: &mut Canvas, text: &str) {
        c.fill(0, 0, W, 15, BLACK);
        c.text(8, 4, text, WHITE);
        if self.hot == Some(0) {
            c.fill(W - 15, 2, 12, 11, WHITE);
        }
        c.text(W - 11, 3, "x", if self.hot == Some(0) { BLACK } else { WHITE });
    }

    fn menu(&self, c: &mut Canvas, f: &Facts) {
        self.title(c, "MINI TEACHER");
        for (i, (label, _)) in f.menu.iter().enumerate() {
            let y = 18 + i as i32 * 14;
            let hot = self.hot == Some(i + 1);
            if hot {
                c.fill(4, y, W - 8, 14, BLACK);
            }
            let ink = if hot { WHITE } else { BLACK };
            // "Size: medium" puts the answer on the right
            let (name, value) = label.split_once(": ").unwrap_or((label, ""));
            c.text(10, y + 3, name, ink);
            if !value.is_empty() {
                c.text(W - 10 - text_width(value), y + 3, value, ink);
            }
        }
    }

    fn days(&self, c: &mut Canvas, f: &Facts) {
        self.title(c, "MY TEACHING");
        for (i, label, on) in [(1, "14 days", !self.weekly), (2, "12 weeks", self.weekly), (3, "Excel", false)] {
            let ((x, y, w, h), _) = [((0, 0, 0, 0), 0), ((8, 17, 45, 13), 0), ((54, 17, 52, 13), 0), ((W - 54, 17, 46, 13), 0)][i];
            c.card(x, y, w, h);
            let dark = on || self.hot == Some(i);
            if dark {
                c.fill(x + 1, y + 1, w - 2, h - 2, BLACK);
            }
            c.text(x + (w - text_width(label)) / 2, y + 3, label, if dark { WHITE } else { BLACK });
        }
        let lines: Vec<u32> = f.buckets.iter().map(|b| b.day.lines).collect();
        let marks: Vec<u32> = f.buckets.iter().map(|b| b.day.scribbles).collect();
        self.chart(c, CHARTS[0], "Code", &lines, f, |d| format!("{} {}", group(d.lines as u64), plural(d.lines, "line")));
        self.chart(c, CHARTS[1], "Maths", &marks, f, |d| format!("{} {}, ~{}", group(d.scribbles as u64), plural(d.scribbles, "scribble"), length(d.metres)));
        c.text(PLOT_X, 145, &fit(&f.since, PLOT_W), BLACK);
    }

    fn chart(&self, c: &mut Canvas, top: i32, title: &str, values: &[u32], f: &Facts, say: impl Fn(&Day) -> String) {
        let step = PLOT_W / values.len().max(1) as i32;
        let right = PLOT_X + step * values.len() as i32;
        let base = top + 11 + PLOT_H;
        let max = values.iter().copied().max().unwrap_or(0);
        let bucket = self.column.and_then(|i| f.buckets.get(i));
        let shown = match bucket {
            Some(b) => say(&b.day),
            None => {
                let mut sum = Day::default();
                f.buckets.iter().for_each(|b| sum.add(&b.day));
                say(&sum)
            }
        };
        c.text(PLOT_X, top, bucket.map_or(title, |b| &b.label), BLACK);
        c.text(right - text_width(&shown), top, &shown, BLACK);
        c.fill(PLOT_X, base, right - PLOT_X, 1, BLACK);
        if max == 0 {
            let none = "nothing here yet";
            c.text((PLOT_X + right - text_width(none)) / 2, base - 17, none, BLACK);
        }
        for (i, v) in values.iter().enumerate() {
            let x = PLOT_X + i as i32 * step;
            if self.column == Some(i) {
                c.shade(x, top + 11, step, PLOT_H, 4);
            }
            if *v > 0 {
                let tall = ((*v as i64 * (PLOT_H - 1) as i64 / max as i64) as i32).max(1);
                let (bx, bw) = (x + 1, step - 3);
                c.fill(bx - 1, base - tall - 1, bw + 2, tall + 1, WHITE);
                c.fill(bx, base - tall, bw, tall, BLACK);
                if tall > 2 {
                    c.set(bx, base - tall, WHITE);
                    c.set(bx + bw - 1, base - tall, WHITE);
                }
            }
        }
        if let Some(b) = f.buckets.first() {
            c.text(PLOT_X, base + 3, b.label.trim_start_matches("week of "), BLACK);
        }
        let now = if self.weekly { "this week" } else { "today" };
        c.text(right - text_width(now), base + 3, now, BLACK);
    }
}

fn speech(c: &mut Canvas, text: &str, at: i32, bottom: i32, right: i32) {
    let mut lines = wrap(text, 91);
    if lines.len() > 2 {
        lines = vec![lines[0].clone(), fit(&lines[1..].join(" "), 91)];
    }
    let w = lines.iter().map(|l| text_width(l)).max().unwrap_or(0) + 11;
    let h = lines.len() as i32 * 10 + 4;
    let y = (bottom - h).max(0);
    let x = (at - w / 2).min(right - w).max(0);
    c.card(x, y, w, h);
    for (i, l) in lines.iter().enumerate() {
        c.text(x + 6, y + 4 + i as i32 * 10, l, BLACK);
    }
    c.sprite(at - 2, y + h - 1, &["#ooo#", ".#o#.", "..#.."]);
}

pub fn plural(n: u32, what: &str) -> String {
    if n == 1 { what.into() } else { format!("{what}s") }
}

pub fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, d) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// Shortened only when it would not fit the chalkboard.
fn chalk(n: u32, what: &str) -> String {
    let forms = [group(n as u64), format!("{:.1}k", n as f64 / 1e3), format!("{}k", n / 1000), format!("{:.1}M", n as f64 / 1e6)];
    let mut all = forms.into_iter().map(|f| format!("{f} {}", plural(n, what)));
    let last = all.next_back().unwrap_or_default();
    all.find(|s| text_width(s) <= 80).unwrap_or(last)
}

pub fn length(metres: f64) -> String {
    if metres >= 1000.0 { format!("{:.1} km", metres / 1000.0) } else { format!("{metres:.0} m") }
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_read_well() {
        assert_eq!((group(7).as_str(), group(1234567).as_str()), ("7", "1,234,567"));
        assert_eq!((length(63.7).as_str(), length(7240.0).as_str()), ("64 m", "7.2 km"));
        assert_eq!((plural(1, "line").as_str(), plural(0, "line").as_str()), ("line", "lines"));
    }
    #[test]
    fn speech_covers_neither_the_numbers_nor_the_cat() {
        let day = World { focus: scene::Focus::Code, idle: 0.0, hour: 12, winter: false, paused: false, small: false };
        for text in ["Hi! We start from zero.", "Break time! Nothing counts.", "OneNote isn't answering me. I'll keep trying.", "1,000 scribbles!", "Close the old one in Excel first.", "Windows said no: some very long story about permissions and policies."] {
            let mut c = Canvas::new(W, H);
            speech(&mut c, text, 91, 78, 104);
            let drawn = |x: i32, y: i32| c.get(x, y) != CLEAR;
            assert!((0..W).all(|x| (0..46).all(|y| !drawn(x, y))), "{text} is over the numbers");
            assert!((104..W).all(|x| (0..H).all(|y| !drawn(x, y))), "{text} is over the chalkboard");
            let mut s = Scene::default();
            for i in 0..200 {
                if i == 60 { s.cheer(); }
                s.step(&day);
                let mut cat = Canvas::new(W, H);
                s.cat(&mut cat);
                let hit = (0..W * H).find(|i| drawn(i % W, i / W) && cat.get(i % W, i / W) != CLEAR);
                assert_eq!(hit.map(|i| (i % W, i / W)), None, "{text} is over the cat, step {i}");
            }
        }
    }
    #[test]
    fn the_chalkboard_holds_the_biggest_numbers() {
        for n in [0, 1, 999, 9_999, 12_204, 99_999, 185_301, 999_999, 1_240_000, 98_700_000] {
            for what in ["line", "scribble"] {
                assert!(text_width(&chalk(n, what)) <= 80, "{}", chalk(n, what));
            }
        }
        assert_eq!((chalk(12_204, "line").as_str(), chalk(185_301, "scribble").as_str()), ("12,204 lines", "185k scribbles"));
        assert!(text_width("~999.9 km of ink") <= 82);
    }
}
