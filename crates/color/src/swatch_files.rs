//! Swatch files from the design tools: Adobe Swatch Exchange (`.ase`, with named groups) and Color Swatches
//! (`.aco`, a flat list). Both are binary, big-endian formats that most design tools read and write, which is why
//! a palette can travel by file between them and this editor.
//!
//! Reading is forgiving: a file that is cut short, or has a block this code does not know, gives what could be read
//! (or nothing when it is not the format at all), never a panic. Writing makes plain RGB colours.
//!
//! ASE: `ASEF`, a version, a block count; blocks of a type (group start `0xC001`, group end `0xC002`, colour
//! `0x0001`) and a length; a colour block holds a UTF-16 name, a model (`RGB `, `GRAY`, `CMYK`, `LAB `), the
//! values as 32-bit floats, and a colour type. ACO: a version 1 section (the colours), then usually a version 2
//! section (the same colours with names); this reads version 2 when there is one.

use crate::Color;
use crate::palette_io::NamedColor;
use crate::spaces::{Cmyk, Lab};

/// The most colours or blocks read from one file.
const MAX_ITEMS: usize = 20_000;

/// A named group of colours in an ASE file (colours outside any group are in a group with an empty name).
#[derive(Clone, Debug, PartialEq)]
pub struct AseGroup {
    pub name: String,
    pub colors: Vec<NamedColor>,
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let s = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(s)
    }

    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f32(&mut self) -> Option<f32> {
        self.take(4).map(|b| f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// A UTF-16 big-endian name of `units` units, the closing NUL left off.
    fn name(&mut self, units: usize) -> Option<String> {
        let raw = self.take(units.checked_mul(2)?)?;
        let u: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        Some(String::from_utf16_lossy(&u))
    }
}

fn unit(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
}

/// Whether the bytes begin like an ASE file.
pub fn is_ase(data: &[u8]) -> bool {
    data.starts_with(b"ASEF")
}

/// The groups of an ASE file; `None` when it is not one.
pub fn parse_ase(data: &[u8]) -> Option<Vec<AseGroup>> {
    if !is_ase(data) {
        return None;
    }
    let mut r = Reader { data, pos: 4 };
    r.take(4)?; // the version
    let blocks = (r.u32()? as usize).min(MAX_ITEMS);
    let mut groups: Vec<AseGroup> = vec![AseGroup { name: String::new(), colors: Vec::new() }];
    let mut open = false;
    for _ in 0..blocks {
        let (Some(kind), Some(len)) = (r.u16(), r.u32()) else { break };
        let Some(body) = r.take(len as usize) else { break };
        let mut b = Reader { data: body, pos: 0 };
        match kind {
            0xC001 => {
                let name = b.u16().and_then(|n| b.name(n as usize)).unwrap_or_default();
                groups.push(AseGroup { name, colors: Vec::new() });
                open = true;
            }
            0xC002 => open = false,
            0x0001 => {
                let Some(name) = b.u16().and_then(|n| b.name(n as usize)) else { continue };
                let Some(model) = b.take(4) else { continue };
                let color = match model {
                    b"RGB " => match (b.f32(), b.f32(), b.f32()) {
                        (Some(r), Some(g), Some(bl)) => Some(Color::new(unit(r), unit(g), unit(bl), 1.0)),
                        _ => None,
                    },
                    b"GRAY" => b.f32().map(|g| Color::new(unit(g), unit(g), unit(g), 1.0)),
                    b"CMYK" => match (b.f32(), b.f32(), b.f32(), b.f32()) {
                        (Some(c), Some(m), Some(y), Some(k)) => Some(Cmyk { c: unit(c), m: unit(m), y: unit(y), k: unit(k) }.to_color()),
                        _ => None,
                    },
                    b"LAB " => match (b.f32(), b.f32(), b.f32()) {
                        (Some(l), Some(a), Some(bl)) if l.is_finite() && a.is_finite() && bl.is_finite() => {
                            Some(Lab { l: l.clamp(0.0, 1.0) * 100.0, a: a.clamp(-128.0, 127.0), b: bl.clamp(-128.0, 127.0) }.to_color())
                        }
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(color) = color {
                    let target = if open { groups.len() - 1 } else { 0 };
                    groups[target].colors.push(NamedColor { name, color });
                }
            }
            _ => {}
        }
    }
    groups.retain(|g| !g.colors.is_empty() || !g.name.is_empty());
    Some(groups)
}

fn push_name(out: &mut Vec<u8>, name: &str) {
    let units: Vec<u16> = name.encode_utf16().take(255).collect();
    out.extend_from_slice(&((units.len() + 1) as u16).to_be_bytes());
    for u in units {
        out.extend_from_slice(&u.to_be_bytes());
    }
    out.extend_from_slice(&[0, 0]);
}

/// An ASE file with one group for each of `groups` (a group with an empty name is written without one).
pub fn write_ase(groups: &[AseGroup]) -> Vec<u8> {
    let mut blocks: Vec<u8> = Vec::new();
    let mut count = 0u32;
    for g in groups {
        let named = !g.name.is_empty();
        if named {
            let mut body = Vec::new();
            push_name(&mut body, &g.name);
            blocks.extend_from_slice(&0xC001u16.to_be_bytes());
            blocks.extend_from_slice(&(body.len() as u32).to_be_bytes());
            blocks.extend_from_slice(&body);
            count += 1;
        }
        for c in &g.colors {
            let mut body = Vec::new();
            push_name(&mut body, &c.name);
            body.extend_from_slice(b"RGB ");
            for v in [c.color.r, c.color.g, c.color.b] {
                body.extend_from_slice(&unit(v).to_be_bytes());
            }
            body.extend_from_slice(&2u16.to_be_bytes());
            blocks.extend_from_slice(&0x0001u16.to_be_bytes());
            blocks.extend_from_slice(&(body.len() as u32).to_be_bytes());
            blocks.extend_from_slice(&body);
            count += 1;
        }
        if named {
            blocks.extend_from_slice(&0xC002u16.to_be_bytes());
            blocks.extend_from_slice(&0u32.to_be_bytes());
            count += 1;
        }
    }
    let mut out = b"ASEF".to_vec();
    out.extend_from_slice(&[0, 1, 0, 0]);
    out.extend_from_slice(&count.to_be_bytes());
    out.extend_from_slice(&blocks);
    out
}

/// A colour of an ACO entry: its space and the four values.
fn aco_color(space: u16, v: [u16; 4]) -> Option<Color> {
    let f = |x: u16| f32::from(x) / 65535.0;
    match space {
        0 => Some(Color::new(f(v[0]), f(v[1]), f(v[2]), 1.0)),
        1 => Some(crate::Hsb { h: f(v[0]) * 360.0, s: f(v[1]), b: f(v[2]) }.to_color()),
        // CMYK values are stored as the amount of ink left out.
        2 => Some(Cmyk { c: 1.0 - f(v[0]), m: 1.0 - f(v[1]), y: 1.0 - f(v[2]), k: 1.0 - f(v[3]) }.to_color()),
        7 => Some(Lab { l: f32::from(v[0]) / 100.0, a: f32::from(v[1] as i16) / 100.0, b: f32::from(v[2] as i16) / 100.0 }.to_color()),
        8 => {
            let g = (f32::from(v[0]) / 10000.0).clamp(0.0, 1.0);
            Some(Color::new(g, g, g, 1.0))
        }
        _ => None,
    }
}

/// Whether the bytes could begin an ACO file (a version of 1 or 2, then a count).
pub fn is_aco(data: &[u8]) -> bool {
    data.len() >= 4 && matches!(u16::from_be_bytes([data[0], data[1]]), 1 | 2)
}

/// The colours of an ACO file (names from its version 2 section when it has one); `None` when it is not one.
pub fn parse_aco(data: &[u8]) -> Option<Vec<NamedColor>> {
    if !is_aco(data) {
        return None;
    }
    let mut r = Reader { data, pos: 0 };
    let mut best: Vec<NamedColor> = Vec::new();
    while let (Some(version), Some(count)) = (r.u16(), r.u16()) {
        if version != 1 && version != 2 {
            break;
        }
        let mut section = Vec::new();
        for _ in 0..(count as usize).min(MAX_ITEMS) {
            let (Some(space), Some(a), Some(b), Some(c), Some(d)) = (r.u16(), r.u16(), r.u16(), r.u16(), r.u16()) else {
                return Some(if section.is_empty() { best } else { section });
            };
            let name = if version == 2 {
                match (r.u16(), r.u16()) {
                    (Some(_), Some(n)) => r.name(n as usize).unwrap_or_default(),
                    _ => return Some(if section.is_empty() { best } else { section }),
                }
            } else {
                String::new()
            };
            if let Some(color) = aco_color(space, [a, b, c, d]) {
                section.push(NamedColor { name, color });
            }
        }
        if !section.is_empty() {
            best = section;
        }
    }
    Some(best)
}

/// An ACO file of RGB colours: a version 1 section and a version 2 section with the names.
pub fn write_aco(colors: &[NamedColor]) -> Vec<u8> {
    let colors = &colors[..colors.len().min(u16::MAX as usize)];
    let to16 = |v: f32| (unit(v) * 65535.0).round() as u16;
    let mut out = Vec::new();
    for version in [1u16, 2] {
        out.extend_from_slice(&version.to_be_bytes());
        out.extend_from_slice(&(colors.len() as u16).to_be_bytes());
        for c in colors {
            out.extend_from_slice(&0u16.to_be_bytes());
            for v in [to16(c.color.r), to16(c.color.g), to16(c.color.b), 0] {
                out.extend_from_slice(&v.to_be_bytes());
            }
            if version == 2 {
                out.extend_from_slice(&0u16.to_be_bytes());
                push_name(&mut out, &c.name);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nc(name: &str, r: u8, g: u8, b: u8) -> NamedColor {
        NamedColor { name: name.into(), color: Color::from_rgba8(r, g, b, 255) }
    }

    fn rgbs(cs: &[NamedColor]) -> Vec<[u8; 4]> {
        cs.iter().map(|c| c.color.to_rgba8()).collect()
    }

    #[test]
    fn ase_round_trips_groups_and_names() {
        let groups = vec![
            AseGroup { name: "Warm".into(), colors: vec![nc("Brand red", 200, 30, 30), nc("Gold \u{2605}", 255, 200, 0)] },
            AseGroup { name: "Cool".into(), colors: vec![nc("Ink", 10, 10, 20)] },
        ];
        let bytes = write_ase(&groups);
        assert!(is_ase(&bytes));
        assert_eq!(&bytes[..4], b"ASEF");
        let back = parse_ase(&bytes).expect("an ASE file");
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].name, "Warm");
        assert_eq!(back[0].colors[1].name, "Gold \u{2605}");
        assert_eq!(rgbs(&back[0].colors), rgbs(&groups[0].colors));
        assert_eq!(rgbs(&back[1].colors), rgbs(&groups[1].colors));
    }

    #[test]
    fn ase_reads_other_models_and_loose_colours() {
        let mut body = Vec::new();
        push_name(&mut body, "Cyan");
        body.extend_from_slice(b"CMYK");
        for v in [1.0f32, 0.0, 0.0, 0.0] {
            body.extend_from_slice(&v.to_be_bytes());
        }
        body.extend_from_slice(&2u16.to_be_bytes());
        let mut gray = Vec::new();
        push_name(&mut gray, "Mid");
        gray.extend_from_slice(b"GRAY");
        gray.extend_from_slice(&0.5f32.to_be_bytes());
        gray.extend_from_slice(&2u16.to_be_bytes());
        let mut file = b"ASEF".to_vec();
        file.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 2]);
        for b in [&body, &gray] {
            file.extend_from_slice(&1u16.to_be_bytes());
            file.extend_from_slice(&(b.len() as u32).to_be_bytes());
            file.extend_from_slice(b);
        }
        let g = parse_ase(&file).expect("an ASE file");
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].name, "");
        assert_eq!(g[0].colors[0].color.to_rgba8(), [0, 255, 255, 255], "cyan ink is cyan");
        assert_eq!(g[0].colors[1].color.to_rgba8()[0], 128);
    }

    #[test]
    fn aco_round_trips_with_names() {
        let colors = vec![nc("Red", 255, 0, 0), nc("Sea", 10, 120, 200), nc("Ink", 8, 8, 16)];
        let bytes = write_aco(&colors);
        assert!(is_aco(&bytes));
        let back = parse_aco(&bytes).expect("an ACO file");
        assert_eq!(rgbs(&back), rgbs(&colors));
        assert_eq!(back.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Red", "Sea", "Ink"]);
    }

    #[test]
    fn aco_reads_a_version_1_file_and_other_spaces() {
        // Version 1 only: RGB white, then HSB pure red, then CMYK (inverted ink) black, then Lab white.
        let entries: [(u16, [u16; 4]); 4] =
            [(0, [65535, 65535, 65535, 0]), (1, [0, 65535, 65535, 0]), (2, [65535, 65535, 65535, 0]), (7, [10000, 0, 0, 0])];
        let mut file = 1u16.to_be_bytes().to_vec();
        file.extend_from_slice(&(entries.len() as u16).to_be_bytes());
        for (space, v) in entries {
            file.extend_from_slice(&space.to_be_bytes());
            for x in v {
                file.extend_from_slice(&x.to_be_bytes());
            }
        }
        let got = parse_aco(&file).expect("an ACO file");
        assert_eq!(got.len(), 4);
        assert_eq!(got[0].color.to_rgba8(), [255, 255, 255, 255]);
        assert_eq!(got[1].color.to_rgba8(), [255, 0, 0, 255]);
        let [r, g, b, _] = got[3].color.to_rgba8();
        assert!(r > 250 && g > 250 && b > 250, "Lab white: {r} {g} {b}");
        assert!(got.iter().all(|c| c.name.is_empty()));
    }

    #[test]
    fn broken_files_never_panic() {
        assert!(parse_ase(b"not an ase file").is_none());
        assert!(parse_aco(b"\x00\x09\x00\x01").is_none());
        let good = write_ase(&[AseGroup { name: "G".into(), colors: vec![nc("a", 1, 2, 3), nc("b", 4, 5, 6)] }]);
        for cut in 0..good.len() {
            let _ = parse_ase(&good[..cut]);
        }
        let aco = write_aco(&[nc("a", 1, 2, 3), nc("b", 4, 5, 6)]);
        for cut in 0..aco.len() {
            let _ = parse_aco(&aco[..cut]);
        }
        // A block that claims to be enormous.
        let mut lie = b"ASEF".to_vec();
        lie.extend_from_slice(&[0, 1, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0, 1, 0xFF, 0xFF, 0xFF, 0xFF]);
        assert_eq!(parse_ase(&lie).map(|g| g.len()), Some(0));
    }
}
