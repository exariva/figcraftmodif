//! Palette files: reading and writing a list of named colours as text. Three plain formats that most
//! design and pixel-art tools read and write:
//!
//! - GIMP palettes (`.gpl`): a `GIMP Palette` header, a `Name:` line, then one `R G B  name` line per
//!   colour. Krita, Inkscape, Aseprite and GIMP all read them.
//! - Hex lists (`.hex`): one colour a line, `ff0000` or `#ff0000`, optionally followed by a name. The
//!   palette sites for pixel art use the bare form.
//! - CSS custom properties: `--brand-red: #ff0000;` lines, as a `:root { ... }` block or loose.
//!
//! Everything here is forgiving on the way in (a line that is not a colour is skipped, never an error) and
//! plain on the way out. A palette holds at most [`MAX_FILE_COLORS`] colours.

use crate::Color;

/// The most colours a palette file is read for.
pub const MAX_FILE_COLORS: usize = 4096;
/// The longest a colour's name is kept.
const MAX_NAME: usize = 120;

/// One colour with its name (empty when the file gave none).
#[derive(Clone, Debug, PartialEq)]
pub struct NamedColor {
    pub name: String,
    pub color: Color,
}

/// A palette as a file holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaletteFile {
    /// The palette's name (empty when the file gave none).
    pub name: String,
    pub colors: Vec<NamedColor>,
}

/// The text formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteFormat {
    Gpl,
    Hex,
    Css,
}

impl PaletteFormat {
    /// Every format, in the order a panel lists them.
    pub const ALL: [PaletteFormat; 3] = [PaletteFormat::Gpl, PaletteFormat::Hex, PaletteFormat::Css];

    /// The name shown for the format.
    pub fn label(self) -> &'static str {
        match self {
            PaletteFormat::Gpl => "GIMP palette (.gpl)",
            PaletteFormat::Hex => "Hex list (.hex)",
            PaletteFormat::Css => "CSS variables (.css)",
        }
    }

    /// The name the format goes by in commands.
    pub fn id(self) -> &'static str {
        match self {
            PaletteFormat::Gpl => "gpl",
            PaletteFormat::Hex => "hex",
            PaletteFormat::Css => "css",
        }
    }

    /// The file extension, without the dot.
    pub fn extension(self) -> &'static str {
        self.id()
    }

    /// The format with that name.
    pub fn from_id(id: &str) -> Option<PaletteFormat> {
        PaletteFormat::ALL.into_iter().find(|f| f.id() == id)
    }

    /// The format a text looks like: a GIMP header, CSS custom properties, or else a hex list.
    pub fn detect(text: &str) -> PaletteFormat {
        let head = text.trim_start_matches('\u{feff}').trim_start();
        if head.starts_with("GIMP Palette") {
            PaletteFormat::Gpl
        } else if head.lines().take(200).any(|l| l.find("--").is_some_and(|i| l[i..].contains(':'))) {
            PaletteFormat::Css
        } else {
            PaletteFormat::Hex
        }
    }

    /// The text of a palette in this format.
    pub fn write(self, palette: &PaletteFile) -> String {
        match self {
            PaletteFormat::Gpl => write_gpl(palette),
            PaletteFormat::Hex => write_hex_list(palette),
            PaletteFormat::Css => write_css_vars(palette),
        }
    }

    /// The palette in a text of this format.
    pub fn read(self, text: &str) -> PaletteFile {
        match self {
            PaletteFormat::Gpl => parse_gpl(text),
            PaletteFormat::Hex => parse_hex_list(text),
            PaletteFormat::Css => parse_css_vars(text),
        }
    }
}

fn clean_name(s: &str) -> String {
    s.trim().chars().filter(|c| !c.is_control()).take(MAX_NAME).collect::<String>().trim().to_string()
}

/// A GIMP palette. Without the header, or with no colours in it, the result is an empty palette.
pub fn parse_gpl(text: &str) -> PaletteFile {
    let mut out = PaletteFile::default();
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if !lines.next().is_some_and(|l| l.trim().starts_with("GIMP Palette")) {
        return out;
    }
    for line in lines {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Name:") {
            out.name = clean_name(rest);
            continue;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with("Columns:") {
            continue;
        }
        let mut parts = line.split_whitespace();
        let rgb: Vec<u8> = parts.by_ref().take(3).filter_map(|t| t.parse::<u8>().ok()).collect();
        if rgb.len() != 3 {
            continue;
        }
        let name = clean_name(&parts.collect::<Vec<_>>().join(" "));
        out.colors.push(NamedColor { name, color: Color::from_rgba8(rgb[0], rgb[1], rgb[2], 255) });
        if out.colors.len() >= MAX_FILE_COLORS {
            break;
        }
    }
    out
}

