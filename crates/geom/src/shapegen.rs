//! Shapes drawn from a few settings instead of by hand: action lines, graph paper, speech balloons
//! and common shapes. Each is a pure function of its settings (the same settings always give the same
//! path) that draws in a box whose top left is the origin, with y running down; the commands in the
//! engine (`cmd/generate.rs`) place the path on the page and give it paint.
//!
//! Ported from TraceDraw (tracedraw/tracedraw, MIT OR Apache-2.0): its Action Lines, Graph Paper,
//! Speech Balloon and Common Shapes tools. To add a generator, add a file here and a command that
//! calls it.

pub mod action_lines;
pub mod balloon;
pub mod common;
pub mod graph_paper;
mod rng;
mod util;
