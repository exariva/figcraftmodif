//! A Markdown subset as styled text: headings, bold, italic, strikethrough, inline code, code blocks,
//! links, bullet and numbered lists, block quotes and rules. Anything else (tables, images, HTML) stays
//! as the literal text it is. Pure: it reads `&str` and a base style, and returns what a text layer
//! holds (`characters`, `runs`, `paragraphs`). No files, no session.
//!
//! One paragraph of the layer per Markdown block (a heading, a list item, a paragraph of lines
//! joined by spaces). The linked layer's own style is the base: runs only differ where Markdown asks.

use figcraft_doc::{ListStyle, MAX_LIST_INDENT, ParaList, StyleRun, TextDecoration, TextStyle};

/// The face for code. A machine without it draws code in the fallback face.
pub const CODE_FONT: &str = "Roboto Mono";
/// Heading sizes as a multiple of the base size, for `#` to `######`.
const HEADING: [f64; 6] = [2.0, 1.6, 1.35, 1.2, 1.1, 1.0];
/// How far (in characters) a mark looks ahead for its partner.
const REACH: usize = 2000;
/// A Markdown file this long (in lines) is cut: far past what a text layer lays out in time.
pub const MAX_LINES: usize = 20_000;

/// What a text layer takes.
#[derive(Debug, Default, PartialEq)]
pub struct Rendered {
    pub characters: String,
    pub runs: Vec<StyleRun>,
    /// One entry per paragraph, or empty when no paragraph is a list item.
    pub paragraphs: Vec<ParaList>,
    /// More than one paragraph: the space the layer wants between them (px).
    pub spacing: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Block {
    Plain,
    Heading(u8),
    Bullet(u8),
    Number(u8, u32),
    Quote,
    Code,
    Rule,
}

/// Render `src` in `base`.
pub fn render(src: &str, base: &TextStyle) -> Rendered {
    let blocks = blocks(src);
    let mut out = Rendered::default();
    let mut pos = 0usize;
    let mut any_list = false;
    let mut lists = Vec::with_capacity(blocks.len());
    let mut prev_number: Option<u8> = None;
    for (n, (block, text)) in blocks.iter().enumerate() {
        if n > 0 {
            out.characters.push('\n');
            pos += 1;
        }
        let spans = if matches!(block, Block::Code | Block::Rule) { vec![Span::plain(text)] } else { inline(text) };
        for sp in &spans {
            let len = sp.text.chars().count();
            if len == 0 {
                continue;
            }
            out.characters.push_str(&sp.text);
            let st = style_for(base, *block, sp);
            if st != *base {
                if out.runs.last().is_some_and(|l| l.end == pos && l.style == st) {
                    if let Some(last) = out.runs.last_mut() {
                        last.end = pos + len;
                    }
                } else {
                    out.runs.push(StyleRun { start: pos, end: pos + len, style: st });
                }
            }
            pos += len;
        }
        let (list, indent, start_offset) = match *block {
            Block::Bullet(i) => (ListStyle::Bulleted, i, 0),
            Block::Number(i, num) => {
                // A list that starts at 5 counts from 5; items that go on counting ignore it.
                let first = prev_number != Some(i);
                (ListStyle::Numbered, i, if first { num.saturating_sub(1) } else { 0 })
            }
            _ => (ListStyle::None, 0, 0),
        };
        prev_number = matches!(block, Block::Number(..)).then(|| list_indent(*block));
        any_list |= list != ListStyle::None;
        lists.push(ParaList { list, indent, start_offset, ..ParaList::default() });
    }
    if any_list {
        out.paragraphs = lists;
    }
    if blocks.len() > 1 {
        out.spacing = (base.font_size * 0.6).round();
    }
    out
}

fn list_indent(b: Block) -> u8 {
    match b {
        Block::Bullet(i) | Block::Number(i, _) => i,
        _ => 0,
    }
}

/// The text's blocks: the kind and the source text of each (inline marks not yet read).
fn blocks(src: &str) -> Vec<(Block, String)> {
    let mut out: Vec<(Block, String)> = Vec::new();
    let mut pending: Option<String> = None;
    let mut fenced = false;
    fn flush(out: &mut Vec<(Block, String)>, pending: &mut Option<String>) {
        if let Some(p) = pending.take() {
            out.push((Block::Plain, p));
        }
    }
    for line in src.lines().take(MAX_LINES) {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            flush(&mut out, &mut pending);
            fenced = !fenced;
            continue;
        }
        if fenced {
            out.push((Block::Code, line.to_string()));
            continue;
        }
        if t.trim().is_empty() {
            flush(&mut out, &mut pending);
            continue;
        }
        if let Some((level, rest)) = heading(t) {
            flush(&mut out, &mut pending);
            out.push((Block::Heading(level), rest.to_string()));
        } else if is_rule(t) {
            flush(&mut out, &mut pending);
            out.push((Block::Rule, "———————".to_string()));
        } else if let Some(rest) = bullet(t) {
            flush(&mut out, &mut pending);
            out.push((Block::Bullet(indent_of(line)), rest.to_string()));
        } else if let Some((num, rest)) = numbered(t) {
            flush(&mut out, &mut pending);
            out.push((Block::Number(indent_of(line), num), rest.to_string()));
        } else if let Some(rest) = t.strip_prefix('>') {
            flush(&mut out, &mut pending);
            out.push((Block::Quote, rest.trim_start().to_string()));
        } else {
            // Lines of one paragraph join with a space; two spaces at the end of a line end it.
            let hard = line.ends_with("  ");
            match pending.as_mut() {
                Some(p) => {
                    p.push(' ');
                    p.push_str(t.trim_end());
                }
                None => pending = Some(t.trim_end().to_string()),
            }
            if hard {
                flush(&mut out, &mut pending);
            }
        }
    }
    flush(&mut out, &mut pending);
    out
}

