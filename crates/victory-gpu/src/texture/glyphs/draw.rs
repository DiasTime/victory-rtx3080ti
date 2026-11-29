//! Our PlayStation-style button pictures, drawn from simple shapes (signed
//! distances, so edges are smooth at any size): the four face symbols, the
//! shoulder and trigger names, the stick presses, Options, the touch pad
//! and Create. Nothing here is copied from anyone's artwork.

/// Which picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sign {
    Cross,
    Circle,
    Square,
    Triangle,
    /// A label in a rounded box: `L1`, `R2`, `L3` and so on.
    Label(&'static str),
    Options,
    Create,
    TouchPad,
}

/// A point in the picture: x right, y down, in pixels.
type P = (f32, f32);

fn len((x, y): P) -> f32 {
    (x * x + y * y).sqrt()
}

/// Distance from `p` to the segment `a`-`b`.
fn segment(p: P, a: P, b: P) -> f32 {
    let (pa, ba) = ((p.0 - a.0, p.1 - a.1), (b.0 - a.0, b.1 - a.1));
    let t = ((pa.0 * ba.0 + pa.1 * ba.1) / (ba.0 * ba.0 + ba.1 * ba.1).max(1e-6)).clamp(0.0, 1.0);
    len((pa.0 - ba.0 * t, pa.1 - ba.1 * t))
}

/// Signed distance to a box of half sizes `half` with corners rounded by
/// `r`, centred on `c`.
fn rounded_box(p: P, c: P, half: P, r: f32) -> f32 {
    let q = ((p.0 - c.0).abs() - half.0 + r, (p.1 - c.1).abs() - half.1 + r);
    len((q.0.max(0.0), q.1.max(0.0))) + q.0.max(q.1).min(0.0) - r
}

/// Strokes of the label letters and digits on a 4 x 6 grid (x right, y
/// down), each a polyline.
fn strokes(c: char) -> &'static [&'static [(f32, f32)]] {
    match c {
        'L' => &[&[(0.0, 0.0), (0.0, 6.0), (4.0, 6.0)]],
        'R' => &[
            &[(0.0, 6.0), (0.0, 0.0), (2.8, 0.0), (4.0, 0.9), (4.0, 2.1), (2.8, 3.0), (0.0, 3.0)],
            &[(2.0, 3.0), (4.0, 6.0)],
        ],
        '1' => &[&[(0.8, 1.2), (2.2, 0.0), (2.2, 6.0)], &[(0.8, 6.0), (3.6, 6.0)]],
        '2' => &[&[
            (0.2, 1.2),
            (1.0, 0.2),
            (2.0, 0.0),
            (3.2, 0.3),
            (3.8, 1.2),
            (3.6, 2.4),
            (0.0, 6.0),
            (4.0, 6.0),
        ]],
        '3' => &[
            &[(0.2, 0.6), (1.2, 0.0), (2.8, 0.0), (3.8, 0.8), (3.8, 2.0), (2.8, 2.9), (1.4, 2.9)],
            &[(2.8, 2.9), (4.0, 3.9), (4.0, 5.1), (2.9, 6.0), (1.1, 6.0), (0.0, 5.3)],
        ],
        _ => &[],
    }
}

/// Distance to a text of `strokes` letters: `height` pixels high, centred
/// on `c`.
fn text(p: P, c: P, label: &str, height: f32) -> f32 {
    let unit = height / 6.0;
    let advance = 5.6 * unit;
    let width = advance * label.chars().count() as f32 - 1.6 * unit;
    let mut best = f32::MAX;
    for (n, ch) in label.chars().enumerate() {
        let origin = (c.0 - width / 2.0 + n as f32 * advance, c.1 - height / 2.0);
        for line in strokes(ch) {
            for pair in line.windows(2) {
                let a = (origin.0 + pair[0].0 * unit, origin.1 + pair[0].1 * unit);
                let b = (origin.0 + pair[1].0 * unit, origin.1 + pair[1].1 * unit);
                best = best.min(segment(p, a, b));
            }
        }
    }
    best
}

