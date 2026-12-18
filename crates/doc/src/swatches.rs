//! Swatches: named colours kept in the file, grouped into palettes. A swatch is a plain colour by default:
//! applying it copies the colour onto a layer. A swatch can be made global: it is then linked to a colour
//! variable (in the collection the swatch commands keep for it), applying it binds the layer to that
//! variable, and changing the swatch changes every layer that uses it. The variable machinery does the
//! linking; this module only keeps the list and which variable a swatch is linked to.
//!
//! Like `Document::image_presets` the list is saved in the file and left out when empty, so a file
//! without swatches reads and writes exactly as before.

use figcraft_color::Color;
use serde::{Deserialize, Serialize};

use crate::VariableId;

pub type SwatchId = String;
pub type SwatchGroupId = String;

/// The most swatches a file keeps (a guard against a runaway import).
pub const MAX_SWATCHES: usize = 4096;
/// The most palettes (groups) a file keeps.
pub const MAX_GROUPS: usize = 256;
/// The name of the palette a swatch goes into when none is named and the file has none.
pub const DEFAULT_GROUP: &str = "Swatches";

/// One named colour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Swatch {
    pub id: SwatchId,
    pub name: String,
    pub color: Color,
    /// The colour variable a global swatch is linked to (`None`: a plain swatch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable: Option<VariableId>,
}

/// A palette: swatches in order, under a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwatchGroup {
    pub id: SwatchGroupId,
    pub name: String,
    #[serde(default)]
    pub swatches: Vec<Swatch>,
}

/// The swatches of a file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Swatches {
    #[serde(default)]
    pub groups: Vec<SwatchGroup>,
    /// The number the next id is made from; it only goes up, so an id is never used twice in a file.
    #[serde(default)]
    next: u32,
}

impl Swatches {
    /// Whether there is nothing to save.
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// How many swatches there are in all.
    pub fn count(&self) -> usize {
        self.groups.iter().map(|g| g.swatches.len()).sum()
    }

    fn fresh(&mut self, prefix: &str) -> String {
        self.next = self.next.saturating_add(1);
        format!("{prefix}{}", self.next)
    }

    /// The palette with that id.
    pub fn group(&self, id: &str) -> Option<&SwatchGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// Make a palette and return its id (`None`: the name is empty after trimming, or the file has the most it
    /// may).
    pub fn add_group(&mut self, name: &str) -> Option<SwatchGroupId> {
        let name = name.trim();
        if name.is_empty() || self.groups.len() >= MAX_GROUPS {
            return None;
        }
        let id = self.fresh("g");
        self.groups.push(SwatchGroup { id: id.clone(), name: name.to_string(), swatches: Vec::new() });
        Some(id)
    }

    /// Rename a palette; false when it does not exist or the name is empty.
    pub fn rename_group(&mut self, id: &str, name: &str) -> bool {
        let name = name.trim();
        match self.groups.iter_mut().find(|g| g.id == id) {
            Some(g) if !name.is_empty() => {
                g.name = name.to_string();
                true
            }
            _ => false,
        }
    }

    /// Take a palette out, with its swatches.
    pub fn remove_group(&mut self, id: &str) -> Option<SwatchGroup> {
        let i = self.groups.iter().position(|g| g.id == id)?;
        Some(self.groups.remove(i))
    }

    /// Put a palette at `index` among the palettes (held to the ends).
    pub fn move_group(&mut self, id: &str, index: usize) -> bool {
        let Some(from) = self.groups.iter().position(|g| g.id == id) else { return false };
        let g = self.groups.remove(from);
        self.groups.insert(index.min(self.groups.len()), g);
        true
    }

    /// Add a swatch at the end of a palette and return its id. With no palette named, the first one takes it
    /// (or one called [`DEFAULT_GROUP`], made for the purpose). An empty name becomes the colour's hex code.
    /// `None` when the palette does not exist or the file has the most swatches it may.
    pub fn add(&mut self, group: Option<&str>, name: &str, color: Color) -> Option<SwatchId> {
        if self.count() >= MAX_SWATCHES {
            return None;
        }
        let gid = match group {
            Some(g) => {
                self.group(g)?;
                g.to_string()
            }
            None => match self.groups.first() {
                Some(g) => g.id.clone(),
                None => self.add_group(DEFAULT_GROUP)?,
            },
        };
        let name = name.trim();
        let name = if name.is_empty() { color.to_css_hex() } else { name.to_string() };
        let id = self.fresh("s");
        let g = self.groups.iter_mut().find(|g| g.id == gid)?;
        g.swatches.push(Swatch { id: id.clone(), name, color, variable: None });
        Some(id)
    }

