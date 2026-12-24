//! Thanh lệnh của Mây. Không biết gì về Windows: nhận sự kiện, trả về việc cần làm.

use crate::bot::{self, Face, Mood};
use crate::canvas::{Align, Canvas, R, r};
use crate::field::Field;
use crate::font::Weight;
use crate::icons::{self, Icon};
use crate::theme::Theme;
use crate::widgets::{Hits, Id, Pen, Slide};

pub const W: f32 = 520.0;
/// Lề quanh thanh để chứa bóng đổ và phần đầu của Mây nhô lên.
const M: f32 = 26.0;
const BAR: R = r(M, 28.0, W - M * 2.0, 60.0);
/// Tâm của Mây trong cửa sổ, cũng là điểm neo khi thu nhỏ hay mở ra.
pub const BOT: (f32, f32) = (M + 42.0, 50.0);
const BOT_SIZE: f32 = 78.0;
pub const SMALL: (f32, f32) = (BOT.0 * 2.0, 104.0);

pub const TIPS: [&str; 3] = ["Mở YouTube tìm nhạc chill", "Dạy mình chụp màn hình", "Giảm âm lượng còn 30%"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Ready,
    Listening,
    Thinking,
    Working,
    Asking,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub text: String,
    pub done: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Said {
    pub text: String,
    pub ok: bool,
}

#[derive(Clone, Debug)]
pub struct AskCard {
    pub text: String,
    /// Việc nghiêm trọng thì không có phím tắt đồng ý mặc định.
    pub grave: bool,
}

#[derive(Default)]
pub struct Panel {
    pub phase: Phase,
    pub input: Field,
    pub mic: bool,
    pub level: f32,
    pub heard: String,
    pub steps: Vec<Step>,
    pub said: Option<Said>,
    pub ask: Option<AskCard>,
    pub speaking: bool,
    /// Bạn đang tự dùng chuột phím nên Mây tạm đứng chờ.
    pub yielding: bool,
    pub tips: bool,
    pub look: (f32, f32),
    pub hover: Option<Id>,
    pub hits: Hits,
    /// 1 là mở hết, 0 là chỉ còn bé Mây.
    pub open: Slide,
    card: Slide,
    shown_level: f32,
    pub t: f32,
    /// Lúc cuối cùng có gì đó xảy ra, để biết khi nào thu nhỏ và khi nào ngủ.
    pub last: f32,
    pub sleepy: bool,
}

impl Panel {
    pub fn new() -> Panel {
        Panel { input: Field::new("", 600), tips: true, ..Default::default() }
    }

    pub fn mood(&self) -> Mood {
        if self.yielding {
            return Mood::Ask;
        }
        match self.phase {
            Phase::Listening => Mood::Listen,
            Phase::Thinking => Mood::Think,
            Phase::Working => Mood::Work,
            Phase::Asking => Mood::Ask,
            Phase::Ready if self.speaking => Mood::Talk,
            Phase::Ready => match &self.said {
                Some(s) if self.t - self.last < 4.0 => {
                    if s.ok {
                        Mood::Happy
                    } else {
                        Mood::Oops
                    }
                }
                _ if self.sleepy && self.open.to == 0.0 => Mood::Sleep,
                _ => Mood::Idle,
            },
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self.phase, Phase::Thinking | Phase::Working | Phase::Asking)
    }

    /// Bắt đầu một yêu cầu mới.
    pub fn begin(&mut self, asked: &str) {
        self.heard = asked.to_string();
        self.steps.clear();
        self.said = None;
        self.ask = None;
        self.tips = false;
        self.phase = Phase::Thinking;
        self.touch();
    }

    pub fn step(&mut self, text: &str) {
        if let Some(s) = self.steps.last_mut() {
            s.done = true;
        }
        self.steps.push(Step { text: text.to_string(), done: false });
        self.phase = Phase::Working;
        self.touch();
    }

    pub fn finish(&mut self, text: &str, ok: bool) {
        for s in &mut self.steps {
            s.done = true;
        }
        self.said = Some(Said { text: text.to_string(), ok });
        self.ask = None;
        self.yielding = false;
        self.phase = Phase::Ready;
        self.touch();
    }

    pub fn touch(&mut self) {
        self.last = self.t;
        self.sleepy = false;
    }

    /// Cho thời gian trôi. Trả về số mili giây nên đợi trước khung hình kế tiếp.
    pub fn tick(&mut self, dt: f32) -> u32 {
        self.t += dt;
        let target = self.level.clamp(0.0, 1.0);
        self.shown_level += (target - self.shown_level) * (1.0 - (-dt * 18.0).exp());
        let moving = self.open.tick(dt, 17.0) | self.card.tick(dt, 19.0);
        let small = self.open.to == 0.0;
        if small && self.t - self.last > 90.0 && self.mood() == Mood::Idle {
            self.sleepy = true;
        }
        match self.mood() {
            _ if moving => 16,
            Mood::Listen | Mood::Talk | Mood::Happy => 28,
            Mood::Think | Mood::Work | Mood::Ask | Mood::Oops => 33,
            Mood::Sleep => 200,
            // Không ai đụng tới thì chỉ nhấp nhô rất khẽ, vẽ thưa cho đỡ tốn pin. Riêng lúc chớp mắt phải vẽ dày.
            Mood::Idle if small && self.t - self.last > 3.0 => {
                if [0.0, 0.1, 0.2].iter().any(|d| bot::blink(self.t + d) > 0.0) { 45 } else { 200 }
            }
            Mood::Idle if small => 90,
            Mood::Idle => 50,
        }
    }

    /// Chiều cao thẻ nội dung khi mở hết, 0 nếu không có gì để hiện.
    fn card_height(&self, c: &mut Canvas) -> f32 {
        let w = BAR.w - 40.0;
        let mut h = 0.0;
        if !self.heard.is_empty() {
            h += c.wrap(&self.heard, 13.0, Weight::Regular, w - 34.0, 2).len() as f32 * 19.0 + 8.0;
        }
        h += self.steps.len().min(3) as f32 * 25.0;
        if let Some(s) = &self.said {
            h += c.wrap(&s.text, 15.5, Weight::Regular, w, 9).len() as f32 * 23.5
                + if self.steps.is_empty() { 0.0 } else { 6.0 };
        }
        if let Some(a) = &self.ask {
            h += c.wrap(&a.text, 16.0, Weight::Bold, w, 5).len() as f32 * 24.0 + 60.0;
        }
        if self.tips && h == 0.0 && self.phase == Phase::Ready {
            h += 26.0 + TIPS.len() as f32 * 40.0;
        }
        if h > 0.0 { h + 32.0 } else { 0.0 }
    }

    /// Kích thước cửa sổ hiện tại.
    pub fn size(&mut self, c: &mut Canvas) -> (f32, f32) {
        self.card.to = self.card_height(c);
        let o = self.open.v;
        let full = BAR.bottom() + 24.0 + if self.card.v > 1.0 { self.card.v + 10.0 } else { 0.0 };
        let w = SMALL.0 + (W - SMALL.0) * o;
        (w, SMALL.1 + (full - SMALL.1).max(0.0) * o)
    }

    /// Khi đang mở mà cỡ thẻ nhảy lần đầu thì khỏi trượt từ 0.
    pub fn settle(&mut self) {
        self.open.v = self.open.to;
        self.card.v = self.card.to;
    }

    pub fn draw(&mut self, c: &mut Canvas, th: Theme) {
        let mut hits = std::mem::take(&mut self.hits);
        hits.0.clear();
        let o = self.open.v;
        if o > 0.03 {
            let mut p = Pen { c, th, hits: &mut hits, hover: self.hover, focus: None, t: self.t };
            let w = 60.0 + (BAR.w - 60.0) * o;
            let bar = r(BAR.x, BAR.y, w, BAR.h);
            p.c.alpha = (o * 1.6).min(1.0);
            if self.card.v > 1.0 {
                self.draw_card(&mut p, r(BAR.x, BAR.bottom() + 10.0, w, self.card.v));
            }
            p.c.shadow(bar, 30.0, 20.0, 6.0, th.shadow);
            p.c.rrect(bar, 30.0, th.card);
            if th.dark {
                p.c.border(bar, 30.0, th.line, 1.0);
            }
            if o > 0.6 {
                p.c.alpha = ((o - 0.6) / 0.4).min(1.0);
                self.draw_bar(&mut p, bar);
            }
            p.c.alpha = 1.0;
        }
        let face = Face { mood: self.mood(), look: self.look, level: self.shown_level };
        bot::draw(c, BOT.0, BOT.1, BOT_SIZE, &face, self.t);
        hits.0.push((r(BOT.0 - 34.0, BOT.1 - 32.0, 68.0, 62.0), Id::Bot));
        self.hits = hits;
    }

    fn draw_bar(&mut self, p: &mut Pen, bar: R) {
        let y = bar.cy();
        let th = p.th;
        let mut x = bar.right() - 30.0;
        let left = BOT.0 + 48.0;
        if self.busy() {
            p.icon_button(Id::Stop, Icon::Stop, x, y, 20.0, Some(th.danger));
        } else if self.phase == Phase::Ready && !self.input.is_empty() {
            p.icon_button(Id::Send, Icon::Send, x, y, 20.0, Some(th.accent));
        } else {
            let on = self.phase == Phase::Listening;
            p.icon_button(Id::Mic, Icon::Mic, x, y, 20.0, on.then_some(th.accent));
        }
        x -= 41.0;
        if !self.busy() {
            p.icon_button(Id::Gear, Icon::Gear, x, y, 18.0, None);
            x -= 24.0;
        }
        let area = r(left, bar.y + 8.0, x - left + 14.0, bar.h - 16.0);
        match self.phase {
            Phase::Ready => {
                let b = r(area.x, area.y, area.w - 8.0, area.h);
                p.field(Id::Input, &mut self.input, b, 15.5, "Bảo Mây làm gì đó…", false);
            }
            Phase::Listening => {
                p.c.text("Mây đang nghe…", area.x, y - 11.5, 15.5, Weight::Bold, th.ink, Align::Left, None);
                let x0 = area.x + p.c.text_width("Mây đang nghe…", 15.5, Weight::Bold) + 16.0;
                let n = ((area.right() - 14.0 - x0) / 7.0) as i32;
                for i in 0..n {
                    let k = i as f32;
                    let wave =
                        ((self.t * 9.0 + k * 0.8).sin() * 0.5 + 0.5) * ((self.t * 5.3 - k * 1.7).sin() * 0.3 + 0.7);
                    let h = 4.0 + wave * self.shown_level * 30.0;
                    p.c.rrect(r(x0 + k * 7.0, y - h / 2.0, 3.6, h), 1.8, th.accent.a(0.9));
                }
            }
            _ => {
                let s = match self.phase {
                    _ if self.yielding => "Bạn đang dùng chuột, Mây chờ chút nhé",
                    Phase::Asking => "Mây cần bạn đồng ý",
                    Phase::Working => self.steps.last().map(|s| s.text.as_str()).unwrap_or("Mây đang làm…"),
                    _ => "Mây đang xem màn hình…",
                };
                let lines = p.c.wrap(s, 15.0, Weight::Bold, area.w - 4.0, 1);
                p.c.text(&lines[0], area.x, area.y + 3.0, 15.0, Weight::Bold, th.ink, Align::Left, None);
                p.c.text(
                    "Nhấn Esc hai lần để dừng",
                    area.x,
                    area.y + 24.0,
                    12.0,
                    Weight::Regular,
                    th.dim,
                    Align::Left,
                    None,
                );
            }
        }
    }

    fn draw_card(&mut self, p: &mut Pen, b: R) {
        let th = p.th;
        // Mũi bong bóng chỉ lên Mây để thấy là Mây đang nói.
        p.c.shadow(b, 22.0, 20.0, 6.0, th.shadow);
        p.c.rrect(b, 22.0, th.card);
        if th.dark {
            p.c.border(b, 22.0, th.line, 1.0);
        }
        if self.card.v < self.card.to * 0.6 {
            return;
        }
        let (x, w) = (b.x + 20.0, b.w - 40.0);
        let mut y = b.y + 16.0;
        let dismissible = self.phase == Phase::Ready;
        if dismissible {
            p.icon_button(Id::Dismiss, Icon::Close, b.right() - 22.0, b.y + 22.0, 12.0, None);
        }
        if !self.heard.is_empty() {
            for l in p.c.wrap(&self.heard, 13.0, Weight::Regular, w - 34.0, 2) {
                p.label(&l, x, y, 13.0, false, true);
                y += 19.0;
            }
            y += 8.0;
        }
        let from = self.steps.len().saturating_sub(3);
        for s in &self.steps[from..] {
            if s.done {
                icons::draw(p.c, Icon::Check, x + 7.0, y + 10.0, 14.0, th.good);
            } else {
                spinner(p, x + 7.0, y + 10.0, 6.0);
            }
            let l = p.c.wrap(&s.text, 14.0, Weight::Regular, w - 26.0, 1);
            p.label(&l[0], x + 24.0, y, 14.0, false, s.done);
            y += 25.0;
        }
        if let Some(s) = &self.said {
            if !self.steps.is_empty() {
                y += 6.0;
            }
            for l in p.c.wrap(&s.text, 15.5, Weight::Regular, w, 9) {
                p.label(&l, x, y, 15.5, false, false);
                y += 23.5;
            }
        }
        if let Some(a) = &self.ask {
            for l in p.c.wrap(&a.text, 16.0, Weight::Bold, w, 5) {
                p.label(&l, x, y, 16.0, true, false);
                y += 24.0;
            }
            y += 16.0;
            let (yes, no) = if a.grave { ("Có, cứ làm", "Không") } else { ("Cho phép", "Không") };
            let bw = p.button_w(yes);
            p.button(Id::Yes, yes, r(x, y, bw, 38.0), true);
            let nw = p.button_w(no);
            p.button(Id::No, no, r(x + bw + 10.0, y, nw, 38.0), false);
            let hint = if a.grave { "Phím: Ctrl + Enter hoặc Esc" } else { "Phím: Enter hoặc Esc" };
            p.label(hint, x + bw + nw + 24.0, y + 10.5, 12.5, false, true);
        }
        if self.tips
            && self.heard.is_empty()
            && self.steps.is_empty()
            && self.said.is_none()
            && self.phase == Phase::Ready
        {
            p.label("Thử bảo mình:", x, y, 13.0, false, true);
            y += 28.0;
            for (i, s) in TIPS.iter().enumerate() {
                let id = Id::Tip(i as u8);
                let tw = p.c.text_width(s, 14.0, Weight::Regular) + 30.0;
                let cell = r(x - 2.0, y, tw, 32.0);
                let bg = if p.hot(id) { th.hover } else { th.soft };
                p.c.rrect(cell, 16.0, bg);
                p.label(s, x + 13.0, y + 6.0, 14.0, false, false);
                p.hits.0.push((cell, id));
                y += 40.0;
            }
        }
    }
}

fn spinner(p: &mut Pen, x: f32, y: f32, rad: f32) {
    p.c.ring(x, y, rad, p.th.line, 2.2);
    let a = p.t * 7.0;
    let pts: Vec<(f32, f32)> =
        (0..9).map(|i| a + i as f32 * 0.22).map(|a| (x + a.cos() * rad, y + a.sin() * rad)).collect();
    p.c.line(&pts, p.th.accent, 2.2);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::Fonts;
    use crate::theme::LIGHT;

    fn render(p: &mut Panel) -> (f32, f32) {
        let mut f = Fonts::default();
        let mut c = Canvas::new(10.0, 10.0, 1.0, &mut f);
        p.size(&mut c);
        p.settle();
        let (w, h) = p.size(&mut c);
        let mut c = Canvas::new(w, h, 1.0, &mut f);
        p.draw(&mut c, LIGHT);
        for (b, id) in &p.hits.0 {
            assert!(b.x >= 0.0 && b.y >= 0.0 && b.right() <= w && b.bottom() <= h, "{id:?} nằm ngoài cửa sổ {b:?}");
        }
        (w, h)
    }

    #[test]
    fn thu_nho_chi_con_may() {
        let mut p = Panel::new();
        assert_eq!(render(&mut p), SMALL);
        assert_eq!(p.hits.at(BOT.0, BOT.1), Some(Id::Bot));
        assert_eq!(p.hits.0.len(), 1);
    }

    #[test]
    fn vong_doi_mot_yeu_cau() {
        let mut p = Panel::new();
        p.open = Slide::at(1.0);
        render(&mut p);
        assert!(p.hits.rect(Id::Mic).is_some() && p.hits.rect(Id::Tip(0)).is_some());
        p.input.insert("mở notepad");
        render(&mut p);
        assert!(p.hits.rect(Id::Send).is_some() && p.hits.rect(Id::Mic).is_none());
        p.begin("mở notepad");
        assert_eq!(p.mood(), Mood::Think);
        p.step("Mở Notepad");
        p.step("Gõ chữ");
        assert!(p.steps[0].done && !p.steps[1].done);
        render(&mut p);
        assert!(p.hits.rect(Id::Stop).is_some());
        p.phase = Phase::Asking;
        p.ask = Some(AskCard { text: "Mây gửi tin này nhé?".into(), grave: false });
        render(&mut p);
        assert!(p.hits.rect(Id::Yes).is_some() && p.hits.rect(Id::No).is_some());
        p.finish("Xong rồi nhé", true);
        assert_eq!(p.mood(), Mood::Happy);
        render(&mut p);
        for _ in 0..50 {
            p.tick(0.1);
        }
        assert_eq!(p.mood(), Mood::Idle);
    }

    #[test]
    fn ngu_khi_lau_khong_dung() {
        let mut p = Panel::new();
        p.tick(100.0);
        assert_eq!(p.mood(), Mood::Sleep);
        p.touch();
        assert_eq!(p.mood(), Mood::Idle);
    }

    #[test]
    fn chu_rat_dai_khong_tran() {
        let mut p = Panel::new();
        p.open = Slide::at(1.0);
        p.begin(&"dài ".repeat(300));
        for _ in 0..12 {
            p.step(&"bấm nút rất dài ".repeat(20));
        }
        p.finish(&"một câu trả lời rất dài ".repeat(200), false);
        assert!(render(&mut p).1 < 520.0);
    }
}
