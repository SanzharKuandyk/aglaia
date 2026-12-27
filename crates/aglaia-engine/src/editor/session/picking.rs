use xilem::kurbo::{Point, Rect};

use crate::{
    document::{Tile, TileKey, clip_group_end},
    editor::Selection,
};

use super::Session;

impl Session {
    pub fn pick_layer(&mut self, point: Point) -> Result<(), &'static str> {
        if self.drawing() {
            return Err("Finish the stroke before picking a layer");
        }
        if !self.document.paint_bounds().contains(point) {
            return Err("Pick a layer inside the drawing area");
        }
        let (x, y) = (point.x.floor() as i32, point.y.floor() as i32);
        let layers = &self.document.layers;
        let mut groups = Vec::new();
        let mut index = 0;
        while index < layers.len() {
            if layers[index].is_folder() {
                index += 1;
                continue;
            }
            let end = clip_group_end(layers, index);
            groups.push((index, end));
            index = end;
        }
        let id = groups
            .into_iter()
            .rev()
            .find_map(|(base_idx, end)| {
                let base = &layers[base_idx];
                if !self.document.is_layer_visible(base)
                    || base.opacity == 0
                    || base.pixel(x, y).is_none_or(|pixel| pixel[3] == 0)
                {
                    return None;
                }
                layers[base_idx + 1..end]
                    .iter()
                    .rev()
                    .find(|child| {
                        self.document.is_layer_visible(child)
                            && child.opacity > 0
                            && child.pixel(x, y).is_some_and(|pixel| pixel[3] > 0)
                    })
                    .map(|child| child.id)
                    .or(Some(base.id))
            })
            .ok_or("No visible layer has paint here")?;
        self.select(id);
        Ok(())
    }

    /// Select paint in the export frame, including on an infinite canvas.
    /// The displayed outline bounds the paint while edits use its exact coverage.
    pub fn select_opaque(&mut self) -> Result<(), &'static str> {
        if self.drawing() {
            return Err("Finish the stroke before selecting pixels");
        }
        let layer = self.current_layer();
        if !layer.is_raster() {
            return Err("Select a raster layer to select opaque pixels");
        }
        let frame = self.document.frame_rect();
        let mut rows = vec![Vec::<i32>::new(); frame.height() as usize];
        // Solid tiles only need one run per row. Bound both the dense scan and
        // the number of crossings so highly detailed layers stay responsive.
        let mut remaining_pixels = 16_777_216usize;
        let mut remaining_crossings = 1_048_576usize;
        let complex = "Too much detail to select opaque pixels in the frame";
        // TileKey orders by x first, so each row receives runs from left to right.
        for (&key, tile) in layer.raster() {
            let rect = key.rect().intersect(frame);
            if rect.area() == 0. || tile.is_blank() {
                continue;
            }
            if matches!(tile, Tile::Pixels(_)) {
                remaining_pixels = remaining_pixels
                    .checked_sub(rect.area() as usize)
                    .ok_or(complex)?;
            }
            let x = rect.x0 as i32;
            let width = rect.width() as usize;
            for y in rect.y0 as i32..rect.y1 as i32 {
                let row = &mut rows[(y - frame.y0 as i32) as usize];
                let mut add_run = |start, end| -> Result<(), &'static str> {
                    if let Some(last) = row.last_mut().filter(|last| **last == start) {
                        *last = end;
                    } else {
                        remaining_crossings = remaining_crossings.checked_sub(2).ok_or(complex)?;
                        row.extend([start, end]);
                    }
                    Ok(())
                };
                match tile {
                    Tile::Solid(color) if color[3] > 0 => add_run(x, rect.x1 as i32)?,
                    Tile::Solid(_) => {}
                    Tile::Pixels(data) => {
                        let (_, offset) = TileKey::address(x, y);
                        let pixels = data[offset..offset + 4 * width].as_chunks::<4>().0;
                        let mut start = None;
                        for (i, pixel) in pixels.iter().enumerate() {
                            if pixel[3] > 0 {
                                start.get_or_insert(i);
                            } else if let Some(start) = start.take() {
                                add_run(x + start as i32, x + i as i32)?;
                            }
                        }
                        if let Some(start) = start {
                            add_run(x + start as i32, rect.x1 as i32)?;
                        }
                    }
                }
            }
        }
        let covered = |row: &Vec<i32>| !row.is_empty();
        let top = rows
            .iter()
            .position(covered)
            .ok_or("This layer has no opaque pixels in the frame")?;
        let bottom = rows.iter().rposition(covered).expect("at least one row") + 1;
        let left = rows.iter().filter_map(|row| row.first()).min();
        let right = rows.iter().filter_map(|row| row.last()).max();
        let bounds = Rect::new(
            f64::from(*left.expect("at least one run")),
            frame.y0 + top as f64,
            f64::from(*right.expect("at least one run")),
            frame.y0 + bottom as f64,
        );
        let rows = rows.into_iter().skip(top).take(bottom - top).collect();
        self.set_selection("Select", Some(Selection::from_pixel_runs(bounds, rows)));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Blend, Document};

    #[test]
    fn picks_top_visible_layer_without_changing_selection_on_miss() {
        let mut session = Session::new(Document::new("Test".into(), 132, 32).unwrap());
        let base = session.active();
        let point = Point::new(6.5, 6.5);
        session
            .document
            .layer_mut(base)
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, Tile::Solid([0, 0, 0, 255]));

        session.create_layer(true, Blend::Normal).unwrap();
        let ink = session.active();
        session
            .add_path(vec![point, Point::new(15.5, 6.5)])
            .unwrap();
        session.document.layer_mut(ink).locked = true;
        session.add_layer().unwrap();
        let transparent = session.active();
        session.document.layer_mut(transparent).opacity = 0;
        session
            .document
            .layer_mut(transparent)
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, Tile::Solid([0, 0, 0, 255]));

        session.pick_layer(point).unwrap();
        assert_eq!(session.active(), ink);
        assert!(session.pick_layer(Point::new(-1., -1.)).is_err());
        assert!(session.pick_layer(Point::new(131., 2.)).is_err());
        assert_eq!(session.active(), ink);
        session.toggle(ink);
        session.pick_layer(point).unwrap();
        assert_eq!(session.active(), base);
    }

    #[test]
    fn selects_alpha_across_tiles_and_preserves_gaps() {
        let mut session = Session::new(Document::new("Test".into(), 132, 3).unwrap());
        let id = session.active();
        let tiles = session.document.layer_mut(id).raster_mut();
        for (x, y, alpha) in [(127, 1, 1), (128, 1, 255), (130, 2, 255)] {
            let (key, offset) = TileKey::address(x, y);
            tiles.entry(key).or_default().edit()[offset + 3] = alpha;
        }
        session.select_opaque().unwrap();
        let selection = session.selection.as_ref().unwrap();
        assert_eq!(selection.bounds, Rect::new(127., 1., 131., 3.));
        assert!(selection.polygon().is_some());
        assert!(selection.contains(127, 1));
        assert!(selection.contains(128, 1));
        assert!(selection.contains(130, 2));
        assert!(!selection.contains(129, 1));
        assert!(!selection.contains(128, 2));
    }
}
