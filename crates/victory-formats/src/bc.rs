//! Block-compressed texels (BC1-BC5, BC7) to and from 8-bit RGBA: the
//! decoders read a texture the title wrote (to look at it, or to tell one
//! apart), the encoders write pictures of ours into one (BC1, BC3, BC4 and
//! BC7 in mode 6 only: one subset, no partition table).
//!
//! The partition and anchor tables are the public BC7 ones (the anchors are
//! [`crate::bcpack`]'s; a test checks each anchor lies in its subset).

/// The block formats, by DXGI format number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Bc1,
    Bc2,
    Bc3,
    Bc4,
    Bc5,
    Bc7,
}

impl Block {
    /// The block format of DXGI format `dxgi` (UNORM, SRGB and TYPELESS
    /// alike), `None` for anything else (BC6H included).
    pub fn of(dxgi: u32) -> Option<Block> {
        Some(match dxgi {
            70..=72 => Block::Bc1,
            73..=75 => Block::Bc2,
            76..=78 => Block::Bc3,
            79..=81 => Block::Bc4,
            82..=84 => Block::Bc5,
            97..=99 => Block::Bc7,
            _ => return None,
        })
    }

    /// Bytes of one 4x4 block.
    pub fn bytes(self) -> usize {
        match self {
            Block::Bc1 | Block::Bc4 => 8,
            _ => 16,
        }
    }

    /// The 16 texels (row by row) of one block.
    pub fn decode(self, block: &[u8]) -> [[u8; 4]; 16] {
        match self {
            Block::Bc1 => color(block, true, None),
            Block::Bc2 => {
                let bits = u64::from_le_bytes(block[..8].try_into().unwrap());
                let alpha: [u8; 16] = std::array::from_fn(|i| ((bits >> (4 * i)) & 15) as u8 * 17);
                color(&block[8..], false, Some(alpha))
            }
            Block::Bc3 => color(&block[8..], false, Some(single(&block[..8]))),
            Block::Bc4 => {
                let r = single(block);
                std::array::from_fn(|i| [r[i], 0, 0, 255])
            }
            Block::Bc5 => {
                let (r, g) = (single(&block[..8]), single(&block[8..]));
                std::array::from_fn(|i| [r[i], g[i], 0, 255])
            }
            Block::Bc7 => bc7(block.try_into().unwrap()),
        }
    }

    /// Rows of 8-bit RGBA (`width * 4` bytes each) of a level whose blocks
    /// lie `pitch` bytes a row of blocks apart.
    pub fn decode_level(self, blocks: &[u8], pitch: usize, width: u32, height: u32) -> Vec<u8> {
        let (w, h) = (width as usize, height as usize);
        let mut out = vec![0u8; w * h * 4];
        for by in 0..h.div_ceil(4) {
            for bx in 0..w.div_ceil(4) {
                let at = by * pitch + bx * self.bytes();
                let Some(block) = blocks.get(at..at + self.bytes()) else {
                    continue;
                };
                let texels = self.decode(block);
                for (i, t) in texels.iter().enumerate() {
                    let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                    if x < w && y < h {
                        out[(y * w + x) * 4..][..4].copy_from_slice(t);
                    }
                }
            }
        }
        out
    }

    /// Blocks (rows `pitch` bytes apart) of 8-bit RGBA rows (`width * 4`
    /// bytes each). `None` for the formats without an encoder here.
    pub fn encode_level(self, rgba: &[u8], width: u32, height: u32, pitch: usize, out: &mut [u8]) -> Option<()> {
        let (w, h) = (width as usize, height as usize);
        for by in 0..h.div_ceil(4) {
            for bx in 0..w.div_ceil(4) {
                // Edge blocks repeat the last row and column.
                let texels: [[u8; 4]; 16] = std::array::from_fn(|i| {
                    let (x, y) = ((bx * 4 + i % 4).min(w - 1), (by * 4 + i / 4).min(h - 1));
                    rgba[(y * w + x) * 4..][..4].try_into().unwrap()
                });
                let at = by * pitch + bx * self.bytes();
                let block = out.get_mut(at..at + self.bytes())?;
                match self {
                    Block::Bc1 => block.copy_from_slice(&encode_color(&texels, true)),
                    Block::Bc3 => {
                        let a: [u8; 16] = std::array::from_fn(|i| texels[i][3]);
                        block[..8].copy_from_slice(&encode_single(&a));
                        block[8..].copy_from_slice(&encode_color(&texels, false));
                    }
                    Block::Bc4 => {
                        let r: [u8; 16] = std::array::from_fn(|i| texels[i][0]);
                        block.copy_from_slice(&encode_single(&r));
                    }
                    Block::Bc7 => block.copy_from_slice(&encode_bc7_mode6(&texels)),
                    Block::Bc2 | Block::Bc5 => return None,
                }
            }
        }
        Some(())
    }
}

