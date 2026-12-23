//! Draws the cat's room into preview/*.png.
use mini_teacher::{art::*, scene::*, store::{Bucket, Day}, ui::{self, Facts, Page, Ui}};
use std::{fs, io::BufWriter};

fn save(name: &str, tiles: &[Canvas], cols: i32, scale: i32) {
    let (w, h) = (tiles[0].w + 4, tiles[0].h + 4);
    let rows = tiles.len().div_ceil(cols as usize) as i32;
    let (pw, ph) = (w * scale * cols, h * scale * rows);
    let mut buf = vec![0u8; (pw * ph) as usize];
    for y in 0..ph {
        for x in 0..pw {
            let (x1, y1) = (x / scale, y / scale);
            let inside = x1 % w < w - 4 && y1 % h < h - 4;
            let c = tiles.get((y1 / h * cols + x1 / w) as usize).filter(|_| inside).map(|t| t.get(x1 % w, y1 % h));
            buf[(y * pw + x) as usize] = match c { Some(BLACK) => 30, Some(_) => 236, None => 120 };
        }
    }
    fs::create_dir_all("preview").unwrap();
    let f = BufWriter::new(fs::File::create(format!("preview/{name}.png")).unwrap());
    let mut e = png::Encoder::new(f, pw as u32, ph as u32);
    e.set_color(png::ColorType::Grayscale);
    e.write_header().unwrap().write_image_data(&buf).unwrap();
}

fn crop(c: &Canvas, x: i32, y: i32, w: i32, h: i32) -> Canvas {
    let mut out = Canvas::new(w, h);
    for j in 0..h { for i in 0..w { out.set(i, j, c.get(x + i, y + j)); } }
    out
}

fn main() {
    let day = World { focus: Focus::Nothing, idle: 5.0, hour: 12, winter: true, paused: false, small: false };
    let shot = |act: Act, more: u32, w: World| {
        let mut s = Scene::default();
        for _ in 0..more { s.step(&w); }
        s.play(act, 20);
        s.draw(&w)
    };
    let night = World { hour: 22, ..day };
    save("room", &[crop(&shot(Act::Type, 3, day), 0, 60, 200, 68), crop(&shot(Act::Write, 9, night), 0, 60, 200, 68)], 1, 4);
    let acts = [Act::Type, Act::Think, Act::Write, Act::Ponder, Act::Sip, Act::Read, Act::Groom, Act::Stretch, Act::Gaze, Act::Cheer, Act::Love, Act::Doze];
    save("acts", &acts.map(|a| crop(&shot(a, 16, day), 26, 60, 112, 68)), 4, 3);
    let away = World { idle: 999.0, ..day };
    let mut s = Scene::default();
    let mut walk = Vec::new();
    for i in 0..90 { s.step(&away); if [8, 10, 12, 14, 80].contains(&i) { walk.push(crop(&s.draw(&away), 90, 60, 110, 68)); } }
    let back = World { focus: Focus::Code, idle: 0.0, ..day };
    for _ in 0..8 { s.step(&back); }
    walk.push(crop(&s.draw(&back), 90, 60, 110, 68));
    save("walk", &walk, 3, 3);

    let bucket = |i: usize| Bucket { label: format!("Tue {} Dec", i + 10), day: Day { lines: [0, 42, 0, 118, 64, 0, 0, 30, 0, 142, 0, 77, 1, 12][i], scribbles: [0, 0, 2572, 0, 0, 0, 3927, 0, 1300, 0, 0, 2529, 0, 640][i], metres: 49.0, pasted: 0 } };
    let menu = ["My teaching", "Colours: paper", "Size: medium", "Stay on top: yes", "Hide when sharing: no", "Start with Windows: no", "Quit"];
    let facts = Facts {
        today: Day { lines: 142, scribbles: 2540, ..Day::default() }, total: Day { lines: 12204, scribbles: 185_301, metres: 7240.0, pasted: 0 },
        status: "main.cpp +12".into(), buckets: (0..14).map(bucket).collect(), since: "Counting since 23 November 2023".into(),
        menu: menu.iter().map(|m| (m.to_string(), ui::Act::Quit)).collect(),
    };
    let card = |page, hot, column, w: World, bubble: bool| {
        let mut s = Scene::default();
        for _ in 0..20 { s.step(&w); }
        if bubble { s.say("150 lines! Purrfect.", 9); s.cheer(); s.step(&w); }
        Ui { page, weekly: false, hot, column }.draw(&facts, &s, &w)
    };
    let code = World { focus: Focus::Code, idle: 0.0, ..day };
    let maths = World { focus: Focus::Maths, hour: 21, ..code };
    save("card", &[card(Page::Room, None, None, code, false), card(Page::Room, Some(1), None, maths, false), card(Page::Room, None, None, code, true), card(Page::Menu, Some(3), None, code, false), card(Page::Days, None, None, code, false), card(Page::Days, None, Some(8), code, false)], 2, 3);
    save("small", &[card(Page::Small, None, None, code, false), card(Page::Small, Some(0), None, code, true)], 2, 4);
}
