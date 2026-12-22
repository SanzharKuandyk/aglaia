#[cfg(test)]
use std::time::Instant;
use std::{
    io::{self, Read, Write},
    sync::Arc,
};

use xilem::{
    kurbo::Point,
    peniko::{Blob, ImageAlphaType, ImageData, ImageFormat},
};

use crate::document::{
    Blend, ColorSet, ColorSetId, Document, EDGE, Frame, InkPath, Layer, LayerContent, LayerId,
    MAX_COLOR_SETS, MAX_LAYERS, MAX_NAME, MAX_PATH_POINTS, MAX_PATHS, MAX_POINTS, MAX_SET_SWATCHES,
    MAX_SIDE, MAX_TILES, PlacedImage, Placement, Resolution, TILE_BYTES, Tile, TileKey,
    WORLD_LIMIT, image::rgba_len,
};

const TILED: &[u8; 8] = b"INSOMN03";
const WITH_REFERENCES: &[u8; 8] = b"INSOMN04";
const EXTENDED: &[u8; 8] = b"INSOMN05";
const COMPRESSED: &[u8; 8] = b"INSOMN06";
const WITH_FOLDERS: &[u8; 8] = b"INSOMN07";
const WITH_RESOLUTION: &[u8; 8] = b"INSOMN08";
const WITH_PALETTES: &[u8; 8] = b"INSOMN09";
const VISIBLE: u8 = 1;
const LOCKED: u8 = 1 << 1;
const ALPHA_LOCKED: u8 = 1 << 2;
const FILL_REFERENCE: u8 = 1 << 3;
const CLIPPED: u8 = 1 << 4;
const TILED_FLAGS: u8 = VISIBLE | LOCKED | ALPHA_LOCKED;
const RLE_THRESHOLD_BYTES: usize = TILE_BYTES * 4 / 5;

