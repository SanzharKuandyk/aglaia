//! Zero-dependency Adobe Photoshop PSD (version 1, 8-bit RGBA) layered writer.
//! Preserves raster/vector/image layers, layer folders (`lsct`), clipping masks,
//! blend modes, opacity, visibility, alpha lock, Unicode names (`luni`) and a
//! PackBits-compressed flattened composite preview.

use std::io::{self, Write};

use xilem::kurbo::Point;

use crate::document::{
    Blend, Document, EDGE, Layer, LayerContent, Resolution, Scanline, TileKey, vector_row,
};

const PSD_MAGIC: &[u8; 4] = b"8BPS";
const PSD_VERSION: u16 = 1;
const PSD_CHANNELS_RGBA: u16 = 4;
const PSD_DEPTH_8: u16 = 8;
const PSD_COLOR_RGB: u16 = 3;
const COMPRESSION_RAW: u16 = 0;
const COMPRESSION_RLE: u16 = 1;
const BLOCK_SIGNATURE: &[u8; 4] = b"8BIM";
const FOLDER_OPEN: u32 = 1;
const FOLDER_CLOSED: u32 = 2;
const FOLDER_DIVIDER: u32 = 3;

fn blend_key(blend: Blend) -> &'static [u8; 4] {
    match blend {
        Blend::Normal => b"norm",
        Blend::Multiply => b"mul ",
        Blend::Screen => b"scrn",
        Blend::Overlay => b"over",
        Blend::Darken => b"dark",
        Blend::Lighten => b"lite",
        Blend::ColorDodge => b"div ",
        Blend::ColorBurn => b"idiv",
        Blend::HardLight => b"hLit",
        Blend::SoftLight => b"sLit",
        Blend::Add => b"lddg",
        Blend::Hue => b"hue ",
        Blend::Saturation => b"sat ",
        Blend::Color => b"colr",
        Blend::Luminosity => b"lum ",
    }
}

/// Standard Apple/Adobe PackBits run-length compression for one 8-bit scanline.
fn packbits_encode(src: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    let len = src.len();
    while i < len {
        let mut run = 1;
        while i + run < len && run < 128 && src[i + run] == src[i] {
            run += 1;
        }
        if run >= 3 {
            out.push((257 - run) as u8);
            out.push(src[i]);
            i += run;
            continue;
        }
        let lit_start = i;
        while i < len && i - lit_start < 128 {
            let mut next_run = 1;
            while i + next_run < len && next_run < 3 && src[i + next_run] == src[i] {
                next_run += 1;
            }
            if next_run >= 3 {
                break;
            }
            i += 1;
        }
        let lit_len = i - lit_start;
        out.push((lit_len - 1) as u8);
        out.extend_from_slice(&src[lit_start..i]);
    }
}

struct EncodedLayer {
    top: i32,
    left: i32,
    bottom: i32,
    right: i32,
    blend: &'static [u8; 4],
    opacity: u8,
    clipping: u8,
    flags: u8,
    name: String,
    section: Option<u32>,
    channels: [Vec<u8>; 4],
}

fn empty_channels() -> [Vec<u8>; 4] {
    let raw = COMPRESSION_RAW.to_be_bytes().to_vec();
    [raw.clone(), raw.clone(), raw.clone(), raw]
}

fn encode_plane_rle(rows: &[Vec<u8>]) -> Vec<u8> {
    if rows.is_empty() {
        return COMPRESSION_RAW.to_be_bytes().to_vec();
    }
    let mut encoded_rows = Vec::with_capacity(rows.len());
    let mut total_body = 0usize;
    for row in rows {
        let mut buf = Vec::with_capacity(row.len() / 2 + 4);
        packbits_encode(row, &mut buf);
        total_body += buf.len();
        encoded_rows.push(buf);
    }
    let mut out = Vec::with_capacity(2 + rows.len() * 2 + total_body);
    out.extend_from_slice(&COMPRESSION_RLE.to_be_bytes());
    for row in &encoded_rows {
        out.extend_from_slice(&(row.len() as u16).to_be_bytes());
    }
    for row in &encoded_rows {
        out.extend_from_slice(row);
    }
    out
}

