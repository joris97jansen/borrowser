use std::fmt::Write;

use css::{ComputedStyle, Length};
use owned_ttf_parser::{AsFaceRef, Face, GlyphId, LineMetrics, OwnedFace};

use crate::runs::{ShapingMode, ShapingRun, TextRun};

use super::{FontFaceId, FontProvider, FontRequest, FontSelection, select_font};

pub use owned_ttf_parser::FaceParsingError as FontDataError;

// Leave headroom for Layout to combine these values with line positions.
const MAX_MEASUREMENT_PX: f32 = 16_777_216.0;

/// Parsed OpenType data for one inventory face. Parsing happens once when the
/// caller supplies the bytes and font collection index.
pub struct FontFaceData {
    face: OwnedFace,
    metrics: DesignMetrics,
}

impl FontFaceData {
    pub fn parse(bytes: Vec<u8>, index: u32) -> Result<Self, FontDataError> {
        let face = OwnedFace::from_vec(bytes, index)?;
        let metrics = DesignMetrics::extract(face.as_face_ref());
        Ok(Self { face, metrics })
    }
}

/// Horizontal font metrics in CSS px at the computed font size. Ascent and
/// descent are nonnegative distances from the baseline. Underline position is
/// signed with positive values above the baseline, as in OpenType.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
    pub em_size: f32,
    pub x_height: f32,
    pub cap_height: f32,
    pub underline_position: f32,
    pub underline_thickness: f32,
    /// Whether the underline metrics came from the selected font.
    pub underline_from_font: bool,
}

impl FontMetrics {
    /// Deterministic metrics for a computed font size in CSS px without face data.
    pub fn fallback(em_size: f32) -> Self {
        let size = em_size.min(MAX_MEASUREMENT_PX);
        let ascent = size * 0.8;
        Self {
            ascent,
            descent: size - ascent,
            line_gap: size * 0.2,
            em_size,
            x_height: size * 0.5,
            cap_height: size * 0.7,
            underline_position: size * -0.1,
            underline_thickness: size * 0.05,
            underline_from_font: false,
        }
    }

    pub fn normal_line_height(self) -> f32 {
        (self.ascent + self.descent + self.line_gap).min(MAX_MEASUREMENT_PX)
    }
}

/// Mapping coverage of the selected face, independent of shaping or advances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphCoverage {
    Unknown,
    Known { missing: usize },
}

/// Logical measurement of one shaping input, independent of wrapping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasuredRun {
    pub face_id: Option<FontFaceId>,
    pub shaping: ShapingMode,
    pub coverage: GlyphCoverage,
    pub advance_width: f32,
    pub metrics: FontMetrics,
}

pub fn font_metrics(provider: &dyn FontProvider, style: &ComputedStyle) -> FontMetrics {
    let (_, data, em_size) = resolve_face(provider, style);
    scaled_metrics(data, em_size)
}

/// Measures the supplied text literally in the selected face, in CSS px.
pub fn measure_text(provider: &dyn FontProvider, style: &ComputedStyle, text: &str) -> MeasuredRun {
    measure_shaping_run(provider, TextRun { text, style }.shaping_run())
}

/// Measures in logical order using scalar advances, including for deferred runs.
pub fn measure_shaping_run(provider: &dyn FontProvider, run: ShapingRun<'_, '_>) -> MeasuredRun {
    let (selection, data, em_size) = resolve_face(provider, run.input().style);
    measure_run(selection, data, em_size, run, |_| {})
}

fn resolve_face<'provider>(
    provider: &'provider dyn FontProvider,
    style: &ComputedStyle,
) -> (
    FontSelection<'provider>,
    Option<&'provider FontFaceData>,
    f32,
) {
    let selection = select_font(FontRequest::from(style), provider);
    let data = match selection {
        FontSelection::Matched { face, .. } => provider.face_data(face.id),
        FontSelection::Unavailable => None,
    };
    let Length::Px(em_size) = style.font_size();
    (selection, data, em_size)
}

