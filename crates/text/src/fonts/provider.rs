use std::{collections::HashMap, error::Error, fmt};

use css::values::GenericFontFamily;

use super::{FontFace, FontFaceData, FontFaceId};

/// Supplies the usable static faces and generic mappings from one inventory.
/// Face IDs must be unique and stable within that inventory. A provider with
/// no mapping or no usable faces reports `None` or an empty slice.
pub trait FontProvider {
    /// Returns all usable faces in the named family. Providers implement name
    /// lookup and any supported aliases consistently across this inventory.
    fn faces_for_family(&self, family: &str) -> &[FontFace];

    /// Maps a CSS generic keyword to a family name in this inventory.
    fn generic_family(&self, generic: GenericFontFamily) -> Option<&str>;

    /// Returns parsed data for a face ID from this inventory, if available.
    fn face_data(&self, _id: FontFaceId) -> Option<&FontFaceData> {
        None
    }
}

/// A fixed in-memory inventory. Names match with ASCII case folding and all
/// generic mappings are supplied explicitly.
#[derive(Default)]
pub struct FontCatalog {
    families: HashMap<String, Vec<FontFace>>,
    generics: HashMap<GenericFontFamily, String>,
    data: HashMap<FontFaceId, FontFaceData>,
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
        faces: Vec<FontFace>,
        generics: impl IntoIterator<Item = (GenericFontFamily, String)>,
    ) -> Result<Self, DuplicateFontFaceId> {
        Self::with_face_data(faces.into_iter().map(|face| (face, None)), generics)
    }

    /// Builds an inventory with optional parsed data attached to each face.
    pub fn with_face_data(
        faces: impl IntoIterator<Item = (FontFace, Option<FontFaceData>)>,
        generics: impl IntoIterator<Item = (GenericFontFamily, String)>,
    ) -> Result<Self, DuplicateFontFaceId> {
        let mut faces: Vec<_> = faces.into_iter().collect();
        faces.sort_unstable_by_key(|(face, _)| face.id);
        for pair in faces.windows(2) {
            if pair[0].0.id == pair[1].0.id {
                return Err(DuplicateFontFaceId(pair[0].0.id));
            }
        }

        let mut families = HashMap::<_, Vec<_>>::new();
        let mut data = HashMap::new();
        for (face, face_data) in faces {
            if let Some(face_data) = face_data {
                data.insert(face.id, face_data);
            }
            families
                .entry(face.family.to_ascii_lowercase())
                .or_default()
                .push(face);
        }
        Ok(Self {
            families,
            generics: generics.into_iter().collect(),
            data,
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

    fn face_data(&self, id: FontFaceId) -> Option<&FontFaceData> {
        self.data.get(&id)
    }
}