fn rgb565(c: u16) -> [u8; 3] {
    let (r, g, b) = (c >> 11 & 31, c >> 5 & 63, c & 31);
    [((r << 3) | (r >> 2)) as u8, ((g << 2) | (g >> 4)) as u8, ((b << 3) | (b >> 2)) as u8]
}

/// The four colours of a BC1 colour block with ends `c0` and `c1`; `bc1`
/// lets it use its three-colour mode (with transparent black), which BC2
/// and BC3 blocks never do.
fn palette4(c0: u16, c1: u16, bc1: bool) -> [[u8; 4]; 4] {
    let (a, b) = (rgb565(c0), rgb565(c1));
    let mix = |wa: u16, wb: u16, d: u16| -> [u8; 4] {
        std::array::from_fn(|k| {
            if k == 3 {
                255
            } else {
                ((u16::from(a[k]) * wa + u16::from(b[k]) * wb) / d) as u8
            }
        })
    };
    if c0 > c1 || !bc1 {
        [[a[0], a[1], a[2], 255], [b[0], b[1], b[2], 255], mix(2, 1, 3), mix(1, 2, 3)]
    } else {
        [[a[0], a[1], a[2], 255], [b[0], b[1], b[2], 255], mix(1, 1, 2), [0, 0, 0, 0]]
    }
}

/// A BC1 colour block (also the second half of BC2 and BC3).
fn color(block: &[u8], bc1: bool, alpha: Option<[u8; 16]>) -> [[u8; 4]; 16] {
    let c0 = u16::from_le_bytes([block[0], block[1]]);
    let c1 = u16::from_le_bytes([block[2], block[3]]);
    let palette = palette4(c0, c1, bc1);
    let bits = u32::from_le_bytes(block[4..8].try_into().unwrap());
    std::array::from_fn(|i| {
        let mut t = palette[(bits >> (2 * i) & 3) as usize];
        if let Some(alpha) = alpha {
            t[3] = alpha[i];
        }
        t
    })
}

/// The eight values of a BC4 block with ends `a0` and `a1`.
fn palette8(a0: u8, a1: u8) -> [u8; 8] {
    let (a, b) = (u32::from(a0), u32::from(a1));
    std::array::from_fn(|k| match k {
        0 => a0,
        1 => a1,
        k if a > b => ((a * (8 - k as u32) + b * (k as u32 - 1)) / 7) as u8,
        6 => 0,
        7 => 255,
        k => ((a * (6 - k as u32) + b * (k as u32 - 1)) / 5) as u8,
    })
}

/// A BC4 block (also BC3's alpha and each half of BC5).
fn single(block: &[u8]) -> [u8; 16] {
    let palette = palette8(block[0], block[1]);
    let mut bits = [0u8; 8];
    bits[..6].copy_from_slice(&block[2..8]);
    let bits = u64::from_le_bytes(bits);
    std::array::from_fn(|i| palette[(bits >> (3 * i) & 7) as usize])
}

fn to565(c: [u8; 3]) -> u16 {
    ((u16::from(c[0]) * 31 + 127) / 255) << 11
        | ((u16::from(c[1]) * 63 + 127) / 255) << 5
        | ((u16::from(c[2]) * 31 + 127) / 255)
}