pub(super) fn encode(doc: &Document, mut w: impl Write) -> io::Result<()> {
    fn name(w: &mut impl Write, s: &str) -> io::Result<()> {
        w.write_all(&[s.len() as u8])?;
        w.write_all(s.as_bytes())
    }

    // Use INSOMN06 only when a raster pixel tile actually benefits from RLE;
    // otherwise preserve older headers so plain drafts remain readable in earlier builds.
    let mut rle_tiles: Vec<Option<Vec<u8>>> = Vec::new();
    let mut use_compressed = false;
    for layer in &doc.layers {
        if layer.is_raster() {
            for tile in layer.raster().values() {
                if let Tile::Pixels(data) = tile {
                    let encoded = encode_rle_tile(data);
                    if encoded.len() <= RLE_THRESHOLD_BYTES {
                        use_compressed = true;
                        rle_tiles.push(Some(encoded));
                    } else {
                        rle_tiles.push(None);
                    }
                }
            }
        }
    }
    let has_palettes =
        !doc.color_sets.is_empty() || doc.layers.iter().any(|layer| layer.color_set.is_some());
    let has_resolution = has_palettes || doc.resolution != Resolution::DEFAULT;
    let has_folders = has_resolution
        || doc.layers.len() > usize::from(u8::MAX)
        || doc
            .layers
            .iter()
            .any(|layer| layer.is_folder() || layer.parent.is_some());
    let has_extended = doc
        .layers
        .iter()
        .any(|layer| layer.clipped || !layer.blend.is_legacy());
    let has_references = doc.layers.iter().any(|layer| layer.fill_reference);
    w.write_all(if has_palettes {
        WITH_PALETTES
    } else if has_resolution {
        WITH_RESOLUTION
    } else if has_folders {
        WITH_FOLDERS
    } else if use_compressed {
        COMPRESSED
    } else if has_extended {
        EXTENDED
    } else if has_references {
        WITH_REFERENCES
    } else {
        TILED
    })?;
    let mut rle_iter = rle_tiles.into_iter();
    w.write_all(&doc.width.to_le_bytes())?;
    w.write_all(&doc.height.to_le_bytes())?;
    w.write_all(&doc.frame.x.to_le_bytes())?;
    w.write_all(&doc.frame.y.to_le_bytes())?;
    w.write_all(&[u8::from(doc.frame.infinite)])?;
    if has_resolution {
        w.write_all(&doc.resolution.ppi().to_le_bytes())?;
    }
    name(&mut w, &doc.name)?;
    if has_palettes {
        if doc.color_sets.len() > MAX_COLOR_SETS {
            return Err(invalid());
        }
        w.write_all(&[doc.color_sets.len() as u8])?;
        for set in &doc.color_sets {
            if set.id.0 == 0 || set.colors.len() > MAX_SET_SWATCHES {
                return Err(invalid());
            }
            w.write_all(&set.id.0.to_le_bytes())?;
            name(&mut w, &set.name)?;
            w.write_all(&[set.colors.len() as u8])?;
            for rgb in &set.colors {
                w.write_all(rgb)?;
            }
        }
    }
    if has_folders {
        w.write_all(&(doc.layers.len() as u16).to_le_bytes())?;
    } else {
        w.write_all(&[doc.layers.len() as u8])?;
    }
    for layer in &doc.layers {
        if !layer.is_raster() && layer.alpha_locked {
            return Err(invalid());
        }
        if has_folders {
            w.write_all(&layer.id.0.to_le_bytes())?;
            w.write_all(&layer.parent.map_or(0u32, |p| p.0).to_le_bytes())?;
        }
        if has_palettes {
            if let Some(id) = layer.color_set
                && doc.color_set(id).is_none()
            {
                return Err(invalid());
            }
            w.write_all(&layer.color_set.map_or(0u32, |id| id.0).to_le_bytes())?;
        }
        name(&mut w, &layer.name)?;
        let mut flags = 0;
        for (enabled, bit) in [
            (layer.visible, VISIBLE),
            (layer.locked, LOCKED),
            (layer.alpha_locked, ALPHA_LOCKED),
            (layer.fill_reference, FILL_REFERENCE),
            (layer.clipped, CLIPPED),
        ] {
            if enabled {
                flags |= bit;
            }
        }
        w.write_all(&[flags, layer.opacity])?;
        if let LayerContent::Folder { collapsed } = layer.content {
            w.write_all(&[layer.blend as u8, 3, u8::from(collapsed)])?;
            continue;
        }
        if let Some(image) = layer.image() {
            if !image.valid() {
                return Err(invalid());
            }
            w.write_all(&[layer.blend as u8, 2])?;
            w.write_all(&image.data.width.to_le_bytes())?;
            w.write_all(&image.data.height.to_le_bytes())?;
            let p = image.placement;
            for value in [p.center.x, p.center.y, p.scale, p.angle] {
                w.write_all(&value.to_le_bytes())?;
            }
            w.write_all(image.data.data.as_ref())?;
            continue;
        }
        w.write_all(&[layer.blend as u8, u8::from(layer.is_vector())])?;
        if layer.is_vector() {
            write_paths(layer, &mut w)?;
            continue;
        }
        w.write_all(&(layer.tile_count() as u32).to_le_bytes())?;
        for (key, tile) in layer.raster() {
            w.write_all(&key.x.to_le_bytes())?;
            w.write_all(&key.y.to_le_bytes())?;
            match tile {
                Tile::Pixels(data) => {
                    if let Some(compressed) = rle_iter.next().flatten() {
                        w.write_all(&[2])?;
                        w.write_all(&(compressed.len() as u32).to_le_bytes())?;
                        w.write_all(&compressed)?;
                    } else {
                        w.write_all(&[0])?;
                        w.write_all(data)?;
                    }
                }
                Tile::Solid(color) => {
                    w.write_all(&[1])?;
                    w.write_all(color)?;
                }
            }
        }
    }
    Ok(())
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid or unsupported draft")
}

fn bytes<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b)?;
    Ok(b)
}

fn number(r: &mut impl Read) -> io::Result<u32> {
    Ok(u32::from_le_bytes(bytes(r)?))
}

fn byte(r: &mut impl Read) -> io::Result<u8> {
    Ok(bytes::<1>(r)?[0])
}

fn name(r: &mut impl Read) -> io::Result<String> {
    let length = byte(r)? as usize;
    if !(1..=MAX_NAME).contains(&length) {
        return Err(invalid());
    }
    let mut b = vec![0; length];
    r.read_exact(&mut b)?;
    let s = String::from_utf8(b).map_err(|_| invalid())?;
    if s.trim().is_empty() || s.chars().any(char::is_control) {
        return Err(invalid());
    }
    Ok(s)
}

fn allowed_layer_flags(version: &[u8; 8]) -> io::Result<u8> {
    Ok(match version {
        WITH_PALETTES | WITH_RESOLUTION | WITH_FOLDERS | COMPRESSED | EXTENDED => {
            TILED_FLAGS | FILL_REFERENCE | CLIPPED
        }
        WITH_REFERENCES => TILED_FLAGS | FILL_REFERENCE,
        TILED => TILED_FLAGS,
        b"INSOMN02" | b"INSOMN01" => VISIBLE,
        _ => return Err(invalid()),
    })
}

/// Read the dimensions without allocating document layers or pixel data.
pub(super) fn dimensions(mut r: impl Read) -> io::Result<(u32, u32)> {
    allowed_layer_flags(&bytes::<8>(&mut r)?)?;
    Ok((number(&mut r)?, number(&mut r)?))
}

