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
    /// Hệ số ngưỡng. Tăng lên khi Mây đang nói qua loa để không tự nghe tiếng mình.
    pub guard: f32,
    pub level: f32,
}

const PRE: usize = RATE * 3 / 10;
const PAUSE_FRAMES: u32 = 18; // 360 ms
const END_FRAMES: u32 = 40; // 800 ms
const MIN_VOICED: u32 = 9; // 180 ms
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
            guard: 1.0,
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
        let on_th = (self.noise * 3.0).clamp(220.0, 3000.0) * self.guard;
        let off_th = on_th * 0.6;
        if !self.speech {
            // Nền ồn: hạ nhanh, nâng chậm.
            let k = if rms < self.noise { 0.2 } else { 0.01 };
            self.noise += (rms - self.noise) * k;
            self.pre.extend(f);
            while self.pre.len() > PRE {
                self.pre.pop_front();
            }
            self.loud = if rms > on_th { self.loud + 1 } else { 0 };
            if self.loud >= 3 {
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
        let ev = run(&mut Vad::default(), &[(1000, 50.0), (1000, 5000.0), (1200, 50.0)]);
        assert_eq!(ev, ["start", "pause14", "end14"]);
    }

    #[test]
    fn ngung_mot_nhip_roi_noi_tiep() {
        let ev = run(&mut Vad::default(), &[(500, 50.0), (600, 5000.0), (500, 50.0), (600, 5000.0), (1000, 50.0)]);
        assert_eq!(ev, ["start", "pause10", "resume", "pause21", "end21"]);
    }

    #[test]
    fn bo_qua_tieng_dong_ngan() {
        let ev = run(&mut Vad::default(), &[(500, 50.0), (80, 6000.0), (1200, 50.0)]);
        assert_eq!(ev, ["start", "end0"]);
        assert!(run(&mut Vad::default(), &[(3000, 150.0)]).is_empty());
    }

    #[test]
    fn khong_tu_nghe_tieng_minh() {
        let mut v = Vad { guard: 6.0, ..Default::default() };
        assert!(run(&mut v, &[(500, 50.0), (1000, 1500.0), (500, 50.0)]).is_empty());
    }

    #[test]
    fn dau_tep_wav() {
        let w = wav(&[1, -1], 16000);
        assert_eq!((w.len(), &w[..4], u32::from_le_bytes(w[40..44].try_into().unwrap())), (48, &b"RIFF"[..], 4));
    }
}