/// Coverage (0 to 1) of the symbol of `sign` at `p` in a square of `size`
/// pixels: the mark alone, without any plate behind it.
pub(crate) fn mark(sign: Sign, p: P, size: f32) -> f32 {
    let c = (size / 2.0, size / 2.0);
    let s = size;
    // Stroke half width.
    let w = (s * 0.055).max(0.75);
    let d = match sign {
        Sign::Cross => {
            let r = s * 0.25;
            segment(p, (c.0 - r, c.1 - r), (c.0 + r, c.1 + r))
                .min(segment(p, (c.0 - r, c.1 + r), (c.0 + r, c.1 - r)))
                - w
        }
        Sign::Circle => (len((p.0 - c.0, p.1 - c.1)) - s * 0.26).abs() - w,
        Sign::Square => rounded_box(p, c, (s * 0.24, s * 0.24), s * 0.02).abs() - w,
        Sign::Triangle => {
            let r = s * 0.3;
            // Equilateral, its centre a little low so it sits in the middle.
            let (cx, cy) = (c.0, c.1 + r * 0.12);
            let top = (cx, cy - r);
            let left = (cx - r * 0.866, cy + r * 0.5);
            let right = (cx + r * 0.866, cy + r * 0.5);
            segment(p, top, left).min(segment(p, left, right)).min(segment(p, right, top)) - w
        }
        Sign::Label(label) => text(p, c, label, s * 0.36) - w * 0.95,
        Sign::Options => {
            // Three short lines.
            let half = s * 0.16;
            (-1..=1)
                .map(|k| {
                    let y = c.1 + k as f32 * s * 0.13;
                    segment(p, (c.0 - half, y), (c.0 + half, y))
                })
                .fold(f32::MAX, f32::min)
                - w * 0.85
        }
        Sign::Create => {
            // Three short slanted lines.
            let h = s * 0.14;
            (-1..=1)
                .map(|k| {
                    let x = c.0 + k as f32 * s * 0.11;
                    segment(p, (x - h * 0.35, c.1 + h), (x + h * 0.35, c.1 - h))
                })
                .fold(f32::MAX, f32::min)
                - w * 0.85
        }
        Sign::TouchPad => rounded_box(p, c, (s * 0.3, s * 0.18), s * 0.05).abs() - w * 0.9,
    };
    (0.5 - d).clamp(0.0, 1.0)
}

/// Coverage of a plate of `shape` behind a sign, in a square of `size`:
/// the original picture's outline, judged from its alpha.
pub(crate) fn plate(round: bool, p: P, size: f32) -> f32 {
    let c = (size / 2.0, size / 2.0);
    let d = if round {
        len((p.0 - c.0, p.1 - c.1)) - size * 0.47
    } else {
        rounded_box(p, c, (size * 0.47, size * 0.36), size * 0.12)
    };
    (0.5 - d).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coverage(sign: Sign) -> f32 {
        let size = 64.0;
        (0..64 * 64)
            .map(|i| mark(sign, ((i % 64) as f32 + 0.5, (i / 64) as f32 + 0.5), size))
            .sum::<f32>()
    }

    #[test]
    fn every_sign_draws_something_inside_its_square() {
        for sign in [
            Sign::Cross,
            Sign::Circle,
            Sign::Square,
            Sign::Triangle,
            Sign::Label("L1"),
            Sign::Label("R2"),
            Sign::Label("L3"),
            Sign::Options,
            Sign::Create,
            Sign::TouchPad,
        ] {
            let c = coverage(sign);
            assert!(c > 64.0 && c < 64.0 * 64.0 * 0.5, "{sign:?}: {c}");
            // The border stays clear.
            for i in 0..64 {
                for (x, y) in [(i, 0), (0, i), (i, 63), (63, i)] {
                    assert_eq!(mark(sign, (x as f32 + 0.5, y as f32 + 0.5), 64.0), 0.0, "{sign:?} at {x},{y}");
                }
            }
        }
    }
}
