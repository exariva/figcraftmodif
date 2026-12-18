//! The Curvature tool's five curves, in the order of the reference editor's chips and keys 1 to 5:
//! Hybrid (the default), S9, Cubic G2, Yuksel Hybrid, Hobby. Switching only changes which solver
//! runs on the same points and corner flags; nothing else about the path moves.
//!
//! A solver that cannot do a path falls back to Hybrid, as the reference does (`s9Build`,
//! `cgBuild`); only if Hybrid fails too is the old circle-arc curve used, so a curve is never
//! left broken.

use std::sync::atomic::{AtomicBool, Ordering};

use super::hybrid;
use super::modes::{self, CurveMode, Span};
use super::s9;
use super::spline::CurvePoint;
use super::yuksel;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Hybrid,
    S9,
    CubicG2,
    YukselHybrid,
    Hobby,
}

impl Kind {
    pub const COUNT: u8 = 5;

    pub fn from_index(i: u8) -> Self {
        match i {
            1 => Self::S9,
            2 => Self::CubicG2,
            3 => Self::YukselHybrid,
            4 => Self::Hobby,
            _ => Self::Hybrid,
        }
    }

    pub fn index(self) -> u8 {
        match self {
            Self::Hybrid => 0,
            Self::S9 => 1,
            Self::CubicG2 => 2,
            Self::YukselHybrid => 3,
            Self::Hobby => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Hybrid => "Hybrid",
            Self::S9 => "S9",
            Self::CubicG2 => "Cubic G2",
            Self::YukselHybrid => "Yuksel Hybrid",
            Self::Hobby => "Hobby",
        }
    }
}

/// Set when the last solve of S9 had to use Hybrid instead (the editor shows the same note).
static FELL_BACK: AtomicBool = AtomicBool::new(false);

pub fn fell_back() -> bool {
    FELL_BACK.load(Ordering::Relaxed)
}

/// Settings of the curves that have any. Only Hybrid has some so far.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CurveParams {
    pub hybrid: hybrid::HybridParams,
}

impl CurveParams {
    /// The simulator's own settings (what the reference numbers were made with).
    pub const SIMULATOR: Self = Self { hybrid: hybrid::HybridParams::SIMULATOR };
}

/// The spans of the curve through `points` in `kind`, with the simulator's settings.
pub fn solve(points: &[CurvePoint], closed: bool, kind: Kind) -> Vec<Span> {
    solve_with(points, closed, kind, &CurveParams::SIMULATOR)
}

/// The spans of the curve through `points` in `kind` with the given settings.
pub fn solve_with(points: &[CurvePoint], closed: bool, kind: Kind, params: &CurveParams) -> Vec<Span> {
    FELL_BACK.store(false, Ordering::Relaxed);
    let spans = match kind {
        Kind::Hybrid => hybrid::hybrid_spans_with(points, closed, params.hybrid),
        Kind::S9 => s9::s9_spans(points, closed).or_else(|| {
            FELL_BACK.store(true, Ordering::Relaxed);
            hybrid::hybrid_spans_with(points, closed, params.hybrid)
        }),
        Kind::CubicG2 => Some(modes::solve(points, closed, CurveMode::CubicG2)),
        Kind::YukselHybrid => yuksel::yuksel_spans(points, closed),
        Kind::Hobby => Some(modes::solve(points, closed, CurveMode::Hobby)),
    };
    spans.unwrap_or_else(|| modes::solve(points, closed, CurveMode::Arc))
}

#[cfg(test)]
mod tests {
    use super::*;
    use figcraft_geom::Point;

    fn pts() -> Vec<CurvePoint> {
        [(0.0, 0.0), (40.0, 60.0), (160.0, 70.0), (180.0, -20.0), (300.0, 10.0)]
            .iter()
            .map(|&(x, y)| CurvePoint { p: Point::new(x, y), corner: false })
            .collect()
    }

    #[test]
    fn the_chips_run_hybrid_s9_cubic_g2_yuksel_hybrid_hobby() {
        let names: Vec<&str> = (0..Kind::COUNT).map(|i| Kind::from_index(i).label()).collect();
        assert_eq!(names, ["Hybrid", "S9", "Cubic G2", "Yuksel Hybrid", "Hobby"]);
        assert_eq!(Kind::default(), Kind::Hybrid);
    }

    #[test]
    fn every_kind_draws_a_finite_curve_through_the_first_and_last_point() {
        for i in 0..Kind::COUNT {
            let spans = solve(&pts(), false, Kind::from_index(i));
            assert!(spans.len() >= 4, "{}", Kind::from_index(i).label());
            let (first, last) = (spans[0].c[0], spans[spans.len() - 1].c[3]);
            assert!(first.x.abs() < 1e-6 && (last.x - 300.0).abs() < 0.5, "{}", Kind::from_index(i).label());
            assert!(spans.iter().all(|s| s.c.iter().all(|q| q.x.is_finite() && q.y.is_finite())));
        }
    }

    #[test]
    fn switching_kinds_and_back_changes_nothing() {
        let p = pts();
        for i in 0..Kind::COUNT {
            let k = Kind::from_index(i);
            let a = solve(&p, false, k);
            let _ = solve(&p, false, Kind::from_index((i + 1) % Kind::COUNT));
            let b = solve(&p, false, k);
            assert_eq!(a.len(), b.len());
            // S9 starts each solve from the last one (a drag then takes a few sweeps), so two solves of
            // the same points can differ by the solver tolerance (about 1e-5 rad): a thousandth of a unit.
            for (x, y) in a.iter().zip(&b) {
                assert!(x.c.iter().zip(&y.c).all(|(m, n)| (m.x - n.x).abs() < 1e-3 && (m.y - n.y).abs() < 1e-3));
            }
        }
    }
}