/// A BC1 colour block of `texels`: the two ends of the colours' longest
/// axis (bounding box diagonal), each texel the nearest of the four.
/// With `bc1`, a block with transparent texels uses the three-colour mode.
fn encode_color(texels: &[[u8; 4]; 16], bc1: bool) -> [u8; 8] {
    let transparent = bc1 && texels.iter().any(|t| t[3] < 128);
    let opaque: Vec<[u8; 3]> = texels
        .iter()
        .filter(|t| !transparent || t[3] >= 128)
        .map(|t| [t[0], t[1], t[2]])
        .collect();
    let mut out = [0u8; 8];
    if opaque.is_empty() {
        // All transparent: three-colour mode, every index 3.
        out[4..].copy_from_slice(&u32::MAX.to_le_bytes());
        return out;
    }
    let lo: [u8; 3] = std::array::from_fn(|k| opaque.iter().map(|c| c[k]).min().unwrap());
    let hi: [u8; 3] = std::array::from_fn(|k| opaque.iter().map(|c| c[k]).max().unwrap());
    // The diagonal's direction per channel: covariance sign with the
    // channel of widest range.
    let widest = (0..3).max_by_key(|&k| hi[k] - lo[k]).unwrap();
    let mean: [f32; 3] =
        std::array::from_fn(|k| opaque.iter().map(|c| f32::from(c[k])).sum::<f32>() / opaque.len() as f32);
    let (mut a, mut b) = (lo, hi);
    for k in 0..3 {
        if k == widest {
            continue;
        }
        let cov: f32 = opaque
            .iter()
            .map(|c| (f32::from(c[k]) - mean[k]) * (f32::from(c[widest]) - mean[widest]))
            .sum();
        if cov < 0.0 {
            std::mem::swap(&mut a[k], &mut b[k]);
        }
    }
    let (mut c0, mut c1) = (to565(b), to565(a));
    let four = !transparent;
    if four && c0 < c1 || !four && c0 > c1 {
        std::mem::swap(&mut c0, &mut c1);
    }
    out[..2].copy_from_slice(&c0.to_le_bytes());
    out[2..4].copy_from_slice(&c1.to_le_bytes());
    if four && c0 == c1 {
        // One colour: every index 0.
        return out;
    }
    let palette = palette4(c0, c1, bc1);
    let mut bits = 0u32;
    for (i, t) in texels.iter().enumerate() {
        let index = if transparent && t[3] < 128 {
            3
        } else {
            let usable = if four { 4 } else { 3 };
            (0..usable)
                .min_by_key(|&j| {
                    (0..3)
                        .map(|k| (i32::from(palette[j][k]) - i32::from(t[k])).pow(2))
                        .sum::<i32>()
                })
                .unwrap()
        };
        bits |= (index as u32) << (2 * i);
    }
    out[4..].copy_from_slice(&bits.to_le_bytes());
    out
}

/// A BC4 block of `values`: the eight-value mode between the lowest and
/// the highest, or the six-value mode (exact 0 and 255 besides) between
/// the others when that comes closer (glyph edges over transparency).
fn encode_single(values: &[u8; 16]) -> [u8; 8] {
    let fit = |a0: u8, a1: u8| -> (u64, u32) {
        let palette = palette8(a0, a1);
        let mut bits = 0u64;
        let mut error = 0u32;
        for (i, &v) in values.iter().enumerate() {
            let (k, e) = (0..8)
                .map(|k| (k, u32::from(palette[k].abs_diff(v))))
                .min_by_key(|&(_, e)| e)
                .unwrap();
            bits |= (k as u64) << (3 * i);
            error += e * e;
        }
        (bits, error)
    };
    let (lo, hi) = (*values.iter().min().unwrap(), *values.iter().max().unwrap());
    let mut best = (hi, lo, fit(hi, lo));
    let inner: Vec<u8> = values.iter().copied().filter(|&v| v != 0 && v != 255).collect();
    if let (Some(&l), Some(&h)) = (inner.iter().min(), inner.iter().max()) {
        let six = fit(l, h);
        if six.1 < best.2.1 {
            best = (l, h, six);
        }
    }
    let mut out = [0u8; 8];
    out[0] = best.0;
    out[1] = best.1;
    out[2..8].copy_from_slice(&best.2.0.to_le_bytes()[..6]);
    out
}

