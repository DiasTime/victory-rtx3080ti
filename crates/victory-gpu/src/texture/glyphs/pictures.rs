//! PlayStation button pictures from files on this PC: Steam keeps its
//! controller pictures as PNG files (`controller_base\images\api\knockout`,
//! a white plate with the sign cut out: the look of the title's own button
//! pictures). They are read from there, or from the folder
//! `VICTORY_PS_GLYPHS_DIR` names, when a button is painted; nothing of
//! theirs is part of this program. A sign whose file is not there is drawn
//! by [`super::draw`] instead.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use super::draw::Sign;

/// The folder the pictures are read from, if there is one.
fn folder() -> Option<&'static PathBuf> {
    // Tests draw our own signs, whatever this PC holds.
    if cfg!(test) {
        return None;
    }
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let named = std::env::var_os("VICTORY_PS_GLYPHS_DIR").map(PathBuf::from);
            let steam = std::env::var_os("ProgramFiles(x86)")
                .map(|p| PathBuf::from(p).join(r"Steam\controller_base\images\api\knockout"));
            let found = named.into_iter().chain(steam).find(|d| d.is_dir());
            match &found {
                Some(d) => tracing::info!(folder = %d.display(), "PlayStation button pictures read from"),
                None => tracing::info!("no folder of PlayStation button pictures: ours are drawn"),
            }
            found
        })
        .as_ref()
}

/// The file names (without `_lg.png`) of a sign, the first found used.
fn names(sign: Sign) -> &'static [&'static str] {
    match sign {
        Sign::Cross => &["ps_button_x"],
        Sign::Circle => &["ps_button_circle"],
        Sign::Square => &["ps_button_square"],
        Sign::Triangle => &["ps_button_triangle"],
        Sign::Label("L1") => &["ps5_l1", "ps4_l1"],
        Sign::Label("R1") => &["ps5_r1", "ps4_r1"],
        Sign::Label("L2") => &["ps5_l2", "ps4_l2"],
        Sign::Label("R2") => &["ps5_r2", "ps4_r2"],
        Sign::Label("L3") => &["shared_l3", "ps_l3"],
        Sign::Label("R3") => &["shared_r3", "ps_r3"],
        Sign::Options => &["ps5_button_options", "ps4_button_options"],
        Sign::Create => &["ps5_button_create", "ps4_button_share"],
        Sign::TouchPad => &["ps5_trackpad_click", "ps4_trackpad_click"],
        Sign::Label(_) => &[],
    }
}

/// A picture: 8-bit RGBA rows.
#[derive(Clone)]
pub(crate) struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Picture {
    /// Coverage-weighted RGBA at `(x, y)` of a `size` square the picture
    /// is fitted into (kept in proportion, centred), by area: the texels of
    /// the picture the target texel covers, averaged.
    pub(crate) fn sample(&self, x: usize, y: usize, size: usize) -> [f32; 4] {
        let scale = self.width.max(self.height) as f32 / size as f32;
        let (ox, oy) = (
            (size as f32 * scale - self.width as f32) / 2.0,
            (size as f32 * scale - self.height as f32) / 2.0,
        );
        let (x0, y0) = (x as f32 * scale - ox, y as f32 * scale - oy);
        let (x1, y1) = (x0 + scale, y0 + scale);
        let mut sum = [0f32; 4];
        let (mut sy, ey) = (y0.floor().max(0.0) as usize, (y1.ceil().max(0.0) as usize).min(self.height));
        while sy < ey {
            let wy = (y1.min(sy as f32 + 1.0) - y0.max(sy as f32)).max(0.0);
            let (mut sx, ex) = (x0.floor().max(0.0) as usize, (x1.ceil().max(0.0) as usize).min(self.width));
            while sx < ex {
                let wx = (x1.min(sx as f32 + 1.0) - x0.max(sx as f32)).max(0.0);
                let t = &self.rgba[(sy * self.width + sx) * 4..][..4];
                let w = wx * wy;
                let a = f32::from(t[3]) / 255.0;
                for c in 0..3 {
                    sum[c] += f32::from(t[c]) * a * w;
                }
                sum[3] += a * w;
                sx += 1;
            }
            sy += 1;
        }
        // Texels outside the picture count as transparent.
        let area = scale * scale;
        if sum[3] <= 0.0 {
            return [0.0; 4];
        }
        [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3], sum[3] / area]
    }
}

