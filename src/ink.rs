//! Reads pen strokes ("scribbles") from OneNote's page XML. Each has its own time and a lasting id,
//! so every one is counted on the day it was written, exactly once, ever.
use chrono::DateTime;
use roxmltree::Document;
use std::{
    collections::HashSet,
    fs,
    io::{self, Seek, SeekFrom, Write},
    path::Path,
};

/// Pen path length divided by the stroke's box diagonal, measured on real maths pages.
const CURVE: f64 = 1.8;

pub struct Page {
    pub id: String,
    pub modified: String,
}

pub fn pages(xml: &str) -> Option<Vec<Page>> {
    let doc = Document::parse(xml).ok()?;
    Some(
        doc.descendants()
            .filter(|n| n.tag_name().name() == "Page" && n.attribute("isInRecycleBin") != Some("true"))
            .filter_map(|n| Some(Page { id: n.attribute("ID")?.into(), modified: n.attribute("lastModifiedTime")?.into() }))
            .collect(),
    )
}

pub struct Stroke {
    pub at: i64,
    pub metres: f64,
}

#[derive(Default)]
pub struct Ink {
    ids: HashSet<u64>,
    unsaved: Vec<u64>,
}

impl Ink {
    /// The strokes on a page that were never seen before. None if the page makes no sense.
    pub fn fresh(&mut self, xml: &str) -> Option<Vec<Stroke>> {
        let doc = Document::parse(xml).ok()?;
        let mut out = Vec::new();
        for n in doc.descendants().filter(|n| n.tag_name().name() == "InkDrawing") {
            let (Some(id), Some(when)) = (n.attribute("objectID"), n.attribute("lastModifiedTime")) else { continue };
            let Ok(at) = DateTime::parse_from_rfc3339(when) else { continue };
            if !self.is_new(id) {
                continue;
            }
            let size = n.children().find(|c| c.tag_name().name() == "Size");
            let side = |k| size.and_then(|s| s.attribute(k)?.parse::<f64>().ok()).unwrap_or(0.0);
            out.push(Stroke { at: at.timestamp_millis(), metres: side("width").hypot(side("height")) / 72.0 * 0.0254 * CURVE });
        }
        Some(out)
    }
    pub fn is_new(&mut self, id: &str) -> bool {
        let h = hash(id.as_bytes());
        let new = self.ids.insert(h);
        if new {
            self.unsaved.push(h);
        }
        new
    }
    pub fn len(&self) -> u64 {
        self.ids.len() as u64
    }
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
    pub fn load(path: &Path, count: u64) -> Self {
        let bytes = fs::read(path).unwrap_or_default();
        let ids = bytes.chunks_exact(8).take(count as usize).map(|b| u64::from_le_bytes(b.try_into().unwrap())).collect();
        Ink { ids, unsaved: Vec::new() }
    }
    /// Append the new ids after the `known` ones already in the file.
    pub fn save(&mut self, path: &Path, known: u64) -> io::Result<()> {
        if self.unsaved.is_empty() {
            return Ok(());
        }
        let mut f = fs::OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
        f.set_len(known * 8)?;
        f.seek(SeekFrom::End(0))?;
        f.write_all(&self.unsaved.iter().flat_map(|h| h.to_le_bytes()).collect::<Vec<_>>())?;
        self.unsaved.clear();
        Ok(())
    }
}

/// FNV-1a. These are stored, so the function must never change.
pub fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(strokes: &[(&str, &str)]) -> String {
        let ink: String = strokes
            .iter()
            .map(|(id, t)| format!(r#"<one:InkDrawing lastModifiedTime="{t}" objectID="{id}"><one:Position x="1" y="1" z="0"/><one:Size width="72.0" height="0.0"/></one:InkDrawing>"#))
            .collect();
        format!(r#"<?xml version="1.0"?><one:Page xmlns:one="http://schemas.microsoft.com/office/onenote/2013/onenote" ID="p">{ink}</one:Page>"#)
    }

    #[test]
    fn each_stroke_counts_once_even_if_moved_later() {
        let mut ink = Ink::default();
        let first = ink.fresh(&page(&[("a", "2026-12-23T10:00:00.000Z"), ("b", "2026-12-23T10:04:00.000Z")])).unwrap();
        assert_eq!(first.len(), 2);
        assert_eq!(first[1].at - first[0].at, 240_000);
        assert!((first[0].metres - 0.0254 * CURVE).abs() < 1e-9);
        // "a" was erased, "b" was moved (new time, same id), "c" is new
        let later = ink.fresh(&page(&[("b", "2026-12-24T09:00:00.000Z"), ("c", "2026-12-24T09:01:00.000Z")])).unwrap();
        assert_eq!(later.len(), 1);
    }

    #[test]
    fn deleted_pages_are_skipped_and_nonsense_is_not_zero() {
        let xml = r#"<n xmlns:one="x"><one:Page ID="a" lastModifiedTime="t"/><one:Page ID="bin" isInRecycleBin="true" lastModifiedTime="t"/></n>"#;
        assert_eq!(pages(xml).unwrap().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["a"]);
        assert!(pages("<oops").is_none() && Ink::default().fresh("").is_none());
    }

    #[test]
    fn the_stored_hash_never_changes() {
        assert_eq!(hash(b""), 0xcbf29ce484222325);
        assert_eq!(hash(b"a"), 0xaf63dc4c8601ec8c);
    }
}