fn scaled_metrics(data: Option<&FontFaceData>, em_size: f32) -> FontMetrics {
    let fallback = FontMetrics::fallback(em_size);
    let Some(data) = data else {
        return fallback;
    };
    let scale = f64::from(em_size) / f64::from(data.face.as_face_ref().units_per_em());
    let metrics = &data.metrics;
    let limit = f64::from(MAX_MEASUREMENT_PX);
    let map = |value| (f64::from(value) * scale).clamp(-limit, limit) as f32;
    let mut result = fallback;
    if let Some(vertical) = metrics.vertical {
        result.ascent = map(vertical.ascent);
        result.descent = -map(vertical.descent);
        result.line_gap = map(vertical.line_gap.max(0));
    }
    if let Some(height) = metrics.x_height {
        result.x_height = map(height);
    }
    if let Some(height) = metrics.cap_height {
        result.cap_height = map(height);
    }
    if let Some(underline) = metrics.underline {
        result.underline_position = map(underline.position);
        result.underline_thickness = map(underline.thickness);
        result.underline_from_font = true;
    }
    result
}

#[derive(Clone, Copy)]
struct VerticalMetrics {
    ascent: i16,
    descent: i16,
    line_gap: i16,
    source: &'static str,
}

struct DesignMetrics {
    vertical: Option<VerticalMetrics>,
    x_height: Option<i16>,
    cap_height: Option<i16>,
    underline: Option<LineMetrics>,
}

impl DesignMetrics {
    fn extract(face: &Face<'_>) -> Self {
        let tables = face.tables();
        let hhea = VerticalMetrics {
            ascent: tables.hhea.ascender,
            descent: tables.hhea.descender,
            line_gap: tables.hhea.line_gap,
            source: "hhea",
        };
        let valid = |metrics: &VerticalMetrics| metrics.ascent > 0 && metrics.descent <= 0;
        let typo = tables.os2.map(|os2| VerticalMetrics {
            ascent: os2.typographic_ascender(),
            descent: os2.typographic_descender(),
            line_gap: os2.typographic_line_gap(),
            source: "os/2",
        });
        let preferred = if tables.os2.is_some_and(|os2| os2.use_typographic_metrics()) {
            [typo, Some(hhea)]
        } else {
            [Some(hhea), typo]
        };
        Self {
            vertical: preferred.into_iter().flatten().find(valid),
            x_height: face.x_height().filter(|height| *height > 0),
            cap_height: face.capital_height().filter(|height| *height > 0),
            underline: face.underline_metrics().filter(|line| line.thickness > 0),
        }
    }
}

#[derive(Clone, Copy)]
enum AdvanceSource {
    Mapped,
    Notdef,
    SyntheticMissingGlyph,
    Synthetic,
    LayoutControl,
}

fn measure_run(
    selection: FontSelection<'_>,
    data: Option<&FontFaceData>,
    em_size: f32,
    run: ShapingRun<'_, '_>,
    mut trace_advance: impl FnMut(AdvanceSource),
) -> MeasuredRun {
    let face = data.map(|data| data.face.as_face_ref());
    let mut advance_em = 0.0;
    let mut missing = 0;
    for ch in run.input().text.chars() {
        let (advance, source) = scalar_advance(face, ch);
        advance_em += advance;
        missing += usize::from(matches!(
            source,
            AdvanceSource::Notdef | AdvanceSource::SyntheticMissingGlyph
        ));
        trace_advance(source);
    }

    MeasuredRun {
        face_id: match selection {
            FontSelection::Matched { face, .. } => Some(face.id),
            FontSelection::Unavailable => None,
        },
        shaping: run.mode(),
        coverage: if face.is_some() {
            GlyphCoverage::Known { missing }
        } else {
            GlyphCoverage::Unknown
        },
        advance_width: (advance_em * f64::from(em_size)).min(f64::from(MAX_MEASUREMENT_PX)) as f32,
        metrics: scaled_metrics(data, em_size),
    }
}