/// The picture of `sign` from the folder, read once.
pub(crate) fn picture(sign: Sign) -> Option<Picture> {
    static READ: Mutex<Vec<(Sign, Option<Picture>)>> = Mutex::new(Vec::new());
    let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, p)) = read.iter().find(|(s, _)| *s == sign) {
        return p.clone();
    }
    let p = folder().and_then(|dir| {
        names(sign).iter().find_map(|name| {
            let path = dir.join(format!("{name}_lg.png"));
            let bytes = std::fs::read(&path).ok()?;
            let p = decode_png(&bytes);
            if p.is_none() {
                tracing::warn!(path = %path.display(), "not a PNG read here");
            }
            p
        })
    });
    read.push((sign, p.clone()));
    p
}

/// 8-bit, non-interlaced PNG (grey, RGB, palette, grey and alpha, RGBA)
/// to RGBA.
pub(crate) fn decode_png(bytes: &[u8]) -> Option<Picture> {
    if bytes.get(..8)? != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let (mut width, mut height, mut kind) = (0usize, 0usize, 0u8);
    let mut data = Vec::new();
    let mut palette: Vec<[u8; 4]> = Vec::new();
    let mut at = 8;
    while at + 12 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[at..at + 4].try_into().ok()?) as usize;
        let name = &bytes[at + 4..at + 8];
        let body = bytes.get(at + 8..at + 8 + len)?;
        match name {
            b"IHDR" => {
                width = u32::from_be_bytes(body[0..4].try_into().ok()?) as usize;
                height = u32::from_be_bytes(body[4..8].try_into().ok()?) as usize;
                let (depth, interlace) = (body[8], body[12]);
                kind = body[9];
                if depth != 8 || interlace != 0 || width == 0 || height == 0 || width * height > 4096 * 4096 {
                    return None;
                }
            }
            b"PLTE" => palette = body.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect(),
            b"tRNS" if kind == 3 => {
                for (p, &a) in palette.iter_mut().zip(body) {
                    p[3] = a;
                }
            }
            b"IDAT" => data.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + len;
    }
    let channels = match kind {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    let row = width * channels;
    let mut raw = vec![0u8; (row + 1) * height];
    let (out, rc) = zlib_rs::decompress_slice(&mut raw, &data, zlib_rs::InflateConfig::default());
    if rc != zlib_rs::ReturnCode::Ok || out.len() != raw.len() {
        return None;
    }
    // Undo the filters, row by row.
    let mut pixels = vec![0u8; row * height];
    for y in 0..height {
        let filter = raw[y * (row + 1)];
        let line = &raw[y * (row + 1) + 1..(y + 1) * (row + 1)];
        let (done, rest) = pixels.split_at_mut(y * row);
        let up = if y > 0 { &done[(y - 1) * row..] } else { &[][..] };
        let cur = &mut rest[..row];
        for i in 0..row {
            let a = if i >= channels { i32::from(cur[i - channels]) } else { 0 };
            let b = if y > 0 { i32::from(up[i]) } else { 0 };
            let c = if y > 0 && i >= channels { i32::from(up[i - channels]) } else { 0 };
            let x = i32::from(line[i]);
            cur[i] = match filter {
                0 => x,
                1 => x + a,
                2 => x + b,
                3 => x + (a + b) / 2,
                4 => {
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    x + if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    }
                }
                _ => return None,
            } as u8;
        }
    }
    let rgba = pixels
        .chunks_exact(channels)
        .flat_map(|p| match kind {
            0 => [p[0], p[0], p[0], 255],
            2 => [p[0], p[1], p[2], 255],
            3 => palette.get(usize::from(p[0])).copied().unwrap_or([0; 4]),
            4 => [p[0], p[0], p[0], p[1]],
            _ => [p[0], p[1], p[2], p[3]],
        })
        .collect();
    Some(Picture { width, height, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_own_png_reads_back() {
        // A 3 x 2 RGB picture written by the dump's encoder.
        let rgb = [255, 0, 0, 0, 255, 0, 0, 0, 255, 10, 20, 30, 40, 50, 60, 70, 80, 90];
        let png = super::super::png(3, 2, &rgb);
        let p = decode_png(&png).unwrap();
        assert_eq!((p.width, p.height), (3, 2));
        assert_eq!(&p.rgba[..8], &[255, 0, 0, 255, 0, 255, 0, 255]);
        assert_eq!(&p.rgba[20..24], &[70, 80, 90, 255]);
    }

    #[test]
    fn sampling_a_white_square_down_keeps_it_white_and_opaque() {
        let p = Picture { width: 8, height: 8, rgba: [255u8; 8 * 8 * 4].to_vec() };
        let t = p.sample(1, 1, 4);
        assert!((t[3] - 1.0).abs() < 1e-4 && (t[0] - 255.0).abs() < 1e-3, "{t:?}");
    }
}
