//! Biết khi nào người dùng bắt đầu nói và nói xong, để không phải giữ phím.

pub const RATE: usize = 16_000;
/// Một khung 20 ms.
pub const FRAME: usize = RATE / 50;

#[derive(Clone, Debug, PartialEq)]
pub enum VadEvent {
    Start,
    /// Vừa ngừng một nhịp: có thể gọi AI trước cho nhanh, chưa chắc đã nói xong.
    Pause(Vec<i16>),
    /// Nói tiếp sau nhịp ngừng: bỏ lượt gọi trước.
    Resume,
    /// Nói xong.
    End(Vec<i16>),
}

pub struct Vad {
    noise: f32,
    speech: bool,
    paused: bool,
    loud: u32,
    quiet: u32,
    voiced: u32,
    pre: std::collections::VecDeque<i16>,
    buf: Vec<i16>,
    rest: Vec<i16>,
    /// Độ to (RMS, thang mẫu 16 bit) của tiếng Mây đang phát ra loa, 0 là đang im.
    pub playing: f32,
    /// Đỉnh của `playing` trong khoảng nửa giây vừa rồi, vì tiếng từ loa tới micro trễ một chút.
    played: f32,
    /// Micro nghe tiếng loa to gấp mấy lần lúc phát, ghi theo từng khung. Đeo tai nghe thì gần 0.
    echo: std::collections::VecDeque<f32>,
    pub level: f32,
}

/// Giữ lại nửa giây trước khi nghe thấy tiếng, vì phụ âm đầu thường rất nhỏ.
const PRE: usize = RATE / 2;
const PAUSE_FRAMES: u32 = 18; // 360 ms
/// 1,2 giây. AI được gọi từ nhịp `Pause` và cũng cần chừng đó mới trả lời, nên đợi thêm không làm Mây chậm đi,
/// mà người nói ngập ngừng thì không bị cắt ngang câu.
const END_FRAMES: u32 = 60;
const MIN_VOICED: u32 = 9; // 180 ms
/// Nhớ mức vọng của 3 giây gần nhất lúc Mây nói.
const ECHO_KEEP: usize = 150;
const MAX_LEN: usize = RATE * 30;

impl Default for Vad {
    fn default() -> Self {
        Vad {
            noise: 120.0,
            speech: false,
            paused: false,
            loud: 0,
            quiet: 0,
            voiced: 0,
            pre: Default::default(),
            buf: vec![],
            rest: vec![],
            playing: 0.0,
            played: 0.0,
            echo: Default::default(),
            level: 0.0,
        }
    }
}

impl Vad {
    pub fn push(&mut self, pcm: &[i16], mut on: impl FnMut(VadEvent)) {
        self.rest.extend_from_slice(pcm);
        let mut rest = std::mem::take(&mut self.rest);
        let n = rest.len() / FRAME * FRAME;
        for f in rest[..n].as_chunks::<FRAME>().0 {
            self.frame(f, &mut on);
        }
        rest.drain(..n);
        self.rest = rest;
    }

    fn frame(&mut self, f: &[i16], on: &mut impl FnMut(VadEvent)) {
        let mean = f.iter().map(|s| *s as f32).sum::<f32>() / f.len() as f32;
        let rms = (f.iter().map(|s| (*s as f32 - mean).powi(2)).sum::<f32>() / f.len() as f32).sqrt();
        self.level = (rms / 6000.0).min(1.0);
        self.played = self.playing.max(self.played * 0.96);
        let talking = self.played > 60.0;
        let mut on_th = (self.noise * 3.0).clamp(220.0, 3000.0);
        if talking {
            on_th = on_th.max(self.played * self.echo_peak() * 1.6);
        }
        let off_th = on_th * 0.6;
        if !self.speech {
            if talking {
                if self.played > 300.0 {
                    self.echo.push_back((rms / self.played).min(4.0));
                    if self.echo.len() > ECHO_KEEP {
                        self.echo.pop_front();
                    }
                }
            } else {
                // Nền ồn: hạ nhanh, nâng chậm.
                let k = if rms < self.noise { 0.2 } else { 0.01 };
                self.noise += (rms - self.noise) * k;
            }
            self.pre.extend(f);
            while self.pre.len() > PRE {
                self.pre.pop_front();
            }
            self.loud = match rms > on_th {
                true => self.loud + 1,
                false if talking => self.loud.saturating_sub(1),
                false => 0,
            };
            // Mây đang nói thì phải nghe tiếng người đủ lâu mới coi là chen ngang.
            if self.loud >= if talking { 6 } else { 3 } {
                self.speech = true;
                self.paused = false;
                self.quiet = 0;
                self.voiced = self.loud;
                self.buf = self.pre.drain(..).collect();
                on(VadEvent::Start);
            }
            return;
        }
        self.buf.extend_from_slice(f);
        if rms > off_th {
            self.voiced += 1;
            // Một tiếng động lẻ không tính là nói tiếp.
            self.loud += 1;
            if self.loud >= 2 || !self.paused {
                self.quiet = 0;
                if std::mem::take(&mut self.paused) {
                    on(VadEvent::Resume);
                }
            }
        } else {
            self.loud = 0;
            self.quiet += 1;
        }
        let enough = self.voiced >= MIN_VOICED;
        if self.quiet == PAUSE_FRAMES && enough && !self.paused {
            self.paused = true;
            on(VadEvent::Pause(self.trimmed()));
        }
        if self.quiet >= END_FRAMES || self.buf.len() >= MAX_LEN {
            let out = self.trimmed();
            self.reset();
            // Quá ngắn (gõ bàn, ho) thì coi như chưa nói gì.
            on(VadEvent::End(if enough { out } else { vec![] }));
        }
    }

