//! Compares two versions of a file and says which lines were written in between.
//!
//! A line counts once. Changing it again, re-indenting it, moving it, or undoing its deletion is free.
use similar::{capture_diff_slices, Algorithm, DiffTag};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

const CODE: &[&str] = &[
    "asm", "bas", "c", "cc", "clj", "cpp", "cs", "css", "cxx", "dart", "denic", "erl", "ex", "exs", "f90", "fs", "go",
    "groovy", "h", "hh", "hpp", "hs", "htm", "html", "hxx", "ino", "java", "jl", "js", "jsx", "kt", "kts", "lua", "m",
    "mjs", "ml", "pas", "php", "pl", "ps1", "py", "r", "rb", "rs", "s", "scala", "scss", "sh", "sql", "svelte",
    "swift", "ts", "tsx", "v", "vb", "vhd", "vue",
];

pub fn is_code(file: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(_, ext)| CODE.contains(&ext.to_ascii_lowercase().as_str()))
}

/// The lines that are not blank, without indentation.
pub fn split(text: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(text).lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
}

#[derive(Default)]
pub struct Text {
    /// Each line, and whether it has been counted already.
    lines: Vec<(String, bool)>,
    /// Lines that were deleted, in case an undo brings them back.
    deleted: HashMap<String, Vec<bool>>,
}

impl Text {
    pub fn new(lines: Vec<String>) -> Self {
        Text { lines: lines.into_iter().map(|l| (l, false)).collect(), deleted: HashMap::new() }
    }

    pub fn is(&self, lines: &[String]) -> bool {
        self.lines.iter().map(|l| &l.0).eq(lines)
    }

    /// Move on to the next version. `count` gets the number of letters that each new line took,
    /// and says whether these lines count from now on.
    pub fn update(&mut self, new: &[String], count: impl FnOnce(&[usize]) -> bool) {
        let old = std::mem::take(&mut self.lines);
        let before: Vec<&str> = old.iter().map(|l| l.0.as_str()).collect();
        let after: Vec<&str> = new.iter().map(String::as_str).collect();
        let hunks = compare(&before, &after);

        // Lines that vanish here and appear there were moved.
        let mut loose: HashMap<&str, Vec<usize>> = HashMap::new();
        for (tag, from, _) in &hunks {
            if *tag != DiffTag::Equal {
                from.clone().for_each(|i| loose.entry(before[i]).or_default().push(i));
            }
        }
        let mut moved = HashSet::new();
        let mut fresh = Vec::new();
        for (tag, from, to) in &hunks {
            if *tag == DiffTag::Equal {
                self.lines.extend_from_slice(&old[from.clone()]);
                continue;
            }
            let mut written = Vec::new();
            for line in &after[to.clone()] {
                let counted = if let Some(i) = loose.get_mut(line).and_then(Vec::pop) {
                    moved.insert(i);
                    old[i].1
                } else if let Some(counted) = self.deleted.get_mut(*line).and_then(Vec::pop) {
                    counted
                } else {
                    written.push(self.lines.len());
                    true
                };
                self.lines.push((line.to_string(), counted));
            }
            fresh.push((from.clone(), written));
        }
        let (mut maybe, mut letters) = (Vec::new(), Vec::new());
        for (from, written) in fresh {
            let gone: Vec<usize> = from.filter(|i| !moved.contains(i)).collect();
            // Rewriting a line that was counted replaces it.
            let free = gone.iter().filter(|i| old[**i].1).count();
            let close = gone.len() * written.len() < 10_000;
            for i in written.into_iter().skip(free) {
                let line = &self.lines[i].0;
                let from = gone.iter().filter(|_| close).map(|g| changed(before[*g], line)).min();
                letters.push(from.unwrap_or(usize::MAX).min(line.chars().count()).max(1));
                maybe.push(i);
            }
            for i in gone {
                self.deleted.entry(old[i].0.clone()).or_default().push(old[i].1);
            }
        }
        let counted = count(&letters);
        maybe.into_iter().for_each(|i| self.lines[i].1 = counted);
    }
}

/// Letters to type to turn one line into the other.
fn changed(old: &str, new: &str) -> usize {
    let (old, new): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    new.len() - head - tail
}

type Hunk = (DiffTag, Range<usize>, Range<usize>);