// BC7.

/// Per mode: subsets, partition bits, rotation bits, index-selection bits,
/// colour bits, alpha bits, endpoint p-bits, shared p-bits, index bits,
/// secondary index bits.
const MODES: [[u8; 10]; 8] = [
    [3, 4, 0, 0, 4, 0, 1, 0, 3, 0],
    [2, 6, 0, 0, 6, 0, 0, 1, 3, 0],
    [3, 6, 0, 0, 5, 0, 0, 0, 2, 0],
    [2, 6, 0, 0, 7, 0, 1, 0, 2, 0],
    [1, 0, 2, 1, 5, 6, 0, 0, 2, 3],
    [1, 0, 2, 0, 7, 8, 0, 0, 2, 2],
    [1, 0, 0, 0, 7, 7, 1, 0, 4, 0],
    [2, 6, 0, 0, 5, 5, 1, 0, 2, 0],
];

const WEIGHTS2: [u32; 4] = [0, 21, 43, 64];
const WEIGHTS3: [u32; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
const WEIGHTS4: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

fn weights(bits: u8) -> &'static [u32] {
    match bits {
        2 => &WEIGHTS2,
        3 => &WEIGHTS3,
        _ => &WEIGHTS4,
    }
}

/// Two subsets: bit `i` set where texel `i` is in the second.
const PARTITIONS2: [u16; 64] = [
    0xCCCC, 0x8888, 0xEEEE, 0xECC8, 0xC880, 0xFEEC, 0xFEC8, 0xEC80, 0xC800, 0xFFEC, 0xFE80, 0xE800,
    0xFFE8, 0xFF00, 0xFFF0, 0xF000, 0xF710, 0x008E, 0x7100, 0x08CE, 0x008C, 0x7310, 0x3100, 0x8CCE,
    0x088C, 0x3110, 0x6666, 0x366C, 0x17E8, 0x0FF0, 0x718E, 0x399C, 0xAAAA, 0xF0F0, 0x5A5A, 0x33CC,
    0x3C3C, 0x55AA, 0x9696, 0xA55A, 0x73CE, 0x13C8, 0x324C, 0x3BDC, 0x6996, 0xC33C, 0x9966, 0x0660,
    0x0272, 0x04E4, 0x4E40, 0x2720, 0xC936, 0x936C, 0x39C6, 0x639C, 0x9336, 0x9CC6, 0x817E, 0xE718,
    0xCCF0, 0x0FCC, 0x7744, 0xEE22,
];