pub(super) fn decode(mut r: impl Read) -> io::Result<Document> {
    let version = bytes::<8>(&mut r)?;
    let allowed_flags = allowed_layer_flags(&version)?;
    let with_palettes = &version == WITH_PALETTES;
    let with_resolution = matches!(&version, WITH_RESOLUTION | WITH_PALETTES);
    let with_folders = matches!(&version, WITH_FOLDERS | WITH_RESOLUTION | WITH_PALETTES);
    let tiled = matches!(
        &version,
        TILED
            | WITH_REFERENCES
            | EXTENDED
            | COMPRESSED
            | WITH_FOLDERS
            | WITH_RESOLUTION
            | WITH_PALETTES
    );
    let extended = matches!(
        &version,
        EXTENDED | COMPRESSED | WITH_FOLDERS | WITH_RESOLUTION | WITH_PALETTES
    );
    let compressed = matches!(
        &version,
        COMPRESSED | WITH_FOLDERS | WITH_RESOLUTION | WITH_PALETTES
    );
    let width = number(&mut r)?;
    let height = number(&mut r)?;
    let frame = if tiled {
        let x = number(&mut r)? as i32;
        let y = number(&mut r)? as i32;
        if x.unsigned_abs().max(y.unsigned_abs()) > WORLD_LIMIT as u32 - MAX_SIDE {
            return Err(invalid());
        }
        Frame {
            x,
            y,
            infinite: match byte(&mut r)? {
                0 => false,
                1 => true,
                _ => return Err(invalid()),
            },
        }
    } else {
        Frame::default()
    };
    let resolution = if with_resolution {
        Resolution::new(number(&mut r)?).map_err(|_| invalid())?
    } else {
        Resolution::default()
    };
    let mut doc = Document::new(name(&mut r)?, width, height).map_err(|_| invalid())?;
    doc.resolution = resolution;
    doc.frame = frame;
    if with_palettes {
        let set_count = byte(&mut r)? as usize;
        if set_count > MAX_COLOR_SETS {
            return Err(invalid());
        }
        let mut set_ids = std::collections::BTreeSet::new();
        for _ in 0..set_count {
            let raw_id = number(&mut r)?;
            if raw_id == 0 || !set_ids.insert(raw_id) {
                return Err(invalid());
            }
            let set_name = name(&mut r)?;
            let color_count = byte(&mut r)? as usize;
            if color_count > MAX_SET_SWATCHES {
                return Err(invalid());
            }
            let mut colors = Vec::with_capacity(color_count);
            for _ in 0..color_count {
                colors.push(bytes::<3>(&mut r)?);
            }
            doc.color_sets
                .push(ColorSet::new(ColorSetId(raw_id), set_name, colors).map_err(|_| invalid())?);
        }
    }
    let count = if with_folders {
        usize::from(u16::from_le_bytes(bytes::<2>(&mut r)?))
    } else {
        byte(&mut r)? as usize
    };
    if !(1..=MAX_LAYERS).contains(&count) {
        return Err(invalid());
    }
    doc.layers.clear();
    let mut remaining = MAX_TILES;
    let mut points_left = MAX_POINTS;
    for index in 1..=count {
        let (id, parent) = if with_folders {
            let raw_id = number(&mut r)?;
            let raw_parent = number(&mut r)?;
            if raw_id == 0 {
                return Err(invalid());
            }
            (
                LayerId(raw_id),
                (raw_parent != 0).then_some(LayerId(raw_parent)),
            )
        } else {
            (LayerId(index as u32), None)
        };
        let mut layer = Layer::new(id);
        layer.parent = parent;
        if with_palettes {
            let raw_set = number(&mut r)?;
            if raw_set != 0 {
                let set_id = ColorSetId(raw_set);
                if doc.color_set(set_id).is_none() {
                    return Err(invalid());
                }
                layer.color_set = Some(set_id);
            }
        }
        layer.name = name(&mut r)?;
        let flags = byte(&mut r)?;
        if flags & !allowed_flags != 0 {
            return Err(invalid());
        }
        layer.visible = flags & VISIBLE != 0;
        layer.locked = flags & LOCKED != 0;
        layer.alpha_locked = flags & ALPHA_LOCKED != 0;
        layer.fill_reference = flags & FILL_REFERENCE != 0;
        layer.clipped = flags & CLIPPED != 0;
        if &version != b"INSOMN01" {
            layer.opacity = byte(&mut r)?;
            if layer.opacity > 100 {
                return Err(invalid());
            }
        }
        if tiled {
            let blend = Blend::from_byte(byte(&mut r)?).ok_or_else(invalid)?;
            if !extended && !blend.is_legacy() {
                return Err(invalid());
            }
            layer.blend = blend;
            match byte(&mut r)? {
                0 => {}
                2 if !layer.alpha_locked => {
                    layer.content = read_image(&mut r, &mut remaining)?;
                    doc.layers.push(layer);
                    continue;
                }
                1 if !layer.alpha_locked => {
                    layer.content = read_paths(&mut r, &mut points_left)?;
                    doc.layers.push(layer);
                    continue;
                }
                3 if with_folders && !layer.alpha_locked && layer.parent.is_none() => {
                    let collapsed = match byte(&mut r)? {
                        0 => false,
                        1 => true,
                        _ => return Err(invalid()),
                    };
                    layer.content = LayerContent::Folder { collapsed };
                    doc.layers.push(layer);
                    continue;
                }
                _ => return Err(invalid()),
            }
        }
        let tiles = number(&mut r)? as usize;
        remaining = remaining.checked_sub(tiles).ok_or_else(invalid)?;
        for _ in 0..tiles {
            let key = TileKey {
                x: number(&mut r)? as i32,
                y: number(&mut r)? as i32,
            };
            let range = -(WORLD_LIMIT / EDGE as i32)..(WORLD_LIMIT / EDGE as i32);
            let legacy_oob = !tiled
                && (key.x as u32 >= width.div_ceil(EDGE) || key.y as u32 >= height.div_ceil(EDGE));
            if legacy_oob
                || !range.contains(&key.x)
                || !range.contains(&key.y)
                || layer.raster().contains_key(&key)
            {
                return Err(invalid());
            }
            let tag = if tiled { byte(&mut r)? } else { 0 };
            let tile = match tag {
                0 => {
                    let mut tile = vec![0; TILE_BYTES];
                    r.read_exact(&mut tile)?;
                    Tile::Pixels(Arc::new(tile))
                }
                1 => Tile::Solid(bytes(&mut r)?),
                2 if compressed => Tile::Pixels(Arc::new(decode_rle_tile(&mut r)?)),
                _ => return Err(invalid()),
            };
            layer.raster_mut().insert(key, tile);
        }
        doc.layers.push(layer);
    }
    if with_folders {
        let mut ids = std::collections::BTreeSet::new();
        for layer in &doc.layers {
            if !ids.insert(layer.id) {
                return Err(invalid());
            }
        }
        for layer in &doc.layers {
            if let Some(parent_id) = layer.parent
                && !doc
                    .layers
                    .iter()
                    .any(|f| f.id == parent_id && f.is_folder())
            {
                return Err(invalid());
            }
        }
        if !doc.layers.iter().any(|l| !l.is_folder()) {
            return Err(invalid());
        }
    }
    if r.read(&mut [0])? != 0 {
        return Err(invalid());
    }
    Ok(doc)
}

