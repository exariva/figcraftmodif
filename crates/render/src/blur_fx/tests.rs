//! Blur FX behaviour: relations that must hold for every kind, not exact pixel values.

use figcraft_doc::blur_fx::{BlurFx, BlurKind, Pin, RampMode};
use figcraft_geom::Affine;
use tiny_skia::Pixmap;

use super::{apply, reach};

fn blank(w: u32, h: u32) -> Pixmap {
    Pixmap::new(w, h).expect("pixmap")
}

fn set(p: &mut Pixmap, x: u32, y: u32, rgba: [u8; 4]) {
    let w = p.width() as usize;
    let i = (y as usize * w + x as usize) * 4;
    p.data_mut()[i..i + 4].copy_from_slice(&rgba);
}

fn alpha(p: &Pixmap, x: u32, y: u32) -> u8 {
    p.data()[(y as usize * p.width() as usize + x as usize) * 4 + 3]
}

fn run(p: &mut Pixmap, b: &BlurFx) {
    let (w, h) = (f64::from(p.width()), f64::from(p.height()));
    apply(p, b, (w, h), Affine::IDENTITY, 1.0);
}

/// A white dot in the middle of a transparent 41 by 41 pixmap.
fn dot() -> Pixmap {
    let mut p = blank(41, 41);
    set(&mut p, 20, 20, [255; 4]);
    p
}

#[test]
fn motion_spreads_along_its_angle_only() {
    let mut p = dot();
    run(&mut p, &BlurFx { kind: BlurKind::Motion, distance: 10.0, angle: 0.0, ..BlurFx::default() });
    assert!(alpha(&p, 23, 20) > 0, "streaks to the right");
    assert!(alpha(&p, 17, 20) > 0, "and to the left");
    assert_eq!(alpha(&p, 20, 23), 0, "not up or down");
    let mut q = dot();
    run(&mut q, &BlurFx { kind: BlurKind::Motion, distance: 10.0, angle: 90.0, ..BlurFx::default() });
    assert!(alpha(&q, 20, 17) > 0 && alpha(&q, 23, 20) == 0, "90 degrees streaks up and down");
}

#[test]
fn gaussian_keeps_the_total_and_widens_the_dot() {
    let mut p = dot();
    run(&mut p, &BlurFx { kind: BlurKind::Gaussian, radius: 6.0, ..BlurFx::default() });
    assert!(alpha(&p, 20, 20) < 255 && alpha(&p, 23, 20) > 0);
    let total: u32 = (0..41).flat_map(|y| (0..41).map(move |x| (x, y))).map(|(x, y)| u32::from(alpha(&p, x, y))).sum();
    assert!((200..=310).contains(&total), "the dot's 255 stays about 255 spread out, got {total}");
}

#[test]
fn every_kind_leaves_an_empty_pixmap_empty_and_a_flat_interior_flat() {
    for kind in BlurKind::ALL {
        let b = BlurFx { kind, radius: 4.0, distance: 6.0, amount: 40.0, ..BlurFx::default() };
        let mut empty = blank(40, 40);
        run(&mut empty, &b);
        assert!(empty.data().iter().all(|v| *v == 0), "{kind:?} made pixels from nothing");
        let mut flat = blank(40, 40);
        for y in 0..40 {
            for x in 0..40 {
                set(&mut flat, x, y, [200, 100, 50, 255]);
            }
        }
        run(&mut flat, &b);
        let i = (20 * 40 + 22) * 4;
        let got = &flat.data()[i..i + 4];
        for (g, want) in got.iter().zip([200u8, 100, 50, 255]) {
            assert!(g.abs_diff(want) <= 3, "{kind:?} changed a flat interior: {got:?}");
        }
        assert!(got.iter().take(3).all(|c| *c <= got[3]), "{kind:?} made colour stronger than alpha");
    }
}

