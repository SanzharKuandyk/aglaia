use crate::{
    brush::{Brush, Sample, Tip},
    document::{Document, EDGE, TileKey},
};

use super::Stroke;

#[test]
fn alpha_locked_strokes_recolor_without_expanding_or_erasing() {
    use crate::document::Tile;

    let mut doc = Document::new("Study".into(), 256, 256).unwrap();
    let id = doc.layers[0].id;
    let (key, offset) = TileKey::address(127, 64);
    let mut tile = Tile::default();
    let original = [20, 40, 60, 90];
    tile.edit()[offset..offset + 4].copy_from_slice(&original);
    doc.layers[0].raster_mut().insert(key, tile);
    doc.layers[0].alpha_locked = true;

    let point = Sample::at((127.5, 64.5).into(), 1.);
    let mut brush = Brush {
        ink: [220, 140, 60, 255],
        ..Brush::default()
    };
    let mut stroke = Stroke::new(id, brush, doc.tile_count(), None);
    stroke.paint(&mut doc, point).unwrap();
    assert!(stroke.finish(&mut doc).is_some());
    let painted = [220, 140, 60, 90];
    assert_eq!(doc.layers[0].pixel(127, 64), Some(painted));
    assert_eq!(doc.layers[0].pixel(126, 64), Some([0; 4]));
    assert_eq!(doc.tile_count(), 1);

    brush.ink = [0; 4];
    let mut eraser = Stroke::new(id, brush, doc.tile_count(), None);
    eraser.paint(&mut doc, point).unwrap();
    assert!(eraser.finish(&mut doc).is_none());
    assert_eq!(doc.layers[0].pixel(127, 64), Some(painted));
}

#[test]
fn flow_accumulates_pigment_toward_opacity_ceiling_in_one_stroke() {
    let mut doc = Document::new("Flow".into(), 128, 128).unwrap();
    let id = doc.layers[0].id;
    let brush = Brush {
        tip: Tip::Round,
        diameter: 24,
        opacity: 80,
        flow: 20,
        ink: [10, 20, 30, 255],
        ..Brush::default()
    };
    let mut stroke = Stroke::new(id, brush, doc.tile_count(), None);
    stroke
        .paint(&mut doc, Sample::at((64., 64.).into(), 1.))
        .unwrap();
    let first = doc.layers[0].pixel(64, 64).unwrap()[3];
    for i in 1..=10 {
        let x = if i % 2 == 0 { 64. } else { 66. };
        stroke
            .paint(&mut doc, Sample::at((x, 64.).into(), 1.))
            .unwrap();
    }
    let built = doc.layers[0].pixel(64, 64).unwrap()[3];
    let ceiling = ((80u32 * 255 + 50) / 100) as u8;
    assert!(first > 0 && built > first && built <= ceiling);
    assert!(stroke.finish(&mut doc).is_some());
}

#[test]
fn light_touch_pencil_stays_delicate_and_scales_smoothly_with_pressure() {
    let pencil = crate::brush::Shelf::default().active().brush;
    let peak_alpha = |pressure: f64| {
        let mut doc = Document::new("Pressure".into(), 128, 128).unwrap();
        let id = doc.layers[0].id;
        let mut stroke = Stroke::new(id, pencil, doc.tile_count(), None);
        for step in 0..=16 {
            let x = 24. + f64::from(step) * 4.;
            stroke
                .paint(&mut doc, Sample::at((x, 64.).into(), pressure))
                .unwrap();
        }
        stroke.finish(&mut doc);
        (24..=88)
            .filter_map(|x| doc.layers[0].pixel(x, 64).map(|p| p[3]))
            .max()
            .unwrap_or(0)
    };
    let light = peak_alpha(0.08);
    let medium = peak_alpha(0.50);
    let firm = peak_alpha(1.00);
    assert!(
        light > 0 && light <= 65,
        "feather-light 8% touch should stay delicate, got alpha {light}"
    );
    assert!(
        medium > light + 25 && firm > medium + 25,
        "pressure should ramp smoothly: light={light}, medium={medium}, firm={firm}"
    );
}

