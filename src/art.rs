//! A 1-bit canvas (plus "transparent"), a pixel font and ASCII-art sprites.

pub const CLEAR: u8 = 0;
pub const BLACK: u8 = 1;
pub const WHITE: u8 = 2;

#[derive(Clone, PartialEq)]
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        Canvas { w, h, px: vec![CLEAR; (w * h) as usize] }
    }
    pub fn get(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x >= self.w || y >= self.h { CLEAR } else { self.px[(y * self.w + x) as usize] }
    }
    pub fn set(&mut self, x: i32, y: i32, c: u8) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = c;
        }
    }
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: u8) {
        for j in y..y + h {
            for i in x..x + w {
                self.set(i, j, c);
            }
        }
    }
    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, c: u8) {
        self.fill(x, y, w, 1, c);
        self.fill(x, y + h - 1, w, 1, c);
        self.fill(x, y, 1, h, c);
        self.fill(x + w - 1, y, 1, h, c);
    }
    /// Dots, from 0 (none) to 16 (solid), in the classic ordered pattern.
    pub fn shade(&mut self, x: i32, y: i32, w: i32, h: i32, level: i32) {
        for j in y..y + h {
            for i in x..x + w {
                self.dot(i, j, level);
            }
        }
    }
    pub fn dot(&mut self, x: i32, y: i32, level: i32) {
        const BAYER: [i32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
        if BAYER[(y.rem_euclid(4) * 4 + x.rem_euclid(4)) as usize] < level {
            self.set(x, y, BLACK);
        }
    }
    pub fn line(&mut self, a: (i32, i32), b: (i32, i32), c: u8) {
        let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
        for i in 0..=n {
            let at = |p: i32, q: i32| (p as f32 + (q - p) as f32 * i as f32 / n as f32).round() as i32;
            self.set(at(a.0, b.0), at(a.1, b.1), c);
        }
    }
    /// A brush `size` pixels wide pulled along a curve.
    pub fn curve(&mut self, a: (f32, f32), mid: (f32, f32), b: (f32, f32), size: i32, c: u8) {
        for i in 0..=48 {
            let t = i as f32 / 48.0;
            let at = |p: f32, q: f32, r: f32| ((1.0 - t) * (1.0 - t) * p + 2.0 * t * (1.0 - t) * q + t * t * r).round() as i32;
            self.fill(at(a.0, mid.0, b.0), at(a.1, mid.1, b.1), size, size, c);
        }
    }
    /// White box, black border, corners knocked off.
    pub fn card(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.fill(x, y, w, h, WHITE);
        self.frame(x, y, w, h, BLACK);
        for (cx, cy) in [(x, y), (x + w - 1, y), (x, y + h - 1), (x + w - 1, y + h - 1)] {
            self.set(cx, cy, CLEAR);
        }
    }
    /// `#` black, `o` white, anything else leaves what is underneath.
    pub fn sprite(&mut self, x: i32, y: i32, rows: &[&str]) {
        for (j, row) in rows.iter().enumerate() {
            for (i, ch) in row.bytes().enumerate() {
                match ch {
                    b'#' => self.set(x + i as i32, y + j as i32, BLACK),
                    b'o' => self.set(x + i as i32, y + j as i32, WHITE),
                    _ => {}
                }
            }
        }
    }
    /// The columns and rows that have something in them.
    fn used(&self) -> (std::ops::Range<i32>, std::ops::Range<i32>) {
        let (mut left, mut right, mut top, mut bottom) = (self.w, 0, self.h, 0);
        for (y, row) in self.px.chunks_exact(self.w as usize).enumerate() {
            if let Some(first) = row.iter().position(|p| *p != CLEAR) {
                let last = row.iter().rposition(|p| *p != CLEAR).unwrap_or(first);
                (left, right) = (left.min(first as i32), right.max(last as i32 + 1));
                (top, bottom) = (top.min(y as i32), y as i32 + 1);
            }
        }
        (left..right, top..bottom)
    }
    pub fn paste(&mut self, x: i32, y: i32, other: &Canvas) {
        let (columns, rows) = other.used();
        for j in rows {
            for i in columns.clone() {
                let c = other.get(i, j);
                if c != CLEAR {
                    self.set(x + i, y + j, c);
                }
            }
        }
    }
    /// One white pixel around everything drawn, so black art survives a dark wallpaper.
    pub fn outline(&mut self) {
        let old = self.clone();
        let (columns, rows) = old.used();
        for y in rows.start - 1..rows.end + 1 {
            for x in columns.start - 1..columns.end + 1 {
                if old.get(x, y) == CLEAR
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| old.get(x + dx, y + dy) != CLEAR)
                {
                    self.set(x, y, WHITE);
                }
            }
        }
    }
    pub fn text(&mut self, x: i32, y: i32, s: &str, c: u8) -> i32 {
        let mut x = x;
        for ch in s.chars() {
            let (cols, n) = glyph(ch);
            for (i, bits) in cols[..n].iter().enumerate() {
                for j in 0..8 {
                    if bits >> j & 1 == 1 {
                        self.set(x + i as i32, y + j, c);
                    }
                }
            }
            x += n as i32 + 1;
        }
        x
    }
}