#[test]
fn a_hidden_or_zero_blur_changes_nothing() {
    let before = dot().data().to_vec();
    for b in [
        BlurFx { visible: false, ..BlurFx::default() },
        BlurFx { radius: 0.0, ..BlurFx::default() },
        BlurFx { kind: BlurKind::Motion, distance: 0.0, ..BlurFx::default() },
    ] {
        let mut p = dot();
        run(&mut p, &b);
        assert_eq!(p.data(), &before[..]);
    }
}

#[test]
fn a_ramp_is_sharp_at_its_start_and_soft_at_its_end() {
    // A vertical edge: left half opaque, right half empty. Ramp from no blur at the top to a wide
    // one at the bottom, and measure how many pixels the edge takes to fade at each end.
    let (w, h) = (64u32, 64u32);
    let mut p = blank(w, h);
    for y in 0..h {
        for x in 0..w / 2 {
            set(&mut p, x, y, [255; 4]);
        }
    }
    let b = BlurFx { radius: 24.0, start_radius: 0.0, ramp: RampMode::Linear, start: (0.5, 0.0), end: (0.5, 1.0), ..BlurFx::default() };
    run(&mut p, &b);
    let fade = |y: u32| (0..w).filter(|x| (8..=247).contains(&alpha(&p, *x, y))).count();
    assert!(fade(2) <= 4, "sharp at the start, got {}", fade(2));
    assert!(fade(h - 3) > fade(2) + 6, "softer at the end: {} against {}", fade(h - 3), fade(2));
}

#[test]
fn spin_and_zoom_leave_their_centre_alone() {
    for kind in [BlurKind::Spin, BlurKind::Zoom] {
        let mut p = blank(41, 41);
        set(&mut p, 20, 20, [255; 4]);
        run(&mut p, &BlurFx { kind, amount: 60.0, center: (0.5, 0.5), ..BlurFx::default() });
        // The centre pixel's own samples all land on it (or its neighbours); it stays visible.
        assert!(alpha(&p, 20, 20) > 0, "{kind:?}");
    }
}

/// A white square of side `2 * half + 1` centred on (`cx`, `cy`).
fn block(p: &mut Pixmap, cx: u32, cy: u32, half: u32) {
    for y in cy - half..=cy + half {
        for x in cx - half..=cx + half {
            set(p, x, y, [255; 4]);
        }
    }
}

#[test]
fn an_angular_ramp_is_sharp_along_its_direction_and_soft_behind_it() {
    // Centre of a 128 pixel square; the line points right. A block on the right stays sharp, one
    // on the left (straight behind) takes the full radius.
    let mut p = blank(128, 128);
    block(&mut p, 100, 64, 2);
    block(&mut p, 28, 64, 2);
    let b = BlurFx { radius: 12.0, ramp: RampMode::Angular, start: (0.5, 0.5), end: (1.0, 0.5), ..BlurFx::default() };
    run(&mut p, &b);
    assert!(alpha(&p, 100, 64) > 240, "sharp ahead, got {}", alpha(&p, 100, 64));
    assert!(alpha(&p, 28, 64) < 80, "soft behind, got {}", alpha(&p, 28, 64));
}

#[test]
fn a_diamond_ramp_measures_with_corners_on_the_axes_not_a_circle() {
    // The block on the axis and the one on the diagonal are the same distance (about 30) from the
    // centre as the crow flies, but the diagonal one is further as a diamond: it is the softer.
    let mut p = blank(128, 128);
    block(&mut p, 94, 64, 2);
    block(&mut p, 85, 85, 2);
    let b = BlurFx { radius: 12.0, ramp: RampMode::Diamond, focus: 0.0, start: (0.5, 0.5), end: (0.8125, 0.5), ..BlurFx::default() };
    run(&mut p, &b);
    let (axis, diagonal) = (u16::from(alpha(&p, 94, 64)), u16::from(alpha(&p, 85, 85)));
    assert!(axis > diagonal + 8, "axis {axis}, diagonal {diagonal}");
}

