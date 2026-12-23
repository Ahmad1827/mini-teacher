//! What is kept: settings.json, data.json (counts per day and how far we have read), ink.bin.
use crate::ink::Ink;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    pub lines: u32,
    /// Lines that arrived in one big lump. Kept, but not counted as written.
    pub pasted: u32,
    pub scribbles: u32,
    pub metres: f64,
}

impl Day {
    pub fn add(&mut self, d: &Day) {
        self.lines += d.lines;
        self.pasted += d.pasted;
        self.scribbles += d.scribbles;
        self.metres += d.metres;
    }
}

pub type Days = BTreeMap<NaiveDate, Day>;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub pos: Option<(i32, i32)>,
    pub scale: i32,
    pub colours: usize,
    pub small: bool,
    pub on_top: bool,
    /// Leave the cat out of screen sharing.
    pub private: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { pos: None, scale: 2, colours: 0, small: false, on_top: true, private: false }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    /// When counting began, in milliseconds. Nothing older counts.
    pub since: i64,
    pub days: Days,
    /// OneNote pages and the version of each that was last read.
    pub pages: BTreeMap<String, String>,
    pub ink_count: u64,
    /// Stretches of time that do not count, in milliseconds. The last may still be open.
    pub pauses: Vec<(i64, Option<i64>)>,
}

impl Data {
    pub fn paused(&self) -> bool {
        self.pauses.last().is_some_and(|p| p.1.is_none())
    }
    pub fn pause(&mut self, on: bool, now: i64) {
        match (on, self.paused()) {
            (true, false) => self.pauses.push((now, None)),
            (false, true) => self.pauses.last_mut().unwrap().1 = Some(now),
            _ => {}
        }
    }
    fn day_at(&mut self, ms: i64) -> Option<&mut Day> {
        if ms < self.since || self.pauses.iter().any(|(from, to)| ms >= *from && to.is_none_or(|t| ms < t)) {
            return None;
        }
        let date = DateTime::from_timestamp_millis(ms)?.with_timezone(&Local).date_naive();
        Some(self.days.entry(date).or_default())
    }
    /// Both return whether it counted.
    pub fn wrote(&mut self, ms: i64, lines: u32, pasted: u32) -> bool {
        self.day_at(ms).map(|d| (d.lines, d.pasted) = (d.lines + lines, d.pasted + pasted)).is_some()
    }
    pub fn scribbled(&mut self, ms: i64, metres: f64) -> bool {
        self.day_at(ms).map(|d| (d.scribbles, d.metres) = (d.scribbles + 1, d.metres + metres)).is_some()
    }

    pub fn open(dir: &Path, now: i64) -> (Self, Ink) {
        let path = dir.join("data.json");
        let mut data: Data = load(&path);
        if data.since == 0 {
            // The first time, or counts from an older version, which included the past.
            if !data.days.is_empty() {
                let _ = fs::copy(&path, dir.join("data.before.json"));
            }
            (data.since, data.days, data.pauses) = (now, Days::new(), Vec::new());
        }
        let ink = Ink::load(&dir.join("ink.bin"), data.ink_count);
        (data, ink)
    }
    /// The ids go first: data.json says how many of them are real, so a crash in between is harmless.
    pub fn save(&mut self, dir: &Path, ink: &mut Ink) -> io::Result<()> {
        ink.save(&dir.join("ink.bin"), self.ink_count)?;
        self.ink_count = ink.len();
        save(&dir.join("data.json"), self)
    }
}

pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(text) = fs::read_to_string(path) else { return T::default() };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        let _ = fs::rename(path, path.with_extension("broken.json"));
        T::default()
    })
}

pub fn save<T: Serialize>(path: &Path, what: &T) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string(what)?)?;
    fs::rename(tmp, path)
}

pub fn csv(days: &Days) -> String {
    let mut out = String::from("\u{feff}date,lines,pasted_lines,scribbles,ink_metres\r\n"); // the mark tells Excel this is UTF-8
    for (date, d) in days {
        out += &format!("{date},{},{},{},{:.1}\r\n", d.lines, d.pasted, d.scribbles, d.metres);
    }
    out
}

pub struct Bucket {
    pub label: String,
    pub day: Day,
}

/// The last 14 days or 12 weeks, oldest first.
pub fn buckets(days: &Days, today: NaiveDate, weekly: bool) -> Vec<Bucket> {
    let (n, len) = if weekly { (12, 7) } else { (14, 1) };
    let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    let last = if weekly { monday } else { today };
    (0..n)
        .rev()
        .map(|i| {
            let from = last - Duration::days(i * len);
            let mut day = Day::default();
            days.range(from..from + Duration::days(len)).for_each(|(_, d)| day.add(d));
            Bucket { label: from.format(if weekly { "week of %-d %b" } else { "%a %-d %b" }).to_string(), day }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    #[test]
    fn days_and_weeks_add_up() {
        let days: Days = [(date(12, 9), 1000), (date(12, 10), 5), (date(12, 21), 40), (date(12, 23), 2)]
            .map(|(d, lines)| (d, Day { lines, ..Day::default() }))
            .into();
        let b = buckets(&days, date(12, 23), false); // a Wednesday
        assert_eq!((b.len(), b[13].day.lines, b[11].day.lines, b[0].day.lines), (14, 2, 40, 5));
        let b = buckets(&days, date(12, 23), true);
        assert_eq!((b.len(), b[11].day.lines, b[9].day.lines), (12, 42, 1005));
    }

    #[test]
    fn nothing_counts_while_paused() {
        let mut d = Data { since: 500, ..Data::default() };
        assert!(!d.wrote(499, 10, 0) && !d.scribbled(499, 1.0) && d.wrote(1_000, 1, 0));
        d.pause(true, 2_000);
        d.pause(true, 2_500);
        assert!(d.paused() && !d.wrote(3_000, 10, 0));
        d.pause(false, 4_000);
        assert!(!d.paused() && !d.wrote(3_999, 10, 0) && d.wrote(4_000, 1, 0));
        assert_eq!(d.days.values().map(|x| x.lines).sum::<u32>(), 2);
    }

    #[test]
    fn data_survives_a_restart_and_a_crash_between_the_two_files() {
        let dir = std::env::temp_dir().join(format!("mini-teacher-store-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (mut data, mut ink) = Data::open(&dir, 1_000);
        assert!(ink.is_new("a") && ink.is_new("b") && !ink.is_new("a"));
        data.scribbled(5_000, 0.5);
        data.save(&dir, &mut ink).unwrap();
        // "c" reaches ink.bin, but the crash comes before data.json knows about it
        ink.is_new("c");
        ink.save(&dir.join("ink.bin"), data.ink_count).unwrap();
        let (mut data, mut ink) = Data::open(&dir, 1_000);
        assert_eq!((ink.len(), data.days.values().next().unwrap().scribbles), (2, 1));
        assert!(!ink.is_new("b") && ink.is_new("c"));
        data.save(&dir, &mut ink).unwrap();
        assert_eq!(Data::open(&dir, 1_000).1.len(), 3);
        // counts from before there was a start are put away, but known strokes stay known
        fs::write(dir.join("data.json"), r#"{"days":{"2026-12-01":{"lines":900}},"ink_count":3,"shelves":{"Code":{"upto":5}}}"#).unwrap();
        let (data, mut ink) = Data::open(&dir, 7_000);
        assert!(data.days.is_empty() && data.since == 7_000 && !ink.is_new("a") && dir.join("data.before.json").exists());
        fs::write(dir.join("data.json"), "{oops").unwrap();
        assert!(Data::open(&dir, 1_000).0.days.is_empty() && dir.join("data.broken.json").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
