//! The arithmetic of a column of tabs that slides when there are more tabs than room (no egui in
//! here, so it is easy to test). `items` are the (top, bottom) of each tab in the column, from 0.

/// Gap between two tabs.
pub(super) const GAP: f32 = 2.0;

/// The place of each tab for the given heights, and the height of them all.
pub(super) fn layout(heights: &[f32]) -> (Vec<(f32, f32)>, f32) {
    let mut y = 0.0;
    let mut items = Vec::with_capacity(heights.len());
    for h in heights {
        items.push((y, y + h));
        y += h + GAP;
    }
    (items, (y - GAP).max(0.0))
}

/// How far the column can slide.
pub(super) fn max_offset(content: f32, room: f32) -> f32 {
    (content - room).max(0.0)
}

/// `offset` held to what the column can slide.
pub(super) fn clamp(offset: f32, content: f32, room: f32) -> f32 {
    if offset.is_finite() { offset.clamp(0.0, max_offset(content, room)) } else { 0.0 }
}

/// The offset that brings `item` fully into the `room`, moving as little as possible. A tab taller
/// than the room shows its top.
pub(super) fn reveal(offset: f32, item: (f32, f32), room: f32) -> f32 {
    let (top, bottom) = item;
    if top < offset || bottom - top > room {
        top
    } else if bottom > offset + room {
        bottom - room
    } else {
        offset
    }
}

/// One step of an arrow: forward brings the first tab that is cut off at the end fully into view,
/// back does the same for the first tab cut off at the start. Unchanged when there is none.
pub(super) fn step(items: &[(f32, f32)], offset: f32, room: f32, forward: bool) -> f32 {
    let cut = if forward {
        items.iter().find(|(_, bottom)| *bottom > offset + room + 0.5)
    } else {
        items.iter().rev().find(|(top, _)| *top < offset - 0.5)
    };
    cut.map_or(offset, |item| reveal(offset, *item, room))
}