/// A GIMP palette's text. Transparency is not kept (the format has none).
pub fn write_gpl(p: &PaletteFile) -> String {
    let mut s = String::from("GIMP Palette\n");
    let name = clean_name(&p.name);
    s.push_str(&format!("Name: {}\nColumns: 4\n#\n", if name.is_empty() { "Palette" } else { &name }));
    for c in &p.colors {
        let [r, g, b, _] = c.color.to_rgba8();
        let label = if c.name.is_empty() { c.color.to_css_hex() } else { clean_name(&c.name) };
        s.push_str(&format!("{r:3} {g:3} {b:3}\t{label}\n"));
    }
    s
}

/// A colour from a word: `#rgb`, `#rrggbb`, `#rrggbbaa`, `rrggbb`, or any CSS colour the colour parser takes.
fn word_color(w: &str) -> Option<Color> {
    let w = w.trim().trim_end_matches([',', ';']);
    if w.is_empty() {
        return None;
    }
    let bare_hex = matches!(w.len(), 6 | 8) && w.chars().all(|c| c.is_ascii_hexdigit());
    if bare_hex {
        return Color::parse_css(&format!("#{w}"));
    }
    if w.starts_with('#') || w.starts_with("rgb") || w.starts_with("hsl") {
        return Color::parse_css(w);
    }
    None
}

/// A hex list: one colour a line (`ff0000`, `#ff0000`, `#f00`, `rgb(255,0,0)`), and after it an optional
/// name. Lines that start with something else (`;`, `//`, a title) are skipped.
pub fn parse_hex_list(text: &str) -> PaletteFile {
    let mut out = PaletteFile::default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with("//") {
            continue;
        }
        // `rgb(1, 2, 3) name` has spaces inside the colour: take up to the closing bracket.
        let (word, rest) = match line.find(')') {
            Some(i) if line.starts_with("rgb") || line.starts_with("hsl") => line.split_at(i + 1),
            _ => match line.split_once(char::is_whitespace) {
                Some((a, b)) => (a, b),
                None => (line, ""),
            },
        };
        if let Some(color) = word_color(word) {
            out.colors.push(NamedColor { name: clean_name(rest.trim_start_matches([',', ';', ' ', '\t'])), color });
            if out.colors.len() >= MAX_FILE_COLORS {
                break;
            }
        }
    }
    out
}

/// A hex list's text: bare `rrggbb` lines (the form pixel-art palette sites use), names left out.
pub fn write_hex_list(p: &PaletteFile) -> String {
    let mut s = String::new();
    for c in &p.colors {
        let hex = c.color.to_hex().to_ascii_lowercase();
        s.push_str(&hex);
        s.push('\n');
    }
    s
}

/// `name` as a CSS custom property name: lower case, letters and digits, single dashes.
fn css_ident(name: &str, fallback: usize) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) { format!("color-{fallback}") } else { out }
}

/// CSS custom properties: `--name: colour;` lines anywhere in the text (inside a `:root` block or not).
/// The property name becomes the colour's name, with the dashes made into spaces.
pub fn parse_css_vars(text: &str) -> PaletteFile {
    let mut out = PaletteFile::default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        // Several declarations on one line are split at the semicolons.
        for decl in line.split(';') {
            let decl = decl.rsplit('{').next().unwrap_or(decl).trim().trim_end_matches('}').trim();
            let Some(rest) = decl.strip_prefix("--") else { continue };
            let Some((name, value)) = rest.split_once(':') else { continue };
            let Some(color) = word_color(value.trim()).or_else(|| Color::parse_css(value.trim())) else { continue };
            out.colors.push(NamedColor { name: clean_name(&name.replace(['-', '_'], " ")), color });
            if out.colors.len() >= MAX_FILE_COLORS {
                return out;
            }
        }
    }
    out
}