fn compare(old: &[&str], new: &[&str]) -> Vec<Hunk> {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (o, n) = (head..old.len() - tail, head..new.len() - tail);
    // An exact comparison takes ages on two big files with little in common, and gains nothing:
    // lines that did survive are still recognised one by one.
    let mut hunks = vec![(DiffTag::Equal, 0..head, 0..head)];
    if o.len() * n.len() > 1_000_000 && strangers(&old[o.clone()], &new[n.clone()]) > 200 {
        hunks.push((DiffTag::Replace, o.clone(), n.clone()));
    } else {
        let shift = |r: Range<usize>| r.start + head..r.end + head;
        let ops = capture_diff_slices(Algorithm::Myers, &old[o.clone()], &new[n.clone()]);
        hunks.extend(ops.iter().map(|op| op.as_tag_tuple()).map(|(t, a, b)| (t, shift(a), shift(b))));
    }
    hunks.push((DiffTag::Equal, o.end..old.len(), n.end..new.len()));
    hunks
}

/// How many lines are in one but not the other.
fn strangers(a: &[&str], b: &[&str]) -> usize {
    let mut bag: HashMap<&str, i64> = HashMap::new();
    a.iter().for_each(|h| *bag.entry(*h).or_default() += 1);
    b.iter().for_each(|h| *bag.entry(*h).or_default() -= 1);
    bag.values().map(|n| n.unsigned_abs() as usize).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Starts from a file that was already there, then saves each version in turn.
    fn written(versions: &[&str]) -> usize {
        letters(versions).iter().map(Vec::len).sum()
    }
    fn letters(versions: &[&str]) -> Vec<Vec<usize>> {
        let mut t = Text::new(split(versions[0].as_bytes()));
        let mut out = Vec::new();
        for v in &versions[1..] {
            t.update(&split(v.as_bytes()), |l| (out.push(l.to_vec()), true).1);
        }
        out
    }

    #[test]
    fn old_code_is_free_and_new_code_counts() {
        assert_eq!(written(&["class Main {\n}\n", "class Main {\n\n  int a;\n  int b;\n}\n"]), 2);
    }
    #[test]
    fn finishing_a_half_typed_line_does_not_count_it_twice() {
        assert_eq!(written(&["", "int ma", "int main() {", "int main() {\n  retu\n}", "int main() {\n    return 0;\n}"]), 3);
    }
    #[test]
    fn editing_an_old_line_counts_once() {
        assert_eq!(written(&["a = 1\nb = 2\nc = 3\n", "a = 1\nb = 20\nc = 3\n", "a = 1\nb = 200\nc = 3\n"]), 1);
    }
    #[test]
    fn indenting_and_moving_are_free() {
        assert_eq!(written(&["one\ntwo\nthree\n", "  one\n\n  two\n  three\n", "three\none\ntwo\n"]), 0);
    }
    #[test]
    fn undo_is_free_but_teaching_something_else_counts() {
        assert_eq!(written(&["", "a\nb\nc\n", "", "a\nb\nc\n"]), 3);
        assert_eq!(written(&["", "a\nb\nc\n", "", "x\ny\n"]), 5);
    }
    #[test]
    fn huge_rewrites_are_quick_and_still_right() {
        let file = |from: usize, to: usize| (from..to).map(|i| format!("line {i}\n")).collect::<String>();
        let t = std::time::Instant::now();
        let n = written(&[&file(0, 20_000), &(file(20_000, 40_000) + &file(5_000, 10_000))]);
        assert_eq!(n, 20_000);
        assert!(t.elapsed().as_secs() < 2, "{:?}", t.elapsed());
    }
    #[test]
    fn a_small_change_takes_few_letters() {
        assert_eq!(letters(&["int a = 1;\nint b;\n", "int a = 10;\nint b;\nreturn a;\n"]), [[1, 9]]);
    }
    #[test]
    fn lines_that_were_not_mine_count_when_i_change_them() {
        let mut t = Text::default();
        t.update(&split(b"one\ntwo\n"), |_| false);
        t.update(&split(b"one\ntwo!\n"), |l| { assert_eq!(l, [1]); true });
        t.update(&split(b"one\ntwo!!\n"), |l| { assert!(l.is_empty()); true });
        assert!(t.is(&split(b" one\n\n two!!")));
    }
    #[test]
    fn only_code_files() {
        assert!(is_code("aB3d.cpp") && is_code("x.PY") && !is_code("notes.md") && !is_code("Makefile"));
    }
}
