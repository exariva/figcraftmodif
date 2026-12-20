//! "Fix contrast": the smallest change that makes a text colour readable on a background (WCAG 2.1 contrast of
//! 4.5 to 1 for normal text). Two ways are tried: move the text's lightness away from the background, or move the
//! background's away from the text. The way with the smaller CIEDE2000 change wins. Only OKLCH lightness moves, so
//! the hue and chroma stay (the colour is gamut-mapped by reducing chroma, never clipped); a binary search finds
//! the first lightness that passes. When neither way reaches the target, the text becomes black or white.

use crate::spaces::color_difference;
use crate::{Color, Oklch};

/// The contrast ratio normal text needs (WCAG AA).
pub const TARGET: f32 = 4.5;

/// What was changed to fix the pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    Text,
    Background,
    /// Neither could be moved far enough: the text is black or white now.
    TextToBlackOrWhite,
}

/// A fixed pair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fix {
    pub text: Color,
    pub background: Color,
    pub changed: Changed,
    /// The contrast of the new pair.
    pub ratio: f32,
    /// How far the changed colour moved (CIEDE2000).
    pub delta_e: f32,
}

/// The contrast ratio of two colours.
pub fn ratio(text: Color, background: Color) -> f32 {
    text.contrast(background)
}

fn opaque(c: Color) -> Color {
    Color::new(c.r, c.g, c.b, 1.0)
}

/// `c` with its OKLCH lightness moved from where it is towards `end` (0 or 1) until `ok` first holds, found by
/// binary search; `None` when it does not hold even at the end.
fn move_lightness(c: Color, end: f32, ok: impl Fn(Color) -> bool) -> Option<Color> {
    let o = Oklch::from_color(c);
    let at = |l: f32| Oklch { l, ..o }.to_color();
    if ok(c) {
        return Some(c);
    }
    if !ok(at(end)) {
        return None;
    }
    let (mut near, mut far) = (o.l, end);
    for _ in 0..40 {
        let mid = (near + far) / 2.0;
        if ok(at(mid)) {
            far = mid;
        } else {
            near = mid;
        }
    }
    Some(at(far))
}

/// The two ways of fixing the pair, each when it works: (move the text, move the background).
pub fn options(text: Color, background: Color, target: f32) -> (Option<Fix>, Option<Fix>) {
    let (text, background) = (opaque(text), opaque(background));
    // Away from each other: the lighter one lightens, the darker one darkens. Equal: white text on a dark
    // background, dark text on a light one.
    let (lt, lb) = (text.luminance(), background.luminance());
    let text_lighter = lt > lb || ((lt - lb).abs() < 1e-6 && lb < 0.18);
    let (text_end, bg_end) = if text_lighter { (1.0, 0.0) } else { (0.0, 1.0) };
    let by_text = move_lightness(text, text_end, |t| ratio(t, background) >= target).map(|t| Fix {
        text: t,
        background,
        changed: Changed::Text,
        ratio: ratio(t, background),
        delta_e: color_difference(text, t),
    });
    let by_bg = move_lightness(background, bg_end, |b| ratio(text, b) >= target).map(|b| Fix {
        text,
        background: b,
        changed: Changed::Background,
        ratio: ratio(text, b),
        delta_e: color_difference(background, b),
    });
    (by_text, by_bg)
}

/// Fix a pair that fails: `None` when it already reaches `target`, else the smallest change (see the module
/// docs). For any target black and white can reach on that background (4.5 always can) the new pair reaches it;
/// a target nothing can reach ends with the better of black and white.
pub fn fix(text: Color, background: Color, target: f32) -> Option<Fix> {
    let (text, background) = (opaque(text), opaque(background));
    if ratio(text, background) >= target {
        return None;
    }
    match options(text, background, target) {
        (Some(a), Some(b)) => Some(if b.delta_e < a.delta_e { b } else { a }),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => {
            let best = if ratio(Color::BLACK, background) >= ratio(Color::WHITE, background) { Color::BLACK } else { Color::WHITE };
            Some(Fix {
                text: best,
                background,
                changed: Changed::TextToBlackOrWhite,
                ratio: ratio(best, background),
                delta_e: color_difference(text, best),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color::from_rgba8(r, g, b, 255)
    }

    #[test]
    fn a_passing_pair_is_left_alone() {
        assert!(fix(Color::BLACK, Color::WHITE, TARGET).is_none());
        assert!(fix(rgb(20, 20, 60), rgb(250, 250, 240), TARGET).is_none());
    }

    #[test]
    fn a_failing_pair_is_fixed_to_the_target() {
        for (t, b) in [
            (rgb(120, 120, 120), rgb(140, 140, 140)),
            (rgb(150, 170, 200), rgb(200, 215, 240)),
            (rgb(255, 120, 0), rgb(255, 160, 30)),
            (rgb(30, 30, 90), rgb(10, 10, 40)),
            (rgb(128, 128, 128), rgb(128, 128, 128)),
            (rgb(118, 118, 118), rgb(255, 255, 255)),
        ] {
            if ratio(t, b) >= TARGET {
                continue;
            }
            let f = fix(t, b, TARGET).expect("a fix");
            assert!(f.ratio >= TARGET, "{t:?} on {b:?}: {}", f.ratio);
            assert!(ratio(f.text, f.background) >= TARGET);
            // Only one of the two colours changed.
            match f.changed {
                Changed::Text | Changed::TextToBlackOrWhite => assert_eq!(f.background.to_rgba8(), b.to_rgba8()),
                Changed::Background => assert_eq!(f.text.to_rgba8(), t.to_rgba8()),
            }
        }
    }

    #[test]
    fn the_smaller_change_wins_and_the_hue_stays() {
        let text = rgb(70, 110, 200);
        let bg = rgb(120, 150, 230);
        let (a, b) = options(text, bg, TARGET);
        let f = fix(text, bg, TARGET).expect("a fix");
        let best = match (a, b) {
            (Some(a), Some(b)) => a.delta_e.min(b.delta_e),
            (Some(a), None) => a.delta_e,
            (None, Some(b)) => b.delta_e,
            (None, None) => f.delta_e,
        };
        assert!((f.delta_e - best).abs() < 1e-4, "{} vs {best}", f.delta_e);
        let (before, after) = match f.changed {
            Changed::Background => (bg, f.background),
            _ => (text, f.text),
        };
        let (o1, o2) = (Oklch::from_color(before), Oklch::from_color(after));
        let gap = (o1.h - o2.h).rem_euclid(360.0);
        assert!(gap.min(360.0 - gap) < 6.0, "the hue moved: {} to {}", o1.h, o2.h);
    }

    #[test]
    fn it_gives_up_gracefully_to_black_or_white() {
        // A mid grey on itself: lightening or darkening only one of the two never reaches 4.5.
        let g = rgb(119, 119, 119);
        let f = fix(g, g, 20.0).expect("a fix");
        assert_eq!(f.changed, Changed::TextToBlackOrWhite);
        assert!(f.text.to_rgba8() == [0, 0, 0, 255] || f.text.to_rgba8() == [255, 255, 255, 255]);
        let g = fix(rgb(0, 0, 0), rgb(10, 10, 10), TARGET).expect("a fix");
        assert!(g.ratio >= TARGET);
    }
}
