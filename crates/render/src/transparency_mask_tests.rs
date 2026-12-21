//! A transparency mask fades the whole layer, not just its box: a bold stroke reaching past the box fades
//! with the fill. A mask can also fade only the fill or only the stroke (`MaskTarget`).

use figcraft_color::{Color, Gradient, GradientKind, Paint};
use figcraft_doc::{Document, MaskTarget, NodeKind};
use tiny_skia::Pixmap;

use crate::{Options, View, render_view_single};

/// A 100 × 100 red square at (100, 100) with a 40 px black stroke (20 px of it past the box), faded from
/// opaque on its left edge to clear on its right edge, in a mask for `target`.
fn scene(target: MaskTarget) -> Pixmap {
    let mut d = Document::new("transparency");
    let page = d.first_page().unwrap();
    let id = d.create(page, NodeKind::Rectangle, "Square", 100.0, 100.0, 100.0, 100.0).unwrap();
    let n = d.get_mut(id).unwrap();
    n.fills = vec![Paint::solid(Color::from_hex("FF0000").unwrap())];
    n.strokes = vec![Paint::solid(Color::BLACK)];
    n.stroke.weight = 40.0;
    n.stroke.align = figcraft_doc::StrokeAlign::Center;
    let mut g = Gradient::default_for(GradientKind::Linear, Color::WHITE);
    if let Some(first) = g.stops.first_mut() {
        first.color.a = 1.0;
    }
    if let Some(last) = g.stops.last_mut() {
        last.color.a = 0.0;
    }
    g.from = (0.0, 0.5);
    g.to = (1.0, 0.5);
    n.transparency = vec![g];
    n.set_mask_target(0, target);
    let view = View { origin: (0.0, 0.0), scale: 1.0, width: 400, height: 300 };
    render_view_single(&d, page, &view, &Options { background: Some(Color::WHITE), ..Default::default() }).unwrap()
}

/// The pixel's red, green and blue (over a white background, so these are what shows).
fn rgb(p: &Pixmap, x: u32, y: u32) -> (u8, u8, u8) {
    let c = p.pixel(x, y).unwrap();
    (c.red(), c.green(), c.blue())
}

fn is_white((r, g, b): (u8, u8, u8)) -> bool {
    r > 240 && g > 240 && b > 240
}

fn is_black((r, g, b): (u8, u8, u8)) -> bool {
    r < 25 && g < 25 && b < 25
}

// Where to look: (90, 150) is stroke past the left of the box (the mask is opaque there), (210, 150) is stroke
// past the right of the box (the mask is clear there), (170, 150) is fill only, a third of the way in.

#[test]
fn a_mask_for_all_fades_the_stroke_past_the_box_too() {
    let p = scene(MaskTarget::All);
    assert!(is_black(rgb(&p, 90, 150)), "stroke at the opaque end stays: {:?}", rgb(&p, 90, 150));
    assert!(is_white(rgb(&p, 210, 150)), "stroke past the box at the clear end is gone: {:?}", rgb(&p, 210, 150));
    assert!(rgb(&p, 170, 150).1 > 120, "the fill fades: {:?}", rgb(&p, 170, 150));
}

#[test]
fn a_mask_for_the_fill_leaves_the_stroke_alone() {
    let p = scene(MaskTarget::Fill);
    assert!(is_black(rgb(&p, 210, 150)), "the stroke is not faded: {:?}", rgb(&p, 210, 150));
    assert!(is_black(rgb(&p, 90, 150)));
    assert!(rgb(&p, 170, 150).1 > 120, "the fill fades: {:?}", rgb(&p, 170, 150));
}

#[test]
fn a_mask_for_the_stroke_leaves_the_fill_alone() {
    let p = scene(MaskTarget::Stroke);
    assert!(is_white(rgb(&p, 210, 150)), "the stroke fades out: {:?}", rgb(&p, 210, 150));
    assert!(is_black(rgb(&p, 90, 150)), "and stays at the opaque end");
    let fill = rgb(&p, 170, 150);
    assert!(fill.0 > 200 && fill.1 < 40 && fill.2 < 40, "the fill is still red: {fill:?}");
}