fn scalar_advance(face: Option<&Face<'_>>, ch: char) -> (f64, AdvanceSource) {
    if matches!(ch, '\t' | '\r' | '\n' | '\u{000c}') {
        return (0.0, AdvanceSource::LayoutControl);
    }
    let fallback = if matches!(ch, ' ' | '\u{00a0}') {
        0.25
    } else {
        0.6
    };
    let Some(face) = face else {
        return (fallback, AdvanceSource::Synthetic);
    };
    let glyph = face
        .glyph_index(ch)
        .filter(|id| id.0 != 0 && id.0 < face.number_of_glyphs());
    match (glyph, face.glyph_hor_advance(glyph.unwrap_or(GlyphId(0)))) {
        (Some(_), Some(advance)) => (
            f64::from(advance) / f64::from(face.units_per_em()),
            AdvanceSource::Mapped,
        ),
        (None, Some(advance)) => (
            f64::from(advance) / f64::from(face.units_per_em()),
            AdvanceSource::Notdef,
        ),
        (Some(_), None) => (fallback, AdvanceSource::Synthetic),
        (None, None) => (fallback, AdvanceSource::SyntheticMissingGlyph),
    }
}

/// Internal regression snapshot of face, metric and scalar advance decisions.
pub fn text_measurement_debug_snapshot(
    provider: &dyn FontProvider,
    style: &ComputedStyle,
    text: &str,
) -> String {
    let (selection, data, em_size) = resolve_face(provider, style);
    let (mut mapped, mut notdef, mut synthetic, mut controls) = (0, 0, 0, 0);
    let shaping = TextRun { text, style }.shaping_run();
    let run = measure_run(selection, data, em_size, shaping, |source| match source {
        AdvanceSource::Mapped => mapped += 1,
        AdvanceSource::Notdef => notdef += 1,
        AdvanceSource::SyntheticMissingGlyph | AdvanceSource::Synthetic => synthetic += 1,
        AdvanceSource::LayoutControl => controls += 1,
    });
    let (coverage, missing) = match run.coverage {
        GlyphCoverage::Unknown => ("unknown", 0),
        GlyphCoverage::Known { missing } => ("known", missing),
    };
    let mut out = String::new();
    match selection {
        FontSelection::Matched { face, source } => writeln!(
            out,
            "face={} family={:?} source={source:?} data={}",
            face.id.0,
            face.family,
            if data.is_some() {
                "opentype"
            } else {
                "unavailable"
            }
        ),
        FontSelection::Unavailable => writeln!(out, "face=unavailable"),
    }
    .unwrap();

    let metrics = data.map(|data| &data.metrics);
    let table_or_fallback = |present, table| if present { table } else { "fallback" };
    writeln!(
        out,
        "metrics vertical={} x-height={} cap-height={} underline={}",
        metrics
            .and_then(|metrics| metrics.vertical)
            .map_or("fallback", |vertical| vertical.source),
        table_or_fallback(
            metrics.is_some_and(|metrics| metrics.x_height.is_some()),
            "os/2"
        ),
        table_or_fallback(
            metrics.is_some_and(|metrics| metrics.cap_height.is_some()),
            "os/2"
        ),
        table_or_fallback(
            metrics.is_some_and(|metrics| metrics.underline.is_some()),
            "post"
        ),
    )
    .unwrap();
    let FontMetrics {
        ascent,
        descent,
        line_gap,
        em_size,
        x_height,
        cap_height,
        underline_position,
        underline_thickness,
        ..
    } = run.metrics;
    writeln!(
        out,
        "css-px em={em_size:.3} ascent={ascent:.3} descent={descent:.3} line-gap={line_gap:.3} x-height={x_height:.3} cap-height={cap_height:.3} underline-position={underline_position:.3} underline-thickness={underline_thickness:.3}"
    )
    .unwrap();
    writeln!(
        out,
        "run bytes={} advance={:.3} mapped={mapped} missing={missing} notdef={notdef} synthetic={synthetic} controls={controls} shaping={:?} coverage={coverage}",
        text.len(),
        run.advance_width,
        run.shaping
    )
    .unwrap();
    out
}
