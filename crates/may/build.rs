//! Nhúng tệp kê khai (DPI, UTF-8) và biểu tượng bé Mây vào May.exe.

use may_ui::bot::{Face, Mood, draw};
use may_ui::canvas::Canvas;
use may_ui::font::Fonts;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    embed_manifest::embed_manifest(embed_manifest::new_manifest("May.Assistant")).expect("tệp kê khai");
    let dir = std::env::var("OUT_DIR").unwrap();
    let ico = format!("{dir}/may.ico");
    std::fs::write(&ico, icon()).unwrap();
    let mut r = winresource::WindowsResource::new();
    r.set_icon(&ico);
    r.set("ProductName", "Mây");
    r.set("FileDescription", "Mây, trợ lý điều khiển máy tính");
    r.set("OriginalFilename", "May.exe");
    r.set("LegalCopyright", "Giấy phép MIT");
    // Khi biên dịch chéo từ Linux có thể thiếu trình tạo tài nguyên. Thiếu biểu tượng vẫn chạy được.
    if let Err(e) = r.compile() {
        println!("cargo::warning=không nhúng được biểu tượng: {e}");
    }
}

fn icon() -> Vec<u8> {
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let mut fonts = Fonts::default();
    let mut images = vec![];
    for s in sizes {
        let k = s as f32;
        let mut c = Canvas::new(k, k, 1.0, &mut fonts);
        draw(&mut c, k * 0.48, k * 0.53, k * 1.02, &Face { mood: Mood::Idle, ..Default::default() }, 0.0);
        // Khung vẽ là BGRA nhân sẵn alpha, PNG cần RGBA thường.
        let px: Vec<u8> =
            c.px.pixels()
                .iter()
                .flat_map(|p| {
                    let p = p.demultiply();
                    [p.blue(), p.green(), p.red(), p.alpha()]
                })
                .collect();
        let mut out = vec![];
        let mut e = png::Encoder::new(&mut out, s, s);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&px).unwrap();
        images.push((s, out));
    }
    let mut ico = vec![0, 0, 1, 0, images.len() as u8, 0];
    let mut at = 6 + 16 * images.len();
    for (s, img) in &images {
        let b = if *s >= 256 { 0 } else { *s as u8 };
        ico.extend([b, b, 0, 0, 1, 0, 32, 0]);
        ico.extend((img.len() as u32).to_le_bytes());
        ico.extend((at as u32).to_le_bytes());
        at += img.len();
    }
    for (_, img) in images {
        ico.extend(img);
    }
    ico
}
