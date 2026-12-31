//! Static font face selection from computed CSS.

mod debug;
mod measurement;
mod provider;

use css::{
    ComputedStyle,
    values::{FontFamily, FontStyle, FontWeight, GenericFontFamily},
};

pub use debug::font_selection_debug_snapshot;
pub use measurement::{
    FontDataError, FontFaceData, FontMetrics, GlyphCoverage, MeasuredRun, font_metrics,
    measure_shaping_run, measure_text, text_measurement_debug_snapshot,
};
pub use provider::{DuplicateFontFaceId, FontCatalog, FontProvider};

/// Stable face identity within one provider inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FontFaceId(pub u32);

/// Metadata for a selectable static face.
#[derive(Clone, Debug, PartialEq)]
pub struct FontFace {
    pub id: FontFaceId,
    pub family: String,
    pub style: FontStyle,
    pub weight: FontWeight,
}

/// The computed CSS inputs that affect static face selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontRequest<'style> {
    pub families: &'style [FontFamily],
    pub style: FontStyle,
    pub weight: FontWeight,
}

impl<'style> From<&'style ComputedStyle> for FontRequest<'style> {
    fn from(style: &'style ComputedStyle) -> Self {
        Self {
            families: style.font_families(),
            style: style.font_style(),
            weight: style.font_weight(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontMatchSource {
    /// Index into the request, including generic family keywords.
    RequestedFamily(usize),
    DefaultFamily,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FontSelection<'provider> {
    Matched {
        face: &'provider FontFace,
        source: FontMatchSource,
    },
    Unavailable,
}

/// Chooses a face from the first available requested family, or the provider's
/// sans-serif family after the request is exhausted.
pub fn select_font<'provider>(
    request: FontRequest<'_>,
    provider: &'provider dyn FontProvider,
) -> FontSelection<'provider> {
    select_with_trace(request, provider, |_, _, _| {})
}

fn select_with_trace<'provider>(
    request: FontRequest<'_>,
    provider: &'provider dyn FontProvider,
    mut trace_family: impl FnMut(FontMatchSource, Option<&str>, &[FontFace]),
) -> FontSelection<'provider> {
    let requested = request.families.iter().enumerate().map(|(index, family)| {
        let name = match family {
            FontFamily::Named(name) => Some(name.as_str()),
            FontFamily::Generic(generic) => provider.generic_family(*generic),
        };
        (FontMatchSource::RequestedFamily(index), name)
    });
    let default = || {
        (
            FontMatchSource::DefaultFamily,
            provider.generic_family(GenericFontFamily::SansSerif),
        )
    };

    for (source, name) in requested.chain(std::iter::once_with(default)) {
        let faces = name
            .map(|name| provider.faces_for_family(name))
            .unwrap_or_default();
        trace_family(source, name, faces);
        if let Some(face) = best_face(faces, request) {
            return FontSelection::Matched { face, source };
        }
    }
    FontSelection::Unavailable
}

fn best_face<'faces>(
    faces: &'faces [FontFace],
    request: FontRequest<'_>,
) -> Option<&'faces FontFace> {
    faces.iter().min_by(|a, b| {
        style_rank(request.style, a.style)
            .cmp(&style_rank(request.style, b.style))
            .then_with(|| {
                let (a_band, a_weight) = weight_rank(request.weight.number(), a.weight.number());
                let (b_band, b_weight) = weight_rank(request.weight.number(), b.weight.number());
                a_band
                    .cmp(&b_band)
                    .then_with(|| a_weight.total_cmp(&b_weight))
            })
            .then_with(|| a.id.cmp(&b.id))
    })
}

// CSS Fonts 4 §5.2 for the static normal, italic and unangled oblique subset.
fn style_rank(requested: FontStyle, available: FontStyle) -> u8 {
    match (requested, available) {
        (a, b) if a == b => 0,
        (FontStyle::Normal | FontStyle::Italic, FontStyle::Oblique)
        | (FontStyle::Oblique, FontStyle::Italic) => 1,
        _ => 2,
    }
}

// Order each search band independently. Negation makes the descending
// bands sort before lighter weights within the same band.
fn weight_rank(requested: f32, available: f32) -> (u8, f32) {
    if requested < 400.0 {
        if available <= requested {
            (0, -available)
        } else {
            (1, available)
        }
    } else if requested <= 500.0 {
        if available < requested {
            (1, -available)
        } else if available <= 500.0 {
            (0, available)
        } else {
            (2, available)
        }
    } else if available >= requested {
        (0, available)
    } else {
        (1, -available)
    }
}
