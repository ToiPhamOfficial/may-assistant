//! Micro và loa qua WASAPI. Windows tự đổi tần số lấy mẫu nên phía mình luôn làm việc với một kênh 16 bit.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::Interface;

const FLAGS: u32 =
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

fn mono(rate: u32) -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: rate,
        nAvgBytesPerSec: rate * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    }
}

struct Event(HANDLE);
impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn client(flow: EDataFlow, rate: u32, ms: i64) -> windows::core::Result<(IAudioClient, Event)> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let c: IAudioClient = e.GetDefaultAudioEndpoint(flow, eConsole)?.Activate(CLSCTX_ALL, None)?;
        if let Ok(c2) = c.cast::<IAudioClient2>() {
            // Báo đây là lời nói để trình điều khiển lọc ồn giúp nếu có.
            let p = AudioClientProperties {
                cbSize: size_of::<AudioClientProperties>() as u32,
                bIsOffload: false.into(),
                eCategory: AudioCategory_Speech,
                Options: AUDCLNT_STREAMOPTIONS_NONE,
            };
            let _ = c2.SetClientProperties(&p);
        }
        c.Initialize(AUDCLNT_SHAREMODE_SHARED, FLAGS, ms * 10_000, 0, &mono(rate), None)?;
        let ev = Event(CreateEventW(None, false, false, None)?);
        c.SetEventHandle(ev.0)?;
        Ok((c, ev))
    }
}

/// Micro đang mở. Bỏ đi là tắt micro.
pub struct Mic {
    stop: Arc<AtomicBool>,
    th: Option<JoinHandle<()>>,
}

impl Mic {
    /// `on` nhận từng mẩu PCM 16 kHz. Chỉ trả về khi micro đã chạy thật hoặc đã hỏng.
    pub fn open(mut on: impl FnMut(&[i16]) + Send + 'static) -> Result<Mic, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let s = stop.clone();
        let th = std::thread::Builder::new()
            .name("micro".into())
            .stack_size(512 * 1024)
            .spawn(move || {
                crate::com();
                let mut run = || -> windows::core::Result<()> {
                    let (c, ev) = client(eCapture, 16_000, 100)?;
                    unsafe {
                        let cap: IAudioCaptureClient = c.GetService()?;
                        c.Start()?;
                        let _ = tx.send(Ok(()));
                        let mut quiet = vec![];
                        while !s.load(Ordering::Relaxed) {
                            WaitForSingleObject(ev.0, 200);
                            while cap.GetNextPacketSize()? > 0 {
                                let (mut p, mut n, mut f) = (std::ptr::null_mut(), 0, 0);
                                cap.GetBuffer(&mut p, &mut n, &mut f, None, None)?;
                                if f & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() {
                                    quiet.resize(n as usize, 0);
                                    on(&quiet);
                                } else {
                                    on(std::slice::from_raw_parts(p.cast::<i16>(), n as usize));
                                }
                                cap.ReleaseBuffer(n)?;
                            }
                        }
                        c.Stop()
                    }
                };
                if let Err(e) = run() {
                    let _ = tx.send(Err(mic_error(&e)));
                }
            })
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(4)).unwrap_or_else(|_| Err("Micro không phản hồi.".into()))?;
        Ok(Mic { stop, th: Some(th) })
    }

    /// Micro còn chạy không. Rút dây hay tắt tai nghe là hỏng ngay.
    pub fn alive(&self) -> bool {
        self.th.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.th.take()
            && t.thread().id() != std::thread::current().id()
        {
            let _ = t.join();
        }
    }
}

fn mic_error(e: &windows::core::Error) -> String {
    match e.code().0 as u32 {
        0x8007_0005 => {
            "Windows đang chặn micro. Bạn mở Cài đặt, Quyền riêng tư, Micro rồi bật cho ứng dụng nhé.".into()
        }
        0x8007_0490 => "Máy chưa có micro nào. Bạn cắm micro hoặc gõ chữ giúp mình nhé.".into(),
        c => format!("Không mở được micro (mã {c:08X})."),
    }
}

/// Một lượt nói. Gửi PCM vào, bỏ `tx` đi là hết câu.
pub struct Voice {
    pub tx: Sender<Vec<i16>>,
    pub ctl: Arc<VoiceCtl>,
}

#[derive(Default)]
pub struct VoiceCtl {
    stop: AtomicBool,
    done: AtomicBool,
    level: AtomicU32,
}

