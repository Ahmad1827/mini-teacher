//! Reads a VS Code save history from the start and says what it finds: cargo run --release --example history -- <History folder>
use mini_teacher::{history::{Mark, Shelf}, store::Data};
// A second argument is a tar file of the same folder (tar --format=posix), to read that instead.
use std::{collections::BTreeMap, time::{Duration, Instant}};

fn main() {
    let root = std::env::args().nth(1).expect("which History folder?");
    let t = Instant::now();
    let (mut shelf, mut mark, mut data) = (Shelf::new(root.into()), Mark::default(), Data::default());
    if let Some(tar) = std::env::args().nth(2) {
        shelf.unpack(&std::fs::read(tar).unwrap());
    }
    let saves = shelf.scan(&mut mark, Duration::MAX).unwrap().saves;
    println!("{} saves with new lines, read in {:?}", saves.len(), t.elapsed());
    for s in &saves {
        data.wrote(s.at, s.lines, s.pasted);
    }
    for top in [1, 3, 10, 20, 30, 50, 100, 200, u32::MAX] {
        let some: Vec<u32> = saves.iter().map(|s| s.lines + s.pasted).filter(|n| *n <= top).collect();
        println!("saves of up to {top} new lines: {} ({} lines)", some.len(), some.iter().sum::<u32>());
    }
    let mut months = BTreeMap::<String, (u32, u32)>::new();
    for (d, x) in &data.days {
        let m = months.entry(d.format("%Y-%m").to_string()).or_default();
        *m = (m.0 + x.lines, m.1 + x.pasted);
    }
    println!("lines and pasted lines per month: {months:?}");
    let t = Instant::now();
    println!("second look: {} saves in {:?}", shelf.scan(&mut mark, Duration::MAX).unwrap().saves.len(), t.elapsed());
}
