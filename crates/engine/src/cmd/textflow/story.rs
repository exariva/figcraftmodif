//! The story of a chain of linked text frames: what the frames hold, joined into one text, and one
//! text cut into pieces for the frames. Pure: it knows characters, style runs and paragraph list
//! attributes, nothing of layout or of the document.
//!
//! The frames' own texts ARE the story (laid end to end), so nothing else is stored: [`merge`] of
//! the frames' pieces gives the story, [`slice`] cuts it again where the layout says each frame
//! ends, and the two undo each other: `merge(cut(story)) == story`.

use figcraft_doc::{ParaList, StyleRun};

/// A stretch of text as a text layer holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub characters: String,
    /// Style runs over `characters` (char indices), sorted, not overlapping.
    pub runs: Vec<StyleRun>,
    /// List attributes per paragraph (a paragraph is a `\n`-ended stretch); empty when none has any.
    pub paragraphs: Vec<ParaList>,
}

impl Piece {
    /// The length in characters.
    pub fn len(&self) -> usize {
        self.characters.chars().count()
    }

    pub fn is_empty(&self) -> bool {
        self.characters.is_empty()
    }
}

/// The characters `a..b` of `p` (indices in characters, clamped). A paragraph that goes on across
/// the cut keeps its list attributes in both pieces.
pub fn slice(p: &Piece, a: usize, b: usize) -> Piece {
    let chars: Vec<char> = p.characters.chars().collect();
    let n = chars.len();
    let b = b.min(n);
    let a = a.min(b);
    let runs = p
        .runs
        .iter()
        .filter_map(|r| {
            let (s, e) = (r.start.max(a), r.end.min(b));
            (s < e).then(|| StyleRun { start: s - a, end: e - a, style: r.style.clone() })
        })
        .collect();
    let paragraphs = if p.paragraphs.is_empty() {
        Vec::new()
    } else {
        let first = chars[..a].iter().filter(|c| **c == '\n').count();
        let last = first + chars[a..b].iter().filter(|c| **c == '\n').count();
        // A piece that ends with a line break (and is not the end of the story) leaves the paragraph
        // that starts after it to the next piece.
        let hands_on = b > a && b < n && chars[b - 1] == '\n';
        let hi = if hands_on { last } else { last + 1 }.min(p.paragraphs.len());
        let lo = first.min(hi);
        p.paragraphs[lo..hi].to_vec()
    };
    Piece { characters: chars[a..b].iter().collect(), runs, paragraphs }
}

/// The pieces end to end as one. Runs that touch with the same style become one; a paragraph that a
/// cut went through (the piece before did not end with a line break) is one paragraph again.
pub fn merge(parts: &[Piece]) -> Piece {
    let any_lists = parts.iter().any(|p| !p.paragraphs.is_empty());
    let mut out = Piece::default();
    let mut at = 0usize;
    for part in parts.iter().filter(|p| !p.characters.is_empty()) {
        let continues = !out.characters.is_empty() && !out.characters.ends_with('\n');
        if any_lists {
            // One entry per paragraph started so far (the ones without attributes get the default).
            let lines = out.characters.matches('\n').count();
            let so_far = if out.characters.is_empty() {
                0
            } else if out.characters.ends_with('\n') {
                lines
            } else {
                lines + 1
            };
            out.paragraphs.resize(so_far, ParaList::default());
            out.paragraphs.extend(part.paragraphs.iter().skip(usize::from(continues)).cloned());
        }
        for r in &part.runs {
            let (start, end) = (r.start + at, r.end + at);
            match out.runs.last_mut() {
                Some(last) if last.end == start && last.style == r.style => last.end = end,
                _ => out.runs.push(StyleRun { start, end, style: r.style.clone() }),
            }
        }
        out.characters.push_str(&part.characters);
        at += part.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use figcraft_doc::{ListStyle, TextStyle};

    fn style(size: f64) -> TextStyle {
        TextStyle { font_size: size, ..TextStyle::default() }
    }

    fn story() -> Piece {
        let characters = "one two\nthree four five\nsix".to_string();
        let runs = vec![StyleRun { start: 4, end: 7, style: style(20.0) }, StyleRun { start: 14, end: 18, style: style(30.0) }];
        let bullet = ParaList { list: ListStyle::Bulleted, ..ParaList::default() };
        Piece { characters, runs, paragraphs: vec![bullet.clone(), ParaList::default(), bullet] }
    }

    #[test]
    fn a_slice_keeps_its_runs_shifted_and_clipped() {
        let s = slice(&story(), 5, 16);
        assert_eq!(s.characters, "wo\nthree fo");
        assert_eq!(s.runs.len(), 2);
        assert_eq!((s.runs[0].start, s.runs[0].end), (0, 2));
        assert_eq!((s.runs[1].start, s.runs[1].end), (9, 11));
    }

    #[test]
    fn a_slice_keeps_the_paragraphs_it_touches() {
        let s = slice(&story(), 8, 14);
        assert_eq!(s.characters, "three ");
        assert_eq!(s.paragraphs.len(), 1);
        assert_eq!(s.paragraphs[0].list, ListStyle::None);
    }

    #[test]
    fn cutting_anywhere_and_merging_gives_the_story_back() {
        let st = story();
        let n = st.len();
        for a in 0..=n {
            for b in a..=n {
                let parts = [slice(&st, 0, a), slice(&st, a, b), slice(&st, b, n)];
                let back = merge(&parts);
                assert_eq!(back.characters, st.characters, "cut {a} {b}");
                assert_eq!(back.runs, st.runs, "runs, cut {a} {b}");
                assert_eq!(back.paragraphs, st.paragraphs, "paragraphs, cut {a} {b}");
            }
        }
    }

    #[test]
    fn a_story_without_lists_has_no_paragraph_entries() {
        let st = Piece { characters: "a b c".into(), runs: vec![], paragraphs: vec![] };
        let back = merge(&[slice(&st, 0, 2), slice(&st, 2, 5)]);
        assert_eq!(back, st);
    }

    #[test]
    fn out_of_range_cuts_are_clamped() {
        let st = story();
        assert_eq!(slice(&st, 100, 200).characters, "");
        assert_eq!(slice(&st, 3, 1).characters, "");
        assert_eq!(slice(&st, 0, 1000).characters, st.characters);
    }
}
