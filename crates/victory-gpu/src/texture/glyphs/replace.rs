//! Our pictures over the title's: the textures that hold its button
//! pictures, known by format, size and the hash of their first level.
//!
//! A known texture's first level is decoded, each cell that holds a button
//! picture is painted anew (the cell's plate kept in its own colour, our
//! sign drawn in the colour of the title's sign), the smaller levels are
//! made from it by halving, and every level is encoded back into the
//! texture's format. That is done once per texture (the result is kept)
//! and copied over the staging buffer at each detiling.

use std::sync::Mutex;


use super::Part;
use super::draw::{self, Sign};

/// A cell of a known texture: where the picture lies (texels of the first
/// level), and what goes there.
pub(super) struct Cell {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub sign: Sign,
}

/// A texture that holds button pictures.
pub(super) struct Known {
    pub format: u32,
    pub width: u32,
    pub height: u32,
    /// The first 16 hex digits of the BLAKE3 hash of its first level's
    /// bytes, as `VICTORY_GLYPH_DUMP` names it.
    pub hash: &'static str,
    pub cells: &'static [Cell],
}

const KNOWN: &[Known] = &[];

/// Whether a texture of `format`, `width` x `height` (its first staged
/// level) may be one of them: only those are hashed.
pub(super) fn known(format: u32, width: u32, height: u32) -> bool {
    KNOWN.iter().any(|k| k.format == format && k.width == width && k.height == height)
}

/// Puts our pictures in place of the title's in `parts` if they hold one
/// of the known textures.
pub(super) fn replace(format: u32, parts: &mut [Part<'_>]) {
    let Some(first) = parts.first() else { return };
    if first.mip != 0 {
        return;
    }
    let len = (first.pitch * first.rows).min(first.bytes.len());
    let hash = blake3::hash(&first.bytes[..len]);
    let hex = hash.to_hex();
    let Some((n, known)) = KNOWN.iter().enumerate().find(|(_, k)| {
        k.format == format && k.width == first.width && k.height == first.height && hex.starts_with(k.hash)
    }) else {
        return;
    };
    static MADE: Mutex<Vec<(usize, Option<Vec<Vec<u8>>>)>> = Mutex::new(Vec::new());
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let levels = match made.iter().position(|(k, _)| *k == n) {
        Some(at) => &made[at].1,
        None => {
            let levels = paint(known, parts);
            tracing::info!(
                format,
                width = known.width,
                height = known.height,
                hash = known.hash,
                made = levels.is_some(),
                "PlayStation button pictures put in place of a texture's"
            );
            made.push((n, levels));
            &made.last().unwrap().1
        }
    };
    let Some(levels) = levels else { return };
    for part in parts.iter_mut() {
        if let Some(level) = levels.get(part.mip as usize) {
            let len = level.len().min(part.bytes.len());
            part.bytes[..len].copy_from_slice(&level[..len]);
        }
    }
}

/// The pictures of every level in `parts`, laid out as `parts` are (their
/// pitches), or `None` for a format without an encoder here.
fn paint(known: &Known, parts: &[Part<'_>]) -> Option<Vec<Vec<u8>>> {
    let first = parts.first()?;
    let kind = super::texels(known.format)?;
    let (w, h) = (first.width as usize, first.height as usize);
    let mut rgba = super::rgba(kind, first.bytes, first.pitch, first.width, first.height);
    for cell in known.cells {
        paint_cell(&mut rgba, w, cell);
    }
    let mut levels = Vec::new();
    let (mut lw, mut lh, mut level) = (w, h, rgba);
    for part in parts {
        if part.mip as usize != levels.len() {
            return None;
        }
        let mut out = vec![0u8; part.pitch * part.rows];
        encode(kind, &level, lw as u32, lh as u32, part.pitch, &mut out)?;
        levels.push(out);
        (level, lw, lh) = halve(&level, lw, lh);
    }
    Some(levels)
}

fn encode(kind: super::Texels, rgba: &[u8], w: u32, h: u32, pitch: usize, out: &mut [u8]) -> Option<()> {
    use super::Texels;
    let (wu, hu) = (w as usize, h as usize);
    match kind {
        Texels::Block(block) => block.encode_level(rgba, w, h, pitch, out),
        Texels::Rgba | Texels::Bgra | Texels::R8 | Texels::A8 => {
            for y in 0..hu {
                for x in 0..wu {
                    let t = &rgba[(y * wu + x) * 4..][..4];
                    match kind {
                        Texels::Rgba => out[y * pitch + x * 4..][..4].copy_from_slice(t),
                        Texels::Bgra => out[y * pitch + x * 4..][..4].copy_from_slice(&[t[2], t[1], t[0], t[3]]),
                        Texels::R8 => out[y * pitch + x] = t[0],
                        _ => out[y * pitch + x] = t[3],
                    }
                }
            }
            Some(())
        }
    }
}

/// The next smaller level: each texel the mean of four, colour weighted by
/// alpha (no dark fringes round shapes on transparency).
fn halve(rgba: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            let mut sum = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (sx, sy) = ((2 * x + dx).min(w - 1), (2 * y + dy).min(h - 1));
                let t = &rgba[(sy * w + sx) * 4..][..4];
                let a = u32::from(t[3]);
                for c in 0..3 {
                    sum[c] += u32::from(t[c]) * a;
                }
                sum[3] += a;
            }
            let o = &mut out[(y * nw + x) * 4..][..4];
            for c in 0..3 {
                o[c] = if sum[3] == 0 { 0 } else { (sum[c] / sum[3]) as u8 };
            }
            o[3] = ((sum[3] + 2) / 4) as u8;
        }
    }
    (out, nw, nh)
}

