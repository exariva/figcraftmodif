//! Bytes of a text file to a `String`: what the file says it is (a byte order mark), else UTF-8,
//! else a lossy read that says so. Pure: no files, no engine types.

/// The most a linked text file may hold. A text layer this long is already slow to lay out.
pub const MAX_BYTES: u64 = 512 * 1024;

/// What a file's bytes came to.
#[derive(Debug, PartialEq, Eq)]
pub struct Decoded {
    /// The text, with line breaks as `\n` and no byte order mark.
    pub text: String,
    /// Some bytes were not valid text and were replaced (U+FFFD).
    pub lossy: bool,
}

/// Why a file is not taken as text.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Contains NUL bytes: a binary file.
    Binary,
}

impl Refused {
    /// What to tell the person.
    pub fn message(&self) -> &'static str {
        match self {
            Refused::Binary => "doesn't look like a text file",
        }
    }
}

/// Decode `bytes`. UTF-8 with or without a mark, and UTF-16 (little or big endian) with a mark.
pub fn decode(bytes: &[u8]) -> Result<Decoded, Refused> {
    let (text, lossy) = if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        utf16(rest, u16::from_le_bytes)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        utf16(rest, u16::from_be_bytes)
    } else {
        // Not UTF-16 (no mark), so a NUL byte means a binary file.
        if bytes.contains(&0) {
            return Err(Refused::Binary);
        }
        let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        match std::str::from_utf8(body) {
            Ok(s) => (s.to_string(), false),
            Err(_) => (String::from_utf8_lossy(body).into_owned(), true),
        }
    };
    Ok(Decoded { text: lines(&text), lossy })
}

/// UTF-16 units from `bytes` (a trailing odd byte is dropped, and counts as lossy).
fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> (String, bool) {
    let units = bytes.chunks_exact(2).map(|c| unit([c[0], c[1]]));
    let mut lossy = bytes.len() % 2 == 1;
    let text: String = char::decode_utf16(units)
        .map(|r| {
            r.unwrap_or_else(|_| {
                lossy = true;
                char::REPLACEMENT_CHARACTER
            })
        })
        .collect();
    (text, lossy)
}

/// Every kind of line break as `\n` (the document's own), the same rule `text.create` applies.
fn lines(s: &str) -> String {
    s.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n")
}

/// A 64-bit FNV-1a hash of `bytes`: tells a changed file from a touched one. Not a security hash.
pub fn fingerprint(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_with_and_without_a_mark_reads_the_same() {
        assert_eq!(decode(b"hello").map(|d| d.text), Ok("hello".to_string()));
        assert_eq!(decode(b"\xEF\xBB\xBFhello").map(|d| d.text), Ok("hello".to_string()));
    }

    #[test]
    fn line_breaks_become_newlines() {
        assert_eq!(decode(b"a\r\nb\rc\nd").map(|d| d.text), Ok("a\nb\nc\nd".to_string()));
    }

    #[test]
    fn utf16_with_a_mark_is_read_either_way_round() {
        let le: Vec<u8> = [0xFF, 0xFE].into_iter().chain("hé".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let be: Vec<u8> = [0xFE, 0xFF].into_iter().chain("hé".encode_utf16().flat_map(u16::to_be_bytes)).collect();
        assert_eq!(decode(&le).map(|d| d.text), Ok("hé".to_string()));
        assert_eq!(decode(&be).map(|d| d.text), Ok("hé".to_string()));
    }

    #[test]
    fn a_binary_file_is_refused_and_bad_utf8_is_read_lossily() {
        assert_eq!(decode(b"ab\0cd"), Err(Refused::Binary));
        let d = decode(b"ab\xFFcd");
        assert!(matches!(&d, Ok(d) if d.lossy && d.text.contains('\u{FFFD}')));
    }

    #[test]
    fn an_empty_file_is_an_empty_text() {
        assert_eq!(decode(b""), Ok(Decoded { text: String::new(), lossy: false }));
    }

    #[test]
    fn the_fingerprint_follows_the_bytes() {
        assert_eq!(fingerprint(b"abc"), fingerprint(b"abc"));
        assert_ne!(fingerprint(b"abc"), fingerprint(b"abd"));
    }
}