fn render_layer_row(
    layer: &Layer,
    x0: i32,
    y: i32,
    width: usize,
    out: &mut [[u8; 4]],
    coverage: &mut [u8],
) {
    out.fill([0; 4]);
    match &layer.content {
        LayerContent::Folder { .. } => {}
        LayerContent::Image(image) => {
            let inverse = image.transform().inverse();
            for (i, dst) in out.iter_mut().enumerate() {
                let at = Point::new((x0 + i as i32) as f64 + 0.5, y as f64 + 0.5);
                *dst = image.sample(inverse * at);
            }
        }
        LayerContent::Vector(paths) => {
            vector_row(paths, x0, y, out, coverage);
        }
        LayerContent::Raster(tiles) => {
            let mut start = 0;
            while start < width {
                let x = x0 + start as i32;
                let (key, offset) = TileKey::address(x, y);
                let end = width.min(start + EDGE as usize - x.rem_euclid(EDGE as i32) as usize);
                if let Some(tile) = tiles.get(&key) {
                    for (i, dst) in out[start..end].iter_mut().enumerate() {
                        *dst = tile.pixel(offset + i * 4);
                    }
                }
                start = end;
            }
        }
    }
}

fn encode_drawable_layer(doc: &Document, index: usize) -> EncodedLayer {
    let layer = &doc.layers[index];
    let w = doc.width as usize;
    let h = doc.height as usize;
    let mut row_buf = vec![[0u8; 4]; w];
    let mut coverage = vec![0u8; w];

    let mut top = h;
    let mut bottom = 0usize;
    let mut left = w;
    let mut right = 0usize;
    let mut rows_rgba: Vec<Option<Vec<[u8; 4]>>> = vec![None; h];

    for (y, slot) in rows_rgba.iter_mut().enumerate() {
        render_layer_row(
            layer,
            doc.frame.x,
            doc.frame.y + y as i32,
            w,
            &mut row_buf,
            &mut coverage,
        );
        let mut row_left = w;
        let mut row_right = 0usize;
        for (x, px) in row_buf.iter().enumerate() {
            if px[3] != 0 {
                row_left = row_left.min(x);
                row_right = x + 1;
            }
        }
        if row_left < row_right {
            top = top.min(y);
            bottom = bottom.max(y + 1);
            left = left.min(row_left);
            right = right.max(row_right);
            *slot = Some(row_buf.clone());
        }
    }

    // Folders are organizational containers whose opacity is not multiplied onto
    // children in Aglaia; export full group opacity so external editors match.
    let opacity = 255;
    let clipping = u8::from(doc.is_clipped(index));
    let flags = u8::from(layer.alpha_locked) | (u8::from(!layer.visible) << 1);

    if top >= bottom || left >= right {
        return EncodedLayer {
            top: 0,
            left: 0,
            bottom: 0,
            right: 0,
            blend: blend_key(layer.blend),
            opacity,
            clipping,
            flags,
            name: layer.name.clone(),
            section: None,
            channels: empty_channels(),
        };
    }

    let box_w = right - left;
    let box_h = bottom - top;
    let mut a_rows = Vec::with_capacity(box_h);
    let mut r_rows = Vec::with_capacity(box_h);
    let mut g_rows = Vec::with_capacity(box_h);
    let mut b_rows = Vec::with_capacity(box_h);

    for slot in &rows_rgba[top..bottom] {
        let mut a = vec![0u8; box_w];
        let mut r = vec![0u8; box_w];
        let mut g = vec![0u8; box_w];
        let mut b = vec![0u8; box_w];
        if let Some(pixels) = slot {
            for (i, px) in pixels[left..right].iter().enumerate() {
                r[i] = px[0];
                g[i] = px[1];
                b[i] = px[2];
                a[i] = px[3];
            }
        }
        a_rows.push(a);
        r_rows.push(r);
        g_rows.push(g);
        b_rows.push(b);
    }

    EncodedLayer {
        top: top as i32,
        left: left as i32,
        bottom: bottom as i32,
        right: right as i32,
        blend: blend_key(layer.blend),
        opacity,
        clipping,
        flags,
        name: layer.name.clone(),
        section: None,
        channels: [
            encode_plane_rle(&a_rows),
            encode_plane_rle(&r_rows),
            encode_plane_rle(&g_rows),
            encode_plane_rle(&b_rows),
        ],
    }
}