fn luma(t: &[u8]) -> u32 {
    (u32::from(t[0]) * 54 + u32::from(t[1]) * 183 + u32::from(t[2]) * 19) >> 8
}

/// Paints one cell anew: the title's picture there is a plate (the larger
/// part of its opaque texels) with a sign on it (the rest: lighter or
/// darker, or cut out of the plate). The plate is redrawn whole in its
/// colour, over the same outline, and our sign drawn on it in the colour
/// of the title's sign (or cut out, as the title's was).
fn paint_cell(rgba: &mut [u8], width: usize, cell: &Cell) {
    let (x0, y0, w, h) = (cell.x as usize, cell.y as usize, cell.w as usize, cell.h as usize);
    let at = |x: usize, y: usize| ((y0 + y) * width + x0 + x) * 4;
    // The cell's opaque texels in two groups by lightness.
    let opaque: Vec<(usize, usize)> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| rgba[at(x, y) + 3] >= 200)
        .collect();
    if opaque.is_empty() {
        return;
    }
    let mut lums: Vec<u32> = opaque.iter().map(|&(x, y)| luma(&rgba[at(x, y)..])).collect();
    lums.sort_unstable();
    let (lo, hi) = (lums[lums.len() / 10], lums[lums.len() * 9 / 10]);
    let split = (lo + hi) / 2;
    let mean = |pick: &dyn Fn(u32) -> bool| -> Option<[u8; 3]> {
        let picked: Vec<_> = opaque
            .iter()
            .map(|&(x, y)| &rgba[at(x, y)..at(x, y) + 4])
            .filter(|t| pick(luma(t)))
            .collect();
        (!picked.is_empty()).then(|| {
            std::array::from_fn(|c| (picked.iter().map(|t| u32::from(t[c])).sum::<u32>() / picked.len() as u32) as u8)
        })
    };
    let dark = mean(&|l| l < split);
    let light = mean(&|l| l >= split);
    let count_dark = lums.iter().filter(|&&l| l < split).count();
    // One group only (hi - lo small): a plate with its sign cut out.
    let two = hi - lo > 40;
    let (plate, sign) = match (two, dark, light) {
        (true, Some(d), Some(l)) if count_dark * 2 >= lums.len() => (d, Some(l)),
        (true, Some(d), Some(l)) => (l, Some(d)),
        _ => (light.or(dark).unwrap(), None),
    };
    // The plate's outline: the bounding box of the opaque texels, a circle
    // if it fills about as much of a square as a circle does.
    let (bx0, bx1) = (opaque.iter().map(|p| p.0).min().unwrap(), opaque.iter().map(|p| p.0).max().unwrap());
    let (by0, by1) = (opaque.iter().map(|p| p.1).min().unwrap(), opaque.iter().map(|p| p.1).max().unwrap());
    let (bw, bh) = ((bx1 - bx0 + 1) as f32, (by1 - by0 + 1) as f32);
    let alpha_sum: f32 = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| f32::from(rgba[at(x, y) + 3]) / 255.0)
        .sum();
    let square = (bw / bh - 1.0).abs() < 0.12;
    let round = square && (alpha_sum / (bw * bh)) < 0.86;
    let (cx, cy) = ((bx0 + bx1 + 1) as f32 / 2.0, (by0 + by1 + 1) as f32 / 2.0);
    let size = bw.min(bh);
    // A picture from the PC (Steam's, a plate with the sign cut out): its
    // coverage in the plate's colour, over the title picture's square.
    if let Some(picture) = super::pictures::picture(cell.sign) {
        let side = bw.max(bh).round() as usize;
        let (sx, sy) = ((cx - side as f32 / 2.0).round() as isize, (cy - side as f32 / 2.0).round() as isize);
        for y in 0..h {
            for x in 0..w {
                let (lx, ly) = (x as isize - sx, y as isize - sy);
                let cover = if lx >= 0 && ly >= 0 && (lx as usize) < side && (ly as usize) < side {
                    picture.sample(lx as usize, ly as usize, side)[3]
                } else {
                    0.0
                };
                let t = &mut rgba[at(x, y)..at(x, y) + 4];
                t[..3].copy_from_slice(&plate);
                t[3] = (cover * 255.0).round() as u8;
            }
        }
        return;
    }
    for y in 0..h {
        for x in 0..w {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let plate_cover = if round {
                let d = ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt() - size / 2.0;
                (0.5 - d).clamp(0.0, 1.0)
            } else {
                let q = ((p.0 - cx).abs() - bw / 2.0, (p.1 - cy).abs() - bh / 2.0);
                let r = bh.min(bw) * 0.25;
                let q2 = (q.0 + r, q.1 + r);
                let d = (q2.0.max(0.0).powi(2) + q2.1.max(0.0).powi(2)).sqrt() + q2.0.max(q2.1).min(0.0) - r;
                (0.5 - d).clamp(0.0, 1.0)
            };
            // The sign in a square of the plate's smaller side, centred.
            let local = (p.0 - (cx - size / 2.0), p.1 - (cy - size / 2.0));
            let mark = if (0.0..size).contains(&local.0) && (0.0..size).contains(&local.1) {
                draw::mark(cell.sign, local, size)
            } else {
                0.0
            };
            let t = &mut rgba[at(x, y)..at(x, y) + 4];
            let (colour, alpha) = match sign {
                Some(s) => {
                    let mix: [u8; 3] = std::array::from_fn(|c| {
                        (f32::from(plate[c]) * (1.0 - mark) + f32::from(s[c]) * mark).round() as u8
                    });
                    (mix, plate_cover)
                }
                None => (plate, plate_cover * (1.0 - mark)),
            };
            t[..3].copy_from_slice(&colour);
            t[3] = (alpha * 255.0).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_painted_cell_keeps_its_plate_and_draws_the_sign() {
        // A dark disc with a white bar across, 32 x 32, in a 64 x 32 picture.
        let (w, h) = (64usize, 32usize);
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..32 {
                let d = ((x as f32 - 15.5).powi(2) + (y as f32 - 15.5).powi(2)).sqrt();
                if d < 15.0 {
                    let white = (12..20).contains(&y);
                    let v = if white { 250 } else { 30 };
                    rgba[(y * w + x) * 4..][..4].copy_from_slice(&[v, v, v, 255]);
                }
            }
        }
        paint_cell(&mut rgba, w, &Cell { x: 0, y: 0, w: 32, h: 32, sign: Sign::Circle });
        // The middle of the disc is plate now (the bar is gone), its rim the sign.
        assert_eq!(&rgba[(16 * w + 16) * 4..][..4], &[30, 30, 30, 255]);
        let rim = &rgba[(16 * w + 16 + 8) * 4..][..4];
        assert!(rim[0] > 150, "{rim:?}");
        // Outside the disc stays clear, and the other half of the picture untouched.
        assert_eq!(rgba[3], 0);
        assert!(rgba[(16 * w + 40) * 4 + 3] == 0);
    }

    #[test]
    fn halving_keeps_colour_under_alpha() {
        let rgba = [255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let (out, w, h) = halve(&rgba, 2, 2);
        assert_eq!((w, h), (1, 1));
        assert_eq!(out, vec![255, 0, 0, 64]);
    }
}
