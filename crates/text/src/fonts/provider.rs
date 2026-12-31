use std::{collections::HashMap, error::Error, fmt};

use css::values::GenericFontFamily;

use super::{FontFace, FontFaceId};

/// Supplies the usable static faces and generic mappings from one inventory.
/// Face IDs must be unique and stable within that inventory. A provider with
/// no mapping or no usable faces reports `None` or an empty slice.
pub trait FontProvider {
    /// Returns all usable faces in the named family. Providers implement name
    /// lookup and any supported aliases consistently across this inventory.
    fn faces_for_family(&self, family: &str) -> &[FontFace];

    /// Maps a CSS generic keyword to a family name in this inventory.
    fn generic_family(&self, generic: GenericFontFamily) -> Option<&str>;
}

/// A fixed in-memory inventory. Names match with ASCII case folding and all
/// generic mappings are supplied explicitly.
#[derive(Default)]
pub struct FontCatalog {
    families: HashMap<String, Vec<FontFace>>,
    generics: HashMap<GenericFontFamily, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DuplicateFontFaceId(pub FontFaceId);

impl fmt::Display for DuplicateFontFaceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "duplicate font face ID {}", self.0.0)
    }
}

impl Error for DuplicateFontFaceId {}

impl FontCatalog {
    pub fn new(
        mut faces: Vec<FontFace>,
        generics: impl IntoIterator<Item = (GenericFontFamily, String)>,
    ) -> Result<Self, DuplicateFontFaceId> {
        faces.sort_unstable_by_key(|face| face.id);
        for pair in faces.windows(2) {
            if pair[0].id == pair[1].id {
                return Err(DuplicateFontFaceId(pair[0].id));
            }
        }

        let mut families = HashMap::<_, Vec<_>>::new();
        for face in faces {
            families
                .entry(face.family.to_ascii_lowercase())
                .or_default()
                .push(face);
        }
        Ok(Self {
            families,
            generics: generics.into_iter().collect(),
        })
    }
}

impl FontProvider for FontCatalog {
    fn faces_for_family(&self, family: &str) -> &[FontFace] {
        self.families
            .get(&family.to_ascii_lowercase())
            .map_or(&[], Vec::as_slice)
    }

    fn generic_family(&self, generic: GenericFontFamily) -> Option<&str> {
        self.generics.get(&generic).map(String::as_str)
    }
}
