//! Persisted training session metadata with lazy-loaded round thumbnails.
//!
//! `training-sessions.v1` holds only compact text metadata (a few KiB total).
//! Round PNG thumbnails live under `<app-data>/training-sessions/<id>-<idx>.png`
//! and are decoded lazily only while the user is viewing the Training Sessions
//! tab, then dropped immediately on exit so inactive memory stays at zero.

use std::{
    fs::{self, File},
    io::{self, BufReader, BufWriter, ErrorKind, Write},
    path::Path,
    sync::Arc,
};

use png::{ColorType, Decoder, Encoder};
use xilem::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};

use crate::document::Document;

use super::{SaveMode, directory, replace};

const INDEX_FILE: &str = "training-sessions.v1";
const THUMB_DIR: &str = "training-sessions";
const MAX_INDEX_BYTES: u64 = 1024 * 1024;
const MAX_SESSIONS: usize = 100;
pub const MAX_SESSION_THUMBS: usize = 6;
const THUMB_MAX_SIDE: u32 = 160;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionThumb {
    pub width: u32,
    pub height: u32,
    pub pixels: Arc<Vec<u8>>,
}

impl SessionThumb {
    pub fn to_image_data(&self) -> ImageData {
        let cloned = Arc::clone(&self.pixels);
        ImageData {
            data: Blob::new(cloned),
            width: self.width,
            height: self.height,
            format: ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::Alpha,
        }
    }
}

/// One round inside a saved session. Pairing `seed` and `has_thumb` prevents
/// thumbnail-to-seed drift when a round is skipped blank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundMeta {
    pub seed: u64,
    pub has_thumb: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrainingSessionRecord {
    pub id: String,
    pub date: String,
    pub drill_id: String,
    pub mode: String,
    pub rounds: u16,
    pub marks: u32,
    pub duration_secs: u32,
    pub entries: Vec<RoundMeta>,
}

/// Capture a compact RGBA thumbnail of a practice sheet composited over white paper.
pub fn capture_session_thumb(doc: &Document) -> SessionThumb {
    let scale = f64::from(THUMB_MAX_SIDE) / f64::from(doc.width.max(doc.height).max(1));
    let width = (f64::from(doc.width) * scale).round().max(1.0) as u32;
    let height = (f64::from(doc.height) * scale).round().max(1.0) as u32;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let sy =
            doc.frame.y + ((f64::from(y) + 0.5) * f64::from(doc.height) / f64::from(height)) as i32;
        for x in 0..width {
            let sx = doc.frame.x
                + ((f64::from(x) + 0.5) * f64::from(doc.width) / f64::from(width)) as i32;
            let [r, g, b, a] = doc.sample(sx, sy);
            // Composite over opaque white paper so dark ink reads cleanly on dark UI cards.
            let inv = 255u16 - u16::from(a);
            let out_r = ((u16::from(r) * u16::from(a) + 255 * inv) / 255) as u8;
            let out_g = ((u16::from(g) * u16::from(a) + 255 * inv) / 255) as u8;
            let out_b = ((u16::from(b) * u16::from(a) + 255 * inv) / 255) as u8;
            pixels.extend_from_slice(&[out_r, out_g, out_b, 255]);
        }
    }
    SessionThumb {
        width,
        height,
        pixels: Arc::new(pixels),
    }
}

pub fn load_training_sessions() -> io::Result<Vec<TrainingSessionRecord>> {
    load_index_from(&directory()?)
}

pub fn load_training_session_thumbs(ids: &[String]) -> Vec<(String, Vec<(usize, SessionThumb)>)> {
    let Ok(root) = directory() else {
        return Vec::new();
    };
    load_thumbs_from(&root, ids)
}

pub fn save_training_session(
    record: &TrainingSessionRecord,
    thumbs: &[(usize, SessionThumb)],
) -> io::Result<()> {
    save_in(&directory()?, record, thumbs)
}

pub fn delete_training_session(id: &str) -> io::Result<()> {
    delete_in(&directory()?, id)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn encode_records(records: &[TrainingSessionRecord]) -> String {
    let mut out = String::new();
    for r in records {
        let entries: Vec<String> = r
            .entries
            .iter()
            .take(MAX_SESSION_THUMBS)
            .map(|e| format!("{:x}:{}", e.seed, u8::from(e.has_thumb)))
            .collect();
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            r.id,
            r.date,
            r.drill_id,
            r.mode,
            r.rounds,
            r.marks,
            r.duration_secs,
            entries.join(","),
        ));
    }
    out
}