/// PackBits-style 4-byte RGBA pixel run-length encoding for sparse raster tiles.
/// Header byte `0..=127` encodes `h + 1` literal pixels; `128..=255` encodes
/// `(h - 128) + 2` repetitions of the single 4-byte pixel that follows.
fn encode_rle_tile(data: &[u8]) -> Vec<u8> {
    let pixels = data.as_chunks::<4>().0;
    let mut out = Vec::with_capacity(pixels.len() / 2);
    let mut i = 0;
    while i < pixels.len() {
        let mut run = 1usize;
        while i + run < pixels.len() && run < 129 && pixels[i + run] == pixels[i] {
            run += 1;
        }
        if run >= 2 {
            out.push((128 + (run - 2)) as u8);
            out.extend_from_slice(&pixels[i]);
            i += run;
            continue;
        }
        let start = i;
        i += 1;
        while i < pixels.len() && i - start < 128 {
            if i + 1 < pixels.len() && pixels[i] == pixels[i + 1] {
                break;
            }
            i += 1;
        }
        out.push((i - start - 1) as u8);
        for pixel in &pixels[start..i] {
            out.extend_from_slice(pixel);
        }
    }
    out
}

fn decode_rle_tile(r: &mut impl Read) -> io::Result<Vec<u8>> {
    let encoded_len = number(r)? as usize;
    if encoded_len == 0 || encoded_len > TILE_BYTES + 2048 {
        return Err(invalid());
    }
    let mut encoded = vec![0u8; encoded_len];
    r.read_exact(&mut encoded)?;
    let mut out = Vec::with_capacity(TILE_BYTES);
    let mut pos = 0;
    while pos < encoded.len() {
        let header = encoded[pos];
        pos += 1;
        if header < 128 {
            let count = usize::from(header) + 1;
            let byte_len = count * 4;
            if pos + byte_len > encoded.len() || out.len() + byte_len > TILE_BYTES {
                return Err(invalid());
            }
            out.extend_from_slice(&encoded[pos..pos + byte_len]);
            pos += byte_len;
        } else {
            let count = usize::from(header - 128) + 2;
            let byte_len = count * 4;
            if pos + 4 > encoded.len() || out.len() + byte_len > TILE_BYTES {
                return Err(invalid());
            }
            let pixel = &encoded[pos..pos + 4];
            pos += 4;
            for _ in 0..count {
                out.extend_from_slice(pixel);
            }
        }
    }
    if out.len() != TILE_BYTES {
        return Err(invalid());
    }
    Ok(out)
}

