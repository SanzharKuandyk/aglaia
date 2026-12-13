//! Export one scanline at a time from a copy-on-write document snapshot.
use std::{
    io::{self, Write},
    path::Path,
};

use png::BitDepth;
use png::ColorType;
use png::Compression;
#[cfg(test)]
use png::Decoder;
use png::Encoder;

use crate::document::{Document, Scanline};
#[cfg(test)]
use crate::editor::Session;

pub fn validate(path: &Path) -> Result<(), &'static str> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
    {
        return Err("Use an absolute file path ending in .png");
    }
    Ok(())
}

pub(crate) fn png(doc: &Document, transparent: bool, output: impl Write) -> io::Result<()> {
    let mut encoder = Encoder::new(output, doc.width, doc.height);
    encoder.set_color(ColorType::Rgba);
    encoder.set_depth(BitDepth::Eight);
    encoder.set_compression(Compression::Fast);
    let mut writer = encoder.write_header()?;
    let mut stream = writer.stream_writer()?;
    let mut scanline = Scanline::new(doc.width as usize);
    let paper = if transparent { [0; 4] } else { [255; 4] };
    for y in 0..doc.height {
        let pixels = scanline.render(&doc.layers, doc.frame.x, doc.frame.y + y as i32, paper);
        stream.write_all(pixels.as_flattened())?;
    }
    stream.finish()?;
    writer.finish()?;
    Ok(())
}

#[test]
fn export_matches_picker_and_preserves_alpha() {
    let mut s = Session::new(Document::new("Test".into(), 137, 36).unwrap());
    s.begin((128., 8.).into()).unwrap();
    s.finish();
    s.layer_opacity(50);
    s.add_layer().unwrap();
    s.brush.ink = [255, 0, 0, 255];
    s.begin((128., 8.).into()).unwrap();
    s.finish();
    s.toggle(s.active());
    for transparent in [true, false] {
        let mut bytes = vec![];
        png(&s.document, transparent, &mut bytes).unwrap();
        let mut reader = Decoder::new(io::Cursor::new(bytes)).read_info().unwrap();
        let mut decoded = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut decoded).unwrap();
        let pixels = decoded.as_chunks::<4>().0;
        assert_eq!(pixels[0], if transparent { [0; 4] } else { [255; 4] });
        for x in 125..=131 {
            assert_eq!(pixels[8 * 137 + x], pixels[8 * 137 + 128]);
        }
        assert_eq!(
            pixels[8 * 137 + 128],
            if transparent {
                [24, 40, 60, 128]
            } else {
                s.document.sample(128, 8)
            }
        );
    }
    assert!(validate(Path::new("relative.png")).is_err());
}
