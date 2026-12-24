//! Intrinsic data belongs to the current selection, even for shared rasters.
use super::Tab;
use super::image::bindings::{Attachment, InventoryError, Unissued};
use crate::page::image_discovery::{
    debug::{ImageDiscoverySnapshot, ImageDiscoverySnapshotError},
    selection::{AltPresence, ImageSourceKind, SelectedSource},
};
use crate::resources::{ImageId, acquisition::Phase};
use crate::resources::{ImageIntrinsicEvidence, RasterDisposition};
use css::cascade::{ImageDimensionProvider, ImageDimensions};
use html::internal::Id;
use layout::replaced::intrinsic::{ImageFallback, IntrinsicSize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AuthoredDimension {
    Missing,
    Empty,
    Invalid,
    OutOfRange,
    Pixels(u32),
}

impl AuthoredDimension {
    fn pixels(self) -> Option<u32> {
        if let Self::Pixels(value) = self {
            Some(value)
        } else {
            None
        }
    }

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
    Video,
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
        if density.is_none()
            != matches!(
                row.operation,
                Err(Unissued::NoCandidate
                    | Unissued::PendingEnvironment
                    | Unissued::ResponsiveRefused(_))
            )
        {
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

/// Fixed-size facts only. Authored values are frozen at DOM acceptance.
/// A later worker completion may replace only the intrinsic evidence.
#[derive(Clone, Copy, PartialEq)]
struct OwnerInput {
    ordinal: u16,
    presents: bool,
    hints: ImageDimensions,
    provenance: (DimensionSource, Id, usize),
    selection: Option<SelectedSource>,
    density: f64,
    operation: Result<ImageId, Unissued>,
    intrinsic: IntrinsicSize,
}

const _: () = assert!(size_of::<(Id, OwnerInput)>() <= 192);

#[derive(Default)]
pub(crate) struct ImageInputs {
    owners: HashMap<Id, OwnerInput>,
    // Borrowed resource observations require a checked document generation
    // and inventory epoch, even for an attachment surviving republication.
    generation_epoch: Option<(core_types::RequestId, u64)>,
}

impl ImageDimensionProvider for ImageInputs {
    fn dimensions(&self, owner: Id) -> ImageDimensions {
        self.owners
            .get(&owner)
            .map(|row| row.hints)
            .unwrap_or_default()
    }
}

#[derive(Default)]
pub(crate) struct ImageChanges {
    pub(crate) inventory_unavailable: bool,
    pub(crate) hints: bool,
    pub(crate) resource: bool,
}

impl ImageInputs {
    pub(super) fn stage(rows: &[Attachment]) -> Result<Self, InventoryError> {
        let mut inputs = HashMap::new();
        inputs
            .try_reserve(rows.len())
            .map_err(|_| InventoryError::Allocation)?;
        for (index, row) in rows.iter().enumerate() {
            let facts = row.authored;
            inputs.insert(
                row.owner,
                OwnerInput {
                    ordinal: u16::try_from(index).map_err(|_| InventoryError::Storage)?,
                    presents: false,
                    hints: ImageDimensions {
                        width: facts.dimensions.width.pixels(),
                        height: facts.dimensions.height.pixels(),
                    },
                    provenance: (facts.source, facts.element, facts.occurrence),
                    selection: row.source,
                    density: row.density,
                    operation: row.operation,
                    intrinsic: IntrinsicSize::default(),
                },
            );
        }
        Ok(Self {
            owners: inputs,
            generation_epoch: None,
        })
    }

    pub(crate) fn paint_input(
        &self,
        owner: Id,
        source: Option<&str>,
        poster: bool,
        resources: &crate::resources::ResourceManager,
        textures: &crate::resources::TextureManagerId,
    ) -> gfx::paint::PaintImage {
        use gfx::paint::{ImageState, PaintImage};
        let Some(row) = self.owners.get(&owner) else {
            return PaintImage::missing();
        };
        if poster != (row.provenance.0 == DimensionSource::Video)
            || row
                .selection
                .is_some_and(|s| poster != (s.kind() == ImageSourceKind::VideoPoster))
        {
            return PaintImage::missing();
        }
        let state = match (self.generation_epoch, row.operation, source) {
            (Some((generation, epoch)), Ok(id), Some(key)) if row.presents => {
                resources.paint_image(id, generation, epoch, key, textures)
            }
            _ if row.selection.is_some() && !row.presents => ImageState::Suppressed,
            _ => ImageState::Missing,
        };
        PaintImage {
            ordinal: Some(row.ordinal),
            state,
        }
    }

    pub(crate) fn intrinsic(&self, owner: Id) -> Option<IntrinsicSize> {
        self.owners.get(&owner).map(|row| row.intrinsic)
    }

    pub(crate) fn has_image_alt(&self, owner: Id) -> bool {
        self.owners
            .get(&owner)
            .is_some_and(|row| row.provenance.0 != DimensionSource::Video)
    }

    pub(super) fn revoke_responsive_owner(&mut self, row: &Attachment, changes: &mut ImageChanges) {
        let Some(input) = self.owners.get_mut(&row.owner) else {
            return;
        };
        let authored = row.authored;
        let hints = ImageDimensions {
            width: authored.dimensions.width.pixels(),
            height: authored.dimensions.height.pixels(),
        };
        let provenance = (authored.source, authored.element, authored.occurrence);
        changes.hints |= input.hints != hints || input.provenance != provenance;
        changes.resource |=
            input.presents || input.selection.is_some() || input.operation != row.operation;
        input.hints = hints;
        input.provenance = provenance;
        input.selection = None;
        input.density = 0.0;
        input.operation = row.operation;
        input.presents = false;
        input.intrinsic = IntrinsicSize::Unavailable(ImageFallback::Unissued);
    }

    pub(super) fn changes(&self, previous: &Self) -> ImageChanges {
        let mut changes = ImageChanges::default();
        for (id, row) in &self.owners {
            let old = previous.owners.get(id);
            changes.hints |= match old {
                Some(old) => old.hints != row.hints || old.provenance != row.provenance,
                None => row.hints != ImageDimensions::default(),
            };
            changes.resource |= old.is_none_or(|old| {
                old.presents != row.presents
                    || old.selection != row.selection
                    || old.operation != row.operation
                    || old.density != row.density
                    || old.intrinsic != row.intrinsic
            });
        }
        for (id, old) in &previous.owners {
            if !self.owners.contains_key(id) {
                changes.hints |= old.hints != ImageDimensions::default();
                changes.resource = true;
            }
        }
        changes
    }

    /// One checked AK6 read per owner. Observation failure cannot preserve
    /// a raster from an older identity or invalidate an accepted CSS hint.
    pub(super) fn refresh(&mut self, tab: &Tab) -> bool {
        let mut changed = false;
        match tab.image_intrinsics() {
            Ok(rows) if rows.len() == self.owners.len() => {
                self.generation_epoch = tab
                    .image_bindings
                    .stamp
                    .map(|stamp| (stamp.1, tab.image_bindings.epoch));
                for (index, (id, metadata)) in rows.enumerate() {
                    let Some(owner) = self.owners.get_mut(&id) else {
                        return self.clear_rasters() || changed;
                    };
                    let row = &tab.image_bindings.rows[index];
                    if usize::from(owner.ordinal) != index
                        || owner.operation != row.operation
                        || owner.selection != row.source
                        || owner.density != row.density
                    {
                        return self.clear_rasters() || changed;
                    }
                    let presents = metadata.as_ref().is_ok_and(|m| m.presents);
                    changed |= owner.presents != presents;
                    owner.presents = presents;
                    let next = metadata.map(|m| m.layout_size()).unwrap_or_default();
                    changed |= owner.intrinsic != next;
                    owner.intrinsic = next;
                }
            }
            _ => return self.clear_rasters(),
        }
        changed
    }

    fn clear_rasters(&mut self) -> bool {
        let mut changed = false;
        self.generation_epoch = None;
        for row in self.owners.values_mut() {
            changed |= row.presents;
            row.presents = false;
            changed |= row.intrinsic != IntrinsicSize::default();
            row.intrinsic = IntrinsicSize::default();
        }
        changed
    }

    #[cfg(test)]
    pub(crate) fn insert_fixture(&mut self, owner: Id, pixels: [u32; 2]) {
        self.owners.insert(
            owner,
            OwnerInput {
                ordinal: 0,
                presents: false,
                hints: ImageDimensions::default(),
                provenance: (DimensionSource::Img, owner, 0),
                selection: None,
                density: 1.0,
                operation: Err(Unissued::NoCandidate),
                intrinsic: IntrinsicSize::raster(pixels),
            },
        );
    }
}

impl ImageIntrinsicMetadata<'_> {
    fn layout_size(&self) -> IntrinsicSize {
        use ImageFallback as F;
        use RasterDisposition as D;
        if let Some(AspectRatio(w, h)) = self.natural_ratio() {
            let ratio = [w, h];
            return match &self.natural_css_px {
                Ok(css_px) => IntrinsicSize::Natural {
                    css_px: *css_px,
                    ratio,
                },
                Err(fallback) => IntrinsicSize::RatioOnly {
                    ratio,
                    reason: if fallback.reason == FallbackReason::ZeroDensity {
                        F::ZeroDensity
                    } else {
                        F::ScaleOutOfRange
                    },
                },
            };
        }
        IntrinsicSize::Unavailable(match self.availability {
            Err(Unissued::NoCandidate) => F::Missing,
            Err(Unissued::PendingEnvironment) => F::Pending,
            Err(_) => F::Unissued,
            Ok(evidence) => match evidence.disposition {
                D::NotAcquired => match evidence.phase {
                    Phase::Failed(_) => F::Failed,
                    Phase::Cancelled => F::Cancelled,
                    _ => F::Pending,
                },
                D::Dormant => F::Dormant,
                D::Waiting | D::Decoding => F::Pending,
                D::Discarded => F::Discarded,
                D::UnsupportedFormat | D::UnsupportedFeature => F::Unsupported,
                _ => F::Failed,
            },
        })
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
