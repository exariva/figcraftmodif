//! The built-in palettes: 48 of five colours each, eight to a category (UI/UX, Retro, Neon, Pastel, Nature, Dark
//! Mode). Plain data with a search, so the palette panel's library lists them and loads one into the studio.

use crate::Color;

/// A built-in palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: &'static str,
    pub category: &'static str,
    /// Five colours, as `0xRRGGBB`.
    pub colors: [u32; 5],
}

impl Preset {
    /// The palette's colours.
    pub fn colors(&self) -> Vec<Color> {
        self.colors.iter().map(|c| Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, *c as u8, 255)).collect()
    }
}

/// The categories, in the order a filter lists them.
pub const CATEGORIES: [&str; 6] = ["UI/UX", "Retro", "Neon", "Pastel", "Nature", "Dark Mode"];

const fn p(name: &'static str, category: &'static str, colors: [u32; 5]) -> Preset {
    Preset { name, category, colors }
}

const PRESETS: [Preset; 48] = [
    p("Indigo Product", "UI/UX", [0x312E81, 0x4F46E5, 0x818CF8, 0xE0E7FF, 0xF8FAFC]),
    p("Fresh Teal", "UI/UX", [0x0F766E, 0x14B8A6, 0x5EEAD4, 0xCCFBF1, 0xF0FDFA]),
    p("Warm Dashboard", "UI/UX", [0x7C2D12, 0xEA580C, 0xFB923C, 0xFED7AA, 0xFFF7ED]),
    p("Calm Blue", "UI/UX", [0x0C4A6E, 0x0284C7, 0x38BDF8, 0xBAE6FD, 0xF0F9FF]),
    p("Rose Brand", "UI/UX", [0x881337, 0xE11D48, 0xFB7185, 0xFECDD3, 0xFFF1F2]),
    p("Slate Neutral", "UI/UX", [0x0F172A, 0x334155, 0x64748B, 0xCBD5E1, 0xF1F5F9]),
    p("Emerald Success", "UI/UX", [0x064E3B, 0x059669, 0x34D399, 0xA7F3D0, 0xECFDF5]),
    p("Amber Alerts", "UI/UX", [0x78350F, 0xD97706, 0xFBBF24, 0xFDE68A, 0xFFFBEB]),
    p("70s Sunset", "Retro", [0x264653, 0x2A9D8F, 0xE9C46A, 0xF4A261, 0xE76F51]),
    p("Diner", "Retro", [0x2B2D42, 0x8D99AE, 0xEDF2F4, 0xEF233C, 0xD90429]),
    p("Vintage Beach", "Retro", [0x003049, 0xD62828, 0xF77F00, 0xFCBF49, 0xEAE2B7]),
    p("Polaroid", "Retro", [0x355070, 0x6D597A, 0xB56576, 0xE56B6F, 0xEAAC8B]),
    p("Old Atlas", "Retro", [0x5F0F40, 0x9A031E, 0xFB8B24, 0xE36414, 0x0F4C5C]),
    p("Mustard Seed", "Retro", [0x335C67, 0xFFF3B0, 0xE09F3E, 0x9E2A2B, 0x540B0E]),
    p("Arcade", "Retro", [0x1A1423, 0x3D314A, 0x684756, 0x96705B, 0xAB8476]),
    p("Retro Pop", "Retro", [0x05668D, 0x028090, 0x00A896, 0x02C39A, 0xF0F3BD]),
    p("Cyber Mint", "Neon", [0x0B0C10, 0x1F2833, 0x45A29E, 0x66FCF1, 0xC5C6C7]),
    p("Synthwave", "Neon", [0x2B0A3D, 0x7A04EB, 0xFF00A8, 0x00E5FF, 0xF9F871]),
    p("Laser Lime", "Neon", [0x0A0908, 0x22333B, 0x39FF14, 0xCCFF00, 0xF2F4F3]),
    p("Hot Pink Glow", "Neon", [0x120458, 0x7A04EB, 0xFF2A6D, 0x05D9E8, 0xD1F7FF]),
    p("Electric Orange", "Neon", [0x0F0F0F, 0x3A0CA3, 0x7209B7, 0xF72585, 0xFF9E00]),
    p("Plasma", "Neon", [0x03071E, 0x370617, 0x6A040F, 0xFF006E, 0x8338EC]),
    p("Acid Pop", "Neon", [0x1B1B1E, 0xFFFF3F, 0x00F5D4, 0x9B5DE5, 0xF15BB5]),
    p("Ultraviolet", "Neon", [0x10002B, 0x3C096C, 0x7B2CBF, 0xC77DFF, 0xE0AAFF]),
    p("Cotton Candy", "Pastel", [0xFFC8DD, 0xFFAFCC, 0xBDE0FE, 0xA2D2FF, 0xCDB4DB]),
    p("Spring Mint", "Pastel", [0xD8F3DC, 0xB7E4C7, 0x95D5B2, 0x74C69D, 0xFEFAE0]),
    p("Peach Cream", "Pastel", [0xFFD6BA, 0xFFE5D9, 0xFFCAD4, 0xF4ACB7, 0x9D8189]),
    p("Lavender Haze", "Pastel", [0xE0BBE4, 0x957DAD, 0xD291BC, 0xFEC8D8, 0xFFDFD3]),
    p("Soft Sky", "Pastel", [0xCAF0F8, 0xADE8F4, 0x90E0EF, 0xB8E0F6, 0xD6EAF8]),
    p("Butter Sage", "Pastel", [0xFAEDCD, 0xE9EDC9, 0xCCD5AE, 0xD4A373, 0xFEFAE0]),
    p("Blush Dusk", "Pastel", [0xEDDCD2, 0xFFF1E6, 0xFDE2E4, 0xFAD2E1, 0xC5DEDD]),
    p("Macaron", "Pastel", [0xF8EDEB, 0xFCD5CE, 0xFAE1DD, 0xD8E2DC, 0xECE4DB]),
    p("Forest Floor", "Nature", [0x081C15, 0x1B4332, 0x2D6A4F, 0x52B788, 0xB7E4C7]),
    p("Desert Dune", "Nature", [0x6B4423, 0xA47148, 0xD4A373, 0xE9D8A6, 0xFAEDCD]),
    p("Deep Ocean", "Nature", [0x03045E, 0x0077B6, 0x00B4D8, 0x90E0EF, 0xCAF0F8]),
    p("Autumn Leaves", "Nature", [0x780000, 0xC1121F, 0xFDF0D5, 0x003049, 0x669BBC]),
    p("Meadow", "Nature", [0x606C38, 0x283618, 0xFEFAE0, 0xDDA15E, 0xBC6C25]),
    p("Glacier", "Nature", [0x1B3A4B, 0x3F7CAC, 0x95B8D1, 0xB8D8D8, 0xEDF2F4]),
    p("Volcanic", "Nature", [0x2B2118, 0x8D0801, 0xBF0603, 0xE85D04, 0xFAA307]),
    p("Dusk Field", "Nature", [0x4A4E69, 0x9A8C98, 0xC9ADA7, 0xF2E9E4, 0x22223B]),
    p("Midnight UI", "Dark Mode", [0x0D1117, 0x161B22, 0x21262D, 0x30363D, 0x8B949E]),
    p("Graphite", "Dark Mode", [0x121212, 0x1E1E1E, 0x2C2C2C, 0x3A3A3A, 0xBBBBBB]),
    p("Deep Navy", "Dark Mode", [0x0A192F, 0x112240, 0x233554, 0x8892B0, 0xCCD6F6]),
    p("Plum Night", "Dark Mode", [0x1A1423, 0x2D1E3E, 0x4A2E5C, 0x9D79BC, 0xE5D4F2]),
    p("Ink and Gold", "Dark Mode", [0x0B0B0F, 0x1B1B22, 0x2E2E38, 0xC9A227, 0xF4E4A6]),
    p("Forest Night", "Dark Mode", [0x0B1510, 0x12261C, 0x1E3A2B, 0x5AA77A, 0xC9EAD6]),
    p("Ember Dark", "Dark Mode", [0x140B0B, 0x2A1414, 0x4A1F1F, 0xE5484D, 0xFFD5D1]),
    p("Ocean Dark", "Dark Mode", [0x06141B, 0x11212D, 0x253745, 0x4A5C6A, 0x9BA8AB]),
];