    /// Where a swatch is: the index of its palette and its own index in it.
    pub fn locate(&self, id: &str) -> Option<(usize, usize)> {
        self.groups.iter().enumerate().find_map(|(gi, g)| g.swatches.iter().position(|s| s.id == id).map(|si| (gi, si)))
    }

    pub fn get(&self, id: &str) -> Option<&Swatch> {
        let (g, s) = self.locate(id)?;
        self.groups.get(g)?.swatches.get(s)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Swatch> {
        let (g, s) = self.locate(id)?;
        self.groups.get_mut(g)?.swatches.get_mut(s)
    }

    /// The id of the palette a swatch is in.
    pub fn group_of(&self, id: &str) -> Option<&SwatchGroupId> {
        let (g, _) = self.locate(id)?;
        self.groups.get(g).map(|g| &g.id)
    }

    /// Take a swatch out.
    pub fn remove(&mut self, id: &str) -> Option<Swatch> {
        let (g, s) = self.locate(id)?;
        Some(self.groups.get_mut(g)?.swatches.remove(s))
    }

    /// Put a swatch at `index` in a palette (held to its end), whichever palette it was in. False when
    /// either does not exist.
    pub fn move_to(&mut self, id: &str, group: &str, index: usize) -> bool {
        if self.group(group).is_none() || self.locate(id).is_none() {
            return false;
        }
        let Some(swatch) = self.remove(id) else { return false };
        match self.groups.iter_mut().find(|g| g.id == group) {
            Some(g) => {
                g.swatches.insert(index.min(g.swatches.len()), swatch);
                true
            }
            None => false,
        }
    }

    /// Every swatch with its palette, in order.
    pub fn all(&self) -> impl Iterator<Item = (&SwatchGroup, &Swatch)> {
        self.groups.iter().flat_map(|g| g.swatches.iter().map(move |s| (g, s)))
    }

    /// The first swatch of exactly this colour.
    pub fn find_color(&self, color: Color) -> Option<&Swatch> {
        self.all().map(|(_, s)| s).find(|s| s.color == color)
    }

    /// The swatch linked to a variable.
    pub fn find_variable(&self, variable: &str) -> Option<&Swatch> {
        self.all().map(|(_, s)| s).find(|s| s.variable.as_deref() == Some(variable))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(r: u8, g: u8, b: u8) -> Color {
        Color::from_rgba8(r, g, b, 255)
    }

    #[test]
    fn a_swatch_goes_into_a_palette_made_for_it_and_keeps_its_name() {
        let mut s = Swatches::default();
        assert!(s.is_empty());
        let a = s.add(None, "  Brand red ", c(200, 30, 30)).unwrap();
        let b = s.add(None, "", c(0, 128, 255)).unwrap();
        assert_eq!(s.groups.len(), 1);
        assert_eq!(s.groups[0].name, DEFAULT_GROUP);
        assert_eq!(s.get(&a).unwrap().name, "Brand red");
        assert_eq!(s.get(&b).unwrap().name, c(0, 128, 255).to_css_hex(), "no name: the hex code");
        assert_eq!(s.count(), 2);
        assert!(!s.is_empty());
    }

    #[test]
    fn ids_are_never_used_twice() {
        let mut s = Swatches::default();
        let a = s.add(None, "a", c(1, 2, 3)).unwrap();
        s.remove(&a);
        let b = s.add(None, "b", c(1, 2, 3)).unwrap();
        assert_ne!(a, b);
        let g = s.add_group("Other").unwrap();
        assert!(![a.as_str(), b.as_str()].contains(&g.as_str()));
    }

    #[test]
    fn swatches_move_between_and_within_palettes() {
        let mut s = Swatches::default();
        let g1 = s.add_group("One").unwrap();
        let g2 = s.add_group("Two").unwrap();
        let ids: Vec<String> = (0..4).map(|i| s.add(Some(&g1), &format!("s{i}"), c(i * 10, 0, 0)).unwrap()).collect();
        assert!(s.move_to(&ids[0], &g2, 0));
        assert_eq!(s.group_of(&ids[0]), Some(&g2));
        assert!(s.move_to(&ids[3], &g1, 0));
        let names: Vec<&str> = s.group(&g1).unwrap().swatches.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["s3", "s1", "s2"]);
        // An index past the end puts it last; an unknown palette or swatch changes nothing.
        assert!(s.move_to(&ids[3], &g1, 99));
        assert_eq!(s.group(&g1).unwrap().swatches.last().unwrap().id, ids[3]);
        let before = s.clone();
        assert!(!s.move_to(&ids[3], "nope", 0));
        assert!(!s.move_to("nope", &g1, 0));
        assert_eq!(s, before);
    }

    #[test]
    fn palettes_rename_move_and_go() {
        let mut s = Swatches::default();
        let a = s.add_group("A").unwrap();
        let b = s.add_group("B").unwrap();
        let x = s.add(Some(&a), "x", c(9, 9, 9)).unwrap();
        assert!(s.rename_group(&a, " Warm "));
        assert_eq!(s.group(&a).unwrap().name, "Warm");
        assert!(!s.rename_group(&a, "  "), "an empty name is refused");
        assert!(s.add_group("   ").is_none());
        assert!(s.move_group(&b, 0));
        assert_eq!(s.groups[0].id, b);
        let gone = s.remove_group(&a).unwrap();
        assert_eq!(gone.swatches[0].id, x);
        assert!(s.get(&x).is_none());
        assert!(s.add(Some(&a), "y", c(1, 1, 1)).is_none(), "the palette is gone");
    }

    #[test]
    fn colours_and_variables_are_found() {
        let mut s = Swatches::default();
        let a = s.add(None, "a", c(10, 20, 30)).unwrap();
        s.get_mut(&a).unwrap().variable = Some("VariableID:1".into());
        assert_eq!(s.find_color(c(10, 20, 30)).map(|x| x.id.as_str()), Some(a.as_str()));
        assert!(s.find_color(c(1, 1, 1)).is_none());
        assert_eq!(s.find_variable("VariableID:1").map(|x| x.id.as_str()), Some(a.as_str()));
        assert!(s.find_variable("VariableID:2").is_none());
    }

    #[test]
    fn the_file_keeps_swatches_and_leaves_none_out() {
        let mut s = Swatches::default();
        let a = s.add(None, "a", c(10, 20, 30)).unwrap();
        s.get_mut(&a).unwrap().variable = Some("VariableID:7".into());
        let text = serde_json::to_string(&s).unwrap();
        let back: Swatches = serde_json::from_str(&text).unwrap();
        assert_eq!(back, s);
        // An id made after loading does not collide with the ones in the file.
        let mut back = back;
        let b = back.add(None, "b", c(1, 2, 3)).unwrap();
        assert_ne!(a, b);
        // A plain swatch writes no variable; a file that has none reads as empty.
        assert!(!serde_json::to_string(&Swatches::default().add_for_test()).unwrap().contains("variable"));
        let empty: Swatches = serde_json::from_str("{}").unwrap();
        assert!(empty.is_empty());
    }

    #[test]
    fn the_counts_are_capped() {
        let mut s = Swatches::default();
        let g = s.add_group("g").unwrap();
        for i in 0..MAX_SWATCHES {
            assert!(s.add(Some(&g), "x", c((i % 256) as u8, 0, 0)).is_some());
        }
        assert!(s.add(Some(&g), "one too many", c(0, 0, 0)).is_none());
        let mut t = Swatches::default();
        for i in 0..MAX_GROUPS {
            assert!(t.add_group(&format!("g{i}")).is_some());
        }
        assert!(t.add_group("one too many").is_none());
    }

    impl Swatches {
        fn add_for_test(mut self) -> Swatches {
            self.add(None, "p", Color::from_rgba8(1, 2, 3, 255));
            self
        }
    }
}