/// Three subsets: two bits a texel (texel `i` at bits `2i`).
const PARTITIONS3: [u32; 64] = {
    const ROWS: [[u8; 16]; 64] = [
        [0, 0, 1, 1, 0, 0, 1, 1, 0, 2, 2, 1, 2, 2, 2, 2],
        [0, 0, 0, 1, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2, 2, 1],
        [0, 0, 0, 0, 2, 0, 0, 1, 2, 2, 1, 1, 2, 2, 1, 1],
        [0, 2, 2, 2, 0, 0, 2, 2, 0, 0, 1, 1, 0, 1, 1, 1],
        [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2],
        [0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 2, 2, 0, 0, 2, 2],
        [0, 0, 2, 2, 0, 0, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1],
        [0, 0, 1, 1, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2, 1, 1],
        [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2],
        [0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2],
        [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2],
        [0, 0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2],
        [0, 1, 1, 2, 0, 1, 1, 2, 0, 1, 1, 2, 0, 1, 1, 2],
        [0, 1, 2, 2, 0, 1, 2, 2, 0, 1, 2, 2, 0, 1, 2, 2],
        [0, 0, 1, 1, 0, 1, 1, 2, 1, 1, 2, 2, 1, 2, 2, 2],
        [0, 0, 1, 1, 2, 0, 0, 1, 2, 2, 0, 0, 2, 2, 2, 0],
        [0, 0, 0, 1, 0, 0, 1, 1, 0, 1, 1, 2, 1, 1, 2, 2],
        [0, 1, 1, 1, 0, 0, 1, 1, 2, 0, 0, 1, 2, 2, 0, 0],
        [0, 0, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2, 1, 1, 2, 2],
        [0, 0, 2, 2, 0, 0, 2, 2, 0, 0, 2, 2, 1, 1, 1, 1],
        [0, 1, 1, 1, 0, 1, 1, 1, 0, 2, 2, 2, 0, 2, 2, 2],
        [0, 0, 0, 1, 0, 0, 0, 1, 2, 2, 2, 1, 2, 2, 2, 1],
        [0, 0, 0, 0, 0, 0, 1, 1, 0, 1, 2, 2, 0, 1, 2, 2],
        [0, 0, 0, 0, 1, 1, 0, 0, 2, 2, 1, 0, 2, 2, 1, 0],
        [0, 1, 2, 2, 0, 1, 2, 2, 0, 0, 1, 1, 0, 0, 0, 0],
        [0, 0, 1, 2, 0, 0, 1, 2, 1, 1, 2, 2, 2, 2, 2, 2],
        [0, 1, 1, 0, 1, 2, 2, 1, 1, 2, 2, 1, 0, 1, 1, 0],
        [0, 0, 0, 0, 0, 1, 1, 0, 1, 2, 2, 1, 1, 2, 2, 1],
        [0, 0, 2, 2, 1, 1, 0, 2, 1, 1, 0, 2, 0, 0, 2, 2],
        [0, 1, 1, 0, 0, 1, 1, 0, 2, 0, 0, 2, 2, 2, 2, 2],
        [0, 0, 1, 1, 0, 1, 2, 2, 0, 1, 2, 2, 0, 0, 1, 1],
        [0, 0, 0, 0, 2, 0, 0, 0, 2, 2, 1, 1, 2, 2, 2, 1],
        [0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 2, 2, 1, 2, 2, 2],
        [0, 2, 2, 2, 0, 0, 2, 2, 0, 0, 1, 2, 0, 0, 1, 1],
        [0, 0, 1, 1, 0, 0, 1, 2, 0, 0, 2, 2, 0, 2, 2, 2],
        [0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2, 0],
        [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 0, 0, 0, 0],
        [0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0],
        [0, 1, 2, 0, 2, 0, 1, 2, 1, 2, 0, 1, 0, 1, 2, 0],
        [0, 0, 1, 1, 2, 2, 0, 0, 1, 1, 2, 2, 0, 0, 1, 1],
        [0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 0, 0, 0, 0, 1, 1],
        [0, 1, 0, 1, 0, 1, 0, 1, 2, 2, 2, 2, 2, 2, 2, 2],
        [0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 2, 1, 2, 1, 2, 1],
        [0, 0, 2, 2, 1, 1, 2, 2, 0, 0, 2, 2, 1, 1, 2, 2],
        [0, 0, 2, 2, 0, 0, 1, 1, 0, 0, 2, 2, 0, 0, 1, 1],
        [0, 2, 2, 0, 1, 2, 2, 1, 0, 2, 2, 0, 1, 2, 2, 1],
        [0, 1, 0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 0, 1, 0, 1],
        [0, 0, 0, 0, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1],
        [0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 2, 2, 2, 2],
        [0, 2, 2, 2, 0, 1, 1, 1, 0, 2, 2, 2, 0, 1, 1, 1],
        [0, 0, 0, 2, 1, 1, 1, 2, 0, 0, 0, 2, 1, 1, 1, 2],
        [0, 0, 0, 0, 2, 1, 1, 2, 2, 1, 1, 2, 2, 1, 1, 2],
        [0, 2, 2, 2, 0, 1, 1, 1, 0, 1, 1, 1, 0, 2, 2, 2],
        [0, 0, 0, 2, 1, 1, 1, 2, 1, 1, 1, 2, 0, 0, 0, 2],
        [0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 2, 2, 2, 2],
        [0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 2, 2, 1, 1, 2],
        [0, 1, 1, 0, 0, 1, 1, 0, 2, 2, 2, 2, 2, 2, 2, 2],
        [0, 0, 2, 2, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 2, 2],
        [0, 0, 2, 2, 1, 1, 2, 2, 1, 1, 2, 2, 0, 0, 2, 2],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 2],
        [0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 1],
        [0, 2, 2, 2, 1, 2, 2, 2, 0, 2, 2, 2, 1, 2, 2, 2],
        [0, 1, 0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2],
        [0, 1, 1, 1, 2, 0, 1, 1, 2, 2, 0, 1, 2, 2, 2, 0],
    ];
    let mut out = [0u32; 64];
    let mut p = 0;
    while p < 64 {
        let mut i = 0;
        while i < 16 {
            out[p] |= (ROWS[p][i] as u32) << (2 * i);
            i += 1;
        }
        p += 1;
    }
    out
};