/// Two spaces of indent are one list level; a tab is one level.
fn indent_of(line: &str) -> u8 {
    let mut cols = 0usize;
    for c in line.chars() {
        match c {
            ' ' => cols += 1,
            '\t' => cols += 2,
            _ => break,
        }
    }
    u8::try_from(cols / 2).unwrap_or(MAX_LIST_INDENT).min(MAX_LIST_INDENT)
}

fn heading(t: &str) -> Option<(u8, &str)> {
    let hashes = t.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &t[hashes..];
    // "#hashtag" is not a heading: a space (or nothing) follows the marks.
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let text = rest.trim().trim_end_matches('#').trim_end();
    Some((u8::try_from(hashes).unwrap_or(6), text))
}

fn is_rule(t: &str) -> bool {
    let s: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    s.chars().count() >= 3 && ['-', '*', '_'].iter().any(|m| s.chars().all(|c| c == *m))
}

fn bullet(t: &str) -> Option<&str> {
    ["- ", "* ", "+ "].iter().find_map(|m| t.strip_prefix(m)).map(str::trim_start)
}

fn numbered(t: &str) -> Option<(u32, &str)> {
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 9 {
        return None;
    }
    let rest = &t[digits..];
    let rest = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))?;
    Some((t[..digits].parse().ok()?, rest.trim_start()))
}

/// A stretch of one paragraph with the same inline marks.
#[derive(Clone, Debug, Default, PartialEq)]
struct Span {
    text: String,
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: Option<String>,
}

impl Span {
    fn plain(text: &str) -> Self {
        Span { text: text.to_string(), ..Span::default() }
    }
}

fn is_escapable(c: char) -> bool {
    "\\`*_{}[]()#+-.!~>|".contains(c)
}

/// Whether `marker` occurs at or after `from` as a closing mark: not after a space.
fn closes_later(ch: &[char], from: usize, marker: &[char]) -> bool {
    let mut i = from;
    // A closing mark further away than this is taken as not there: the scan stays bounded.
    while i + marker.len() <= ch.len() && i < from + REACH {
        if ch[i..i + marker.len()] == *marker && i > from && !ch[i - 1].is_whitespace() {
            return true;
        }
        i += 1;
    }
    false
}

/// A paragraph's inline marks read into spans. A mark with no match stays as literal text.
fn inline(src: &str) -> Vec<Span> {
    inline_in(src, 0)
}