    /// Mức vọng to nhất gần đây. Bỏ qua 0,4 giây cuối, vì đó có thể là người đang bắt đầu nói chứ không phải vọng.
    fn echo_peak(&self) -> f32 {
        let n = self.echo.len().saturating_sub(20);
        if n < 40 {
            // Chưa biết máy vọng cỡ nào thì cứ coi là vọng rất to.
            return 2.5;
        }
        self.echo.iter().take(n).fold(0.0, |a, b| b.max(a))
    }

    /// Bỏ bớt khoảng lặng ở cuối cho nhẹ.
    fn trimmed(&self) -> Vec<i16> {
        let cut = (self.quiet.saturating_sub(8)) as usize * FRAME;
        self.buf[..self.buf.len().saturating_sub(cut)].to_vec()
    }

    pub fn reset(&mut self) {
        self.speech = false;
        self.paused = false;
        self.loud = 0;
        self.quiet = 0;
        self.voiced = 0;
        self.buf.clear();
        self.pre.clear();
    }

    pub fn speaking(&self) -> bool {
        self.speech
    }
}

/// Kéo giọng nhỏ lên mức dễ nghe. Micro để xa thì AI hay nghe thiếu chữ, dù bộ nhận biết vẫn bắt được tiếng.
pub fn louder(pcm: &[i16]) -> Vec<i16> {
    let mut v: Vec<u16> = pcm.iter().map(|s| s.unsigned_abs()).collect();
    if v.is_empty() {
        return vec![];
    }
    // Bỏ qua vài tiếng lách cách to nhất.
    let k = (v.len() - 1) * 995 / 1000;
    let peak = *v.select_nth_unstable(k).1;
    let gain = (16_000.0 / peak.max(1) as f32).clamp(1.0, 12.0);
    pcm.iter().map(|s| (*s as f32 * gain) as i16).collect()
}