/// Every built-in palette.
pub fn all() -> &'static [Preset] {
    &PRESETS
}

/// The built-in palettes in a category (or in all, for `None`) whose name or category contains `query` (case is
/// ignored; an empty query matches all).
pub fn search(query: &str, category: Option<&str>) -> Vec<&'static Preset> {
    let q = query.trim().to_lowercase();
    PRESETS
        .iter()
        .filter(|p| category.is_none_or(|c| p.category == c))
        .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q) || p.category.to_lowercase().contains(&q))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_48_palettes_eight_to_a_category() {
        assert_eq!(all().len(), 48);
        for c in CATEGORIES {
            assert_eq!(all().iter().filter(|p| p.category == c).count(), 8, "{c}");
        }
        assert!(all().iter().all(|p| CATEGORIES.contains(&p.category)));
    }

    #[test]
    fn names_and_palettes_are_unique_and_colours_valid() {
        let mut names = std::collections::HashSet::new();
        let mut lists = std::collections::HashSet::new();
        for p in all() {
            assert!(names.insert(p.name), "{} twice", p.name);
            assert!(lists.insert(p.colors), "{} repeats a palette", p.name);
            assert!(p.colors.iter().all(|c| *c <= 0xFF_FFFF));
            assert_eq!(p.colors().len(), 5);
        }
    }

    #[test]
    fn search_filters_by_text_and_category() {
        assert_eq!(search("", None).len(), 48);
        assert_eq!(search("", Some("Neon")).len(), 8);
        assert!(search("sunset", None).iter().any(|p| p.name == "70s Sunset"));
        assert_eq!(search("  DARK  ", Some("Dark Mode")).len(), 8, "the category name matches too");
        assert!(search("zzz", None).is_empty());
        assert!(search("neon", Some("Retro")).is_empty());
    }
}