#[test]
fn restarting_graphite_does_not_create_a_dark_bead() {
    use crate::brush::Shelf;

    let pencil = Shelf::default().active().brush;
    let draw = |split: bool| {
        let mut doc = Document::new("Continuation".into(), 128, 128).unwrap();
        let id = doc.layers[0].id;
        let mut stroke = Stroke::new(id, pencil, doc.tile_count(), None);
        for x in 20..=108 {
            stroke
                .paint(&mut doc, Sample::at((f64::from(x), 64.).into(), 0.65))
                .unwrap();
            if split && x == 64 {
                stroke.finish(&mut doc);
                stroke = Stroke::new(id, pencil, doc.tile_count(), None);
                stroke
                    .paint(&mut doc, Sample::at((f64::from(x), 64.).into(), 0.65))
                    .unwrap();
            }
        }
        stroke.finish(&mut doc);
        doc
    };
    let continuous = draw(false);
    let continued = draw(true);
    let mut excess = 0;
    for y in 60..69 {
        for x in 61..68 {
            let expected = continuous.layers[0].pixel(x, y).unwrap_or_default()[3];
            let actual = continued.layers[0].pixel(x, y).unwrap_or_default()[3];
            excess = excess.max(actual.saturating_sub(expected));
        }
    }
    assert!(excess <= 28, "graphite join added {excess} alpha");
}

#[test]
fn pencil_builds_graphite_on_the_same_pixel_without_lifting() {
    let pencil = crate::brush::Shelf::default().active().brush;
    let mut doc = Document::new("Graphite".into(), 128, 128).unwrap();
    let id = doc.layers[0].id;
    let pressure = 0.65;
    let mut stroke = Stroke::new(id, pencil, doc.tile_count(), None);
    stroke
        .paint(&mut doc, Sample::at((64., 64.).into(), pressure))
        .unwrap();

    let mut strongest = (64, 64, 0);
    for y in 61..68 {
        for x in 61..68 {
            let alpha = doc.layers[0].pixel(x, y).unwrap_or_default()[3];
            if alpha > strongest.2 {
                strongest = (x, y, alpha);
            }
        }
    }
    let (x, y, first) = strongest;
    let ceiling = pencil.pressure_alpha_ceiling(pressure);
    assert!(first > 0 && first < ceiling);
    for step in 0..12 {
        let x = if step % 2 == 0 { 65. } else { 64. };
        stroke
            .paint(&mut doc, Sample::at((x, 64.).into(), pressure))
            .unwrap();
    }
    let built = doc.layers[0].pixel(x, y).unwrap()[3];
    assert!(built > first && built <= ceiling);
}

#[test]
fn wet_blender_pulls_existing_color_across_without_adding_ink() {
    use crate::document::Tile;

    let mut doc = Document::new("Wet".into(), 128, 128).unwrap();
    let id = doc.layers[0].id;
    let mut tile = Tile::default();
    for y in 40..80 {
        for x in 20..60 {
            let offset = (y * EDGE as usize + x) * 4;
            tile.edit()[offset..offset + 4].copy_from_slice(&[240, 60, 40, 255]);
        }
    }
    doc.layers[0]
        .raster_mut()
        .insert(TileKey { x: 0, y: 0 }, tile);

    let blender = Brush {
        tip: Tip::Blender,
        diameter: 28,
        opacity: 100,
        flow: 85,
        wet: 100,
        hardness: 30,
        ink: [0, 0, 255, 255], // Must NOT deposit blue ink!
        ..Brush::default()
    };
    let mut stroke = Stroke::new(id, blender, doc.tile_count(), None);
    for x in (45..=76).step_by(3) {
        stroke
            .paint(&mut doc, Sample::at((f64::from(x), 60.).into(), 1.))
            .unwrap();
    }
    assert!(stroke.finish(&mut doc).is_some());
    let pulled = doc.layers[0].pixel(64, 60).unwrap_or_default();
    assert!(pulled[3] > 0, "blender should pull red paint past x=60");
    assert!(
        pulled[0] > 180 && pulled[2] < 80,
        "must keep warm red, not blue ink: {pulled:?}"
    );
}