impl VoiceCtl {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
    pub fn done(&self) -> bool {
        self.done.load(Ordering::Relaxed)
    }
    /// Độ to của đoạn đang phát, 0 đến 1, để bé Mây mấp máy môi.
    pub fn level(&self) -> f32 {
        (self.rms() * 5.0).min(1.0)
    }
    /// Độ to thật của đoạn đang phát, 0 đến 1. Micro dùng số này để nhận ra tiếng vọng của Mây.
    pub fn rms(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
}

impl Voice {
    pub fn start(rate: u32) -> Voice {
        let (tx, rx) = channel::<Vec<i16>>();
        let ctl = Arc::new(VoiceCtl::default());
        let c = ctl.clone();
        let _ = std::thread::Builder::new().name("loa".into()).stack_size(512 * 1024).spawn(move || {
            crate::com();
            if let Err(e) = play(rate, rx, &c) {
                may_core::log::write(|| format!("loa: {e}"));
            }
            c.level.store(0, Ordering::Relaxed);
            c.done.store(true, Ordering::Relaxed);
        });
        Voice { tx, ctl }
    }
}

fn play(rate: u32, rx: Receiver<Vec<i16>>, ctl: &VoiceCtl) -> windows::core::Result<()> {
    // Đợi có tiếng rồi mới mở loa.
    let mut buf: std::collections::VecDeque<i16> = Default::default();
    let mut open = true;
    match rx.recv() {
        Ok(p) => buf.extend(p),
        Err(_) => return Ok(()),
    }
    let (c, ev) = client(eRender, rate, 120)?;
    unsafe {
        let out: IAudioRenderClient = c.GetService()?;
        let size = c.GetBufferSize()?;
        let mut started = false;
        while !ctl.stop.load(Ordering::Relaxed) {
            loop {
                match rx.try_recv() {
                    Ok(p) => buf.extend(p),
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        open = false;
                        break;
                    }
                    Err(_) => break,
                }
            }
            // Mạng chậm: gom ít nhất 80 ms rồi phát để khỏi giật.
            if !started && open && buf.len() < rate as usize * 80 / 1000 {
                match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(p) => buf.extend(p),
                    Err(RecvTimeoutError::Disconnected) => open = false,
                    Err(_) => {}
                }
                continue;
            }
            let pad = c.GetCurrentPadding()?;
            if buf.is_empty() && !open && pad == 0 {
                break;
            }
            let n = (size - pad).min(buf.len() as u32);
            if n > 0 {
                let p = out.GetBuffer(n)?.cast::<i16>();
                let mut sum = 0.0;
                for i in 0..n as usize {
                    let s = buf.pop_front().unwrap_or(0);
                    sum += (s as f32 / 32768.0).powi(2);
                    *p.add(i) = s;
                }
                out.ReleaseBuffer(n, 0)?;
                ctl.level.store((sum / n as f32).sqrt().to_bits(), Ordering::Relaxed);
            } else {
                ctl.level.store(0, Ordering::Relaxed);
            }
            if !started {
                c.Start()?;
                started = true;
            }
            if WaitForSingleObject(ev.0, 30) != WAIT_OBJECT_0 && buf.is_empty() && !open && c.GetCurrentPadding()? == 0
            {
                break;
            }
        }
        c.Stop()
    }
}

/// Giọng có sẵn của Windows, dùng khi hết lượt giọng Gemini. Không có giọng Việt thì trả về None.
pub fn local_speech(text: &str) -> Option<(u32, Vec<i16>)> {
    use windows::Media::SpeechSynthesis::SpeechSynthesizer;
    use windows::Storage::Streams::DataReader;
    crate::com();
    let run = || -> windows::core::Result<Option<Vec<u8>>> {
        let voices = SpeechSynthesizer::AllVoices()?;
        let Some(v) = voices.into_iter().find(|v| v.Language().is_ok_and(|l| l.to_string_lossy().starts_with("vi")))
        else {
            return Ok(None);
        };
        let s = SpeechSynthesizer::new()?;
        s.SetVoice(&v)?;
        let st = s.SynthesizeTextToStreamAsync(&text.into())?.join()?;
        let n = st.Size()? as u32;
        let r = DataReader::CreateDataReader(&st.GetInputStreamAt(0)?)?;
        r.LoadAsync(n)?.join()?;
        let mut b = vec![0; n as usize];
        r.ReadBytes(&mut b)?;
        Ok(Some(b))
    };
    let b = run().ok()??;
    let rate = u32::from_le_bytes(b.get(24..28)?.try_into().ok()?);
    let at = b.windows(4).position(|w| w == b"data")? + 8;
    Some((rate, b.get(at..)?.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect()))
}