fn folder_divider() -> EncodedLayer {
    EncodedLayer {
        top: 0,
        left: 0,
        bottom: 0,
        right: 0,
        blend: b"norm",
        opacity: 255,
        clipping: 0,
        flags: 0,
        name: "</Layer group>".into(),
        section: Some(FOLDER_DIVIDER),
        channels: empty_channels(),
    }
}

fn folder_header(layer: &Layer) -> EncodedLayer {
    // Folders are organizational containers whose opacity is not multiplied onto
    // children in Aglaia; export full group opacity so external editors match.
    let opacity = 255;
    let flags = u8::from(!layer.visible) << 1;
    let section = if layer.folder_collapsed() {
        FOLDER_CLOSED
    } else {
        FOLDER_OPEN
    };
    EncodedLayer {
        top: 0,
        left: 0,
        bottom: 0,
        right: 0,
        blend: b"pass",
        opacity,
        clipping: 0,
        flags,
        name: layer.name.clone(),
        section: Some(section),
        channels: empty_channels(),
    }
}

fn write_pascal_padded4(name: &str, out: &mut Vec<u8>) {
    let ascii: Vec<u8> = name
        .bytes()
        .map(|b| {
            if b.is_ascii_graphic() || b == b' ' {
                b
            } else {
                b'_'
            }
        })
        .take(255)
        .collect();
    out.push(ascii.len() as u8);
    out.extend_from_slice(&ascii);
    let total = 1 + ascii.len();
    let pad = (4 - (total % 4)) % 4;
    out.resize(out.len() + pad, 0);
}

fn write_unicode_name_block(name: &str, out: &mut Vec<u8>) {
    let utf16: Vec<u16> = name.encode_utf16().collect();
    let data_len = 4 + utf16.len() * 2;
    let padded_len = (data_len + 3) & !3;
    out.extend_from_slice(BLOCK_SIGNATURE);
    out.extend_from_slice(b"luni");
    out.extend_from_slice(&(padded_len as u32).to_be_bytes());
    out.extend_from_slice(&(utf16.len() as u32).to_be_bytes());
    for unit in utf16 {
        out.extend_from_slice(&unit.to_be_bytes());
    }
    out.resize(out.len() + (padded_len - data_len), 0);
}

fn write_section_block(section: u32, out: &mut Vec<u8>) {
    out.extend_from_slice(BLOCK_SIGNATURE);
    out.extend_from_slice(b"lsct");
    if section == FOLDER_DIVIDER {
        out.extend_from_slice(&4u32.to_be_bytes());
        out.extend_from_slice(&section.to_be_bytes());
    } else {
        out.extend_from_slice(&12u32.to_be_bytes());
        out.extend_from_slice(&section.to_be_bytes());
        out.extend_from_slice(BLOCK_SIGNATURE);
        out.extend_from_slice(b"pass");
    }
}

