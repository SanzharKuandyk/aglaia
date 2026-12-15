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

use super::psd;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExportFormat {
    #[default]
    Png,
    Psd,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Psd => "psd",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Psd => "PSD",
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?;
        if ext.eq_ignore_ascii_case("png") {
            Some(Self::Png)
        } else if ext.eq_ignore_ascii_case("psd") {
            Some(Self::Psd)
        } else {
            None
        }
    }
}

pub fn validate(path: &Path) -> Result<ExportFormat, &'static str> {
    if !path.is_absolute() {
        return Err("Use an absolute file path ending in .png or .psd");
    }
    ExportFormat::from_path(path).ok_or("Use an absolute file path ending in .png or .psd")
}

pub(crate) fn psd(doc: &Document, transparent: bool, output: impl Write) -> io::Result<()> {
    psd::write(doc, transparent, output)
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