const ANCHOR2: [u8; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8,
    2, 2, 8, 8, 2, 2, 15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2,
    2, 15, 15, 15, 15, 15, 2, 2, 15,
];
const ANCHOR3A: [u8; 64] = [
    3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3, 3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5,
    15, 15, 8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15, 3, 15, 5, 5, 5, 8, 5, 10, 5,
    10, 8, 13, 15, 12, 3, 3,
];
const ANCHOR3B: [u8; 64] = [
    15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8, 15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6,
    10, 15, 15, 10, 8, 15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8, 15, 3, 15, 15, 15,
    15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
];

/// The subset of texel `i` in partition `part` of a mode with `subsets`.
fn subset(subsets: u8, part: usize, i: usize) -> usize {
    match subsets {
        2 => usize::from(PARTITIONS2[part] >> i & 1 == 1),
        3 => (PARTITIONS3[part] >> (2 * i) & 3) as usize,
        _ => 0,
    }
}

/// Whether texel `i` is an anchor (its index one bit short).
fn anchor(subsets: u8, part: usize, i: usize) -> bool {
    i == 0
        || match subsets {
            2 => i == usize::from(ANCHOR2[part]),
            3 => i == usize::from(ANCHOR3A[part]) || i == usize::from(ANCHOR3B[part]),
            _ => false,
        }
}

struct Bits {
    value: u128,
    at: u32,
}

impl Bits {
    fn take(&mut self, n: u8) -> u32 {
        if n == 0 {
            return 0;
        }
        let v = (self.value >> self.at) as u32 & ((1u64 << n) - 1) as u32;
        self.at += u32::from(n);
        v
    }
}

fn expand(v: u32, bits: u32) -> u8 {
    let v = v << (8 - bits);
    (v | v >> bits) as u8
}