fn decode_records(text: &str) -> io::Result<Vec<TrainingSessionRecord>> {
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split('\t');
        let (
            Some(id),
            Some(date),
            Some(drill_id),
            Some(mode),
            Some(rounds),
            Some(marks),
            Some(duration_secs),
            Some(entries_str),
        ) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        )
        else {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "Malformed training session row",
            ));
        };
        if !valid_id(id) || parts.next().is_some() {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "Invalid training session row",
            ));
        }
        let (Ok(rounds), Ok(marks), Ok(duration_secs)) =
            (rounds.parse(), marks.parse(), duration_secs.parse())
        else {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "Invalid training session counters",
            ));
        };
        let mut entries = Vec::new();
        for item in entries_str.split(',').filter(|s| !s.is_empty()) {
            let Some((seed_hex, flag)) = item.split_once(':') else {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    "Invalid training round entry",
                ));
            };
            let Ok(seed) = u64::from_str_radix(seed_hex, 16) else {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    "Invalid training round seed",
                ));
            };
            let has_thumb = match flag {
                "0" => false,
                "1" => true,
                _ => {
                    return Err(io::Error::new(
                        ErrorKind::InvalidData,
                        "Invalid training round thumb flag",
                    ));
                }
            };
            if entries.len() < MAX_SESSION_THUMBS {
                entries.push(RoundMeta { seed, has_thumb });
            }
        }
        rows.push(TrainingSessionRecord {
            id: id.to_owned(),
            date: date.to_owned(),
            drill_id: drill_id.to_owned(),
            mode: mode.to_owned(),
            rounds,
            marks,
            duration_secs,
            entries,
        });
    }
    Ok(rows)
}

/// Load metadata only — never decodes PNG thumbnails.
fn load_index_from(root: &Path) -> io::Result<Vec<TrainingSessionRecord>> {
    let index_path = root.join(INDEX_FILE);
    let text = match fs::read_to_string(&index_path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    if text.len() as u64 > MAX_INDEX_BYTES {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "Training sessions index exceeds limit",
        ));
    }
    decode_records(&text)
}

/// Decode thumbnails on demand strictly for the requested session IDs.
fn load_thumbs_from(root: &Path, ids: &[String]) -> Vec<(String, Vec<(usize, SessionThumb)>)> {
    let dir = root.join(THUMB_DIR);
    let mut loaded = Vec::with_capacity(ids.len());
    for id in ids {
        if !valid_id(id) {
            continue;
        }
        let mut thumbs = Vec::new();
        for idx in 0..MAX_SESSION_THUMBS {
            let path = dir.join(format!("{id}-{idx}.png"));
            if let Ok(thumb) = read_thumb_png(&path) {
                thumbs.push((idx, thumb));
            }
        }
        if !thumbs.is_empty() {
            loaded.push((id.clone(), thumbs));
        }
    }
    loaded
}

fn save_in(
    root: &Path,
    record: &TrainingSessionRecord,
    thumbs: &[(usize, SessionThumb)],
) -> io::Result<()> {
    if !valid_id(&record.id) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "Invalid training session id",
        ));
    }
    // Fail loudly on an unreadable/corrupt index instead of wiping prior history.
    let mut existing = load_index_from(root)?;
    let dir = root.join(THUMB_DIR);
    fs::create_dir_all(&dir)?;

    for (idx, thumb) in thumbs {
        if *idx < MAX_SESSION_THUMBS {
            let path = dir.join(format!("{}-{idx}.png", record.id));
            write_thumb_png(&path, thumb)?;
        }
    }

    existing.retain(|r| r.id != record.id);
    existing.insert(0, record.clone());

    let evicted_ids: Vec<String> = if existing.len() > MAX_SESSIONS {
        existing.drain(MAX_SESSIONS..).map(|r| r.id).collect()
    } else {
        Vec::new()
    };

    let encoded = encode_records(&existing);
    if let Err(err) = replace(&root.join(INDEX_FILE), SaveMode::Replace, |w| {
        w.write_all(encoded.as_bytes())
    }) {
        // Don't leave orphaned PNGs behind if updating the index fails.
        for (idx, _) in thumbs {
            if *idx < MAX_SESSION_THUMBS {
                let _ = fs::remove_file(dir.join(format!("{}-{idx}.png", record.id)));
            }
        }
        return Err(err);
    }
    for evicted_id in evicted_ids {
        remove_thumbs(&dir, &evicted_id);
    }
    Ok(())
}