/// A `:root` block of custom properties named from the colours' names (a colour with none is `--color-N`).
/// A name used twice gets its number as a suffix, so no property overwrites another.
pub fn write_css_vars(p: &PaletteFile) -> String {
    let mut s = String::from(":root {\n");
    let mut used: Vec<String> = Vec::new();
    for (i, c) in p.colors.iter().enumerate() {
        let mut id = css_ident(&c.name, i + 1);
        if used.contains(&id) {
            id = format!("{id}-{}", i + 1);
        }
        used.push(id.clone());
        s.push_str(&format!("  --{id}: {};\n", c.color.to_css_hex().to_ascii_lowercase()));
    }
    s.push_str("}\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pal() -> PaletteFile {
        PaletteFile {
            name: "Warm  tones".into(),
            colors: vec![
                NamedColor { name: "Brand red".into(), color: Color::from_rgba8(200, 30, 30, 255) },
                NamedColor { name: String::new(), color: Color::from_rgba8(255, 200, 0, 255) },
                NamedColor { name: "Ink".into(), color: Color::from_rgba8(10, 10, 20, 255) },
            ],
        }
    }

    fn colors(p: &PaletteFile) -> Vec<[u8; 4]> {
        p.colors.iter().map(|c| c.color.to_rgba8()).collect()
    }

    #[test]
    fn gpl_round_trips() {
        let text = write_gpl(&pal());
        assert!(text.starts_with("GIMP Palette\nName: Warm  tones\n"));
        let back = parse_gpl(&text);
        assert_eq!(back.name, "Warm  tones");
        assert_eq!(colors(&back), colors(&pal()));
        assert_eq!(back.colors[0].name, "Brand red");
        assert_eq!(back.colors[1].name, Color::from_rgba8(255, 200, 0, 255).to_css_hex(), "no name: the hex code");
    }

    #[test]
    fn gpl_skips_what_is_not_a_colour_and_needs_its_header() {
        let text = "GIMP Palette\nName: Mine\nColumns: 3\n# a comment\n255 0 0 Red\n  0 300 0 Bad\n12 34\n0 0 255\n";
        let p = parse_gpl(text);
        assert_eq!(colors(&p), vec![[255, 0, 0, 255], [0, 0, 255, 255]]);
        assert_eq!(p.name, "Mine");
        assert!(parse_gpl("255 0 0 Red\n").colors.is_empty(), "no header, no palette");
        assert!(parse_gpl("").colors.is_empty());
    }

    #[test]
    fn hex_lists_take_every_common_spelling() {
        let text = "; a palette\n#ff0000 Red\n00ff00\n#00f\n  rgb(1, 2, 3) dark\nnonsense line\n12345\nffcc00aa\n";
        let p = parse_hex_list(text);
        assert_eq!(colors(&p), vec![[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [1, 2, 3, 255], [255, 204, 0, 170]]);
        assert_eq!(p.colors[0].name, "Red");
        assert_eq!(p.colors[3].name, "dark");
        assert_eq!(p.colors[1].name, "");
    }

    #[test]
    fn hex_lists_write_bare_lines() {
        let text = write_hex_list(&pal());
        assert_eq!(text, "c81e1e\nffc800\n0a0a14\n");
        assert_eq!(colors(&parse_hex_list(&text)), colors(&pal()));
    }

    #[test]
    fn css_variables_round_trip_with_names() {
        let text = write_css_vars(&pal());
        assert!(text.starts_with(":root {\n  --brand-red: #c81e1e;\n"));
        assert!(text.contains("--color-2: #ffc800;"), "a colour with no name is numbered: {text}");
        let back = parse_css_vars(&text);
        assert_eq!(colors(&back), colors(&pal()));
        assert_eq!(back.colors[0].name, "brand red");
    }

    #[test]
    fn css_names_never_collide_and_loose_declarations_are_read() {
        let p = PaletteFile {
            name: String::new(),
            colors: vec![
                NamedColor { name: "Sky".into(), color: Color::from_rgba8(1, 2, 3, 255) },
                NamedColor { name: "sky".into(), color: Color::from_rgba8(4, 5, 6, 255) },
                NamedColor { name: "9 lives".into(), color: Color::from_rgba8(7, 8, 9, 255) },
            ],
        };
        let text = write_css_vars(&p);
        assert!(text.contains("--sky: #010203;") && text.contains("--sky-2: #040506;") && text.contains("--color-3: #070809;"), "{text}");
        let loose = parse_css_vars("a { color: red; }\n--one: #111; --two: rgb(0, 0, 255);\n:root{ --three: #222222 }\n");
        assert_eq!(colors(&loose), vec![[17, 17, 17, 255], [0, 0, 255, 255], [34, 34, 34, 255]]);
    }

    #[test]
    fn the_format_is_recognised_and_dispatches() {
        assert_eq!(PaletteFormat::detect("GIMP Palette\nName: x\n"), PaletteFormat::Gpl);
        assert_eq!(PaletteFormat::detect(":root { --a: #fff; }"), PaletteFormat::Css);
        assert_eq!(PaletteFormat::detect("ff0000\n00ff00\n"), PaletteFormat::Hex);
        for f in PaletteFormat::ALL {
            assert_eq!(PaletteFormat::from_id(f.id()), Some(f));
            assert_eq!(colors(&f.read(&f.write(&pal()))), colors(&pal()), "{f:?}");
        }
        assert_eq!(PaletteFormat::from_id("nope"), None);
    }

    #[test]
    fn a_huge_file_is_cut_short() {
        let text = "ff0000\n".repeat(MAX_FILE_COLORS + 500);
        assert_eq!(parse_hex_list(&text).colors.len(), MAX_FILE_COLORS);
    }
}