/// One BC7 block. Reserved mode 8 (a zero first byte) decodes as
/// transparent black, as the hardware does.
fn bc7(block: &[u8; 16]) -> [[u8; 4]; 16] {
    if block[0] == 0 {
        return [[0; 4]; 16];
    }
    let mode = block[0].trailing_zeros() as usize;
    let [ns, pb, rb, isb, cb, ab, epb, spb, ib, ib2] = MODES[mode];
    let mut bits = Bits {
        value: u128::from_le_bytes(*block),
        at: mode as u32 + 1,
    };
    let part = bits.take(pb) as usize;
    let rotation = bits.take(rb);
    let selection = bits.take(isb);
    let n = usize::from(ns) * 2;
    let mut ends = [[0u32; 4]; 6];
    for channel in 0..3 {
        for end in ends.iter_mut().take(n) {
            end[channel] = bits.take(cb);
        }
    }
    for end in ends.iter_mut().take(n) {
        end[3] = if ab > 0 { bits.take(ab) } else { 255 };
    }
    let (mut cbits, mut abits) = (u32::from(cb), u32::from(ab));
    if epb > 0 || spb > 0 {
        let p: Vec<u32> = if epb > 0 {
            (0..n).map(|_| bits.take(1)).collect()
        } else {
            let shared: Vec<u32> = (0..usize::from(ns)).map(|_| bits.take(1)).collect();
            (0..n).map(|e| shared[e / 2]).collect()
        };
        for (e, end) in ends.iter_mut().take(n).enumerate() {
            for (k, c) in end.iter_mut().enumerate() {
                if k < 3 || ab > 0 {
                    *c = *c << 1 | p[e];
                }
            }
        }
        cbits += 1;
        if ab > 0 {
            abits += 1;
        }
    }
    let ends: Vec<[u8; 4]> = ends[..n]
        .iter()
        .map(|e| {
            [
                expand(e[0], cbits),
                expand(e[1], cbits),
                expand(e[2], cbits),
                if ab > 0 { expand(e[3], abits) } else { 255 },
            ]
        })
        .collect();
    let mut primary = [0u32; 16];
    for (i, p) in primary.iter_mut().enumerate() {
        *p = bits.take(ib - u8::from(anchor(ns, part, i)));
    }
    let mut secondary = [0u32; 16];
    if ib2 > 0 {
        for (i, s) in secondary.iter_mut().enumerate() {
            *s = bits.take(ib2 - u8::from(i == 0));
        }
    }
    std::array::from_fn(|i| {
        let s = subset(ns, part, i);
        let (e0, e1) = (ends[2 * s], ends[2 * s + 1]);
        let (cw, aw) = if ib2 == 0 {
            let w = weights(ib)[primary[i] as usize];
            (w, w)
        } else if selection == 0 {
            (weights(ib)[primary[i] as usize], weights(ib2)[secondary[i] as usize])
        } else {
            (weights(ib2)[secondary[i] as usize], weights(ib)[primary[i] as usize])
        };
        let mix = |a: u8, b: u8, w: u32| (((64 - w) * u32::from(a) + w * u32::from(b) + 32) >> 6) as u8;
        let mut t = [
            mix(e0[0], e1[0], cw),
            mix(e0[1], e1[1], cw),
            mix(e0[2], e1[2], cw),
            mix(e0[3], e1[3], aw),
        ];
        match rotation {
            1 => t.swap(0, 3),
            2 => t.swap(1, 3),
            3 => t.swap(2, 3),
            _ => {}
        }
        t
    })
}

