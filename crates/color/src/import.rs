//! Colours from text the user pastes: CSS, SVG, JSON or a colour site's link. Anything that looks like a hex code
//! (`#rgb`, `#rrggbb`, with or without alpha), an `rgb()` / `rgba()` or an `hsl()` / `hsla()` colour is taken, in
//! the order it appears, each colour once. A link such as `coolors.co/264653-2a9d8f-e9c46a` carries its colours
//! as six-digit codes in the path, so those are taken too. A long list can be cut to its most distinct colours.

use crate::Color;
use crate::spaces::color_difference;

/// The most colours a paste is read for.
pub const MAX_PASTED: usize = 512;

/// Whether `s` is a run of hex digits of exactly one of the lengths a CSS hex colour has.
fn hex_len_ok(n: usize) -> bool {
    matches!(n, 3 | 4 | 6 | 8)
}

fn add(out: &mut Vec<Color>, c: Color) {
    let c = Color::new(c.r, c.g, c.b, c.a);
    if out.len() < MAX_PASTED && !out.iter().any(|o| o.to_css_hex() == c.to_css_hex()) {
        out.push(c);
    }
}

/// The colours in a pasted text, in order of appearance, each once.
pub fn scrape_colors(text: &str) -> Vec<Color> {
    let mut out: Vec<Color> = Vec::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'#' if i == 0 || b[i - 1] != b'&' => {
                let digits = b[i + 1..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
                let after = b.get(i + 1 + digits).copied();
                let clear_end = !after.is_some_and(|c| c.is_ascii_alphanumeric());
                if hex_len_ok(digits) && clear_end {
                    if let Some(c) = Color::parse_css(&text[i..=i + digits]) {
                        add(&mut out, c);
                    }
                    i += digits;
                }
            }
            b'r' | b'h' if text[i..].starts_with("rgb") || text[i..].starts_with("hsl") => {
                let before_ok = i == 0 || !b[i - 1].is_ascii_alphanumeric();
                if let (true, Some(close)) = (before_ok, text[i..].find(')')) {
                    if let Some(c) = Color::parse_css(&text[i..=i + close]) {
                        add(&mut out, c);
                        i += close;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    // A link of six-digit codes (coolors.co/264653-2a9d8f-e9c46a): each part of the path that is six hex digits.
    if text.contains("://") || text.contains("coolors") || text.contains('/') {
        let tokens: Vec<&str> = text
            .split(['/', '-', '?', '&', '=', ',', ' ', '\n', '"', '\''])
            .filter(|t| t.len() == 6 && t.bytes().all(|c| c.is_ascii_hexdigit()))
            .collect();
        if tokens.len() >= 2 {
            for t in tokens {
                if let Some(c) = Color::parse_css(&format!("#{t}")) {
                    add(&mut out, c);
                }
            }
        }
    }
    out
}

/// The `n` most distinct of `colors` (farthest-point selection by CIEDE2000: start with the first colour, then keep
/// adding the colour farthest from all those chosen), in their original order.
pub fn most_distinct(colors: &[Color], n: usize) -> Vec<Color> {
    if n == 0 || colors.is_empty() {
        return Vec::new();
    }
    if colors.len() <= n {
        return colors.to_vec();
    }
    let mut chosen = vec![0usize];
    let mut nearest: Vec<f32> = colors.iter().map(|c| color_difference(*c, colors[0])).collect();
    while chosen.len() < n {
        let Some((next, _)) = nearest.iter().enumerate().filter(|(i, _)| !chosen.contains(i)).max_by(|a, b| a.1.total_cmp(b.1)) else { break };
        chosen.push(next);
        for (i, d) in nearest.iter_mut().enumerate() {
            *d = d.min(color_difference(colors[i], colors[next]));
        }
    }
    chosen.sort_unstable();
    chosen.into_iter().map(|i| colors[i]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hexes(cs: &[Color]) -> Vec<String> {
        cs.iter().map(|c| c.to_hex()).collect()
    }

    #[test]
    fn pasted_hex_codes_become_colours() {
        assert_eq!(hexes(&scrape_colors("#ff0000 #00ff00 #0000ff")), ["FF0000", "00FF00", "0000FF"]);
        assert_eq!(hexes(&scrape_colors("a #abc b #AABBCC c")), ["AABBCC"], "the same colour once");
    }

    #[test]
    fn css_svg_and_json_are_read_in_order() {
        let css = ":root { --a: #264653; --b: rgb(42, 157, 143); --c: hsl(0, 100%, 50%); } p { color: rgba(0,0,0,0.5) }";
        let got = scrape_colors(css);
        assert_eq!(got.len(), 4);
        assert_eq!(got[0].to_hex(), "264653");
        assert_eq!(got[1].to_hex(), "2A9D8F");
        assert_eq!(got[2].to_hex(), "FF0000");
        assert!((got[3].a - 0.5).abs() < 0.01);
        assert_eq!(hexes(&scrape_colors(r##"<rect fill="#E9C46A" stroke='#f4a261'/>"##)), ["E9C46A", "F4A261"]);
        assert_eq!(hexes(&scrape_colors(r##"{"palette": ["#e76f51", "#264653"], "name": "x"}"##)), ["E76F51", "264653"]);
    }

    #[test]
    fn things_that_only_look_like_colours_are_not() {
        assert!(scrape_colors("a &#8212; dash, item #12345, the decade of the facade").is_empty());
        assert!(scrape_colors("#1234567").is_empty());
        assert!(scrape_colors("").is_empty());
    }

    #[test]
    fn a_colour_site_link_carries_its_colours() {
        let got = scrape_colors("https://coolors.co/264653-2a9d8f-e9c46a-f4a261-e76f51");
        assert_eq!(hexes(&got), ["264653", "2A9D8F", "E9C46A", "F4A261", "E76F51"]);
        assert!(scrape_colors("https://example.com/decade").is_empty(), "one word is not a palette");
    }

    #[test]
    fn the_most_distinct_are_kept() {
        let cs: Vec<Color> = [(250, 0, 0), (252, 4, 2), (0, 0, 250), (3, 2, 248), (0, 250, 0), (255, 255, 255)]
            .iter()
            .map(|(r, g, b)| Color::from_rgba8(*r, *g, *b, 255))
            .collect();
        let kept = most_distinct(&cs, 3);
        assert_eq!(kept.len(), 3);
        // Never both of a near-identical pair.
        let near = |a: Color, b: Color| color_difference(a, b) < 3.0;
        for (i, a) in kept.iter().enumerate() {
            for b in &kept[i + 1..] {
                assert!(!near(*a, *b));
            }
        }
        assert_eq!(most_distinct(&cs, 10).len(), 6);
        assert!(most_distinct(&cs, 0).is_empty());
        assert_eq!(kept[0].to_hex(), cs[0].to_hex(), "original order, the first kept");
    }
}