#[test]
fn taper_preserves_crossings_even_after_reentering_the_page() {
    use crate::{brush::Tip, editor::Session};
    for disconnected in [true, false] {
        let mut s = Session::new(Document::new("Taper".into(), 256, 256).unwrap());
        s.brush.tip = Tip::Flick;
        s.brush.diameter = 16;
        s.begin((20., 120.).into()).unwrap();
        s.extend((200., 120.).into()).unwrap();
        if disconnected {
            s.extend((-5., -5.).into()).unwrap();
        }
        s.extend((128., 30.).into()).unwrap();
        s.extend((128., 140.).into()).unwrap();
        s.finish();
        let alpha = |x, y| s.current_layer().pixel(x, y).unwrap_or_default()[3];
        assert_eq!(alpha(134, 120), 255);
        assert_eq!(alpha(134, 139), 0);
        assert_eq!(alpha(134, 80), 255);
        assert!(alpha(128, 138) > 0);
    }
}

#[test]
fn directional_tap_is_a_single_undoable_mark() {
    use crate::{brush::Tip, editor::Session};
    let mut s = Session::new(Document::new("Ink".into(), 256, 256).unwrap());
    s.brush.tip = Tip::Flick;
    let point = (48., 48.).into();
    s.begin(point).unwrap();
    s.input(point, 1., true).unwrap();
    s.finish();
    assert_ne!(s.document.sample(48, 48), [255; 4]);
    assert_eq!(s.past().len(), 1);
    assert_eq!(s.brush.tip, Tip::Flick);
}

#[test]
fn wedge_tip_is_crisp_on_one_side_and_feathered_on_the_other() {
    use crate::{brush::Tip, editor::Session};
    let mut s = Session::new(Document::new("Wedge".into(), 256, 256).unwrap());
    s.brush = s.brush.preset(Tip::Wedge);
    s.brush.diameter = 48;
    s.brush.opacity = 100;
    s.brush.flow = 100;
    s.brush.hardness = 20;
    s.brush.opacity_pressure = 0;
    s.begin((40., 128.).into()).unwrap();
    s.extend((200., 128.).into()).unwrap();
    s.finish();

    // Moving +x gives +across = +y (hard cut near y = 128 + r * 0.28 ≈ 134)
    // and -across = -y (wide soft feathered falloff extending upward toward y = 104).
    let alpha = |y| s.current_layer().pixel(120, y).unwrap_or_default()[3];
    assert!(alpha(132) > 200, "near hard edge should be dense");
    assert_eq!(
        alpha(138),
        0,
        "just past hard edge must drop cleanly to zero"
    );
    assert!(
        alpha(116) > 20 && alpha(116) < alpha(132),
        "soft side should feather smoothly"
    );
    assert!(
        alpha(112) > 0,
        "soft side should extend much further than hard side"
    );
}

#[test]
fn two_color_ribbons_combine_primary_and_secondary_ink_in_one_stroke() {
    use crate::{brush::Tip, editor::Session};
    // Outlined lock: primary outlines outer rim, secondary fills center.
    let mut s = Session::new(Document::new("Lock".into(), 256, 256).unwrap());
    s.brush = s.brush.preset(Tip::OutlineLock);
    s.brush.diameter = 36;
    s.brush.ink = [20, 20, 30, 255];
    s.secondary_ink = [240, 200, 120, 255];
    s.begin((30., 128.).into()).unwrap();
    s.extend((220., 128.).into()).unwrap();
    s.finish();

    let center = s.current_layer().pixel(125, 128).unwrap();
    let edge = s.current_layer().pixel(125, 113).unwrap();
    assert!(
        center[0] > 200 && center[1] > 170,
        "center should use secondary fill: {center:?}"
    );
    assert!(
        edge[3] > 180 && edge[0] < 60,
        "outer rim should use primary outline: {edge:?}"
    );

    // Shade ribbon: smooth gradient from primary on one edge to secondary on the other.
    let mut g = Session::new(Document::new("Ribbon".into(), 256, 256).unwrap());
    g.brush = g.brush.preset(Tip::ShadeRibbon);
    g.brush.diameter = 36;
    g.brush.ink = [20, 40, 200, 255];
    g.secondary_ink = [220, 80, 30, 255];
    g.begin((30., 128.).into()).unwrap();
    g.extend((220., 128.).into()).unwrap();
    g.finish();

    let top_side = g.current_layer().pixel(125, 115).unwrap();
    let bottom_side = g.current_layer().pixel(125, 141).unwrap();
    assert!(top_side[3] > 100 && bottom_side[3] > 100);
    assert!(
        (top_side[0] as i32 - bottom_side[0] as i32).abs() > 100,
        "opposite sides should grade between primary and secondary: top={top_side:?}, bottom={bottom_side:?}"
    );
}

