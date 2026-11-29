//! Button glyphs: the textures that hold the title's pad button pictures,
//! looked at and (`VICTORY_PS_GLYPHS=1`) given PlayStation pictures.
//!
//! GTA VI 1.0.2.1 (Xbox Series) has no such texture: its prompts
//! ("ФОТОСТУДИЯ (X) ВЫБРАТЬ (A) НАЗАД (B)", "Удерживайте [LT]") are vector
//! shapes of its Scaleform movie `gamepad_icons*.gfx`
//! (`platform_xbsx.input_icons.Main_Button_%d`), filled by the solid-colour
//! pipelines (pixel shaders e370f602fa0db9b2 and 02c6cf86ca283ce1) in
//! batches with the text around them: leaving those out removed prompts
//! and their text alike (runs leave-e370 and leave-02c6, 2026-11-29). So the
//! replacement here finds nothing in that title ([`replace`]'s list is
//! empty); the dump and the codecs are what is left to use.
//!
//! `VICTORY_GLYPH_DUMP=<folder>` saves the first level of every small 2D
//! texture of one level the title fills (once per content) as a PNG, to
//! find them: the picture over dark grey beside its alpha, named
//! `<w>x<h>-f<format>-m<mips>-<hash>.png`, and a line per texture in
//! `index.csv` (when, which memory, at once). A thread of its own decodes
//! and writes the pictures. `VICTORY_GLYPH_DUMP_ALL=1`: textures with mip
//! chains too.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use victory_formats::bc::Block;

// Used once a title's button texture is known (none in GTA VI: see above).
#[allow(dead_code)]
mod draw;
#[allow(dead_code)]
mod pictures;
mod replace;

/// One subresource of a texture's staging buffer, as a detiling filled it.
pub(crate) struct Part<'a> {
    /// The title's level it holds.
    pub mip: u32,
    pub width: u32,
    pub height: u32,
    /// Bytes between rows (of blocks, for block formats), and rows.
    pub pitch: usize,
    pub rows: usize,
    pub bytes: &'a mut [u8],
}

/// Whether a 2D texture of `format` whose first staged level is `width` x
/// `height` is looked at after its detilings ([`detiled`]).
pub(crate) fn looking(format: u32, width: u32, height: u32) -> bool {
    dumper().is_some() || (ps_glyphs() && replace::known(format, width, height))
}

/// Called after a detiling of a 2D texture that [`looking`] asked for, with
/// its parts (levels from the first staged on), its DXGI `format`, its
/// levels and where it lies in title memory.
pub(crate) fn detiled(format: u32, mips: u32, memory: usize, mut parts: Vec<Part<'_>>) {
    let Some(first) = parts.first() else { return };
    if let Some(dump) = dumper() {
        dump.offer(format, mips, memory, first);
    }
    if ps_glyphs() {
        replace::replace(format, &mut parts);
    }
}

/// Whether our PlayStation pictures replace the title's Xbox ones
/// (`VICTORY_PS_GLYPHS=1`; read once).
pub(crate) fn ps_glyphs() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("VICTORY_PS_GLYPHS").is_some_and(|v| v == "1");
        if on {
            tracing::info!("PlayStation button pictures in place of the Xbox ones (VICTORY_PS_GLYPHS)");
        }
        on
    })
}

/// How the bytes of a format become RGBA: block, or texel bytes and order.
#[derive(Clone, Copy)]
pub(super) enum Texels {
    Block(Block),
    Rgba,
    Bgra,
    R8,
    A8,
}

pub(super) fn texels(format: u32) -> Option<Texels> {
    Some(match format {
        27..=29 => Texels::Rgba,
        87 | 90 | 91 => Texels::Bgra,
        60..=62 => Texels::R8,
        65 => Texels::A8,
        f => Texels::Block(Block::of(f)?),
    })
}

/// 8-bit RGBA rows (`width * 4` bytes each) of `bytes`.
pub(super) fn rgba(kind: Texels, bytes: &[u8], pitch: usize, width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    match kind {
        Texels::Block(block) => block.decode_level(bytes, pitch, width, height),
        Texels::Rgba | Texels::Bgra | Texels::R8 | Texels::A8 => {
            let mut out = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let o = &mut out[(y * w + x) * 4..][..4];
                    match kind {
                        Texels::Rgba => o.copy_from_slice(&bytes[y * pitch + x * 4..][..4]),
                        Texels::Bgra => {
                            let p = &bytes[y * pitch + x * 4..][..4];
                            o.copy_from_slice(&[p[2], p[1], p[0], p[3]]);
                        }
                        Texels::R8 => {
                            let v = bytes[y * pitch + x];
                            o.copy_from_slice(&[v, v, v, 255]);
                        }
                        _ => {
                            let v = bytes[y * pitch + x];
                            o.copy_from_slice(&[255, 255, 255, v]);
                        }
                    }
                }
            }
            out
        }
    }
}

// The dump.

struct Picture {
    name: String,
    format: u32,
    width: u32,
    height: u32,
    pitch: usize,
    bytes: Vec<u8>,
}

struct Dump {
    folder: PathBuf,
    send: Mutex<Sender<Picture>>,
    /// Pictures offered per title address (a texture the title rewrites
    /// every frame is saved a few times only), the contents saved, and
    /// `index.csv`, written at once (the pictures by a thread of their own).
    seen: Mutex<(HashMap<usize, u32>, HashSet<[u8; 32]>, Option<std::fs::File>)>,
    started: Instant,
}