#[test]
fn a_freeform_ramp_follows_its_pins_and_without_pins_is_uniform() {
    let mut p = blank(128, 64);
    block(&mut p, 14, 32, 2);
    block(&mut p, 114, 32, 2);
    let b = BlurFx {
        ramp: RampMode::Freeform,
        pins: vec![Pin { x: 0.1, y: 0.5, radius: 0.0 }, Pin { x: 0.9, y: 0.5, radius: 12.0 }],
        ..BlurFx::default()
    };
    run(&mut p, &b);
    assert!(alpha(&p, 14, 32) > 240, "sharp at the pin with no radius, got {}", alpha(&p, 14, 32));
    assert!(alpha(&p, 114, 32) < 80, "soft at the pin with a radius, got {}", alpha(&p, 114, 32));
    // No pins: the plain radius everywhere, the same pixels as a uniform Gaussian.
    let (mut free, mut uniform) = (dot(), dot());
    run(&mut free, &BlurFx { ramp: RampMode::Freeform, radius: 6.0, ..BlurFx::default() });
    run(&mut uniform, &BlurFx { radius: 6.0, ..BlurFx::default() });
    assert_eq!(free.data(), uniform.data());
}

#[test]
fn a_lens_blur_is_a_flat_disc_not_a_bell() {
    let mut p = dot();
    run(&mut p, &BlurFx { kind: BlurKind::Lens, radius: 6.0, ..BlurFx::default() });
    let centre = alpha(&p, 20, 20);
    assert!(centre > 0);
    assert_eq!(alpha(&p, 24, 20), centre, "flat inside the disc");
    assert_eq!(alpha(&p, 27, 20), 0, "and nothing past its radius");
}

#[test]
fn a_lens_boost_lets_a_bright_spot_outweigh_the_dark() {
    let make = || {
        let mut p = blank(41, 41);
        for y in 0..41 {
            for x in 0..41 {
                set(&mut p, x, y, [10, 10, 10, 255]);
            }
        }
        set(&mut p, 20, 20, [255; 4]);
        p
    };
    let (mut flat, mut boosted) = (make(), make());
    run(&mut flat, &BlurFx { kind: BlurKind::Lens, radius: 6.0, boost: 0.0, ..BlurFx::default() });
    run(&mut boosted, &BlurFx { kind: BlurKind::Lens, radius: 6.0, boost: 100.0, ..BlurFx::default() });
    let red = |p: &Pixmap| u16::from(p.data()[(20 * 41 + 23) * 4]);
    assert!(red(&boosted) > red(&flat) + 8, "{} against {}", red(&boosted), red(&flat));
}

#[test]
fn the_gaussian_ramps_give_the_effects_blur_pixels() {
    use figcraft_doc::{Blur, BlurEase, BlurType};
    let mut edge = blank(64, 64);
    for y in 0..64 {
        for x in 0..32 {
            set(&mut edge, x, y, [255; 4]);
        }
    }
    for (ramp, kind) in [(RampMode::Linear, BlurType::Progressive), (RampMode::Radial, BlurType::Radial), (RampMode::Tilt, BlurType::Tilt)] {
        let fx = BlurFx { radius: 10.0, start_radius: 1.0, ramp, ..BlurFx::default() };
        let old = Blur {
            radius: 10.0,
            blur_type: kind,
            start_radius: 1.0,
            start: fx.start,
            end: fx.end,
            ease: BlurEase::Linear,
            focus: fx.focus,
        };
        let (mut a, mut b) = (edge.clone(), edge.clone());
        run(&mut a, &fx);
        crate::blur::apply(&mut b, &old, (64.0, 64.0), Affine::IDENTITY, 1.0);
        assert_eq!(a.data(), b.data(), "{ramp:?}");
    }
}

#[test]
fn reach_grows_with_the_radius_and_the_scale() {
    let small = BlurFx { radius: 4.0, ..BlurFx::default() };
    let big = BlurFx { radius: 40.0, ..BlurFx::default() };
    assert!(reach(&big, 1.0) > reach(&small, 1.0));
    assert!(reach(&small, 2.0) > reach(&small, 1.0));
    assert_eq!(reach(&BlurFx { visible: false, ..big.clone() }, 1.0), 0.0);
}
