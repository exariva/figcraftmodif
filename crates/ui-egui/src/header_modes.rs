//! The mode switcher (Draw · Design · Prototype · Animation · Inspect) in the top header, just left of
//! the notifications bell (T27, an experiment).
//!
//! This is a second view of the switcher in the bottom toolbar (`toolbar.rs`, which is unchanged and
//! still shows its own): both read the mode from `toolbar::active_mode` and change it through
//! `toolbar::pick_mode`, so they can never disagree and there is no mode logic here, only layout and
//! painting. To drop the experiment set [`ENABLED`] to `false`, or delete this file, its `mod` line in
//! `lib.rs` and the two hook lines in `tabs.rs` (search `header_modes`).
//!
//! The hooks in `tabs.rs`: [`room`] says how much of the strip the group takes (the tabs share what is
//! left), and [`show`] paints it and says where the strip's free space now ends.

mod text_update;

use egui::{CornerRadius, Rect, Sense, Ui, pos2, vec2};

use crate::a11y;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::Tokens;
use crate::{FigApp, toolbar};

/// `false` hides the header's switcher and gives its room back to the tabs.
const ENABLED: bool = true;
/// How many modes there are: the length of the list in [`show`].
const COUNT: usize = 5;
/// One mode's button.
const CELL_W: f32 = 30.0;
const CELL_H: f32 = 28.0;
/// A mode's mark, the size of the toolbar switcher's.
const GLYPH: f32 = 14.0;
/// Clear space between the group and the bell.
const GAP: f32 = 8.0;
/// The group's width.
const WIDTH: f32 = COUNT as f32 * CELL_W;
/// What the group takes from the strip: its width and the gap before the bell.
const ROOM: f32 = WIDTH + GAP;
/// A strip narrower than this keeps its tabs and has no switcher (a phone-sized window).
const MIN_BAR: f32 = 640.0;

/// Whether the header shows the switcher: not on Home or in a presentation (there is no canvas to
/// switch the mode of), not on a board (it has no prototypes or Dev Mode, and the toolbar's switcher
/// is hidden there too), and not in a strip too narrow for it.
fn visible(app: &FigApp, bar_width: f32) -> bool {
    ENABLED
        && bar_width >= MIN_BAR
        && !app.ui.home
        && app.ui.present.is_none()
        && app.session.doc().is_ok_and(|d| !figcraft_engine::board::is_board(d))
}

/// The room the group takes from a strip `bar_width` wide: 0 when it is not shown. A linked text
/// file that changed on disk adds the room of the "Update" button (`text_update.rs`, T28).
pub(crate) fn room(app: &FigApp, bar_width: f32) -> f32 {
    if !visible(app, bar_width) {
        return 0.0;
    }
    ROOM + if text_update::changed(app).is_empty() { 0.0 } else { text_update::CHIP_W + GAP }
}

/// The group's box when the bell's left edge is at `bell_left`, centred in `bar`.
fn segment(bar: Rect, bell_left: f32) -> Rect {
    Rect::from_min_size(pos2(bell_left - ROOM, bar.center().y - CELL_H / 2.0), vec2(WIDTH, CELL_H))
}

/// Mode `i`'s button in `seg`.
fn cell(seg: Rect, i: usize) -> Rect {
    Rect::from_min_size(pos2(seg.min.x + i as f32 * CELL_W, seg.min.y), vec2(CELL_W, CELL_H))
}

/// Paints the switcher in `bar` (the tab strip's rect) ending [`ROOM`] before `bell_left` and runs a
/// click on a mode. Returns the x where the strip's free space (the window's drag area) now ends:
/// the group's left edge, or `bell_left` when nothing is shown.
pub(crate) fn show(app: &mut FigApp, ui: &mut Ui, t: &Tokens, bar: Rect, bell_left: f32) -> f32 {
    if !visible(app, bar.width()) {
        return bell_left;
    }
    let modes = [
        (Icon::Pencil, tr("Draw")),
        (Icon::Frame, tr("Design")),
        (Icon::Prototype, tr("Prototype")),
        (Icon::Timer, tr("Animation")),
        (Icon::Code, tr("Inspect")),
    ];
    let seg = segment(bar, bell_left);
    let active = toolbar::active_mode(app);
    ui.painter().rect_filled(seg, CornerRadius::same(5), t.field);
    let mut picked = None;
    for (i, (icon, tip)) in modes.into_iter().enumerate() {
        let r = cell(seg, i);
        let resp = ui.interact(r, ui.scope_id().with(("header_mode", i)), Sense::click()).on_hover_text(tip);
        a11y::toggle(&resp, tip, i == active);
        if i == active {
            // The current mode lifts with a plain inset, as in the toolbar.
            ui.painter().rect_filled(r.shrink(2.0), CornerRadius::same(3), t.panel);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(5), t.hover);
        }
        icons::paint(
            ui.painter(),
            Rect::from_center_size(r.center(), vec2(GLYPH, GLYPH)),
            icon,
            if i == active { t.accent_text } else { t.icon_secondary },
        );
        if resp.clicked() {
            picked = Some(i);
        }
    }
    if let Some(i) = picked {
        toolbar::pick_mode(app, i);
    }
    // A linked text file changed on disk: its "Update" button, left of the modes.
    let changed = text_update::changed(app);
    if changed.is_empty() {
        return seg.min.x;
    }
    text_update::chip(app, ui, t, bar, seg.min.x - GAP, &changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The buttons tile the group edge to edge, the group is as wide as it says, it is centred in the
    /// strip, and what the tabs give up (`ROOM`) is exactly the group and its gap before the bell.
    #[test]
    fn the_buttons_tile_the_group_and_the_room_matches_what_is_drawn() {
        let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 40.0));
        let bell_left = 1200.0;
        let seg = segment(bar, bell_left);
        assert!((seg.width() - WIDTH).abs() < 0.01);
        assert!((seg.center().y - bar.center().y).abs() < 0.01);
        assert!((bell_left - seg.max.x - GAP).abs() < 0.01, "the gap before the bell");
        assert!((bell_left - seg.min.x - ROOM).abs() < 0.01, "the room is the group and its gap");
        assert!((cell(seg, 0).min.x - seg.min.x).abs() < 0.01);
        for i in 1..COUNT {
            assert!((cell(seg, i - 1).max.x - cell(seg, i).min.x).abs() < 0.01, "button {i} follows the one before");
        }
        assert!((cell(seg, COUNT - 1).max.x - seg.max.x).abs() < 0.01);
    }

    /// The group fits in the 40 pt strip, so it never pushes the strip taller.
    #[test]
    fn the_group_fits_in_the_strip() {
        assert!(CELL_H <= crate::tabs::HEIGHT);
        assert!(GLYPH <= CELL_H && GLYPH <= CELL_W);
    }
}
