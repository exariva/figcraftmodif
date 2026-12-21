//! Radial (round focus area) and tilt-shift blurs, and the easing of a ramp.

use figcraft_doc::{Blur, BlurEase, BlurType};
use figcraft_geom::Affine;
use tiny_skia::Pixmap;

/// 64 × 64 opaque pixels, alternating black and white columns: any blur turns them grey.
fn stripes() -> Pixmap {
    let mut p = Pixmap::new(64, 64).unwrap();
    for (i, px) in p.data_mut().chunks_exact_mut(4).enumerate() {
        let v = if (i % 64) % 2 == 0 { 255 } else { 0 };
        px.copy_from_slice(&[v, v, v, 255]);
    }
    p
}

fn at(p: &Pixmap, x: u32, y: u32) -> u8 {
    p.data()[((y * 64 + x) * 4) as usize]
}

fn blur(t: BlurType) -> Blur {
    Blur { radius: 16.0, blur_type: t, start_radius: 0.0, start: (0.5, 0.5), end: (1.0, 0.5), focus: 0.5, ..Blur::default() }
}

#[test]
fn a_radial_blur_keeps_its_centre_sharp_and_blurs_the_corners() {
    let (mut p, orig) = (stripes(), stripes());
    crate::blur::apply(&mut p, &blur(BlurType::Radial), (64.0, 64.0), Affine::IDENTITY, 1.0);
    assert_eq!(at(&p, 32, 32), at(&orig, 32, 32), "inside the focus area nothing changes");
    assert_eq!(at(&p, 33, 32), at(&orig, 33, 32));
    let (a, b) = (at(&p, 2, 2), at(&p, 3, 2));
    assert!((i32::from(a) - i32::from(b)).abs() < 100, "the corner is blurred to grey: {a} {b}");
}

#[test]
fn a_tilt_shift_blur_keeps_a_band_sharp_across_the_whole_width() {
    let (mut p, orig) = (stripes(), stripes());
    // The band lies along x: the line goes from the centre to the right edge, so the sharp band
    // is the columns near the centre and everything to either side blurs.
    crate::blur::apply(&mut p, &blur(BlurType::Tilt), (64.0, 64.0), Affine::IDENTITY, 1.0);
    assert_eq!(at(&p, 32, 5), at(&orig, 32, 5), "the band's column stays sharp at every height");
    assert_eq!(at(&p, 33, 60), at(&orig, 33, 60));
    let (a, b) = (at(&p, 2, 30), at(&p, 3, 30));
    assert!((i32::from(a) - i32::from(b)).abs() < 100, "far from the band it is blurred: {a} {b}");
}

#[test]
fn easing_keeps_the_ends_and_bends_the_middle() {
    for e in BlurEase::ALL {
        assert_eq!(e.apply(0.0), 0.0);
        assert_eq!(e.apply(1.0), 1.0);
    }
    assert_eq!(BlurEase::Linear.apply(0.5), 0.5);
    assert_eq!(BlurEase::EaseIn.apply(0.5), 0.25);
    assert_eq!(BlurEase::EaseOut.apply(0.5), 0.75);
    assert_eq!(BlurEase::EaseInOut.apply(0.5), 0.5);
}

#[test]
fn an_eased_ramp_blurs_less_a_quarter_in_than_a_linear_one() {
    let line = |ease| Blur { radius: 20.0, blur_type: BlurType::Progressive, start: (0.0, 0.5), end: (1.0, 0.5), ease, ..Blur::default() };
    let (mut lin, mut slow) = (stripes(), stripes());
    crate::blur::apply(&mut lin, &line(BlurEase::Linear), (64.0, 64.0), Affine::IDENTITY, 1.0);
    crate::blur::apply(&mut slow, &line(BlurEase::EaseIn), (64.0, 64.0), Affine::IDENTITY, 1.0);
    let swing = |p: &Pixmap| (i32::from(at(p, 16, 10)) - i32::from(at(p, 17, 10))).abs();
    assert!(swing(&slow) > swing(&lin), "ease in keeps more detail a quarter in: {} vs {}", swing(&slow), swing(&lin));
}