/// A BC7 block in mode 6 (one subset, RGBA 7.7.7.7 endpoints with a p-bit
/// each, 4-bit indices): the ends of the texels' bounding box diagonal,
/// oriented by covariance, then each texel the nearest of the 16.
fn encode_bc7_mode6(texels: &[[u8; 4]; 16]) -> [u8; 16] {
    let lo: [u8; 4] = std::array::from_fn(|k| texels.iter().map(|t| t[k]).min().unwrap());
    let hi: [u8; 4] = std::array::from_fn(|k| texels.iter().map(|t| t[k]).max().unwrap());
    let widest = (0..4).max_by_key(|&k| hi[k] - lo[k]).unwrap();
    let mean: [f32; 4] = std::array::from_fn(|k| texels.iter().map(|t| f32::from(t[k])).sum::<f32>() / 16.0);
    let (mut a, mut b) = (lo, hi);
    for k in 0..4 {
        if k == widest {
            continue;
        }
        let cov: f32 = texels
            .iter()
            .map(|t| (f32::from(t[k]) - mean[k]) * (f32::from(t[widest]) - mean[widest]))
            .sum();
        if cov < 0.0 {
            std::mem::swap(&mut a[k], &mut b[k]);
        }
    }
    // Endpoints of 7 bits plus a p-bit: the p-bit of each picked to suit
    // the most channels (the lowest bit of the 8-bit value).
    let quantize = |c: [u8; 4]| -> ([u32; 4], u32) {
        let ones = c.iter().filter(|&&v| v & 1 == 1).count();
        let p = u32::from(ones >= 2);
        // The 7 bits whose 8-bit value with p is nearest each channel's.
        let q = c.map(|v| {
            (0..128u32)
                .min_by_key(|&q| ((q << 1 | p) as u8).abs_diff(v))
                .unwrap()
        });
        (q, p)
    };
    let (qa, pa) = quantize(a);
    let (qb, pb) = quantize(b);
    let ea: [u8; 4] = qa.map(|q| (q << 1 | pa) as u8);
    let eb: [u8; 4] = qb.map(|q| (q << 1 | pb) as u8);
    let palette: [[u8; 4]; 16] = std::array::from_fn(|k| {
        let w = WEIGHTS4[k];
        std::array::from_fn(|c| (((64 - w) * u32::from(ea[c]) + w * u32::from(eb[c]) + 32) >> 6) as u8)
    });
    let mut indices: [u32; 16] = std::array::from_fn(|i| {
        (0..16)
            .min_by_key(|&k| {
                (0..4)
                    .map(|c| (i32::from(palette[k][c]) - i32::from(texels[i][c])).pow(2))
                    .sum::<i32>()
            })
            .unwrap() as u32
    });
    let (mut qa, mut pa, mut qb, mut pb) = (qa, pa, qb, pb);
    // The anchor (texel 0) has a 3-bit index: its top bit must be clear;
    // swapping the ends flips every index.
    if indices[0] & 8 != 0 {
        std::mem::swap(&mut qa, &mut qb);
        std::mem::swap(&mut pa, &mut pb);
        for i in &mut indices {
            *i = 15 - *i;
        }
    }
    let mut value: u128 = 1 << 6; // mode 6
    let mut at = 7u32;
    let mut put = |v: u32, n: u32| {
        value |= u128::from(v) << at;
        at += n;
    };
    for c in 0..4 {
        put(qa[c], 7);
        put(qb[c], 7);
    }
    put(pa, 1);
    put(pb, 1);
    for (i, &index) in indices.iter().enumerate() {
        put(index, if i == 0 { 3 } else { 4 });
    }
    value.to_le_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_anchor_lies_in_its_subset() {
        for p in 0..64 {
            assert_eq!(subset(2, p, 0), 0);
            assert_eq!(subset(2, p, usize::from(ANCHOR2[p])), 1, "two subsets, partition {p}");
            assert_eq!(subset(3, p, 0), 0);
            assert_eq!(subset(3, p, usize::from(ANCHOR3A[p])), 1, "three subsets, partition {p}");
            assert_eq!(subset(3, p, usize::from(ANCHOR3B[p])), 2, "three subsets, partition {p}");
        }
    }

    fn picture() -> Vec<[u8; 4]> {
        // A white ring with soft edges on transparency, and a coloured corner.
        (0..64)
            .flat_map(|y| (0..64).map(move |x| (x, y)))
            .map(|(x, y)| {
                let d = (((x as f32 - 31.5).powi(2) + (y as f32 - 31.5).powi(2)).sqrt() - 20.0).abs();
                let a = (255.0 * (3.0 - d).clamp(0.0, 1.0)) as u8;
                if x < 16 && y < 16 {
                    [200, 40, 30, 255]
                } else {
                    [255, 255, 255, a]
                }
            })
            .collect()
    }

    fn round_trip(block: Block) -> u32 {
        let rgba: Vec<u8> = picture().into_iter().flatten().collect();
        let pitch = 16 * block.bytes();
        let mut blocks = vec![0u8; pitch * 16];
        block.encode_level(&rgba, 64, 64, pitch, &mut blocks).unwrap();
        let back = block.decode_level(&blocks, pitch, 64, 64);
        rgba.iter()
            .zip(&back)
            .map(|(&a, &b)| u32::from(a.abs_diff(b)))
            .max()
            .unwrap()
    }

    #[test]
    fn encoded_pictures_decode_close_to_what_went_in() {
        // Alpha and colour within what the formats keep.
        assert!(round_trip(Block::Bc7) <= 24, "bc7 {}", round_trip(Block::Bc7));
        assert!(round_trip(Block::Bc3) <= 40, "bc3 {}", round_trip(Block::Bc3));
    }

    #[test]
    fn a_mode_6_block_decodes_its_ends() {
        let mut texels = [[0u8, 0, 0, 0]; 16];
        texels[5] = [255, 255, 255, 255];
        let block = encode_bc7_mode6(&texels);
        let back = bc7(&block);
        assert_eq!(back[0], [0, 0, 0, 0]);
        assert_eq!(back[5], [255, 255, 255, 255]);
    }

    #[test]
    fn bc1_four_colour_ends() {
        let block = [0xff, 0xff, 0, 0, 0b0000_0100, 0, 0, 0];
        let t = Block::Bc1.decode(&block);
        assert_eq!(t[0], [255, 255, 255, 255]);
        assert_eq!(t[1], [0, 0, 0, 255]);
    }
}