#[test]
fn watercolor_edge_darkens_outer_silhouette_while_keeping_interior_luminous() {
    use crate::{brush::Tip, editor::Session};
    let mut s = Session::new(Document::new("Edge".into(), 256, 256).unwrap());
    s.brush = s.brush.preset(Tip::Wash);
    s.brush.diameter = 44;
    s.brush.opacity = 65;
    s.brush.hardness = 90;
    s.brush.flow = 100;
    s.brush.wet = 0;
    s.brush.grain = 0;
    s.brush.opacity_pressure = 0;
    s.brush.edge_pool = 90;
    s.brush.ink = [120, 160, 220, 255];
    s.begin((50., 128.).into()).unwrap();
    s.extend((190., 128.).into()).unwrap();
    s.finish();

    let interior = s.current_layer().pixel(120, 128).unwrap();
    // Find outermost painted pixel along the vertical slice at x = 120.
    let rim_y = (128..160)
        .rev()
        .find(|&y| s.current_layer().pixel(120, y).unwrap_or_default()[3] > 80)
        .unwrap();
    let rim = s.current_layer().pixel(120, rim_y).unwrap();
    assert!(
        rim[0] < interior[0] && rim[1] < interior[1] && rim[2] < interior[2],
        "outer watercolor rim should be darker than interior: rim={rim:?}, interior={interior:?}"
    );
}

#[test]
fn outlined_lock_has_clean_fill_without_internal_segment_ribs() {
    use crate::{brush::Tip, editor::Session};
    let mut s = Session::new(Document::new("SmoothLock".into(), 320, 160).unwrap());
    s.brush = s.brush.preset(Tip::OutlineLock);
    s.brush.diameter = 36;
    s.brush.ink = [20, 20, 30, 255];
    s.secondary_ink = [245, 240, 225, 255];
    s.begin((30., 80.).into()).unwrap();
    for step in 1..=45 {
        let x = 30. + f64::from(step) * 5.;
        let y = 80. + (f64::from(step) * 0.14).sin() * 14.;
        s.extend((x, y).into()).unwrap();
    }
    s.finish();

    // Every point along the inner centerline must stay bright secondary fill
    // with zero dark outline ribs between segments.
    for step in 8..=36 {
        let x = (30. + f64::from(step) * 5.).round() as i32;
        let y = (80. + (f64::from(step) * 0.14).sin() * 14.).round() as i32;
        let px = s.current_layer().pixel(x, y).unwrap();
        assert!(
            px[0] > 210 && px[1] > 200 && px[2] > 180,
            "dark internal rib detected at ({x}, {y}): {px:?}"
        );
    }
}

#[test]
fn large_wet_brush_respects_spacing_across_high_rate_micro_moves() {
    let mut doc = Document::new("Perf".into(), 512, 256).unwrap();
    let id = doc.layers[0].id;
    let brush = Brush {
        tip: Tip::Wash,
        diameter: 240,
        opacity: 85,
        flow: 38,
        wet: 80,
        hardness: 35,
        ink: [40, 110, 210, 255],
        ..Brush::default()
    };
    let mut stroke = Stroke::new(id, brush, doc.tile_count(), None);
    stroke
        .paint(&mut doc, Sample::at((80., 128.).into(), 1.))
        .unwrap();
    // Simulate 200 high-frequency 1.5 px stylus events (300 px total drag).
    for step in 1..=200 {
        let x = 80. + f64::from(step) * 1.5;
        stroke
            .paint(&mut doc, Sample::at((x, 128.).into(), 1.))
            .unwrap();
    }
    assert!(
        stroke.stamps.dab_count() <= 16,
        "240 px wet brush over 300 px should emit ~10 spaced dabs, not {} redundant dabs",
        stroke.stamps.dab_count()
    );
    assert!(stroke.finish(&mut doc).is_some());
}

