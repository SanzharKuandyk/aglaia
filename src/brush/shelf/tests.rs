use crate::brush::Quality;

use super::*;

#[test]
fn browsing_does_not_select_a_brush() {
    let mut shelf = Shelf::default();
    shelf.browse(Some(Category::Hair));
    let brushes = shelf.dock_entries();
    assert!(!brushes.is_empty());
    assert_eq!(shelf.active, 0);
    let mut brush = Brush::default();
    shelf.choose(*brushes.last().unwrap(), &mut brush);
    assert!(shelf.dock_entries().contains(&shelf.active));
    assert_eq!(shelf.active().category, Category::Hair);
}

#[test]
fn previous_brush_toggles_and_restores_working_size() {
    let mut shelf = Shelf::default();
    let mut brush = shelf.active().brush;
    assert_eq!(shelf.previous_brush(), None);
    brush.diameter = 31;
    shelf.choose(1, &mut brush);
    brush.diameter = 17;
    shelf.choose(1, &mut brush);
    let previous = shelf.previous_brush().unwrap();
    assert_eq!(previous, 0);
    shelf.choose(previous, &mut brush);
    assert_eq!(brush.diameter, 31);
    let previous = shelf.previous_brush().unwrap();
    assert_eq!(previous, 1);
    shelf.choose(previous, &mut brush);
    assert_eq!(brush.diameter, 17);
}

#[test]
fn compiled_slots_fit_the_catalog_and_retain_the_active_brush() {
    let mut shelf = Shelf::default();
    assert_eq!(shelf.quick_slots.len(), Desktop::QUICK_BRUSH_SLOTS);
    assert!(shelf.quick_slots.len() <= shelf.entries.len());
    let mut brush = shelf.active().brush;
    shelf.choose(shelf.entries.len() - 1, &mut brush);
    assert!(shelf.quick_slots.contains(&shelf.active));
}

#[test]
fn quick_slots_stay_put_and_replace_the_least_recent_brush() {
    let mut shelf = Shelf::default();
    let mut brush = shelf.active().brush;
    shelf.browse(None);
    let count = Desktop::QUICK_BRUSH_SLOTS;
    let mut expected: Vec<_> = (0..count).collect();
    assert_eq!(shelf.dock_entries(), expected);

    for index in 0..count {
        shelf.choose(index, &mut brush);
    }
    shelf.choose(0, &mut brush);
    assert_eq!(shelf.dock_entries(), expected);

    // Brush 1 is now the least recent. Only its slot should change.
    let outside = count;
    shelf.choose(outside, &mut brush);
    expected[1] = outside;
    assert_eq!(shelf.dock_entries(), expected);
    shelf.choose(2, &mut brush);
    assert_eq!(shelf.dock_entries(), expected);
}

#[test]
fn starter_names_do_not_block_older_personal_recipes() {
    let mut shelf = Shelf::default();
    let recipe = Recipe::new("Hair lock", Brush::default()).unwrap();
    let index = shelf.add(recipe.clone()).unwrap();
    let mut loaded = Shelf::decode(&shelf.encode()).unwrap();
    assert_eq!(loaded.entries()[index], recipe);
    assert!(loaded.add(recipe).is_err());
}

#[test]
fn custom_brush_round_trip_preserves_live_ink() {
    let mut shelf = Shelf::default();
    let brush = Brush {
        diameter: 37,
        grain: 31,
        ink: [220, 20, 80, 255],
        quality: Quality::Fine,
        ..Brush::default()
    };
    let index = shelf.add(Recipe::new("Petal", brush).unwrap()).unwrap();
    let encoded = shelf.encode();
    let mut copy = Shelf::decode(&encoded).unwrap();
    assert_eq!(copy.entries(), shelf.entries());
    let mut working = Brush {
        ink: [100, 26, 41, 255],
        ..Brush::default()
    };
    copy.choose(index, &mut working);
    assert_eq!(
        working,
        Brush {
            ink: [100, 26, 41, 255],
            ..brush
        }
    );
    assert!(Shelf::decode(&encoded.replace("Petal\tRound\t37", "Petal\tRound\t999")).is_none());
}

#[test]
fn starred_brushes_toggle_filter_and_round_trip_through_tools() {
    let mut shelf = Shelf::default();
    assert_eq!(shelf.starred_count(), 0);
    assert!(shelf.toggle_star(0));
    assert!(shelf.toggle_star(2));
    assert!(shelf.is_starred(0));
    assert!(shelf.is_starred(2));
    assert_eq!(shelf.starred_count(), 2);

    shelf.filter_starred();
    let visible: Vec<usize> = shelf.filtered().map(|(i, _)| i).collect();
    assert_eq!(visible, vec![0, 2]);

    shelf.toggle_dock_starred();
    assert!(shelf.dock_starred());
    assert_eq!(shelf.dock_entries(), vec![0, 2]);

    let mut active = shelf.active().brush;
    let mut eraser = None;
    let encoded = shelf.encode_tools(active, eraser);
    let mut restored = Shelf::default();
    restored
        .restore_tools(&encoded, &mut active, &mut eraser)
        .unwrap();
    assert!(restored.is_starred(0));
    assert!(restored.is_starred(2));
    assert!(!restored.is_starred(1));

    assert!(!restored.toggle_star(0));
    assert_eq!(restored.starred_count(), 1);
}