const BIG: [&str; 11] = [
    "..###.. ...##.. .#####. .#####. ....##. ####### ..####. ####### .#####. .####.. ..",
    ".##.##. .####.. ##...## ##...## ...###. ##..... .##..## ####### ##...## ##..##. ..",
    "##...## ...##.. ##...## .....## ..####. ##..... ##..... #....## ##...## ##...## ..",
    "##...## ...##.. .....## .....## ..#.##. ##..... ##..... ....##. ##...## ##...## ..",
    "##...## ...##.. ....##. ..####. .##.##. ######. ######. ....##. .#####. ##...## ..",
    "##...## ...##.. ...##.. .....## ##..##. ##...## ###..## ...##.. ##...## ##..### ..",
    "##...## ...##.. ..##... .....## ##..##. .....## ##...## ...##.. ##...## .###### ..",
    "##...## ...##.. .##.... .....## ####### .....## ##...## ..##... ##...## .....## ..",
    "##...## ...##.. ##....# ##...## ....##. ##...## ##...## ..##... ##...## .....## ##",
    ".##.##. ...##.. ####### ##...## ....##. ##...## .##..## ..##... ##...## ##..##. ##",
    "..###.. .###### ####### .#####. ...#### .#####. ..####. ..##... .#####. .####.. .#",
];

impl Canvas {
    /// Eleven pixels tall digits (and commas). Returns where the next thing can go.
    pub fn big(&mut self, x: i32, y: i32, s: &str, c: u8) -> i32 {
        let mut x = x;
        for ch in s.chars() {
            let (from, w) = match ch.to_digit(10) {
                Some(d) => (d as usize * 8, 7),
                None => (80, 2),
            };
            for (j, row) in BIG.iter().enumerate() {
                for (i, b) in row.as_bytes()[from..from + w].iter().enumerate() {
                    if *b == b'#' {
                        self.set(x + i as i32, y + j as i32, c);
                    }
                }
            }
            if w == 2 {
                c_tail(self, x, y, c);
            }
            x += w as i32 + 1;
        }
        x
    }
}

/// The part of a big comma that hangs below the line.
fn c_tail(canvas: &mut Canvas, x: i32, y: i32, c: u8) {
    canvas.set(x + 1, y + 11, c);
    canvas.set(x, y + 12, c);
}

pub fn text_width(s: &str) -> i32 {
    s.chars().map(|c| glyph(c).1 as i32 + 1).sum::<i32>() - 1
}

/// Shorten to fit, ending in "..".
pub fn fit(s: &str, max: i32) -> String {
    if text_width(s) <= max {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        if text_width(&format!("{out}{c}..")) > max {
            break;
        }
        out.push(c);
    }
    out + ".."
}

pub fn wrap(s: &str, max: i32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in s.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if text_width(&next) > max && !line.is_empty() {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = next;
            }
        }
        lines.push(fit(&line, max));
    }
    lines
}

/// Columns, lowest bit on top, and how many of them are used.
fn glyph(c: char) -> ([u8; 5], usize) {
    let g = match c {
        ' ' => return ([0; 5], 3),
        'π' => return ([0x04, 0x7C, 0x04, 0x7C, 0x44], 5),
        '√' => return ([0x10, 0x60, 0x1E, 0x01, 0x01], 5),
        '²' => return ([0x19, 0x15, 0x12, 0, 0], 3),
        'Σ' => return ([0x63, 0x55, 0x49, 0x41, 0x41], 5),
        '∫' => return ([0x20, 0x40, 0x3E, 0x01, 0x02], 5),
        '×' => return ([0x14, 0x08, 0x14, 0, 0], 3),
        '▸' => return ([0x3E, 0x1C, 0x08, 0, 0], 3),
        '◂' => return ([0x08, 0x1C, 0x3E, 0, 0], 3),
        '!'..='~' => FONT[c as usize - 33],
        _ => match plain(c) {
            Some(p) => return glyph(p),
            None => FONT['?' as usize - 33],
        },
    };
    if c.is_ascii_digit() {
        return (g, 5); // digits keep one width, so counters do not wobble
    }
    let first = g.iter().position(|b| *b != 0).unwrap_or(0);
    let last = g.iter().rposition(|b| *b != 0).unwrap_or(0);
    let mut out = [0; 5];
    out[..=last - first].copy_from_slice(&g[first..=last]);
    (out, last - first + 1)
}

fn plain(c: char) -> Option<char> {
    Some(match c {
        'ă' | 'â' | 'á' | 'à' | 'ä' => 'a',
        'Ă' | 'Â' | 'Á' | 'À' | 'Ä' => 'A',
        'î' | 'í' | 'ï' => 'i',
        'Î' | 'Í' => 'I',
        'ș' | 'ş' => 's',
        'Ș' | 'Ş' => 'S',
        'ț' | 'ţ' => 't',
        'Ț' | 'Ţ' => 'T',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'ö' | 'ó' | 'ô' => 'o',
        'ü' | 'ú' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        '’' | '‘' => '\'',
        '–' | '—' => '-',
        _ => return None,
    })
}