#[test]
fn wet_and_max_diameter_directional_ribbons_finish_without_panicking_or_dropping() {
    use crate::{brush::Tip, editor::Session};

    let mut wet = Session::new(Document::new("WetRibbon".into(), 256, 256).unwrap());
    wet.brush = wet.brush.preset(Tip::Lock);
    wet.brush.wet = 40;
    wet.brush.edge_pool = 0;
    wet.brush.diameter = 32;
    wet.begin((40., 128.).into()).unwrap();
    wet.extend((200., 128.).into()).unwrap();
    wet.finish();
    assert_ne!(wet.document.sample(120, 128), [255; 4]);

    let mut wide = Session::new(Document::new("WideRibbon".into(), 1024, 600).unwrap());
    wide.brush = wide.brush.preset(Tip::Lock);
    wide.brush.diameter = 512;
    wide.begin((120., 300.).into()).unwrap();
    wide.extend((880., 300.).into()).unwrap();
    wide.finish();
    assert_ne!(wide.document.sample(500, 300), [255; 4]);
}

#[test]
#[ignore = "local benchmark"]
fn bench_large_brushes() {
    use crate::{brush::Shelf, render::Images};
    use std::time::Instant;
    use xilem::kurbo::Affine;
    use xilem::masonry::imaging::{Painter, record::Scene};

    let shelf = Shelf::default();
    for name in [
        "Pencil",
        "Round",
        "G-Pen",
        "Water blend",
        "Wet watercolor",
        "Opaque paint",
        "Gouache flat",
        "Soft blender",
        "Soft airbrush",
        "Fold wedge",
        "Pastel",
        "Hair lock",
        "Outlined lock",
        "Shade ribbon",
    ] {
        let mut brush = shelf
            .entries()
            .iter()
            .find(|r| r.name == name)
            .unwrap()
            .brush;
        brush.diameter = 400;
        let mut doc = Document::new("Bench".into(), 1600, 1000).unwrap();
        let id = doc.layers[0].id;
        let mut images = Images::default();
        let cam = Affine::scale(0.619);
        let clip = xilem::kurbo::Rect::new(0., 0., 1280., 800.);
        let mut stroke = Stroke::new(id, brush, doc.tile_count(), None);
        let mut paint_ns = 0u128;
        let mut draw_ns = 0u128;
        // 12 frames of 8 moves each across 600 px (realistic 60 fps fast drag).
        let mut x = 200.;
        let t0 = Instant::now();
        stroke
            .paint(&mut doc, Sample::at((x, 500.).into(), 0.8))
            .unwrap();
        paint_ns += t0.elapsed().as_nanos();
        for _frame in 0..12 {
            let tp = Instant::now();
            for _m in 0..8 {
                x += 6.25;
                stroke
                    .paint(&mut doc, Sample::at((x, 500.).into(), 0.8))
                    .unwrap();
            }
            paint_ns += tp.elapsed().as_nanos();
            let td = Instant::now();
            let mut scene = Scene::default();
            let mut painter = Painter::new(&mut scene);
            images.draw(&mut painter, &doc, cam, clip, 1.);
            draw_ns += td.elapsed().as_nanos();
        }
        let dabs = stroke.stamps.dab_count();
        let tf = Instant::now();
        let _ = stroke.finish(&mut doc);
        let finish_ms = tf.elapsed().as_secs_f64() * 1000.;
        eprintln!(
            "{name:<15} dabs={dabs:<3} paint={:>6.2}ms/f  draw={:>5.2}ms/f  finish={:>5.2}ms",
            paint_ns as f64 / 12e6,
            draw_ns as f64 / 12e6,
            finish_ms
        );
    }
}