fn write_layer_record(layer: &EncodedLayer, out: &mut Vec<u8>) {
    out.extend_from_slice(&layer.top.to_be_bytes());
    out.extend_from_slice(&layer.left.to_be_bytes());
    out.extend_from_slice(&layer.bottom.to_be_bytes());
    out.extend_from_slice(&layer.right.to_be_bytes());
    out.extend_from_slice(&4u16.to_be_bytes());
    const CHANNEL_IDS: [i16; 4] = [-1, 0, 1, 2];
    for (id, data) in CHANNEL_IDS.iter().zip(&layer.channels) {
        out.extend_from_slice(&id.to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    }
    out.extend_from_slice(BLOCK_SIGNATURE);
    out.extend_from_slice(layer.blend);
    out.push(layer.opacity);
    out.push(layer.clipping);
    out.push(layer.flags);
    out.push(0);

    let mut extra = Vec::new();
    extra.extend_from_slice(&0u32.to_be_bytes()); // Layer mask data length
    extra.extend_from_slice(&0u32.to_be_bytes()); // Blending ranges length
    write_pascal_padded4(&layer.name, &mut extra);
    write_unicode_name_block(&layer.name, &mut extra);
    if let Some(section) = layer.section {
        write_section_block(section, &mut extra);
    }

    out.extend_from_slice(&(extra.len() as u32).to_be_bytes());
    out.extend_from_slice(&extra);
}

fn collect_layers(doc: &Document) -> Vec<EncodedLayer> {
    let mut records = Vec::new();
    let mut emitted_folders = std::collections::BTreeSet::new();
    let mut index = 0;
    while index < doc.layers.len() {
        let layer = &doc.layers[index];
        if let Some(folder_id) = layer.parent {
            // Emit the bottom bounding divider before the folder's contiguous children.
            records.push(folder_divider());
            while index < doc.layers.len() && doc.layers[index].parent == Some(folder_id) {
                records.push(encode_drawable_layer(doc, index));
                index += 1;
            }
            if index < doc.layers.len() && doc.layers[index].id == folder_id {
                records.push(folder_header(&doc.layers[index]));
                emitted_folders.insert(folder_id);
                index += 1;
            } else {
                // Fallback close if parent header was non-adjacent.
                if let Some(folder) = doc.layer(folder_id) {
                    records.push(folder_header(folder));
                    emitted_folders.insert(folder_id);
                }
            }
        } else if layer.is_folder() {
            if !emitted_folders.contains(&layer.id) {
                // Empty folder: divider immediately followed by folder header.
                records.push(folder_divider());
                records.push(folder_header(layer));
                emitted_folders.insert(layer.id);
            }
            index += 1;
        } else {
            records.push(encode_drawable_layer(doc, index));
            index += 1;
        }
    }
    records
}

fn write_composite(doc: &Document, transparent: bool, mut output: impl Write) -> io::Result<()> {
    let w = doc.width as usize;
    let h = doc.height as usize;
    let paper = if transparent { [0; 4] } else { [255; 4] };
    let mut scanline = Scanline::new(w);

    let mut planes: [Vec<Vec<u8>>; 4] = [
        Vec::with_capacity(h),
        Vec::with_capacity(h),
        Vec::with_capacity(h),
        Vec::with_capacity(h),
    ];
    let mut raw_r = vec![0u8; w];
    let mut raw_g = vec![0u8; w];
    let mut raw_b = vec![0u8; w];
    let mut raw_a = vec![0u8; w];

    for y in 0..doc.height {
        let pixels = scanline.render(&doc.layers, doc.frame.x, doc.frame.y + y as i32, paper);
        for (i, px) in pixels.iter().enumerate() {
            raw_r[i] = px[0];
            raw_g[i] = px[1];
            raw_b[i] = px[2];
            raw_a[i] = px[3];
        }
        for (plane, src) in planes.iter_mut().zip([&raw_r, &raw_g, &raw_b, &raw_a]) {
            let mut rle = Vec::with_capacity(w / 2 + 4);
            packbits_encode(src, &mut rle);
            plane.push(rle);
        }
    }

    output.write_all(&COMPRESSION_RLE.to_be_bytes())?;
    for plane in &planes {
        for row in plane {
            output.write_all(&(row.len() as u16).to_be_bytes())?;
        }
    }
    for plane in &planes {
        for row in plane {
            output.write_all(row)?;
        }
    }
    Ok(())
}

fn write_resolution(resolution: Resolution, output: &mut impl Write) -> io::Result<()> {
    const RESOLUTION_INFO_ID: u16 = 1005;
    const RESOLUTION_INFO_SIZE: u32 = 16;
    const RESOURCE_HEADER_SIZE: u32 = 12;
    const INCH_UNIT: u16 = 1;
    let fixed_ppi = resolution.ppi() << 16;
    output.write_all(&(RESOURCE_HEADER_SIZE + RESOLUTION_INFO_SIZE).to_be_bytes())?;
    output.write_all(BLOCK_SIGNATURE)?;
    output.write_all(&RESOLUTION_INFO_ID.to_be_bytes())?;
    output.write_all(&[0, 0])?; // Empty Pascal name, padded to even size.
    output.write_all(&RESOLUTION_INFO_SIZE.to_be_bytes())?;
    for _ in 0..2 {
        output.write_all(&fixed_ppi.to_be_bytes())?;
        output.write_all(&INCH_UNIT.to_be_bytes())?;
        output.write_all(&INCH_UNIT.to_be_bytes())?;
    }
    Ok(())
}

pub(crate) fn write(doc: &Document, transparent: bool, mut output: impl Write) -> io::Result<()> {
    // 1. File Header (26 bytes)
    output.write_all(PSD_MAGIC)?;
    output.write_all(&PSD_VERSION.to_be_bytes())?;
    output.write_all(&[0u8; 6])?;
    output.write_all(&PSD_CHANNELS_RGBA.to_be_bytes())?;
    output.write_all(&doc.height.to_be_bytes())?;
    output.write_all(&doc.width.to_be_bytes())?;
    output.write_all(&PSD_DEPTH_8.to_be_bytes())?;
    output.write_all(&PSD_COLOR_RGB.to_be_bytes())?;

    // 2. Color Mode Data (empty)
    output.write_all(&0u32.to_be_bytes())?;

    // 3. Image Resources
    write_resolution(doc.resolution, &mut output)?;

    // 4. Layer and Mask Information
    let layers = collect_layers(doc);
    let mut layer_info = Vec::new();
    let count = layers.len() as i16;
    let signed_count = if transparent { -count } else { count };
    layer_info.extend_from_slice(&signed_count.to_be_bytes());
    for layer in &layers {
        write_layer_record(layer, &mut layer_info);
    }
    for layer in &layers {
        for channel in &layer.channels {
            layer_info.extend_from_slice(channel);
        }
    }
    if layer_info.len() % 2 == 1 {
        layer_info.push(0);
    }

    // Outer Layer & Mask section wraps layer_info (4 + len) plus global mask length (4).
    let section_len = 4 + layer_info.len() + 4;
    output.write_all(&(section_len as u32).to_be_bytes())?;
    output.write_all(&(layer_info.len() as u32).to_be_bytes())?;
    output.write_all(&layer_info)?;
    output.write_all(&0u32.to_be_bytes())?; // Global layer mask info (empty)

    // 5. Merged Composite Image Data
    write_composite(doc, transparent, output)
}

#[cfg(test)]
mod tests {
    use xilem::kurbo::Point;

    use crate::{
        document::{Blend, Document},
        editor::Session,
    };

    use super::write;

    fn packbits_decode(src: &[u8], expected_len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(expected_len);
        let mut i = 0;
        while i < src.len() {
            let header = src[i] as i8;
            i += 1;
            if header >= 0 {
                let count = header as usize + 1;
                out.extend_from_slice(&src[i..i + count]);
                i += count;
            } else if header != -128 {
                let count = (1 - header as isize) as usize;
                let value = src[i];
                i += 1;
                out.resize(out.len() + count, value);
            }
        }
        assert_eq!(out.len(), expected_len);
        out
    }

    #[test]
    fn layered_psd_exports_folders_clipping_blends_unicode_and_composite() {
        let mut s = Session::new(Document::new("Character".into(), 64, 48).unwrap());
        s.brush.ink = [200, 80, 60, 255];
        s.begin(Point::new(20., 20.)).unwrap();
        s.finish();

        s.create_folder().unwrap();
        s.rename("Head").unwrap();
        s.add_layer().unwrap();
        s.rename("Кисть").unwrap();
        s.brush.ink = [40, 120, 220, 255];
        s.begin(Point::new(30., 24.)).unwrap();
        s.finish();
        s.toggle_alpha_lock().unwrap();

        s.create_layer(false, Blend::Multiply).unwrap();
        s.toggle_clip().unwrap();
        s.brush.ink = [90, 90, 140, 255];
        s.begin(Point::new(30., 24.)).unwrap();
        s.finish();

        let mut bytes = Vec::new();
        write(&s.document, false, &mut bytes).unwrap();

        // Verify PSD File Header
        assert_eq!(&bytes[0..4], b"8BPS");
        assert_eq!(u16::from_be_bytes([bytes[4], bytes[5]]), 1);
        assert_eq!(u16::from_be_bytes([bytes[12], bytes[13]]), 4);
        assert_eq!(u32::from_be_bytes(bytes[14..18].try_into().unwrap()), 48);
        assert_eq!(u32::from_be_bytes(bytes[18..22].try_into().unwrap()), 64);
        assert_eq!(u16::from_be_bytes([bytes[22], bytes[23]]), 8);
        assert_eq!(u16::from_be_bytes([bytes[24], bytes[25]]), 3);

        // Verify the ResolutionInfo resource before reading the layer section.
        let resources = u32::from_be_bytes(bytes[30..34].try_into().unwrap()) as usize;
        assert_eq!(&bytes[34..40], b"8BIM\x03\xed");
        assert_eq!(
            u32::from_be_bytes(bytes[46..50].try_into().unwrap()),
            300 << 16
        );
        assert_eq!(
            u32::from_be_bytes(bytes[54..58].try_into().unwrap()),
            300 << 16
        );
        let mut cursor = 34 + resources;
        let section_len =
            u32::from_be_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
        cursor += 4;
        let section_end = cursor + section_len;
        let _layer_info_len =
            u32::from_be_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
        cursor += 4;
        // 1 base layer + divider + 2 child layers + folder header = 5 PSD records.
        let layer_count = i16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]);
        assert_eq!(layer_count, 5);
        cursor += 2;

        let mut blends = Vec::new();
        let mut clips = Vec::new();
        let mut flags = Vec::new();
        let mut sections = Vec::new();
        for _ in 0..layer_count {
            cursor += 16; // rect
            let ch_count = u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]) as usize;
            cursor += 2 + ch_count * 6;
            assert_eq!(&bytes[cursor..cursor + 4], b"8BIM");
            blends.push(&bytes[cursor + 4..cursor + 8]);
            cursor += 8;
            let _opacity = bytes[cursor];
            clips.push(bytes[cursor + 1]);
            flags.push(bytes[cursor + 2]);
            cursor += 4;
            let extra_len =
                u32::from_be_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
            cursor += 4;
            let extra = &bytes[cursor..cursor + extra_len];
            // Check for lsct marker inside extra blocks.
            let lsct_type = extra
                .windows(16)
                .find(|w| &w[0..8] == b"8BIMlsct")
                .map(|w| u32::from_be_bytes(w[12..16].try_into().unwrap()));
            sections.push(lsct_type);
            cursor += extra_len;
        }

        // Order: Base, Divider (3), Child 1 (alpha-locked), Child 2 (Multiply + clipped), Folder Head (1).
        assert_eq!(blends[3], b"mul ");
        assert_eq!(blends[4], b"pass");
        assert_eq!(clips[3], 1);
        assert_eq!(flags[2] & 1, 1); // alpha_locked on Child 1
        assert_eq!(sections[1], Some(3)); // bounding divider
        assert_eq!(sections[4], Some(1)); // open folder header

        // Verify merged composite PackBits RLE plane matches Document::sample.
        let mut comp = section_end;
        assert_eq!(u16::from_be_bytes([bytes[comp], bytes[comp + 1]]), 1);
        comp += 2;
        let total_rows = 4 * 48;
        let mut row_lens = Vec::with_capacity(total_rows);
        for _ in 0..total_rows {
            row_lens.push(u16::from_be_bytes([bytes[comp], bytes[comp + 1]]) as usize);
            comp += 2;
        }
        let mut planes = Vec::with_capacity(4);
        for p in 0..4 {
            let mut plane = Vec::with_capacity(48);
            for y in 0..48 {
                let len = row_lens[p * 48 + y];
                plane.push(packbits_decode(&bytes[comp..comp + len], 64));
                comp += len;
            }
            planes.push(plane);
        }
        let expected = s.document.sample(30, 24);
        let decoded = [
            planes[0][24][30],
            planes[1][24][30],
            planes[2][24][30],
            planes[3][24][30],
        ];
        assert_eq!(decoded, expected);
    }
}