/// [`inline`] one level down inside a link's label (links don't nest, so the depth stays at 1).
fn inline_in(src: &str, depth: u8) -> Vec<Span> {
    let ch: Vec<char> = src.chars().collect();
    let n = ch.len();
    let mut spans: Vec<Span> = Vec::new();
    let (mut bold, mut italic, mut strike) = (false, false, false);
    let mut buf = String::new();
    let link: Option<String> = None;
    let mut i = 0;
    macro_rules! flush {
        () => {
            if !buf.is_empty() {
                spans.push(Span { text: std::mem::take(&mut buf), bold, italic, strike, code: false, link: link.clone() });
            }
        };
    }
    while i < n {
        let c = ch[i];
        if c == '\\' && i + 1 < n && is_escapable(ch[i + 1]) {
            buf.push(ch[i + 1]);
            i += 2;
            continue;
        }
        if c == '`'
            && let Some(len) = ch[i + 1..].iter().position(|x| *x == '`')
            && len > 0
        {
            flush!();
            spans.push(Span { text: ch[i + 1..i + 1 + len].iter().collect(), bold, italic, strike, code: true, link: link.clone() });
            i += len + 2;
            continue;
        }
        if c == '['
            && depth == 0
            && let Some((label_end, url_end)) = link_at(&ch, i)
        {
            flush!();
            let label: String = ch[i + 1..label_end].iter().collect();
            let url: String = ch[label_end + 2..url_end].iter().collect::<String>().trim().to_string();
            // The label can carry marks of its own; it takes the link.
            for mut sp in inline_in(&label, depth + 1) {
                sp.link = Some(url.clone());
                sp.bold |= bold;
                sp.italic |= italic;
                sp.strike |= strike;
                spans.push(sp);
            }
            i = url_end + 1;
            continue;
        }
        if c == '*' || c == '_' {
            let double = i + 1 < n && ch[i + 1] == c;
            let marker: &[char] = if double { &ch[i..i + 2] } else { &ch[i..i + 1] };
            let open = if double { bold } else { italic };
            let after = i + marker.len();
            // An underscore inside a word ("snake_case") is not a mark.
            let intraword = c == '_' && ((i > 0 && ch[i - 1].is_alphanumeric()) && (after < n && ch[after].is_alphanumeric()));
            let starts = !open && after < n && !ch[after].is_whitespace() && closes_later(&ch, after, marker);
            let ends = open && i > 0 && !ch[i - 1].is_whitespace();
            if !intraword && (starts || ends) {
                flush!();
                if double {
                    bold = !bold;
                } else {
                    italic = !italic;
                }
                i = after;
                continue;
            }
        }
        if c == '~' && i + 1 < n && ch[i + 1] == '~' {
            let after = i + 2;
            let starts = !strike && after < n && !ch[after].is_whitespace() && closes_later(&ch, after, &['~', '~']);
            let ends = strike && i > 0 && !ch[i - 1].is_whitespace();
            if starts || ends {
                flush!();
                strike = !strike;
                i = after;
                continue;
            }
        }
        buf.push(c);
        i += 1;
    }
    flush!();
    spans
}

/// `[label](url)` at `i`: where the label ends (`]`) and the url ends (`)`), both indices.
fn link_at(ch: &[char], i: usize) -> Option<(usize, usize)> {
    let close = i + 1 + ch[i + 1..].iter().take(REACH).position(|c| *c == ']')?;
    if ch.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = close + 2 + ch[close + 2..].iter().take(REACH).position(|c| *c == ')')?;
    Some((close, end))
}

