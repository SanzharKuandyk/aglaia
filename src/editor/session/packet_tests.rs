use crate::{
    brush::{Brush, Sample, Tip},
    document::{Document, TILE_BYTES},
};

use super::Session;

#[test]
fn packet_lookahead_matches_each_individual_sample() {
    for tip in [
        Tip::Pencil,
        Tip::Air,
        Tip::Round,
        Tip::Pastel,
        Tip::Flat,
        Tip::Nib,
        Tip::Silk,
    ] {
        let mut stream = Session::new(Document::new("Stream".into(), 256, 256).unwrap());
        let mut batch = Session::new(stream.document.clone());
        for session in [&mut stream, &mut batch] {
            session.brush = Brush {
                diameter: 96,
                ..Brush::default().preset(tip)
            };
            session.begin((112., 115.).into()).unwrap();
        }
        // Include reversals, duplicate positions, pressure changes, a long
        // interpolated segment and leaving and re-entering the page.
        let mut samples = (0..130)
            .map(|i| {
                let t = f64::from(i) / 8.;
                Sample::at((112. + t, 115. + t.sin()).into(), 1.)
            })
            .collect::<Vec<_>>();
        for (x, y, p) in [
            (128., 115., 1.),
            (128., 117., 1.),
            (128., 117., 1.),
            (128., 110., 1.),
            (128., 110., 0.4),
            (194., 180., 0.4),
            (100., 25., 0.4),
            (-1., 5., 1.),
            (50., 55., 0.8),
            (80., 59., 0.8),
        ] {
            samples.push(Sample::at((x, y).into(), p));
        }
        for packet in samples.chunks(29) {
            for sample in packet {
                stream
                    .extend_pressure(sample.position, sample.pressure)
                    .unwrap();
            }
            batch.input_packet(packet.iter().copied()).unwrap();
            let expected = stream.current_layer().raster();
            let actual = batch.current_layer().raster();
            assert_eq!(actual.len(), expected.len());
            for (key, tile) in expected {
                let output = &actual[key];
                for offset in (0..TILE_BYTES).step_by(4) {
                    assert_eq!(
                        output.pixel(offset),
                        tile.pixel(offset),
                        "{tip:?} {key:?} at {offset}"
                    );
                }
            }
        }
    }
}
#[test]
fn print_resolution_is_undoable_without_touching_pixels() {
    use crate::document::Resolution;

    let mut session = Session::new(Document::new("Print".into(), 64, 64).unwrap());
    session.begin((32., 32.).into()).unwrap();
    session.finish();
    let before = session.current_layer().raster().clone();
    session
        .resize_with_resolution(
            session.document.frame,
            64,
            64,
            Resolution::new(600).unwrap(),
        )
        .unwrap();
    assert_eq!(session.document.resolution.ppi(), 600);
    assert_eq!(session.current_layer().raster(), &before);
    session.undo();
    assert_eq!(session.document.resolution, Resolution::DEFAULT);
    assert_eq!(session.current_layer().raster(), &before);
    session.redo();
    assert_eq!(session.document.resolution.ppi(), 600);
}