#[rustfmt::skip]
const FONT: [[u8; 5]; 94] = [
    [0,0,0x5F,0,0],[0,7,0,7,0],[0x14,0x7F,0x14,0x7F,0x14],[0x24,0x2A,0x7F,0x2A,0x12],[0x23,0x13,8,0x64,0x62],
    [0x36,0x49,0x56,0x20,0x50],[0,8,7,3,0],[0,0x1C,0x22,0x41,0],[0,0x41,0x22,0x1C,0],[0x2A,0x1C,0x7F,0x1C,0x2A],
    [8,8,0x3E,8,8],[0,0x80,0x70,0x30,0],[8,8,8,8,8],[0,0,0x60,0x60,0],[0x20,0x10,8,4,2],
    [0x3E,0x51,0x49,0x45,0x3E],[0,0x42,0x7F,0x40,0],[0x72,0x49,0x49,0x49,0x46],[0x21,0x41,0x49,0x4D,0x33],[0x18,0x14,0x12,0x7F,0x10],
    [0x27,0x45,0x45,0x45,0x39],[0x3C,0x4A,0x49,0x49,0x31],[0x41,0x21,0x11,9,7],[0x36,0x49,0x49,0x49,0x36],[0x46,0x49,0x49,0x29,0x1E],
    [0,0,0x14,0,0],[0,0x40,0x34,0,0],[0,8,0x14,0x22,0x41],[0x14,0x14,0x14,0x14,0x14],[0,0x41,0x22,0x14,8],[2,1,0x59,9,6],
    [0x3E,0x41,0x5D,0x59,0x4E],[0x7C,0x12,0x11,0x12,0x7C],[0x7F,0x49,0x49,0x49,0x36],[0x3E,0x41,0x41,0x41,0x22],[0x7F,0x41,0x41,0x41,0x3E],
    [0x7F,0x49,0x49,0x49,0x41],[0x7F,9,9,9,1],[0x3E,0x41,0x41,0x51,0x73],[0x7F,8,8,8,0x7F],[0,0x41,0x7F,0x41,0],
    [0x20,0x40,0x41,0x3F,1],[0x7F,8,0x14,0x22,0x41],[0x7F,0x40,0x40,0x40,0x40],[0x7F,2,0x1C,2,0x7F],[0x7F,4,8,0x10,0x7F],
    [0x3E,0x41,0x41,0x41,0x3E],[0x7F,9,9,9,6],[0x3E,0x41,0x51,0x21,0x5E],[0x7F,9,0x19,0x29,0x46],[0x26,0x49,0x49,0x49,0x32],
    [3,1,0x7F,1,3],[0x3F,0x40,0x40,0x40,0x3F],[0x1F,0x20,0x40,0x20,0x1F],[0x3F,0x40,0x38,0x40,0x3F],[0x63,0x14,8,0x14,0x63],
    [3,4,0x78,4,3],[0x61,0x59,0x49,0x4D,0x43],[0,0x7F,0x41,0x41,0x41],[2,4,8,0x10,0x20],[0,0x41,0x41,0x41,0x7F],
    [4,2,1,2,4],[0x40,0x40,0x40,0x40,0x40],[0,3,7,8,0],[0x20,0x54,0x54,0x78,0x40],[0x7F,0x28,0x44,0x44,0x38],
    [0x38,0x44,0x44,0x44,0x28],[0x38,0x44,0x44,0x28,0x7F],[0x38,0x54,0x54,0x54,0x18],[0,8,0x7E,9,2],[0x18,0xA4,0xA4,0x9C,0x78],
    [0x7F,8,4,4,0x78],[0,0x44,0x7D,0x40,0],[0x20,0x40,0x40,0x3D,0],[0x7F,0x10,0x28,0x44,0],[0,0x41,0x7F,0x40,0],
    [0x7C,4,0x78,4,0x78],[0x7C,8,4,4,0x78],[0x38,0x44,0x44,0x44,0x38],[0xFC,0x18,0x24,0x24,0x18],[0x18,0x24,0x24,0x18,0xFC],
    [0x7C,8,4,4,8],[0x48,0x54,0x54,0x54,0x24],[4,4,0x3F,0x44,0x24],[0x3C,0x40,0x40,0x20,0x7C],[0x1C,0x20,0x40,0x20,0x1C],
    [0x3C,0x40,0x30,0x40,0x3C],[0x44,0x28,0x10,0x28,0x44],[0x4C,0x90,0x90,0x90,0x7C],[0x44,0x64,0x54,0x4C,0x44],
    [0,8,0x36,0x41,0],[0,0,0x77,0,0],[0,0x41,0x36,8,0],[8,4,8,0x10,8],
];
