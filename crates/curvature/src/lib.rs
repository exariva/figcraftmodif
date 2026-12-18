//! The curve solvers of the Curvature tool, as pure math: points (with corner flags) in, cubic Bézier
//! spans out. No document, no interface; the tool in `figcraft-engine` calls [`solve`].
//!
//! Five curves, in the order of the Super Curvature Editor's chips and keys 1 to 5:
//! Hybrid (the default), S9, Cubic G2, Yuksel Hybrid, Hobby. They are ports of the editor's reference
//! code, which in turn follows Aurimas Gasiulis's splines (MIT, https://github.com/aurimasg/splines)
//! for S9, John Hobby's METAFONT spline, Yan et al.'s εκ-curve for Hybrid and Yuksel's circle and
//! ellipse blend.
//!
//! The crate is its own unit so a debug build can optimise it fully (see the workspace `Cargo.toml`)
//! without slowing the rest of the engine.

mod fit;
mod hybrid;
mod kinds;
mod modes;
mod s9;
mod spline;
mod yuksel;

#[cfg(test)]
mod guide_tests;
#[cfg(test)]
mod hybrid_cases;
#[cfg(test)]
mod reference_tests;

pub use fit::cubics_through;
pub use hybrid::{HybridParams, hybrid_spans, hybrid_spans_with};
pub use kinds::{CurveParams, Kind, fell_back, solve, solve_with};
pub use modes::{CurveMode, Span, nearest_on_curve, solve as solve_mode, spans_path};
pub use s9::s9_spans;
pub use spline::{Anchor, CurvePoint, curvature_anchors, curvature_path, end_handle, smooth_handles};
pub use yuksel::yuksel_spans;