fn read_image(r: &mut impl Read, remaining: &mut usize) -> io::Result<LayerContent> {
    let (width, height) = (number(r)?, number(r)?);
    let len = rgba_len(width, height).ok_or_else(invalid)?;
    *remaining = remaining
        .checked_sub(len.div_ceil(TILE_BYTES))
        .ok_or_else(invalid)?;
    let mut value = || bytes(r).map(f64::from_le_bytes);
    let placement = Placement {
        center: Point::new(value()?, value()?),
        scale: value()?,
        angle: value()?,
    };
    let mut pixels = vec![0; len];
    r.read_exact(&mut pixels)?;
    let image = PlacedImage {
        data: ImageData {
            width,
            height,
            data: Blob::new(Arc::new(pixels)),
            format: ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::Alpha,
        },
        placement,
    };
    if !image.valid() {
        return Err(invalid());
    }
    Ok(LayerContent::Image(image))
}

fn write_paths(layer: &Layer, w: &mut impl Write) -> io::Result<()> {
    w.write_all(&(layer.paths().len() as u32).to_le_bytes())?;
    for path in layer.paths() {
        // Width zero was invalid in INSOMN03. Use it as an escape only for
        // wide strokes, so existing files keep their byte-for-byte layout.
        if let Ok(width) = u8::try_from(path.width) {
            w.write_all(&[width])?;
        } else {
            w.write_all(&[0])?;
            w.write_all(&path.width.to_le_bytes())?;
        }
        w.write_all(&path.color)?;
        w.write_all(&(path.points.len() as u32).to_le_bytes())?;
        for p in &path.points {
            w.write_all(&p.x.to_le_bytes())?;
            w.write_all(&p.y.to_le_bytes())?;
        }
    }
    Ok(())
}

fn read_paths(r: &mut impl Read, points_left: &mut usize) -> io::Result<LayerContent> {
    let count = number(r)? as usize;
    if count > MAX_PATHS {
        return Err(invalid());
    }
    let mut paths = Vec::with_capacity(count);
    for _ in 0..count {
        let width = match byte(r)? {
            0 => number(r)?,
            width => u32::from(width),
        };
        let color = bytes(r)?;
        let size = number(r)? as usize;
        if size > MAX_PATH_POINTS {
            return Err(invalid());
        }
        *points_left = points_left.checked_sub(size).ok_or_else(invalid)?;
        let mut points = Vec::with_capacity(size);
        for _ in 0..size {
            points.push(Point::new(
                f64::from_le_bytes(bytes(r)?),
                f64::from_le_bytes(bytes(r)?),
            ));
        }
        paths.push(Arc::new(
            InkPath::new(points, width, color).map_err(|_| invalid())?,
        ));
    }
    Ok(LayerContent::Vector(paths))
}

#[cfg(test)]
mod tests {
    use crate::editor::Session;

    use super::*;

    #[test]
    fn resolution_round_trips_and_defaults_for_older_drafts() {
        let mut doc = Document::new("Print".into(), 160, 100).unwrap();
        let mut old = Vec::new();
        encode(&doc, &mut old).unwrap();
        assert_eq!(decode(&old[..]).unwrap().resolution, Resolution::DEFAULT);
        doc.resolution = Resolution::new(600).unwrap();
        let mut bytes = Vec::new();
        encode(&doc, &mut bytes).unwrap();
        assert_eq!(&bytes[..8], WITH_RESOLUTION);
        let restored = decode(&bytes[..]).unwrap();
        assert_eq!(restored.resolution.ppi(), 600);
        assert_eq!(restored.frame_rect(), doc.frame_rect());
        bytes[25..29].copy_from_slice(&0u32.to_le_bytes());
        assert!(decode(&bytes[..]).is_err());
    }