fn delete_in(root: &Path, id: &str) -> io::Result<()> {
    if !valid_id(id) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "Invalid training session id",
        ));
    }
    // Preserve an unreadable/corrupt index instead of truncating it.
    let mut existing = load_index_from(root)?;
    existing.retain(|r| r.id != id);

    let encoded = encode_records(&existing);
    // Write index first so a failed write never destroys a session's thumbnails.
    replace(&root.join(INDEX_FILE), SaveMode::Replace, |w| {
        w.write_all(encoded.as_bytes())
    })?;
    remove_thumbs(&root.join(THUMB_DIR), id);
    Ok(())
}

fn remove_thumbs(dir: &Path, id: &str) {
    for idx in 0..MAX_SESSION_THUMBS {
        let _ = fs::remove_file(dir.join(format!("{id}-{idx}.png")));
    }
}

fn write_thumb_png(path: &Path, thumb: &SessionThumb) -> io::Result<()> {
    replace(path, SaveMode::Replace, |writer| {
        let mut encoder = Encoder::new(BufWriter::new(writer), thumb.width, thumb.height);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut png_writer = encoder
            .write_header()
            .map_err(|e| io::Error::other(e.to_string()))?;
        png_writer
            .write_image_data(&thumb.pixels)
            .map_err(|e| io::Error::other(e.to_string()))
    })
}

fn read_thumb_png(path: &Path) -> io::Result<SessionThumb> {
    let file = File::open(path)?;
    let decoder = Decoder::new(BufReader::new(file));
    let mut reader = decoder
        .read_info()
        .map_err(|e| io::Error::new(ErrorKind::InvalidData, e.to_string()))?;
    let buf_len = reader
        .output_buffer_size()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "Missing PNG output buffer size"))?;
    let mut buf = vec![0; buf_len];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| io::Error::new(ErrorKind::InvalidData, e.to_string()))?;
    if info.color_type != ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "Unexpected thumbnail PNG format",
        ));
    }
    buf.truncate(info.buffer_size());
    Ok(SessionThumb {
        width: info.width,
        height: info.height,
        pixels: Arc::new(buf),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn training_sessions_round_trip_metadata_and_lazy_thumbs() {
        let dir =
            std::env::temp_dir().join(format!("aglaia-training-sessions-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let doc = Document::new("Boxes".into(), 320, 228).unwrap();
        let thumb = capture_session_thumb(&doc);
        assert_eq!((thumb.width, thumb.height), (160, 114));

        let record = TrainingSessionRecord {
            id: uuid::Uuid::new_v4().to_string(),
            date: "2026-12-22".into(),
            drill_id: "boxes".into(),
            mode: "copy".into(),
            rounds: 3,
            marks: 24,
            duration_secs: 145,
            entries: vec![
                RoundMeta {
                    seed: 0x12AB,
                    has_thumb: false,
                },
                RoundMeta {
                    seed: 0x34CD,
                    has_thumb: true,
                },
            ],
        };
        save_in(&dir, &record, &[(1, thumb.clone())]).unwrap();

        // Metadata load stays free of pixel buffers.
        let loaded = load_index_from(&dir).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0], record);

        // Thumbnails load only on demand and keep exact round index pairing.
        let thumbs = load_thumbs_from(&dir, std::slice::from_ref(&record.id));
        assert_eq!(thumbs.len(), 1);
        assert_eq!(thumbs[0].1.len(), 1);
        assert_eq!(thumbs[0].1[0].0, 1);
        assert_eq!(thumbs[0].1[0].1.pixels, thumb.pixels);

        delete_in(&dir, &record.id).unwrap();
        assert!(load_index_from(&dir).unwrap().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_index_is_never_overwritten_on_save_or_delete() {
        let dir =
            std::env::temp_dir().join(format!("aglaia-training-corrupt-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let index_path = dir.join(INDEX_FILE);
        fs::write(&index_path, "corrupt\tgarbage\n").unwrap();

        let record = TrainingSessionRecord {
            id: uuid::Uuid::new_v4().to_string(),
            date: "2026-12-22".into(),
            drill_id: "boxes".into(),
            mode: "copy".into(),
            rounds: 1,
            marks: 1,
            duration_secs: 5,
            entries: vec![],
        };
        assert!(save_in(&dir, &record, &[]).is_err());
        assert!(delete_in(&dir, &record.id).is_err());
        assert_eq!(
            fs::read_to_string(&index_path).unwrap(),
            "corrupt\tgarbage\n"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
