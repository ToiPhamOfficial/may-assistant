//! Xuất ảnh mọi trạng thái giao diện để xem bằng mắt: `cargo run -p may-ui --example shots -- thu-muc`.

use may_core::action::Mark;
use may_core::config::Config;
use may_ui::bot::{self, Face, Mood};
use may_ui::canvas::{Canvas, r, rgb};
use may_ui::font::{Fonts, Weight};
use may_ui::panel::*;
use may_ui::prefs::*;
use may_ui::theme::*;
use may_ui::widgets::Slide;

fn save(dir: &str, name: &str, c: Canvas) {
    let (w, h) = (c.px.width(), c.px.height());
    let data: Vec<u8> = c.px.data().as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], 255]).collect();
    let f = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgba);
    e.write_header().unwrap().write_image_data(&data).unwrap();
}

/// Dán một ảnh đã vẽ lên ảnh nền.
fn paste(c: &mut Canvas, top: &Canvas, x: f32, y: f32) {
    c.px.draw_pixmap(
        (x * c.scale) as i32,
        (y * c.scale) as i32,
        top.px.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        tiny_skia::Transform::identity(),
        None,
    );
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or("anh".into());
    std::fs::create_dir_all(&dir).unwrap();
    let k = 1.5;
    let (mut f, mut g, mut m) = (Fonts::default(), Fonts::default(), Fonts::default());

    let mut c = Canvas::new(960.0, 420.0, k, &mut f);
    c.rrect(r(0.0, 0.0, 960.0, 420.0), 0.0, rgb(0xE9F0FA));
    let moods = [
        (Mood::Idle, "Nghỉ"),
        (Mood::Listen, "Nghe"),
        (Mood::Think, "Nghĩ"),
        (Mood::Work, "Làm"),
        (Mood::Talk, "Nói"),
        (Mood::Ask, "Hỏi"),
        (Mood::Happy, "Xong"),
        (Mood::Oops, "Trục trặc"),
        (Mood::Sleep, "Ngủ"),
    ];
    for (i, (mood, name)) in moods.iter().enumerate() {
        let (x, y) = (110.0 + (i % 5) as f32 * 185.0, 95.0 + (i / 5) as f32 * 205.0);
        bot::draw(&mut c, x, y, 130.0, &Face { mood: *mood, look: (0.3, 0.2), level: 0.6 }, 3.3);
        c.text(name, x, y + 62.0, 15.0, Weight::Bold, LIGHT.ink, may_ui::canvas::Align::Center, None);
    }
    save(&dir, "may", c);

    for (th, tag) in [(LIGHT, "sang"), (DARK, "toi")] {
        let mut all = vec![];
        let base = || {
            let mut p = Panel::new();
            p.open = Slide::at(1.0);
            p.t = 3.2;
            p
        };
        let mut p = base();
        p.open = Slide::at(0.0);
        all.push(p);
        all.push(base());
        let mut p = base();
        p.tips = false;
        p.phase = Phase::Listening;
        p.level = 0.8;
        all.push(p);
        let mut p = base();
        p.begin("Nhắn vào nhóm lớp là mai mình đến muộn 10 phút");
        p.step("Mở nhóm Lớp 12A3");
        p.step("Gõ “Mai mình đến muộn 10 phút nhé”");
        all.push(p);
        let mut p = base();
        p.begin("Nhắn vào nhóm lớp là mai mình đến muộn 10 phút");
        p.step("Gõ “Mai mình đến muộn 10 phút nhé”");
        p.phase = Phase::Asking;
        p.ask = Some(AskCard {
            text: "Mây gửi tin “Mai mình đến muộn 10 phút nhé” vào nhóm Lớp 12A3 nhé?".into(),
            grave: false,
        });
        all.push(p);
        let mut p = base();
        p.begin("Số điện thoại của quán này là gì?");
        p.step("Cuộn xuống");
        p.finish("Số điện thoại của quán là 0238 123 456. Quán mở cửa từ 10 giờ sáng đến 9 giờ tối, bạn muốn mình ghi lại không?", true);
        p.input.insert("Ghi vào Notepad giúp mình");
        p.input.focus = true;
        p.input.select_all();
        all.push(p);
        let mut c = Canvas::new(1120.0, 760.0, k, &mut f);
        c.rrect(r(0.0, 0.0, 1120.0, 760.0), 0.0, if th.dark { rgb(0x3A4B6B) } else { rgb(0xB9CBE4) });
        let (mut x, mut y) = (15.0, 5.0);
        for mut p in all {
            let mut probe = Canvas::new(1.0, 1.0, k, &mut g);
            for _ in 0..20 {
                p.size(&mut probe);
                p.tick(0.02);
            }
            p.size(&mut probe);
            p.settle();
            let (w, h) = p.size(&mut probe);
            let mut top = Canvas::new(w, h, k, &mut m);
            p.draw(&mut top, th);
            if y + h > 760.0 {
                (x, y) = (570.0, 5.0);
            }
            paste(&mut c, &top, x, y);
            y += h + 2.0;
        }
        save(&dir, &format!("thanh-{tag}"), c);

        for (welcome, name) in [(true, "chao"), (false, "cai-dat")] {
            let mut p = Prefs::new(Config::default(), welcome);
            p.t = 3.2;
            let (w, h) = p.size();
            let mut c = Canvas::new(w, h, k, &mut f);
            c.rrect(r(0.0, 0.0, w, h), 0.0, if th.dark { rgb(0x3A4B6B) } else { rgb(0xB9CBE4) });
            p.draw(&mut c, th);
            save(&dir, &format!("{name}-{tag}"), c);
        }
    }

    let mut c = Canvas::new(900.0, 240.0, k, &mut f);
    c.rrect(r(0.0, 0.0, 900.0, 240.0), 0.0, rgb(0xF7F7F7));
    let mut x = 10.0;
    for (mark, s) in [
        (Mark::Circle, "Bấm vào đây để chọn vùng chụp"),
        (Mark::Arrow, "Nút này là Lưu"),
        (Mark::Note, "Bước 2: kéo chuột chọn vùng bạn muốn chụp rồi thả ra"),
    ] {
        let mut probe = Canvas::new(1.0, 1.0, k, &mut g);
        let l = may_ui::marks::layout(&mut probe, mark, s, Default::default());
        let (w, h) = l.size;
        let mut top = Canvas::new(w, h, k, &mut m);
        may_ui::marks::mark(&mut top, mark, &l, 1.0);
        paste(&mut c, &top, x, 20.0);
        x += w + 6.0;
    }
    let mut top = Canvas::new(may_ui::marks::POINTER.0, may_ui::marks::POINTER.1, k, &mut m);
    may_ui::marks::pointer(&mut top, 1.0, 0.4);
    paste(&mut c, &top, x, 60.0);
    save(&dir, "chi-dan", c);
}