    #[test]
    fn placed_image_round_trip_export_undo_and_rasterize() {
        use crate::workspace::{export, reference};

        let mut s = Session::new(Document::new("Image".into(), 8, 8).unwrap());
        let pixels = vec![255_u8, 0, 0, 255, 0, 0, 255, 128];
        let data = ImageData {
            width: 2,
            height: 1,
            format: ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::Alpha,
            data: Blob::new(Arc::new(pixels.clone())),
        };
        s.paste_image(data).unwrap();
        let original = s.current_layer().image().unwrap().placement;
        let placement = Placement {
            center: Point::new(2., 1.5),
            ..original
        };
        s.transform_image(placement).unwrap();
        let mut bytes = Vec::new();
        encode(&s.document, &mut bytes).unwrap();
        let doc = decode(&bytes[..]).unwrap();
        let image = doc.layers[1].image().unwrap();
        assert_eq!(image.placement, placement);
        assert_eq!(image.data.data.as_ref(), pixels);
        let mut png = Vec::new();
        export::png(&doc, true, &mut png).unwrap();
        let exported = reference::decode(&png).unwrap();
        assert_eq!(&exported.data.as_ref()[36..44], pixels);
        assert!(s.prepare_fill(Point::new(1., 1.)).is_err());
        let tiles = s.prepare_rasterize().unwrap().run().unwrap();
        s.install_raster(tiles).unwrap();
        assert_eq!(s.current_layer().pixel(2, 1), Some([0, 0, 255, 128]));
        s.undo();
        assert_eq!(s.current_layer().image().unwrap().placement, placement);
        s.undo();
        assert_eq!(s.current_layer().image().unwrap().placement, original);
        s.undo();
        assert_eq!(s.document.layers.len(), 1);
        s.redo();
        s.redo();
        s.redo();
        assert_eq!(s.current_layer().pixel(2, 1), Some([0, 0, 255, 128]));
        let scale = bytes.len() - pixels.len() - 16;
        bytes[scale..scale + 8].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(decode(&bytes[..]).is_err());
    }

    #[test]
    fn reference_flags_round_trip_only_in_projects_that_use_them() {
        let mut s = Session::new(Document::new("Study".into(), 64, 64).unwrap());
        s.create_layer(true, Blend::Normal).unwrap();
        let mut bytes = Vec::new();
        encode(&s.document, &mut bytes).unwrap();
        assert!(bytes.starts_with(TILED));
        assert!(!decode(&bytes[..]).unwrap().layers[1].fill_reference);
        s.toggle_fill_reference();
        s.toggle_lock();
        bytes.clear();
        encode(&s.document, &mut bytes).unwrap();
        assert!(bytes.starts_with(WITH_REFERENCES));
        let restored = decode(&bytes[..]).unwrap();
        assert!(!restored.layers[0].fill_reference);
        assert!(restored.layers[1].fill_reference && restored.layers[1].locked);
        bytes[..TILED.len()].copy_from_slice(TILED);
        assert!(decode(&bytes[..]).is_err());
    }

    #[test]
    fn alpha_lock_round_trips_for_raster_but_is_invalid_for_vector() {
        let mut s = Session::new(Document::new("Study".into(), 64, 64).unwrap());
        s.document.layers[0].alpha_locked = true;
        let mut data = Vec::new();
        encode(&s.document, &mut data).unwrap();
        assert!(decode(&data[..]).unwrap().layers[0].alpha_locked);

        s.create_layer(true, Blend::Normal).unwrap();
        data.clear();
        encode(&s.document, &mut data).unwrap();
        let vector_flags = data.len() - 8;
        data[vector_flags] |= 4;
        assert!(decode(&data[..]).is_err());
        s.document.layers[1].alpha_locked = true;
        assert!(encode(&s.document, Vec::new()).is_err());
    }

    #[test]
    fn wide_tools_reach_outer_tiles_and_vector_width_survives_save() {
        let mut s = Session::new(Document::new("Wide".into(), 640, 640).unwrap());
        s.set_tool_diameter(512);
        let center = Point::new(320.25, 320.25);
        s.begin(center).unwrap();
        s.finish();
        let edge = (524, 320);
        assert!(
            s.current_layer()
                .pixel(edge.0, edge.1)
                .is_some_and(|p| p[3] > 0)
        );
        s.tool = crate::editor::Tool::Eraser;
        s.set_tool_diameter(512);
        s.begin(center).unwrap();
        s.finish();
        assert!(
            s.current_layer()
                .pixel(edge.0, edge.1)
                .is_none_or(|p| p[3] == 0)
        );
        s.tool = crate::editor::Tool::Brush;
        s.create_layer(true, Blend::Normal).unwrap();
        s.add_path(vec![center, center + (0., 1.)]).unwrap();
        let mut data = Vec::new();
        encode(&s.document, &mut data).unwrap();
        let doc = decode(&data[..]).unwrap();
        assert_eq!(doc.sample(524, 320), s.brush.ink);
    }

