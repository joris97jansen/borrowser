//! Intrinsic data belongs to the current selection, even for shared rasters.
use super::Tab;
use super::image::bindings::{Attachment, InventoryError, Unissued};
use crate::page::image_discovery::{
    debug::{ImageDiscoverySnapshot, ImageDiscoverySnapshotError},
    selection::{AltPresence, SelectedSource},
};
use crate::resources::{ImageIntrinsicEvidence, RasterDisposition};
use html::internal::Id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AuthoredDimension {
    Missing,
    Empty,
    Invalid,
    OutOfRange,
    Pixels(u32),
}

impl AuthoredDimension {
    fn parse(value: Option<&str>) -> Self {
        let Some(value) = value else {
            return Self::Missing;
        };
        if value.is_empty() {
            return Self::Empty;
        }
        let mut number = Some(0u32);
        let mut digits = false;
        let mut trailing = false;
        for byte in value.bytes() {
            match byte {
                b' ' | b'\t' | b'\n' | b'\r' | 0x0c => trailing = digits,
                b'0'..=b'9' if !trailing => {
                    digits = true;
                    // Continue checking syntax even after numeric overflow.
                    number =
                        number.and_then(|n| n.checked_mul(10)?.checked_add(u32::from(byte - b'0')));
                }
                _ => return Self::Invalid,
            }
        }
        if digits {
            number.map_or(Self::OutOfRange, Self::Pixels)
        } else {
            Self::Invalid
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DimensionPair {
    pub(crate) width: AuthoredDimension,
    pub(crate) height: AuthoredDimension,
}

#[cfg(test)]
thread_local! {
    pub(crate) static PARSED_PAIRS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl DimensionPair {
    pub(super) fn parse((width, height): (Option<&str>, Option<&str>)) -> Self {
        #[cfg(test)]
        PARSED_PAIRS.with(|count| count.set(count.get() + 1));
        Self {
            width: AuthoredDimension::parse(width),
            height: AuthoredDimension::parse(height),
        }
    }

    pub(super) fn has_attribute(self) -> bool {
        self.width != AuthoredDimension::Missing || self.height != AuthoredDimension::Missing
    }

    pub(crate) fn ratio_hint(self) -> Option<AspectRatio> {
        use AuthoredDimension::Pixels;
        match (self.width, self.height) {
            (Pixels(w), Pixels(h)) if w > 0 && h > 0 => Some(AspectRatio(w, h)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DimensionSource {
    Img,
    Picture,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AuthoredImageFacts {
    pub(crate) source: DimensionSource,
    pub(crate) element: Id,
    pub(crate) occurrence: usize,
    pub(crate) dimensions: DimensionPair,
    pub(crate) alt: AltPresence,
}

const _: () = {
    assert!(size_of::<DimensionPair>() <= 16);
    assert!(size_of::<AuthoredImageFacts>() <= 64);
};

/// Exact numerator and denominator, independent of CSS-pixel rounding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AspectRatio(pub(crate) u32, pub(crate) u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IntrinsicError {
    NoDocument,
    Inventory(InventoryError),
    InconsistentDocument,
    InconsistentOperation,
    InvalidDensity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FallbackReason {
    NoRaster,
    ZeroDensity,
    ScaleOutOfRange,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Fallback<'a> {
    /// Acquisition and decode details remain in the row's availability.
    pub(crate) reason: FallbackReason,
    pub(crate) hints: &'a AuthoredImageFacts,
    pub(crate) independent_px: Option<[u32; 2]>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct ImageIntrinsicMetadata<'a> {
    pub(crate) source: Option<SelectedSource>,
    /// Only this owner's selection grants presentation. Resource visibility
    /// can instead come from a different owner of the same acquisition.
    pub(crate) presents: bool,
    pub(crate) density: Option<f64>,
    pub(crate) authored: &'a AuthoredImageFacts,
    pub(crate) availability: Result<ImageIntrinsicEvidence, Unissued>,
    pub(crate) natural_css_px: Result<[f64; 2], Fallback<'a>>,
}

fn correct(pixels: [u32; 2], density: f64) -> Result<[f64; 2], FallbackReason> {
    if density == 0.0 {
        return Err(FallbackReason::ZeroDensity);
    }
    let size = pixels.map(|axis| f64::from(axis) / density);
    if size.iter().all(|v| v.is_finite() && *v > 0.0) {
        Ok(size)
    } else {
        Err(FallbackReason::ScaleOutOfRange)
    }
}

fn raster(availability: Result<ImageIntrinsicEvidence, Unissued>) -> Option<[u32; 2]> {
    match availability.ok()?.disposition {
        RasterDisposition::Validated { pixels, .. } => Some(pixels),
        _ => None,
    }
}

impl<'a> ImageIntrinsicMetadata<'a> {
    fn from_attachment(
        tab: &Tab,
        row: &'a Attachment,
        generation: core_types::RequestId,
    ) -> Result<Self, IntrinsicError> {
        let density = row.source.map(|_| row.density);
        if density.is_none() != matches!(row.operation, Err(Unissued::NoCandidate)) {
            return Err(IntrinsicError::InconsistentOperation);
        }
        if density.is_some_and(|d| !d.is_finite() || d < 0.0) {
            return Err(IntrinsicError::InvalidDensity);
        }
        let availability = match row.operation {
            Err(reason) => Err(reason),
            Ok(id) => Ok(tab
                .resources
                .intrinsic_evidence(id, generation, tab.image_bindings.epoch)
                .ok_or(IntrinsicError::InconsistentOperation)?),
        };
        let natural_css_px = match raster(availability) {
            Some(pixels) => correct(
                pixels,
                density.ok_or(IntrinsicError::InconsistentOperation)?,
            ),
            None => Err(FallbackReason::NoRaster),
        }
        .map_err(|reason| Fallback {
            reason,
            hints: &row.authored,
            independent_px: None,
        });
        Ok(Self {
            source: row.source,
            presents: row.presents(),
            density,
            authored: &row.authored,
            availability,
            natural_css_px,
        })
    }

    pub(crate) fn natural_ratio(&self) -> Option<AspectRatio> {
        raster(self.availability).map(|[w, h]| AspectRatio(w, h))
    }
}

type IntrinsicRow<'a> = (Id, Result<ImageIntrinsicMetadata<'a>, IntrinsicError>);

impl Tab {
    /// Keys are document-local owner IDs in publication order. The view and
    /// each row borrow the accepted inventory, including on the fallback path.
    pub(crate) fn image_intrinsics(
        &self,
    ) -> Result<impl ExactSizeIterator<Item = IntrinsicRow<'_>> + '_, IntrinsicError> {
        let bindings = &self.image_bindings;
        let input = self
            .admitted_image_inputs()
            .map_err(|_| IntrinsicError::InconsistentDocument)?
            .ok_or(IntrinsicError::NoDocument)?;
        if let Some(error) = bindings.failure {
            return Err(IntrinsicError::Inventory(error));
        }
        let stamp = input.identity();
        if bindings.stamp != Some(stamp) {
            return Err(IntrinsicError::InconsistentDocument);
        }
        Ok(bindings.rows.iter().map(move |row| {
            (
                row.owner,
                ImageIntrinsicMetadata::from_attachment(self, row, stamp.1),
            )
        }))
    }

    /// Internal regression evidence. Never reselect, schedule or consume work.
    pub fn image_intrinsic_debug_snapshot(&self) -> Result<String, ImageDiscoverySnapshotError> {
        let mut out = ImageDiscoverySnapshot::new()?;
        let rows = match self.image_intrinsics() {
            Ok(rows) => rows,
            Err(error) => return out.unavailable_fetch(format_args!("{error:?}")),
        };
        let count = rows.len();
        for (index, (_, result)) in rows.enumerate() {
            let written = match result {
                Err(error) => out.structure(format_args!("owner={index} error={error:?}\n")),
                Ok(row) => {
                    let source = row
                        .source
                        .map(|s| (s.kind(), s.occurrence(), s.candidate_ordinal()));
                    let (facts, independent) = match &row.natural_css_px {
                        Ok(_) => (row.authored, None),
                        Err(fallback) => (fallback.hints, fallback.independent_px),
                    };
                    let pair = facts.dimensions;
                    let natural = row
                        .natural_css_px
                        .as_ref()
                        .map_err(|fallback| fallback.reason);
                    out.structure(format_args!(
                        "owner={index} selected={source:?} presents={} density={:?} dims={:?}[{}] w={:?} h={:?} \
                         hint={:?} alt={:?} state={:?} ratio={:?} natural={natural:?} default={independent:?}\n",
                        row.presents, row.density, facts.source, facts.occurrence, pair.width, pair.height,
                        pair.ratio_hint(), facts.alt, row.availability, row.natural_ratio()
                    ))
                }
            };
            if !written {
                break;
            }
        }
        out.finish_fetch(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ak6_dimension_syntax() {
        use AuthoredDimension::*;
        assert_eq!(AuthoredDimension::parse(None), Missing);
        for (text, expected) in [
            ("", Empty),
            (" \t\n\r\x0c", Invalid),
            (" \t\n\r\x0c00042 \t\n\r\x0c", Pixels(42)),
            ("00", Pixels(0)),
            ("4294967295", Pixels(u32::MAX)),
            ("4294967296", OutOfRange),
            ("429496729600x", Invalid),
            ("1 2", Invalid),
            ("-0", Invalid),
            ("+1", Invalid),
            ("1px", Invalid),
            ("1.5", Invalid),
            ("1e3", Invalid),
            ("5%", Invalid),
            ("NaN", Invalid),
            ("inf", Invalid),
            ("١", Invalid),
            ("\u{a0}5", Invalid),
            ("4\x0b", Invalid),
        ] {
            assert_eq!(AuthoredDimension::parse(Some(text)), expected, "{text:?}");
        }
        let long = "9".repeat(16 * 1024);
        assert_eq!(AuthoredDimension::parse(Some(&long)), OutOfRange);
        for (w, h, expected) in [
            (None, None, None),
            (Some("5"), None, None),
            (None, Some("5"), None),
            (Some("0"), Some("5"), None),
            (Some("5"), Some("0"), None),
            (Some("5"), Some(""), None),
            (Some("5"), Some("x"), None),
            (Some(&long[..]), Some("5"), None),
            (Some("6"), Some("4"), Some(AspectRatio(6, 4))),
        ] {
            assert_eq!(
                DimensionPair::parse((w, h)).ratio_hint(),
                expected,
                "{w:?} {h:?}"
            );
        }
    }

    #[test]
    fn ak6_density_and_ratio() {
        for (d, expected) in [
            (1.0, [3.0, 1.0]),
            (2.0, [1.5, 0.5]),
            (1.5, [2.0, 2.0 / 3.0]),
            (0.25, [12.0, 4.0]),
        ] {
            assert_eq!(correct([3, 1], d), Ok(expected), "{d}");
        }
        let tiny = correct([3, 1], f64::MAX).unwrap();
        assert!(tiny.iter().all(|v| v.is_subnormal() && *v > 0.0));
        assert_eq!(correct([3, 1], 0.0), Err(FallbackReason::ZeroDensity));
        for d in [f64::from_bits(1), 1e-308] {
            assert_eq!(correct([3, 1], d), Err(FallbackReason::ScaleOutOfRange));
        }
        assert!(correct([1, 1], 1e-308).is_ok());
    }
}
