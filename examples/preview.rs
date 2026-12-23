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

const DAY: World = World { focus: Focus::Nothing, idle: 5.0, hour: 12, winter: true, paused: false, small: false };

/// Every `every`th frame after `skip`, side by side.
fn film(name: &str, s: &mut Scene, w: &World, (skip, every, n): (u32, u32, u32), (x, y, wide, tall): (i32, i32, i32, i32), cols: i32) {
    let mut frames = Vec::new();
    for i in 0..skip + every * n {
        s.step(w);
        if i >= skip && (i - skip) % every == 0 { frames.push(crop(&s.draw(w), x, y, wide, tall)); }
    }
    save(name, &frames, cols, if wide < 100 { 5 } else { 3 });
}

fn main() {
    let shot = |act: Act, more: u32, w: World| {
        let mut s = Scene::default();
        for _ in 0..30 { s.step(&w); }
        s.play(act, 999);
        for _ in 0..more { s.step(&World { small: true, ..w }); if s.act != act { s.act = act; } }
        s.draw(&w)
    };
    let code = World { focus: Focus::Code, idle: 0.0, ..DAY };
    let maths = World { focus: Focus::Maths, hour: 21, ..code };
    let night = World { hour: 22, ..DAY };
    let desk = (0, 58, 118, 80);
    save("room", &[crop(&shot(Act::Type, 60, code), 0, 60, 200, 78), crop(&shot(Act::Write, 40, maths), 0, 60, 200, 78)], 1, 4);
    let still = [(Act::Think, 40, DAY), (Act::Sip, 75, DAY), (Act::Read, 88, DAY), (Act::Groom, 30, DAY), (Act::Stretch, 20, DAY), (Act::Gaze, 40, DAY), (Act::Cheer, 25, DAY), (Act::Love, 24, DAY), (Act::Doze, 160, night)];
    save("acts", &still.map(|(a, n, w)| { let (x, y, wide, tall) = desk; crop(&shot(a, n, w), x, y, wide, tall) }), 3, 3);
    let near = [(Act::Type, 40), (Act::Type, 42), (Act::Write, 30), (Act::Think, 40), (Act::Sip, 75), (Act::Read, 60), (Act::Groom, 30), (Act::Stretch, 20), (Act::Gaze, 40), (Act::Cheer, 25), (Act::Cheer, 31), (Act::Love, 24)];
    save("arms", &near.map(|(a, n)| crop(&shot(a, n, DAY), 50, 76, 66, 58)), 4, 6);
    let mut s = Scene::default();
    film("typing", &mut s, &code, (40, 1, 12), (48, 78, 70, 46), 4);
    film("writing", &mut s, &maths, (40, 5, 12), (48, 78, 70, 46), 4);
    let t = std::time::Instant::now();
    for _ in 0..1000 { s.step(&maths); std::hint::black_box(s.draw(&maths)); }
    println!("one frame of the room: {:?}", t.elapsed() / 1000);
    let away = World { idle: 999.0, ..DAY };
    let mut s = Scene::default();
    film("walk-there", &mut s, &away, (0, 3, 12), (70, 60, 130, 78), 3);
    film("walk-back", &mut s, &code, (0, 2, 12), (70, 60, 130, 78), 3);
    let mut s = Scene::default();
    s.play(Act::Sip, 140);
    film("sip", &mut s, &DAY, (0, 4, 12), desk, 4);

    let bucket = |i: usize| Bucket { label: format!("Tue {} Dec", i + 10), day: Day { lines: [0, 42, 0, 118, 64, 0, 0, 30, 0, 142, 0, 77, 1, 12][i], scribbles: [0, 0, 2572, 0, 0, 0, 3927, 0, 1300, 0, 0, 2529, 0, 640][i], metres: 49.0, pasted: 0 } };
    let menu = ["My teaching", "Colours: paper", "Size: medium", "Stay on top: yes", "Hide when sharing: no", "Start with Windows: no", "Quit"];
    let facts = Facts {
        today: Day { lines: 142, scribbles: 2540, ..Day::default() }, total: Day { lines: 12204, scribbles: 185_301, metres: 7240.0, pasted: 0 },
        status: "main.cpp +12".into(), buckets: (0..14).map(bucket).collect(), since: "Since 23 December 2026".into(),
        menu: menu.iter().map(|m| (m.to_string(), ui::Act::Quit)).collect(),
    };
    let card = |page, hot, column, w: World, bubble: bool| {
        let mut s = Scene::default();
        for _ in 0..60 { s.step(&w); }
        if bubble { s.say("150 lines today!", 9); s.cheer(); for _ in 0..12 { s.step(&w); } }
        Ui { page, weekly: false, hot, column }.draw(&facts, &s, &w)
    };
    save("card", &[card(Page::Room, None, None, code, false), card(Page::Room, Some(1), None, maths, false), card(Page::Room, None, None, code, true), card(Page::Menu, Some(3), None, code, false), card(Page::Days, None, None, code, false), card(Page::Days, None, Some(8), code, false)], 2, 3);
    save("small", &[card(Page::Small, None, None, code, false), card(Page::Small, Some(0), None, code, true)], 2, 4);
}