/// Versions of one texture saved at most.
const VERSIONS: u32 = 12;
/// The largest side saved: of single-channel textures (glyph caches), of
/// the others.
const LARGEST_SINGLE: u32 = 2048;
const LARGEST: u32 = 512;

fn dumper() -> Option<&'static Dump> {
    static DUMP: OnceLock<Option<Dump>> = OnceLock::new();
    DUMP.get_or_init(|| {
        let folder = PathBuf::from(std::env::var_os("VICTORY_GLYPH_DUMP")?);
        std::fs::create_dir_all(&folder).ok()?;
        let (send, take) = channel::<Picture>();
        let out = folder.clone();
        std::thread::Builder::new()
            .name("glyph dump".into())
            .spawn(move || write_pictures(&out, take))
            .ok()?;
        let mut index = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(folder.join("index.csv"))
            .ok();
        if let Some(index) = index.as_mut() {
            let _ = writeln!(index, "seconds,frame,memory,width,height,format,mip,mips,hash,file");
        }
        tracing::info!(folder = %folder.display(), "texture pictures saved (VICTORY_GLYPH_DUMP)");
        Some(Dump {
            folder,
            send: Mutex::new(send),
            seen: Mutex::new((HashMap::new(), HashSet::new(), index)),
            started: Instant::now(),
        })
    })
    .as_ref()
}

impl Dump {
    fn offer(&self, format: u32, mips: u32, memory: usize, f: &Part<'_>) {
        let Some(kind) = texels(format) else { return };
        let largest = if matches!(kind, Texels::R8 | Texels::A8) { LARGEST_SINGLE } else { LARGEST };
        // Pictures of the interface have one level; the world's have chains
        // (`VICTORY_GLYPH_DUMP_ALL=1`: those too).
        static ALL: OnceLock<bool> = OnceLock::new();
        let all = *ALL.get_or_init(|| std::env::var_os("VICTORY_GLYPH_DUMP_ALL").is_some_and(|v| v == "1"));
        if f.width < 8 || f.height < 8 || f.width > largest || f.height > largest || (mips > 1 && !all) {
            return;
        }
        let len = (f.pitch * f.rows).min(f.bytes.len());
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        let (versions, saved, index) = &mut *seen;
        let n = versions.entry(memory).or_default();
        if *n >= VERSIONS {
            return;
        }
        *n += 1;
        let hash = blake3::hash(&f.bytes[..len]);
        let short = &hash.to_hex()[..16];
        let name = format!("{}x{}-f{format}-m{mips}-{short}", f.width, f.height);
        if let Some(index) = index.as_mut() {
            let _ = writeln!(
                index,
                "{:.1},{},{memory:#x},{},{},{format},{},{mips},{short},{name}.png",
                self.started.elapsed().as_secs_f32(),
                crate::frame::current(),
                f.width,
                f.height,
                f.mip,
            );
        }
        if !saved.insert(*hash.as_bytes()) {
            return;
        }
        drop(seen);
        let picture = Picture {
            name,
            format,
            width: f.width,
            height: f.height,
            pitch: f.pitch,
            bytes: f.bytes[..len].to_vec(),
        };
        let _ = self.send.lock().unwrap_or_else(|e| e.into_inner()).send(picture);
        let _ = &self.folder;
    }
}

fn write_pictures(folder: &std::path::Path, take: std::sync::mpsc::Receiver<Picture>) {
    while let Ok(p) = take.recv() {
        let Some(kind) = texels(p.format) else { continue };
        let pixels = rgba(kind, &p.bytes, p.pitch, p.width, p.height);
        // Over dark grey, then the alpha as grey levels.
        let (w, h) = (p.width as usize, p.height as usize);
        let mut rgb = vec![0u8; w * 2 * h * 3];
        for y in 0..h {
            for x in 0..w {
                let t = &pixels[(y * w + x) * 4..][..4];
                let a = u32::from(t[3]);
                let over = |c: u8| ((u32::from(c) * a + 48 * (255 - a)) / 255) as u8;
                rgb[(y * 2 * w + x) * 3..][..3].copy_from_slice(&[over(t[0]), over(t[1]), over(t[2])]);
                rgb[(y * 2 * w + w + x) * 3..][..3].copy_from_slice(&[t[3]; 3]);
            }
        }
        let _ = std::fs::write(folder.join(format!("{}.png", p.name)), png(2 * p.width, p.height, &rgb));
        if p.width * p.height <= 512 * 512 {
            // The bytes too, to make a picture of ours in the same layout.
            let _ = std::fs::write(folder.join(format!("{}.bin", p.name)), &p.bytes);
        }
    }
}

/// A PNG of `width * height` pixels of 8-bit RGB.
fn png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let row = width as usize * 3;
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in rgb.chunks_exact(row.max(1)) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    let mut compressed = vec![0u8; zlib_rs::compress_bound(raw.len())];
    let (idat, _) = zlib_rs::compress_slice(&mut compressed, &raw, zlib_rs::DeflateConfig::new(3));
    chunk(&mut out, b"IDAT", idat);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend((data.len() as u32).to_be_bytes());
    let start = png.len();
    png.extend(kind);
    png.extend(data);
    let mut crc = !0u32;
    for &b in &png[start..] {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    png.extend((!crc).to_be_bytes());
}
