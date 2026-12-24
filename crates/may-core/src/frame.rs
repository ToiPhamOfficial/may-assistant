//! Thu nhỏ ảnh màn hình và nén JPEG trước khi gửi cho AI.

use crate::geom::Thumb;
use fast_image_resize as fir;
use fir::images::{Image, ImageRef};

/// Cạnh ngang của ảnh gửi đi. Đo thật: 1280 đủ để AI bấm trúng nút nhỏ mà vẫn nhẹ.
pub const SEND_W: u32 = 1280;
pub const THUMB_W: u32 = 320;

pub struct Frame {
    pub jpeg: Vec<u8>,
    pub thumb: Thumb,
}

/// `bgra` là điểm ảnh 32-bit liền nhau, `w * h * 4` byte.
pub fn encode(bgra: &[u8], w: u32, h: u32) -> Option<Frame> {
    let sw = SEND_W.min(w);
    let small = resize(bgra, w, h, sw)?;
    let mut jpeg = Vec::with_capacity(96 * 1024);
    jpeg_encoder::Encoder::new(&mut jpeg, 74)
        .encode(&small.0, sw as u16, small.1 as u16, jpeg_encoder::ColorType::Bgra)
        .ok()?;
    Some(Frame { jpeg, thumb: thumb(&small.0, sw, small.1)? })
}

pub fn thumb(bgra: &[u8], w: u32, h: u32) -> Option<Thumb> {
    let tw = THUMB_W.min(w);
    let (px, th) = resize(bgra, w, h, tw)?;
    let gray =
        px.as_chunks::<4>().0.iter().map(|p| ((p[0] as u32 * 29 + p[1] as u32 * 150 + p[2] as u32 * 77) >> 8) as u8);
    Some(Thumb { w: tw as usize, h: th as usize, px: gray.collect() })
}

fn resize(bgra: &[u8], w: u32, h: u32, tw: u32) -> Option<(Vec<u8>, u32)> {
    if w == 0 || h == 0 || bgra.len() < (w * h * 4) as usize {
        return None;
    }
    if tw == w {
        return Some((bgra[..(w * h * 4) as usize].to_vec(), h));
    }
    let th = ((h as u64 * tw as u64 + w as u64 / 2) / w as u64).max(1) as u32;
    let src = ImageRef::new(w, h, bgra, fir::PixelType::U8x4).ok()?;
    let mut dst = Image::new(tw, th, fir::PixelType::U8x4);
    let opt =
        fir::ResizeOptions::new().resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear)).use_alpha(false);
    fir::Resizer::new().resize(&src, &mut dst, &opt).ok()?;
    Some((dst.into_vec(), th))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thu_nho_giu_ti_le() {
        let f = encode(&vec![128; 1920 * 1080 * 4], 1920, 1080).unwrap();
        assert_eq!((f.thumb.w, f.thumb.h), (320, 180));
        assert!(f.thumb.px.iter().all(|p| p.abs_diff(128) <= 1));
        assert_eq!(&f.jpeg[..2], [0xff, 0xd8]);
        assert!(encode(&[0; 10], 1920, 1080).is_none());
    }
}