/// Đóng gói WAV 16-bit một kênh.
pub fn wav(pcm: &[i16], rate: u32) -> Vec<u8> {
    let n = (pcm.len() * 2) as u32;
    let mut o = Vec::with_capacity(44 + n as usize);
    o.extend(b"RIFF");
    o.extend((36 + n).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(rate.to_le_bytes());
    o.extend((rate * 2).to_le_bytes());
    o.extend(2u16.to_le_bytes());
    o.extend(16u16.to_le_bytes());
    o.extend(b"data");
    o.extend(n.to_le_bytes());
    pcm.iter().for_each(|s| o.extend(s.to_le_bytes()));
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: usize, amp: f32) -> Vec<i16> {
        (0..RATE * ms / 1000).map(|i| ((i as f32 * 0.2).sin() * amp) as i16).collect()
    }
    fn run(v: &mut Vad, parts: &[(usize, f32)]) -> Vec<String> {
        let mut out = vec![];
        for (ms, amp) in parts {
            // Chia khối lẻ như khi micro đưa về.
            for c in tone(*ms, *amp).chunks(441) {
                v.push(c, |e| {
                    out.push(match e {
                        VadEvent::Start => "start".into(),
                        VadEvent::Pause(b) => format!("pause{}", b.len() * 10 / RATE),
                        VadEvent::Resume => "resume".into(),
                        VadEvent::End(b) => format!("end{}", b.len() * 10 / RATE),
                    })
                });
            }
        }
        out
    }

    #[test]
    fn mot_cau_noi() {
        let ev = run(&mut Vad::default(), &[(1000, 50.0), (1000, 5000.0), (1400, 50.0)]);
        assert_eq!(ev, ["start", "pause16", "end16"]);
    }

    #[test]
    fn ngung_mot_nhip_roi_noi_tiep() {
        let ev = run(&mut Vad::default(), &[(500, 50.0), (600, 5000.0), (1000, 50.0), (600, 5000.0), (1400, 50.0)]);
        assert_eq!(ev, ["start", "pause12", "resume", "pause28", "end28"]);
    }

    #[test]
    fn bo_qua_tieng_dong_ngan() {
        let ev = run(&mut Vad::default(), &[(500, 50.0), (80, 6000.0), (1400, 50.0)]);
        assert_eq!(ev, ["start", "end0"]);
        assert!(run(&mut Vad::default(), &[(3000, 150.0)]).is_empty());
    }

    /// Mây nói 6 giây qua loa, micro nghe lại trễ 160 ms và to gấp `echo` lần. Từ giây thứ 4 người dùng chen vào.
    fn talk(echo: f32, user: f32) -> Vec<(usize, &'static str)> {
        // Giọng nói giả: âm tiết 4 lần mỗi giây, cứ 1,2 giây nghỉ 0,3 giây.
        let amp = |t: f32| {
            if t < 0.0 || t % 1.5 > 1.2 { 0.0 } else { 6000.0 * (t * 4.0 * std::f32::consts::PI).sin().abs() }
        };
        let mut v = Vad::default();
        let mut out = vec![];
        run(&mut v, &[(600, 60.0)]);
        for ms in (0..7000).step_by(10) {
            let t = ms as f32 / 1000.0;
            let play = if t < 6.0 { amp(t) } else { 0.0 };
            let heard = if t - 0.16 < 6.0 { amp(t - 0.16) * echo } else { 0.0 };
            let voice = if t > 4.0 && t < 5.0 { user } else { 0.0 };
            v.playing = play * 0.707;
            let pcm: Vec<i16> = (0..RATE / 100)
                .map(|i| {
                    let k = (ms * RATE / 1000 + i) as f32;
                    ((k * 0.2).sin() * heard + (k * 0.11).sin() * voice + (k * 1.7).sin() * 60.0) as i16
                })
                .collect();
            v.push(&pcm, |e| match e {
                VadEvent::Start => out.push((ms, "start")),
                VadEvent::End(_) => out.push((ms, "end")),
                _ => {}
            });
        }
        out
    }

    #[test]
    fn khong_tu_nghe_tieng_minh() {
        // Từ đeo tai nghe tới loa ngoài mở hết cỡ sát micro.
        for echo in [0.0, 0.05, 0.3, 0.8, 1.5] {
            assert_eq!(talk(echo, 0.0), [], "vọng {echo}");
        }
    }

    #[test]
    fn van_nghe_khi_nguoi_dung_chen_ngang() {
        for (echo, user) in [(0.0, 1500.0), (0.05, 2500.0), (0.3, 9000.0)] {
            let ev = talk(echo, user);
            assert!(ev.first().is_some_and(|e| e.1 == "start" && (4000..4500).contains(&e.0)), "vọng {echo}: {ev:?}");
        }
    }

    #[test]
    fn keo_giong_nho_len() {
        let top = |v: &[i16]| v.iter().map(|s| s.abs()).max().unwrap();
        assert!((15_000..18_000).contains(&top(&louder(&tone(300, 2000.0)))));
        // Rất nhỏ thì cũng chỉ kéo có mức, để không biến tiếng xì thành tiếng gào. Đã to thì để nguyên.
        assert!(top(&louder(&tone(300, 100.0))) <= 1200);
        assert_eq!(louder(&tone(300, 20_000.0)), tone(300, 20_000.0));
        let mut click = tone(300, 1000.0);
        click[5] = 30_000;
        assert!(louder(&click)[1000..].iter().any(|s| *s > 10_000) && louder(&click)[5] == i16::MAX);
        assert!(louder(&[]).is_empty());
    }

    #[test]
    fn dau_tep_wav() {
        let w = wav(&[1, -1], 16000);
        assert_eq!((w.len(), &w[..4], u32::from_le_bytes(w[40..44].try_into().unwrap())), (48, &b"RIFF"[..], 4));
    }
}