/// The style of a span in a block, over `base`.
fn style_for(base: &TextStyle, block: Block, sp: &Span) -> TextStyle {
    let mut st = base.clone();
    let (mut bold, mut italic) = (sp.bold, sp.italic);
    match block {
        Block::Heading(level) => {
            let k = HEADING.get(usize::from(level).saturating_sub(1)).copied().unwrap_or(1.0);
            st.font_size = (base.font_size * k * 2.0).round() / 2.0;
            bold = true;
        }
        Block::Quote => italic = true,
        Block::Code => st.font_family = CODE_FONT.to_string(),
        Block::Plain | Block::Bullet(_) | Block::Number(..) | Block::Rule => {}
    }
    if sp.code {
        st.font_family = CODE_FONT.to_string();
    }
    if bold || italic {
        st.font_style = match (bold, italic) {
            (true, true) => "Bold Italic",
            (true, false) => "Bold",
            _ => "Italic",
        }
        .to_string();
    }
    if sp.strike {
        st.decoration = TextDecoration::Strikethrough;
    }
    if let Some(url) = &sp.link {
        st.link = Some(url.clone());
        st.decoration = TextDecoration::Underline;
    }
    st
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> TextStyle {
        TextStyle { font_size: 16.0, ..TextStyle::default() }
    }

    fn chars(src: &str) -> String {
        render(src, &base()).characters
    }

    fn styled(src: &str) -> Vec<(String, TextStyle)> {
        let r = render(src, &base());
        let cs: Vec<char> = r.characters.chars().collect();
        r.runs.iter().map(|run| (cs[run.start..run.end].iter().collect(), run.style.clone())).collect()
    }

    #[test]
    fn plain_text_has_no_runs_and_no_lists() {
        let r = render("just words", &base());
        assert_eq!(r.characters, "just words");
        assert!(r.runs.is_empty() && r.paragraphs.is_empty());
    }

    #[test]
    fn lines_of_a_paragraph_join_and_blank_lines_split() {
        assert_eq!(chars("one\ntwo\n\nthree"), "one two\nthree");
    }

    #[test]
    fn headings_are_bigger_and_bold_and_a_hashtag_is_not_one() {
        let s = styled("# Title\n\ntext");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].0, "Title");
        assert_eq!(s[0].1.font_size, 32.0);
        assert_eq!(s[0].1.font_style, "Bold");
        assert_eq!(chars("#hashtag"), "#hashtag");
    }

    #[test]
    fn bold_italic_strike_and_code_make_runs() {
        let s = styled("a **b** *c* ~~d~~ `e`");
        let find = |t: &str| s.iter().find(|(x, _)| x == t).map(|(_, st)| st.clone());
        assert_eq!(find("b").map(|st| st.font_style), Some("Bold".to_string()));
        assert_eq!(find("c").map(|st| st.font_style), Some("Italic".to_string()));
        assert_eq!(find("d").map(|st| st.decoration), Some(TextDecoration::Strikethrough));
        assert_eq!(find("e").map(|st| st.font_family), Some(CODE_FONT.to_string()));
        assert_eq!(chars("a **b** *c* ~~d~~ `e`"), "a b c d e");
    }

    #[test]
    fn unmatched_marks_and_snake_case_stay_literal() {
        assert_eq!(chars("2 * 3 and **open"), "2 * 3 and **open");
        assert_eq!(chars("snake_case_name"), "snake_case_name");
        assert_eq!(chars("a \\*not\\* b"), "a *not* b");
    }

    #[test]
    fn a_link_keeps_its_url_on_its_label() {
        let s = styled("see [the docs](https://example.com/x) now");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].0, "the docs");
        assert_eq!(s[0].1.link.as_deref(), Some("https://example.com/x"));
    }

    #[test]
    fn lists_set_paragraph_list_styles_with_levels() {
        let r = render("- a\n  - b\n1. c\n3. d", &base());
        assert_eq!(r.characters, "a\nb\nc\nd");
        assert_eq!(r.paragraphs.len(), 4);
        assert_eq!((r.paragraphs[0].list, r.paragraphs[0].indent), (ListStyle::Bulleted, 0));
        assert_eq!((r.paragraphs[1].list, r.paragraphs[1].indent), (ListStyle::Bulleted, 1));
        assert_eq!(r.paragraphs[2].list, ListStyle::Numbered);
    }

    #[test]
    fn a_numbered_list_starting_at_five_counts_from_five() {
        let r = render("5. x\n6. y", &base());
        assert_eq!(r.paragraphs[0].start_offset, 4);
        assert_eq!(r.paragraphs[1].start_offset, 0);
    }

    #[test]
    fn code_blocks_keep_their_lines_and_marks_inside_them() {
        let r = render("```\n**x**\n  y\n```", &base());
        assert_eq!(r.characters, "**x**\n  y");
        assert!(r.runs.iter().all(|run| run.style.font_family == CODE_FONT));
    }

    #[test]
    fn runs_are_sorted_and_inside_the_text() {
        let r = render("# H\n**b** and *i*\n- `c` item", &base());
        let n = r.characters.chars().count();
        let mut end = 0;
        for run in &r.runs {
            assert!(run.start >= end && run.start < run.end && run.end <= n, "{run:?}");
            end = run.end;
        }
    }

    #[test]
    fn hostile_input_does_not_panic() {
        for src in ["*", "**", "***", "[", "[]", "[](", "[a](b", "`", "``", "~~", "_", "\\", "# ", "- ", "1. ", ">", "```", "[a]([b](c))", "*a**b*"] {
            let _ = render(src, &base());
        }
    }

    #[test]
    fn a_long_file_renders_in_linear_time() {
        let src = "- item **bold** and `code` and [link](u)\n".repeat(5000);
        let t = std::time::Instant::now();
        let r = render(&src, &base());
        assert_eq!(r.paragraphs.len(), 5000);
        assert!(t.elapsed().as_secs() < 5);
    }
}