    #[test]
    fn round_trip_preserves_pixels_and_hidden_layers() {
        let mut s = Session::new(Document::new("Study".into(), 600, 400).unwrap());
        s.begin((275., 20.).into()).unwrap();
        s.finish();
        s.add_layer().unwrap();
        s.toggle(s.active());
        let mut data = vec![];
        encode(&s.document, &mut data).unwrap();
        let d = decode(&data[..]).unwrap();
        assert_eq!(d.sample(275, 20), s.brush.ink);
        assert!(!d.layers[1].visible);
        assert_eq!(d.name, "Study");
        assert!(decode(&data[..data.len() - 1]).is_err());
        data.push(42);
        assert!(decode(&data[..]).is_err());
        data[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&data[..]).is_err());
    }

    #[test]
    fn signed_frame_and_locked_vectors_round_trip() {
        let mut s = Session::new(Document::new("Profile".into(), 128, 128).unwrap());
        let frame = Frame {
            x: -128,
            y: -128,
            infinite: true,
        };
        s.resize(frame, 128, 128).unwrap();
        let job = s.prepare_fill((-90., -90.).into()).unwrap();
        s.install_fill(job.run().unwrap());
        assert!(matches!(
            s.current_layer().raster().values().next(),
            Some(Tile::Solid(_))
        ));
        s.create_layer(true, Blend::Screen).unwrap();
        s.brush.ink = [230, 90, 45, 255];
        s.add_path(vec![(-120., -80.).into(), (-4., -80.).into()])
            .unwrap();
        let color = s.document.sample(-40, -80);
        s.toggle_lock();
        assert!(s.remove_path().is_err() && s.adjust_path(None).is_err());
        let mut data = Vec::new();
        encode(&s.document, &mut data).unwrap();
        assert!(data.len() < 256);
        let d = decode(&data[..]).unwrap();
        assert_eq!(d.frame, frame);
        assert_eq!(d.sample(-40, -80), color);
        assert!(d.layers[1].is_vector() && d.layers[1].locked);
        assert_eq!(d.layers[1].blend, Blend::Screen);
        s.undo();
        assert!(s.select_path((-40., -80.).into(), 1.));
        s.adjust_path(Some((0., 20.).into())).unwrap();
        assert_ne!(s.document.sample(-40, -80), color);
        s.undo();
        assert_eq!(s.document.sample(-40, -80), color);
    }

    #[test]
    fn draft_versions_validate_opacity_and_preserve_legacy_defaults() {
        let mut doc = Document::new("Study".into(), 64, 64).unwrap();
        doc.layers[0].opacity = 38;
        let mut data = vec![];
        encode(&doc, &mut data).unwrap();
        assert_eq!(decode(&data[..]).unwrap().layers[0].opacity, 38);
        let opacity_offset = data.len() - 7;
        data[opacity_offset] = 101;
        assert!(decode(&data[..]).is_err());
        data[opacity_offset] = 38;
        data.drain(opacity_offset + 1..opacity_offset + 3);
        data.drain(16..25);
        data[..8].copy_from_slice(b"INSOMN02");
        assert_eq!(decode(&data[..]).unwrap().layers[0].opacity, 38);
        assert!(!decode(&data[..]).unwrap().layers[0].alpha_locked);
        data.remove(opacity_offset - 9);
        data[..8].copy_from_slice(b"INSOMN01");
        assert_eq!(decode(&data[..]).unwrap().layers[0].opacity, 100);
    }

    #[test]
    fn extended_blends_and_clipping_use_insomn05_while_plain_drafts_stay_insomn03() {
        let mut doc = Document::new("Render".into(), 64, 64).unwrap();
        let mut plain = vec![];
        encode(&doc, &mut plain).unwrap();
        assert_eq!(&plain[..8], TILED);

        let mut clipped = Layer::new(LayerId(2));
        clipped.clipped = true;
        clipped.blend = Blend::SoftLight;
        clipped.opacity = 72;
        doc.layers.push(clipped);

        let mut glow = Layer::new(LayerId(3));
        glow.clipped = true;
        glow.blend = Blend::Add;
        doc.layers.push(glow);

        let mut extended = vec![];
        encode(&doc, &mut extended).unwrap();
        assert_eq!(&extended[..8], EXTENDED);

        let decoded = decode(&extended[..]).unwrap();
        assert!(!decoded.layers[0].clipped);
        assert!(decoded.layers[1].clipped);
        assert_eq!(decoded.layers[1].blend, Blend::SoftLight);
        assert_eq!(decoded.layers[1].opacity, 72);
        assert!(decoded.layers[2].clipped);
        assert_eq!(decoded.layers[2].blend, Blend::Add);

        // Older headers must still reject extended flags/blends.
        extended[..8].copy_from_slice(WITH_REFERENCES);
        assert!(decode(&extended[..]).is_err());
    }

    #[test]
    fn compressed_rle_tiles_shrink_sparse_lineart_and_round_trip() {
        let mut doc = Document::new("Lineart".into(), 256, 256).unwrap();
        let mut tile = Tile::default();
        // Simulate sparse character lineart across a 128x128 tile.
        for i in 0..128 {
            let offset = (i * 128 + i) * 4;
            tile.edit()[offset..offset + 4].copy_from_slice(&[28, 32, 42, 255]);
        }
        doc.layers[0]
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, tile);

        let mut encoded = Vec::new();
        encode(&doc, &mut encoded).unwrap();
        assert_eq!(&encoded[..8], COMPRESSED);
        // Raw tile alone is 65,536 bytes; sparse RLE should be well under 5 KB.
        assert!(
            encoded.len() < 5_000,
            "expected >10x compression on sparse lineart, got {} bytes",
            encoded.len()
        );
        let decoded = decode(encoded.as_slice()).unwrap();
        assert_eq!(decoded.layers[0].pixel(42, 42), Some([28, 32, 42, 255]));
        assert_eq!(decoded.layers[0].pixel(42, 43), Some([0; 4]));
    }

    #[test]
    #[ignore = "local timing fixture, run explicitly"]
    fn timed_decode() {
        let mut doc = Document::new("Timing".into(), 2048, 2048).unwrap();
        doc.layers.clear();
        for id in 1..=4 {
            let mut layer = Layer::new(LayerId(id));
            for i in 0..32 {
                layer.raster_mut().insert(
                    TileKey {
                        x: i % 16,
                        y: i / 16,
                    },
                    Tile::Pixels(Arc::new(vec![i as u8; TILE_BYTES])),
                );
            }
            doc.layers.push(layer);
        }
        let mut bytes = Vec::new();
        encode(&doc, &mut bytes).unwrap();
        let mut times = vec![];
        for _ in 0..30 {
            let t = Instant::now();
            let d = decode(bytes.as_slice()).unwrap();
            times.push(t.elapsed());
            assert_eq!(d.tile_count(), 128);
        }
        times.sort();
        println!(
            "In-memory decode, 128 tiles, 30 runs. Median {:?}, p95 {:?}",
            times[14], times[28]
        );
    }

    #[test]
    fn folders_and_dynamic_layer_counts_round_trip_with_insomn07() {
        let mut s = Session::new(Document::new("Rig".into(), 64, 64).unwrap());
        s.create_folder().unwrap();
        let folder = s.active();
        s.rename("Character").unwrap();
        s.toggle_folder_collapsed(folder);
        s.add_layer().unwrap();
        let child = s.active();
        s.toggle(folder);
        assert_eq!(s.document.layer(child).unwrap().parent, Some(folder));

        let mut bytes = Vec::new();
        encode(&s.document, &mut bytes).unwrap();
        assert_eq!(&bytes[..8], WITH_FOLDERS);
        let decoded = decode(bytes.as_slice()).unwrap();
        assert_eq!(decoded.layers.len(), 3);
        let dec_folder = decoded.layer(folder).unwrap();
        assert!(dec_folder.is_folder());
        assert!(!dec_folder.visible);
        assert_eq!(decoded.layer(child).unwrap().parent, Some(folder));

        // Plain documents with > 255 layers also upgrade cleanly to INSOMN07.
        let mut many = Session::new(Document::new("Sheet".into(), 32, 32).unwrap());
        for _ in 0..260 {
            many.add_layer().unwrap();
        }
        let mut many_bytes = Vec::new();
        encode(&many.document, &mut many_bytes).unwrap();
        assert_eq!(&many_bytes[..8], WITH_FOLDERS);
        let decoded_many = decode(many_bytes.as_slice()).unwrap();
        assert_eq!(decoded_many.layers.len(), 261);
    }

    #[test]
    fn project_color_sets_and_layer_bindings_round_trip_with_insomn09() {
        let mut s = Session::new(Document::new("Character".into(), 64, 64).unwrap());
        s.create_folder().unwrap();
        let folder = s.active();
        s.rename("Hair").unwrap();
        s.add_layer().unwrap();
        let child = s.active();

        let hair_set = s
            .add_color_set("Hair", vec![[44, 58, 92], [116, 148, 212], [230, 240, 255]])
            .unwrap();
        let skin_set = s
            .add_color_set("Skin", vec![[245, 206, 186], [202, 134, 114]])
            .unwrap();
        s.bind_layer_color_set(folder, Some(hair_set));
        assert_eq!(
            s.document.effective_color_set(child),
            Some((s.document.color_set(hair_set).unwrap(), true))
        );

        let mut encoded = Vec::new();
        encode(&s.document, &mut encoded).unwrap();
        assert_eq!(&encoded[..8], WITH_PALETTES);

        let decoded = decode(encoded.as_slice()).unwrap();
        assert_eq!(decoded.color_sets.len(), 2);
        assert_eq!(decoded.color_set(hair_set).unwrap().name, "Hair");
        assert_eq!(decoded.color_set(skin_set).unwrap().colors.len(), 2);
        assert_eq!(decoded.layer(folder).unwrap().color_set, Some(hair_set));
        assert_eq!(
            decoded.effective_color_set(child),
            Some((decoded.color_set(hair_set).unwrap(), true))
        );

        let mut broken = decoded;
        broken.layers[0].color_set = Some(crate::document::ColorSetId(999));
        let mut out = Vec::new();
        assert!(encode(&broken, &mut out).is_err());
    }
}
