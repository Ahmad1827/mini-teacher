//! Tells typing from pasting. Counts key presses in VS Code: how many, for which window, never which.
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// Completion writes part of the code, so fewer keys than letters is normal. Not this few, though.
const HELP: usize = 3;
/// Keys pressed between a save and the moment it is noticed belong to the next save.
const SPARE: usize = 10;
const STALE: Duration = Duration::from_secs(30 * 60);

#[derive(Default)]
pub struct Typing {
    keys: HashMap<String, (usize, Instant)>,
    /// What VS Code's window said the last time it was in front, like "main.cpp - my project - Visual Studio Code".
    title: String,
}

impl Typing {
    pub fn look(&mut self, title: &str) {
        self.title = title.trim_start_matches("● ").into();
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn press(&mut self) {
        let k = self.keys.entry(self.title.clone()).or_insert((0, Instant::now()));
        *k = (k.0 + 1, Instant::now());
    }

    /// A file was saved with new lines that take this many letters each: how many were typed by hand?
    /// Uses up the keys. `file` is its name, or just ".cpp" when that is all we know.
    pub fn claim(&mut self, file: &str, letters: &[usize], first: bool) -> usize {
        self.keys.retain(|_, k| k.1.elapsed() < STALE);
        // A new file may have been typed under another name, and some people change the title.
        let all = first || !self.keys.keys().any(|t| shows(t, file));
        let mut keys = 0;
        self.keys.retain(|t, k| {
            let used = all || shows(t, file);
            keys += if used { k.0 } else { 0 };
            !used
        });
        let (lines, cost) = (letters.len(), letters.iter().sum::<usize>());
        let spare = keys.saturating_sub(cost).min(SPARE);
        if spare > 0 {
            self.keys.insert(self.title.clone(), (spare, Instant::now()));
        }
        // The first save may hold old code, so there it takes a key for every letter.
        if cost <= if first { keys } else { keys * HELP } { lines } else { lines * keys / cost }
    }
}

/// Whether a window title is about this file.
pub fn shows(title: &str, file: &str) -> bool {
    title.split(" - ").any(|part| {
        let rest = part.strip_prefix(file);
        rest.is_some_and(|r| r.is_empty() || r.starts_with(' ')) || file.starts_with('.') && part.ends_with(file)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(title: &str, keys: usize) -> Typing {
        let mut t = Typing::default();
        t.look(title);
        (0..keys).for_each(|_| t.press());
        t
    }
    const MAIN: &str = "● main.cpp - lesson [WSL: Ubuntu] - Visual Studio Code";

    #[test]
    fn typing_counts_even_with_some_completion() {
        assert_eq!(typed(MAIN, 80).claim("main.cpp", &[33, 20, 1, 30], false), 4);
        assert_eq!(typed(MAIN, 30).claim("main.cpp", &[33, 20, 1, 30], false), 4);
    }
    #[test]
    fn pasting_does_not_count() {
        assert_eq!(typed(MAIN, 0).claim("main.cpp", &[20, 1, 1], false), 0);
        assert_eq!(typed(MAIN, 3).claim("main.cpp", &[20; 10], false), 0);
        // one line typed, ten pasted
        assert_eq!(typed(MAIN, 20).claim("main.cpp", &[20; 11], false), 1);
    }
    #[test]
    fn keys_are_used_once_and_by_the_right_file() {
        let mut t = typed(MAIN, 40);
        t.look("util.h - lesson - Visual Studio Code");
        (0..20).for_each(|_| t.press());
        assert_eq!(t.claim("util.h", &[20], false), 1);
        assert_eq!(t.claim("main.cpp", &[20, 20], false), 2);
        assert_eq!(t.claim("main.cpp", &[20, 20], false), 0);
    }
    #[test]
    fn a_first_save_with_old_code_in_it_is_mostly_not_yours() {
        assert_eq!(typed(MAIN, 40).claim("main.cpp", &[20; 500], true), 2);
        assert_eq!(typed(MAIN, 60).claim("main.cpp", &[20, 20, 1], true), 3);
    }
    #[test]
    fn titles() {
        let t = "data.cpp - lesson [WSL: Ubuntu] - Visual Studio Code";
        assert!(shows(t, "data.cpp") && shows(t, "lesson") && shows(t, ".cpp"));
        assert!(!shows(t, "a.cpp") && !shows(t, "data.c") && !shows(t, ".c") && !shows("", "a.cpp"));
        assert!(shows("main.cpp (Working Tree) - lesson - Visual Studio Code", "main.cpp"));
    }
}
