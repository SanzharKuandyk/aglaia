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
                Sample {
                    position: (112. + t, 115. + t.sin()).into(),
                    pressure: 1.,
                }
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
            samples.push(Sample {
                position: (x, y).into(),
                pressure: p,
            });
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
