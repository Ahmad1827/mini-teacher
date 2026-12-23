//! Compares two versions of a file and says how many lines were written in between.
//!
//! A line counts once. Changing it again, re-indenting it, moving it, or undoing its deletion is free.
use crate::ink::hash;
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

/// One number per non-blank line, ignoring indentation.
pub fn fingerprint(text: &[u8]) -> Vec<u64> {
    String::from_utf8_lossy(text).lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| hash(l.as_bytes())).collect()
}

#[derive(Default)]
pub struct Text {
    /// Each line, and whether it has been counted already.
    lines: Vec<(u64, bool)>,
    /// Lines that were deleted, in case an undo brings them back.
    deleted: HashMap<u64, Vec<bool>>,
}

impl Text {
    pub fn new(lines: Vec<u64>, counted: bool) -> Self {
        Text { lines: lines.into_iter().map(|h| (h, counted)).collect(), deleted: HashMap::new() }
    }

    /// Move on to the next version. Returns how many lines were written to get there.
    pub fn update(&mut self, new: &[u64]) -> usize {
        let old = std::mem::take(&mut self.lines);
        let before: Vec<u64> = old.iter().map(|l| l.0).collect();
        let hunks = compare(&before, new);

        // Lines that vanish here and appear there were moved.
        let mut loose: HashMap<u64, Vec<usize>> = HashMap::new();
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
            let mut n = 0usize;
            for h in &new[to.clone()] {
                if let Some(i) = loose.get_mut(h).and_then(Vec::pop) {
                    moved.insert(i);
                    self.lines.push(old[i]);
                } else if let Some(counted) = self.deleted.get_mut(h).and_then(Vec::pop) {
                    self.lines.push((*h, counted));
                } else {
                    n += 1;
                    self.lines.push((*h, true));
                }
            }
            fresh.push((from.clone(), n));
        }
        // Rewriting a line that was counted replaces it.
        let mut written = 0;
        for (from, n) in fresh {
            let gone: Vec<usize> = from.filter(|i| !moved.contains(i)).collect();
            written += n.saturating_sub(gone.iter().filter(|i| old[**i].1).count());
            for i in gone {
                self.deleted.entry(old[i].0).or_default().push(old[i].1);
            }
        }
        written
    }
}

type Hunk = (DiffTag, Range<usize>, Range<usize>);

fn compare(old: &[u64], new: &[u64]) -> Vec<Hunk> {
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
fn strangers(a: &[u64], b: &[u64]) -> usize {
    let mut bag: HashMap<u64, i64> = HashMap::new();
    a.iter().for_each(|h| *bag.entry(*h).or_default() += 1);
    b.iter().for_each(|h| *bag.entry(*h).or_default() -= 1);
    bag.values().map(|n| n.unsigned_abs() as usize).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Starts from a file that was already there, then saves each version in turn.
    fn written(versions: &[&str]) -> usize {
        let mut t = Text::new(fingerprint(versions[0].as_bytes()), false);
        versions[1..].iter().map(|v| t.update(&fingerprint(v.as_bytes()))).sum()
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
    fn only_code_files() {
        assert!(is_code("aB3d.cpp") && is_code("x.PY") && !is_code("notes.md") && !is_code("Makefile"));
    }
}
