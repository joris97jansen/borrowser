//! Static source-set selection over the committed AK2 inventory.
use super::{
    CandidateOutcome, CandidateSyntaxError, DeferredAttribute, ImageAddress, ImageDescriptor,
    ImageDiscovery, ImageDiscoveryError, ImageDiscoveryLimits, ImageOccurrence, ImgSrc, Limit,
    SrcsetEntry, ascii_whitespace, discover_html_images,
};
use crate::page::DocumentAddressState;
use crate::tab::Tab;
use addressing::{ResourceAddress, ResourceCapability, UrlDiagnostic, UrlFailure};
use core_types::{DomHandle, DomVersion, RequestId, TabId};
use html::{Node, internal::Id};
use std::mem::size_of;

#[cfg(test)]
mod tests;

const DPR: f64 = 1.0;
pub(crate) const OCCURRENCES: usize = 8_192;
const OWNERS: usize = 4_096;
const ENTRIES: usize = 16_384;
const RANKS_PER_SET: usize = 1_025;
const RANKS: usize = 20_480;
const ATTRIBUTE_BYTES: usize = 10 * 1024 * 1024;
const SELECTION_BYTES: usize = 794_648;
const BATCH_BYTES: usize = 704_512;

#[derive(Clone, Copy)]
pub(crate) struct ImageSelectionDocument<'tab> {
    identity: (TabId, RequestId, DomHandle, DomVersion),
    addresses: &'tab DocumentAddressState,
}

impl<'tab> ImageSelectionDocument<'tab> {
    pub(crate) fn identity(&self) -> (TabId, RequestId, DomHandle, DomVersion) {
        self.identity
    }

    pub(crate) fn addresses(&self) -> &'tab DocumentAddressState {
        self.addresses
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageSelectionError {
    CommittedStateInconsistent,
    Discovery(ImageDiscoveryError),
    InventoryInconsistent,
    LimitExceeded {
        dimension: SelectionLimit,
        maximum: usize,
    },
    ArithmeticOverflow(SelectionLimit),
    ReservationFailed {
        storage: SelectionStorage,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectionLimit {
    Occurrences,
    Groups,
    SourceEvaluations,
    Owners,
    Jobs,
    Entries,
    Fallbacks,
    AttributeBytes,
    DeclarationRanks,
    AggregateRanks,
    BatchBytes,
    SelectionBytes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectionStorage {
    Sources,
    Owners,
    Entries,
    Jobs,
    Groups,
    Ranking,
}

#[derive(Clone, Copy)]
pub(crate) struct SelectionLimits {
    occurrences: usize,
    groups: usize,
    sources: usize,
    owners: usize,
    jobs: usize,
    entries: usize,
    fallbacks: usize,
    attribute_bytes: usize,
    declaration_ranks: usize,
    ranks: usize,
    batch_bytes: usize,
    selection_bytes: usize,
    #[cfg(test)]
    fail_reservation: Option<SelectionStorage>,
}

impl Default for SelectionLimits {
    fn default() -> Self {
        Self {
            occurrences: OCCURRENCES,
            groups: OWNERS,
            sources: OWNERS,
            owners: OWNERS,
            jobs: OWNERS,
            entries: ENTRIES,
            fallbacks: OWNERS,
            attribute_bytes: ATTRIBUTE_BYTES,
            declaration_ranks: RANKS_PER_SET,
            ranks: RANKS,
            batch_bytes: BATCH_BYTES,
            selection_bytes: SELECTION_BYTES,
            #[cfg(test)]
            fail_reservation: None,
        }
    }
}

#[cfg(test)]
impl SelectionLimits {
    pub(crate) fn without_owners() -> Self {
        Self {
            owners: 0,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageSourceKind {
    VideoPoster,
    ImgSrc,
    ImgSrcset,
    PictureSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SelectedSource {
    kind: ImageSourceKind,
    element: Id,
    occurrence: usize,
    candidate_ordinal: Option<usize>,
}

impl ImageSourceKind {
    pub(crate) fn is_responsive(self) -> bool {
        matches!(self, Self::ImgSrcset | Self::PictureSource)
    }

    pub(crate) fn presents(self) -> bool {
        matches!(self, Self::ImgSrc | Self::VideoPoster)
    }
}

impl SelectedSource {
    pub(crate) fn kind(&self) -> ImageSourceKind {
        self.kind
    }

    pub(crate) fn element(&self) -> Id {
        self.element
    }

    pub(crate) fn occurrence(&self) -> usize {
        self.occurrence
    }

    pub(crate) fn candidate_ordinal(&self) -> Option<usize> {
        self.candidate_ordinal
    }
}

#[derive(Clone, Copy)]
pub(crate) enum SelectedAddress<'batch> {
    Resolved {
        address: &'batch ResourceAddress,
        retrieval: ResourceCapability,
        diagnostics: &'batch [UrlDiagnostic],
    },
    Failed(&'batch UrlFailure),
}

impl<'batch> SelectedAddress<'batch> {
    pub(crate) fn diagnostics(self) -> &'batch [UrlDiagnostic] {
        match self {
            Self::Resolved { diagnostics, .. } => diagnostics,
            Self::Failed(failure) => &failure.diagnostics,
        }
    }
}

impl<'a> From<&'a ImageAddress> for SelectedAddress<'a> {
    fn from(value: &'a ImageAddress) -> Self {
        match value {
            ImageAddress::Resolved {
                address,
                retrieval,
                diagnostics,
            } => Self::Resolved {
                address,
                retrieval: *retrieval,
                diagnostics,
            },
            ImageAddress::Failed(failure) => Self::Failed(failure),
        }
    }
}

pub(crate) struct SelectedImage<'batch> {
    token: &'batch str,
    source: SelectedSource,
    density: f64,
    address: SelectedAddress<'batch>,
}

impl<'batch> SelectedImage<'batch> {
    pub(crate) fn poster(video: &'batch super::media::Video<'_>) -> ImageSelectionOutcome<'batch> {
        let Some((token, address)) = &video.poster else {
            return ImageSelectionOutcome::NoSupportedCandidate;
        };
        ImageSelectionOutcome::Selected(Self {
            token,
            address: address.into(),
            density: 1.,
            source: SelectedSource {
                kind: ImageSourceKind::VideoPoster,
                element: video.owner,
                occurrence: video.occurrence,
                candidate_ordinal: None,
            },
        })
    }

    pub(crate) fn token(&self) -> &'batch str {
        self.token
    }

    pub(crate) fn source(&self) -> SelectedSource {
        self.source
    }

    pub(crate) fn density(&self) -> f64 {
        self.density
    }

    pub(crate) fn address(&self) -> SelectedAddress<'batch> {
        self.address
    }
}

pub(crate) enum ImageSelectionOutcome<'batch> {
    NoSupportedCandidate,
    Selected(SelectedImage<'batch>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AltPresence {
    Missing,
    Empty,
    Nonempty,
}

pub(crate) struct ImageSelection<'batch> {
    batch: &'batch ImageSelectionBatch<'batch>,
    row: &'batch OwnerDecision,
}

impl<'batch> ImageSelection<'batch> {
    fn image(&self) -> &'batch super::ImageOwner<'batch> {
        let ImageOccurrence::Img(image) = &self.batch.discovery.occurrences[self.row.occurrence]
        else {
            unreachable!("owner rows are emitted only for img occurrences")
        };
        image
    }

    pub(crate) fn owner(&self) -> Id {
        self.image().element
    }

    pub(crate) fn alt_presence(&self) -> AltPresence {
        match self.image().alt {
            super::Authored::Missing => AltPresence::Missing,
            super::Authored::Empty => AltPresence::Empty,
            super::Authored::Present(_) => AltPresence::Nonempty,
        }
    }

    pub(crate) fn declaration(&self) -> DeclarationEvidence<'batch> {
        self.batch
            .declaration(self.row.occurrence)
            .expect("owner declaration")
    }

    pub(crate) fn outcome(&self) -> ImageSelectionOutcome<'batch> {
        self.row
            .winner
            .map_or(ImageSelectionOutcome::NoSupportedCandidate, |winner| {
                ImageSelectionOutcome::Selected(self.batch.selected(winner))
            })
    }

    pub(crate) fn fallback(&self) -> FallbackEvidence<'batch> {
        let (input, address) = match &self.image().fallback {
            ImgSrc::Missing => (FallbackInput::Missing, None),
            ImgSrc::Empty => (FallbackInput::Empty, None),
            ImgSrc::AsciiWhitespace(source) => (
                FallbackInput::AsciiWhitespace,
                Some((&source.address).into()),
            ),
            ImgSrc::Present(source) => (FallbackInput::Present, Some((&source.address).into())),
        };
        FallbackEvidence {
            input,
            disposition: self.row.fallback,
            address,
        }
    }

    pub(super) fn picture_order(&self) -> Option<usize> {
        self.image()
            .picture
            .as_ref()
            .map(|picture| picture.picture_order)
    }

    pub(crate) fn preceding_sources(
        &self,
    ) -> impl ExactSizeIterator<Item = PrecedingSource<'batch>> + 'batch {
        let batch = self.batch;
        let prefix = self.image().picture.as_ref().map_or(&[][..], |picture| {
            batch
                .discovery
                .checked_source_indices(picture)
                .expect("checked owner prefix")
        });
        let winner = self.row.winner.map(|winner| winner.candidate.occurrence);
        prefix.iter().map(move |&occurrence| {
            let eligibility = batch.source_decision(occurrence).expect("picture source");
            let precedence = if winner == Some(occurrence) {
                SourcePrecedence::Selected
            } else if matches!(eligibility.outcome, SourceOutcome::Unconsidered) {
                SourcePrecedence::Bypassed
            } else {
                SourcePrecedence::Rejected
            };
            PrecedingSource {
                declaration: batch.declaration(occurrence).expect("source declaration"),
                eligibility,
                precedence,
            }
        })
    }
}

pub(crate) struct FallbackEvidence<'batch> {
    pub(crate) input: FallbackInput,
    pub(crate) disposition: FallbackDecision,
    pub(crate) address: Option<SelectedAddress<'batch>>,
}

pub(crate) struct PrecedingSource<'batch> {
    // The global debug projection only writes each declaration once.
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "typed owner-relative picture evidence")
    )]
    pub(crate) declaration: DeclarationEvidence<'batch>,
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "typed owner-relative picture evidence")
    )]
    pub(crate) eligibility: SourceDecision,
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "typed owner-relative picture evidence")
    )]
    pub(crate) precedence: SourcePrecedence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourcePrecedence {
    Selected,
    Rejected,
    Bypassed,
}

pub(crate) struct UnissuedImageFetchJob<'batch> {
    document: ImageSelectionDocument<'batch>,
    owner: Id,
    source: SelectedSource,
    density: f64,
    address: &'batch ResourceAddress,
}

impl<'batch> UnissuedImageFetchJob<'batch> {
    // The redacted projection counts jobs. Typed issuance inputs are for AK4.
    pub(crate) fn document(&self) -> ImageSelectionDocument<'batch> {
        self.document
    }

    pub(crate) fn owner(&self) -> Id {
        self.owner
    }

    pub(crate) fn source(&self) -> SelectedSource {
        self.source
    }

    pub(crate) fn density(&self) -> f64 {
        self.density
    }

    pub(crate) fn address(&self) -> &'batch ResourceAddress {
        self.address
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FallbackInput {
    Missing,
    Empty,
    AsciiWhitespace,
    Present,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FallbackDecision {
    Unconsidered,
    Missing,
    Empty,
    SuppressedByExplicitOne,
    Selected,
    DuplicateDensity,
    DensityRejected,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CandidateDecision {
    Unconsidered,
    Separator,
    Malformed,
    WidthDeferred,
    Selected,
    DuplicateDensity,
    DensityRejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MediaEligibility {
    Missing,
    Empty,
    AsciiWhitespace,
    Deferred,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MimeEligibility {
    Missing,
    Empty,
    Invalid,
    Png,
    Jpeg,
    Unsupported,
    ParametersDeferred,
}

#[derive(Clone, Copy)]
pub(crate) enum SourceOutcome {
    Unconsidered,
    NoSupportedCandidate,
    MediaDeferred,
    MimeIneligible,
    Eligible(Winner),
}

#[derive(Clone, Copy)]
pub(crate) struct SourceDecision {
    pub(crate) media: Option<MediaEligibility>,
    pub(crate) mime: Option<MimeEligibility>,
    pub(crate) outcome: SourceOutcome,
}

impl SourceDecision {
    const UNCONSIDERED: Self = Self {
        media: None,
        mime: None,
        outcome: SourceOutcome::Unconsidered,
    };
}

#[derive(Clone, Copy)]
struct CandidateRef {
    occurrence: usize,
    entry: Option<usize>,
}

#[derive(Clone, Copy)]
pub(crate) struct Winner {
    candidate: CandidateRef,
    density: f64,
}

struct OwnerDecision {
    occurrence: usize,
    winner: Option<Winner>,
    fallback: FallbackDecision,
}

struct Rank {
    density: f64,
    // Responsive entries sort in inventory order. Fallback follows every entry.
    entry: Option<usize>,
}

#[derive(Default)]
pub(super) struct SelectionCounts {
    pub(super) source_evaluations: usize,
    pub(super) entry_visits: usize,
    pub(super) fallback_inspections: usize,
    pub(super) ranked: usize,
    pub(super) rank_visits: usize,
    pub(super) attribute_bytes: usize,
}

const _: () = {
    assert!(size_of::<SourceDecision>() <= 48);
    assert!(size_of::<OwnerDecision>() <= 64);
    assert!(size_of::<Option<usize>>() <= 16);
    assert!(size_of::<CandidateDecision>() == 1);
    assert!(size_of::<usize>() <= 8);
    assert!(size_of::<Rank>() <= 24);
};

pub(crate) struct DeclarationEvidence<'batch> {
    occurrence: usize,
    element: Id,
    pub(super) responsive: &'batch super::ResponsiveAttributes<'batch>,
    entries: &'batch [SrcsetEntry<'batch>],
    decisions: &'batch [CandidateDecision],
}

impl<'dom> super::Authored<'dom> {
    fn value(&self) -> Option<&'dom str> {
        match self {
            Self::Missing => None,
            Self::Empty => Some(""),
            Self::Present(value) => Some(*value),
        }
    }
}

impl<'batch> DeclarationEvidence<'batch> {
    pub(crate) fn occurrence(&self) -> usize {
        self.occurrence
    }

    pub(crate) fn element(&self) -> Id {
        self.element
    }

    pub(crate) fn dimensions(&self) -> (Option<&'batch str>, Option<&'batch str>) {
        (
            self.responsive.width.value(),
            self.responsive.height.value(),
        )
    }

    pub(crate) fn sizes(&self) -> DeferredSizes<'batch> {
        match self.responsive.sizes {
            DeferredAttribute::Missing => DeferredSizes::Missing,
            DeferredAttribute::DeferredEmpty => DeferredSizes::Empty,
            DeferredAttribute::DeferredPresent(value) => DeferredSizes::Present(value),
        }
    }

    pub(crate) fn entries(&self) -> impl ExactSizeIterator<Item = EntryEvidence<'batch>> + 'batch {
        self.entries.iter().zip(self.decisions).enumerate().map(
            |(position, (entry, &disposition))| {
                let syntax = match entry {
                    SrcsetEntry::UnexpectedSeparator => EntrySyntax::Separator,
                    SrcsetEntry::Candidate {
                        ordinal,
                        input,
                        outcome,
                    } => EntrySyntax::Candidate {
                        ordinal: *ordinal,
                        notices: SyntaxNotices {
                            multiple_trailing_commas: input.notices.multiple_trailing_commas,
                            future_compat_height_count: input.notices.future_compat_height_count,
                        },
                        outcome: match outcome {
                            CandidateOutcome::Malformed(reason) => {
                                CandidateFacts::Malformed((*reason).into())
                            }
                            CandidateOutcome::Parsed {
                                descriptor,
                                address,
                            } => CandidateFacts::Parsed {
                                descriptor: match descriptor {
                                    ImageDescriptor::Omitted => DescriptorFact::Omitted,
                                    ImageDescriptor::Density(value) => {
                                        DescriptorFact::Density(*value)
                                    }
                                    ImageDescriptor::WidthDeferred(_) => {
                                        DescriptorFact::WidthDeferred
                                    }
                                },
                                address: address.into(),
                            },
                        },
                    },
                };
                EntryEvidence {
                    position,
                    disposition,
                    syntax,
                }
            },
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeferredSizes<'batch> {
    Missing,
    Empty,
    Present(&'batch str),
}

pub(crate) struct EntryEvidence<'batch> {
    #[cfg_attr(
        not(test),
        allow(
            dead_code,
            reason = "entry position is distinct from authored candidate ordinal"
        )
    )]
    pub(crate) position: usize,
    pub(crate) disposition: CandidateDecision,
    pub(crate) syntax: EntrySyntax<'batch>,
}

pub(crate) enum EntrySyntax<'batch> {
    Separator,
    Candidate {
        ordinal: usize,
        notices: SyntaxNotices,
        outcome: CandidateFacts<'batch>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SyntaxNotices {
    pub(crate) multiple_trailing_commas: bool,
    pub(crate) future_compat_height_count: usize,
}

pub(crate) enum CandidateFacts<'batch> {
    Malformed(MalformedReason),
    Parsed {
        descriptor: DescriptorFact,
        address: SelectedAddress<'batch>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum DescriptorFact {
    Omitted,
    Density(f64),
    WidthDeferred,
}

/// Exact projection of AK2's parser-local errors at the typed observation boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MalformedReason {
    UnsupportedDescriptor,
    InvalidDensitySyntax,
    DensityOutOfRange,
    NegativeDensity,
    InvalidWidth,
    InvalidHeight,
    ConflictingDescriptors,
    HeightWithoutWidth,
}

impl From<CandidateSyntaxError> for MalformedReason {
    fn from(reason: CandidateSyntaxError) -> Self {
        match reason {
            CandidateSyntaxError::UnsupportedDescriptor => Self::UnsupportedDescriptor,
            CandidateSyntaxError::InvalidDensitySyntax => Self::InvalidDensitySyntax,
            CandidateSyntaxError::DensityOutOfRange => Self::DensityOutOfRange,
            CandidateSyntaxError::NegativeDensity => Self::NegativeDensity,
            CandidateSyntaxError::InvalidWidth => Self::InvalidWidth,
            CandidateSyntaxError::InvalidHeight => Self::InvalidHeight,
            CandidateSyntaxError::ConflictingDescriptors => Self::ConflictingDescriptors,
            CandidateSyntaxError::HeightWithoutWidth => Self::HeightWithoutWidth,
        }
    }
}

pub(crate) struct ImageSelectionBatch<'tab> {
    document: ImageSelectionDocument<'tab>,
    discovery: ImageDiscovery<'tab>,
    owners: Vec<OwnerDecision>,
    sources: Vec<SourceDecision>,
    entries: Vec<CandidateDecision>,
    job_rows: Vec<usize>,
    pub(super) counts: SelectionCounts,
}

impl<'tab> ImageSelectionBatch<'tab> {
    pub(crate) fn take_media(&mut self) -> super::media::Inventory<'tab> {
        std::mem::take(&mut self.discovery.media)
    }

    pub(crate) fn document(&self) -> ImageSelectionDocument<'_> {
        self.document
    }

    pub(crate) fn source_decision(&self, occurrence: usize) -> Option<SourceDecision> {
        match self.discovery.occurrences.get(occurrence)? {
            ImageOccurrence::PictureSource(_) => self.sources.get(occurrence).copied(),
            ImageOccurrence::Img(_) => None,
        }
    }

    pub(crate) fn declaration(&self, occurrence: usize) -> Option<DeclarationEvidence<'_>> {
        let record = self.discovery.occurrences.get(occurrence)?;
        let responsive = record.responsive();
        Some(DeclarationEvidence {
            occurrence,
            element: record.element(),
            responsive,
            entries: self.discovery.entries(responsive),
            decisions: &self.entries[responsive.entries.clone()],
        })
    }

    pub(crate) fn declarations(
        &self,
    ) -> impl ExactSizeIterator<Item = DeclarationEvidence<'_>> + '_ {
        (0..self.discovery.occurrences.len())
            .map(|index| self.declaration(index).expect("inventory declaration"))
    }

    pub(super) fn source_position(&self, index: usize) -> Option<(usize, usize)> {
        let ImageOccurrence::PictureSource(source) = self.discovery.occurrences.get(index)? else {
            return None;
        };
        Some((source.picture_order, source.source_order))
    }

    pub(super) fn projection_totals(&self) -> (usize, usize) {
        (
            self.discovery.occurrences.len() + self.discovery.srcset_entries.len(),
            self.discovery.counts[Limit::SyntaxDiagnostics as usize]
                + self.discovery.counts[Limit::AhDiagnostics as usize],
        )
    }

    pub(crate) fn selections(&self) -> impl ExactSizeIterator<Item = ImageSelection<'_>> + '_ {
        self.owners
            .iter()
            .map(|row| ImageSelection { batch: self, row })
    }

    pub(crate) fn jobs(&self) -> impl ExactSizeIterator<Item = UnissuedImageFetchJob<'_>> + '_ {
        self.job_rows.iter().map(|&index| {
            let row = &self.owners[index];
            let selected = self.selected(row.winner.expect("jobs have a winner"));
            let SelectedAddress::Resolved { address, .. } = selected.address else {
                unreachable!("jobs require a resolved address")
            };
            UnissuedImageFetchJob {
                document: self.document(),
                owner: self.discovery.occurrences[row.occurrence].element(),
                source: selected.source,
                density: selected.density,
                address,
            }
        })
    }

    fn selected(&self, winner: Winner) -> SelectedImage<'_> {
        let CandidateRef { occurrence, entry } = winner.candidate;
        let record = &self.discovery.occurrences[occurrence];
        let (kind, candidate_ordinal) = match entry {
            None => (ImageSourceKind::ImgSrc, None),
            Some(index) => {
                let SrcsetEntry::Candidate { ordinal, .. } = self.discovery.srcset_entries[index]
                else {
                    unreachable!("only a candidate can win")
                };
                let kind = match record {
                    ImageOccurrence::Img(_) => ImageSourceKind::ImgSrcset,
                    ImageOccurrence::PictureSource(_) => ImageSourceKind::PictureSource,
                };
                (kind, Some(ordinal))
            }
        };
        let token = match entry {
            Some(index) => {
                let SrcsetEntry::Candidate { input, .. } = &self.discovery.srcset_entries[index]
                else {
                    unreachable!("validated responsive winner")
                };
                input.url_token
            }
            None => {
                let ImageOccurrence::Img(owner) = record else {
                    unreachable!("fallback owner")
                };
                match &owner.fallback {
                    ImgSrc::AsciiWhitespace(src) | ImgSrc::Present(src) => src.input,
                    _ => unreachable!("validated fallback winner"),
                }
            }
        };
        SelectedImage {
            token,
            source: SelectedSource {
                kind,
                element: record.element(),
                occurrence,
                candidate_ordinal,
            },
            density: winner.density,
            address: candidate_address(&self.discovery, winner.candidate)
                .expect("validated winner")
                .into(),
        }
    }
}

fn candidate_address<'a>(
    inventory: &'a ImageDiscovery<'_>,
    candidate: CandidateRef,
) -> Option<&'a ImageAddress> {
    if let Some(entry) = candidate.entry {
        let SrcsetEntry::Candidate {
            outcome: CandidateOutcome::Parsed { address, .. },
            ..
        } = inventory.srcset_entries.get(entry)?
        else {
            return None;
        };
        return Some(address);
    }
    let ImageOccurrence::Img(owner) = inventory.occurrences.get(candidate.occurrence)? else {
        return None;
    };
    match &owner.fallback {
        ImgSrc::AsciiWhitespace(source) | ImgSrc::Present(source) => Some(&source.address),
        ImgSrc::Missing | ImgSrc::Empty => None,
    }
}

fn admit(
    dimension: SelectionLimit,
    maximum: usize,
    amount: usize,
) -> Result<(), ImageSelectionError> {
    if amount > maximum {
        return Err(ImageSelectionError::LimitExceeded { dimension, maximum });
    }
    Ok(())
}

fn charge(
    dimension: SelectionLimit,
    maximum: usize,
    total: &mut usize,
    amount: usize,
) -> Result<(), ImageSelectionError> {
    let next = total
        .checked_add(amount)
        .ok_or(ImageSelectionError::ArithmeticOverflow(dimension))?;
    admit(dimension, maximum, next)?;
    *total = next;
    Ok(())
}

fn charge_payload<T>(
    dimension: SelectionLimit,
    max: usize,
    bytes: &mut usize,
    count: usize,
) -> Result<(), ImageSelectionError> {
    let amount = size_of::<T>()
        .checked_mul(count)
        .ok_or(ImageSelectionError::ArithmeticOverflow(dimension))?;
    charge(dimension, max, bytes, amount)
}

fn reserve<T>(
    count: usize,
    storage: SelectionStorage,
    _limits: &SelectionLimits,
) -> Result<Vec<T>, ImageSelectionError> {
    #[cfg(test)]
    if _limits.fail_reservation == Some(storage) {
        return Err(ImageSelectionError::ReservationFailed { storage });
    }
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(count)
        .map_err(|_| ImageSelectionError::ReservationFailed { storage })?;
    Ok(buffer)
}

pub(crate) fn select_images<'tab>(
    tab: &'tab Tab,
    limits: &SelectionLimits,
) -> Result<Option<ImageSelectionBatch<'tab>>, ImageSelectionError> {
    let Some(inputs) = tab.admitted_image_inputs()? else {
        return Ok(None);
    };
    let document = ImageSelectionDocument {
        identity: inputs.identity(),
        addresses: inputs.addresses(),
    };
    select_document(inputs.document(), document, limits).map(Some)
}

fn select_document<'tab>(
    root: &'tab Node,
    document: ImageSelectionDocument<'tab>,
    limits: &SelectionLimits,
) -> Result<ImageSelectionBatch<'tab>, ImageSelectionError> {
    let discovery = discover_html_images(
        root,
        document.addresses.active_base_url(),
        &ImageDiscoveryLimits::default(),
    )
    .map_err(ImageSelectionError::Discovery)?;
    select_inventory(discovery, document, limits)
}

fn select_inventory<'tab>(
    discovery: ImageDiscovery<'tab>,
    document: ImageSelectionDocument<'tab>,
    limits: &SelectionLimits,
) -> Result<ImageSelectionBatch<'tab>, ImageSelectionError> {
    use SelectionLimit as L;
    use SelectionStorage as S;
    let occurrences = discovery.occurrences.len();
    let groups = discovery.picture_sources.len();
    let entries = discovery.srcset_entries.len();
    let owners = discovery.counts[Limit::ImageOwners as usize];
    admit(L::Occurrences, limits.occurrences, occurrences)?;
    admit(L::Groups, limits.groups, groups)?;
    admit(L::Entries, limits.entries, entries)?;
    admit(L::Owners, limits.owners, owners)?;
    let job_capacity = owners.min(limits.jobs);
    let mut rank_capacity = 0;
    for record in &discovery.occurrences {
        let size = record.responsive().entries.len()
            + usize::from(matches!(record, ImageOccurrence::Img(_)));
        rank_capacity = rank_capacity.max(size);
    }
    rank_capacity = rank_capacity
        .min(limits.declaration_ranks)
        .min(limits.ranks);

    let mut bytes = 0;
    let batch = L::BatchBytes;
    charge_payload::<SourceDecision>(batch, limits.batch_bytes, &mut bytes, occurrences)?;
    charge_payload::<OwnerDecision>(batch, limits.batch_bytes, &mut bytes, owners)?;
    charge_payload::<CandidateDecision>(batch, limits.batch_bytes, &mut bytes, entries)?;
    charge_payload::<usize>(batch, limits.batch_bytes, &mut bytes, job_capacity)?;
    let peak = L::SelectionBytes;
    charge_payload::<Option<usize>>(peak, limits.selection_bytes, &mut bytes, groups)?;
    charge_payload::<Rank>(peak, limits.selection_bytes, &mut bytes, rank_capacity)?;

    let mut builder = SelectionBuilder {
        limits,
        entries: reserve(entries, S::Entries, limits)?,
        ranks: reserve(rank_capacity, S::Ranking, limits)?,
        counts: SelectionCounts::default(),
    };
    builder
        .entries
        .resize(entries, CandidateDecision::Unconsidered);
    let mut sources = reserve(occurrences, S::Sources, limits)?;
    sources.resize(occurrences, SourceDecision::UNCONSIDERED);
    let mut first_sources = reserve(groups, S::Groups, limits)?;
    for group in &discovery.picture_sources {
        let mut first = None;
        for (position, &index) in group.iter().enumerate() {
            let Some(ImageOccurrence::PictureSource(source)) = discovery.occurrences.get(index)
            else {
                return Err(ImageSelectionError::InventoryInconsistent);
            };
            if source.source_order != position {
                return Err(ImageSelectionError::InventoryInconsistent);
            }
            let decision = builder.source(&discovery, index, source)?;
            sources[index] = decision;
            if matches!(decision.outcome, SourceOutcome::Eligible(_)) {
                first = Some(position);
                break;
            }
        }
        first_sources.push(first);
    }

    let mut rows = reserve(owners, S::Owners, limits)?;
    let mut job_rows = reserve(job_capacity, S::Jobs, limits)?;
    for (occurrence, record) in discovery.occurrences.iter().enumerate() {
        let ImageOccurrence::Img(owner) = record else {
            continue;
        };
        if rows.len() == owners {
            return Err(ImageSelectionError::InventoryInconsistent);
        }
        let picture_winner = match &owner.picture {
            Some(picture) => {
                let prefix = discovery
                    .checked_source_indices(picture)
                    .ok_or(ImageSelectionError::InventoryInconsistent)?;
                match picture
                    .source_prefix
                    .as_ref()
                    .and_then(|p| first_sources.get(p.group))
                    .copied()
                    .flatten()
                {
                    Some(position) if position < prefix.len() => {
                        let index = prefix[position];
                        let Some(ImageOccurrence::PictureSource(source)) =
                            discovery.occurrences.get(index)
                        else {
                            return Err(ImageSelectionError::InventoryInconsistent);
                        };
                        let SourceOutcome::Eligible(winner) = sources[index].outcome else {
                            return Err(ImageSelectionError::InventoryInconsistent);
                        };
                        if source.picture != picture.element {
                            return Err(ImageSelectionError::InventoryInconsistent);
                        }
                        Some(winner)
                    }
                    _ => None,
                }
            }
            None => None,
        };

        let (winner, fallback) = if let Some(winner) = picture_winner {
            (Some(winner), FallbackDecision::Unconsidered)
        } else {
            builder.owner(&discovery, occurrence, owner)?
        };
        if let Some(winner) = winner {
            let address = candidate_address(&discovery, winner.candidate)
                .ok_or(ImageSelectionError::InventoryInconsistent)?;
            if matches!(
                address,
                ImageAddress::Resolved {
                    retrieval: ResourceCapability::Supported,
                    ..
                }
            ) {
                admit(L::Jobs, limits.jobs, job_rows.len() + 1)?;
                job_rows.push(rows.len());
            }
        }
        rows.push(OwnerDecision {
            occurrence,
            winner,
            fallback,
        });
    }
    if rows.len() != owners {
        return Err(ImageSelectionError::InventoryInconsistent);
    }
    let SelectionBuilder {
        entries,
        counts,
        ranks,
        ..
    } = builder;
    drop(ranks);
    drop(first_sources);
    Ok(ImageSelectionBatch {
        discovery,
        document,
        owners: rows,
        sources,
        entries,
        job_rows,
        counts,
    })
}

struct SelectionBuilder<'a> {
    limits: &'a SelectionLimits,
    entries: Vec<CandidateDecision>,
    ranks: Vec<Rank>,
    counts: SelectionCounts,
}

impl SelectionBuilder<'_> {
    /// Returns whether an explicit 1x exists before normalizing omitted descriptors.
    fn declaration(
        &mut self,
        discovery: &ImageDiscovery<'_>,
        range: std::ops::Range<usize>,
    ) -> Result<bool, ImageSelectionError> {
        self.ranks.clear();
        let items = discovery
            .srcset_entries
            .get(range.clone())
            .ok_or(ImageSelectionError::InventoryInconsistent)?;
        charge(
            SelectionLimit::Entries,
            self.limits.entries,
            &mut self.counts.entry_visits,
            items.len(),
        )?;
        let mut explicit_one = false;
        for (index, item) in range.zip(items) {
            self.entries[index] = match item {
                SrcsetEntry::UnexpectedSeparator => CandidateDecision::Separator,
                SrcsetEntry::Candidate {
                    outcome: CandidateOutcome::Malformed(_),
                    ..
                } => CandidateDecision::Malformed,
                SrcsetEntry::Candidate {
                    outcome: CandidateOutcome::Parsed { descriptor, .. },
                    ..
                } => {
                    let density = match descriptor {
                        ImageDescriptor::Omitted => 1.0,
                        ImageDescriptor::Density(density) => {
                            explicit_one |= *density == 1.0;
                            *density
                        }
                        ImageDescriptor::WidthDeferred(_) => {
                            self.entries[index] = CandidateDecision::WidthDeferred;
                            continue;
                        }
                    };
                    self.push_rank(Rank {
                        density,
                        entry: Some(index),
                    })?;
                    CandidateDecision::Unconsidered
                }
            };
        }
        Ok(explicit_one)
    }

    fn push_rank(&mut self, rank: Rank) -> Result<(), ImageSelectionError> {
        admit(
            SelectionLimit::DeclarationRanks,
            self.limits.declaration_ranks,
            self.ranks.len() + 1,
        )?;
        charge(
            SelectionLimit::AggregateRanks,
            self.limits.ranks,
            &mut self.counts.ranked,
            1,
        )?;
        self.ranks.push(rank);
        Ok(())
    }

    fn source(
        &mut self,
        discovery: &ImageDiscovery<'_>,
        index: usize,
        source: &super::PictureSource<'_>,
    ) -> Result<SourceDecision, ImageSelectionError> {
        charge(
            SelectionLimit::SourceEvaluations,
            self.limits.sources,
            &mut self.counts.source_evaluations,
            1,
        )?;
        self.declaration(discovery, source.responsive.entries.clone())?;
        let mut decision = SourceDecision::UNCONSIDERED;
        if self.ranks.is_empty() {
            decision.outcome = SourceOutcome::NoSupportedCandidate;
            return Ok(decision);
        }
        self.charge_attribute(&source.media)?;
        let media = media_eligibility(&source.media);
        decision.media = Some(media);
        if media == MediaEligibility::Deferred {
            decision.outcome = SourceOutcome::MediaDeferred;
            return Ok(decision);
        }
        self.charge_attribute(&source.mime_type)?;
        let mime = mime_eligibility(&source.mime_type);
        decision.mime = Some(mime);
        if !matches!(
            mime,
            MimeEligibility::Missing | MimeEligibility::Png | MimeEligibility::Jpeg
        ) {
            decision.outcome = SourceOutcome::MimeIneligible;
            return Ok(decision);
        }
        let (winner, _) = self.rank(index)?;
        decision.outcome = SourceOutcome::Eligible(winner.expect("supported set is nonempty"));
        Ok(decision)
    }

    fn charge_attribute(
        &mut self,
        attribute: &DeferredAttribute<'_>,
    ) -> Result<(), ImageSelectionError> {
        if let DeferredAttribute::DeferredPresent(value) = attribute {
            charge(
                SelectionLimit::AttributeBytes,
                self.limits.attribute_bytes,
                &mut self.counts.attribute_bytes,
                value.len(),
            )?;
        }
        Ok(())
    }

    fn owner(
        &mut self,
        discovery: &ImageDiscovery<'_>,
        index: usize,
        owner: &super::ImageOwner<'_>,
    ) -> Result<(Option<Winner>, FallbackDecision), ImageSelectionError> {
        let explicit_one = self.declaration(discovery, owner.responsive.entries.clone())?;
        charge(
            SelectionLimit::Fallbacks,
            self.limits.fallbacks,
            &mut self.counts.fallback_inspections,
            1,
        )?;
        let authored = match owner.fallback {
            ImgSrc::Missing => FallbackDecision::Missing,
            ImgSrc::Empty => FallbackDecision::Empty,
            ImgSrc::AsciiWhitespace(_) | ImgSrc::Present(_) if explicit_one => {
                FallbackDecision::SuppressedByExplicitOne
            }
            ImgSrc::AsciiWhitespace(_) | ImgSrc::Present(_) => {
                self.push_rank(Rank {
                    density: 1.0,
                    entry: None,
                })?;
                FallbackDecision::DensityRejected
            }
        };
        let (winner, fallback) = self.rank(index)?;
        Ok((winner, fallback.unwrap_or(authored)))
    }

    fn rank(
        &mut self,
        occurrence: usize,
    ) -> Result<(Option<Winner>, Option<FallbackDecision>), ImageSelectionError> {
        charge(
            SelectionLimit::AggregateRanks,
            self.limits.ranks,
            &mut self.counts.rank_visits,
            self.ranks.len(),
        )?;
        // AK2 provides finite nonnegative densities and canonical positive zero.
        self.ranks.sort_unstable_by_key(|rank| {
            (rank.density.to_bits(), rank.entry.unwrap_or(usize::MAX))
        });
        let mut previous = None;
        let mut winner = None::<&Rank>;
        let mut fallback = None;
        for rank in &self.ranks {
            let duplicate = previous == Some(rank.density);
            previous = Some(rank.density);
            if let Some(index) = rank.entry {
                self.entries[index] = if duplicate {
                    CandidateDecision::DuplicateDensity
                } else {
                    CandidateDecision::DensityRejected
                };
            } else {
                fallback = Some(if duplicate {
                    FallbackDecision::DuplicateDensity
                } else {
                    FallbackDecision::DensityRejected
                });
            }
            if !duplicate && winner.is_none_or(|current| current.density < DPR) {
                winner = Some(rank);
            }
        }
        let winner = winner.map(|rank| {
            if let Some(index) = rank.entry {
                self.entries[index] = CandidateDecision::Selected;
            } else {
                fallback = Some(FallbackDecision::Selected);
            }
            Winner {
                candidate: CandidateRef {
                    occurrence,
                    entry: rank.entry,
                },
                density: rank.density,
            }
        });
        Ok((winner, fallback))
    }
}

fn media_eligibility(media: &DeferredAttribute<'_>) -> MediaEligibility {
    match media {
        DeferredAttribute::Missing => MediaEligibility::Missing,
        DeferredAttribute::DeferredEmpty => MediaEligibility::Empty,
        DeferredAttribute::DeferredPresent(value) if value.bytes().all(ascii_whitespace) => {
            MediaEligibility::AsciiWhitespace
        }
        DeferredAttribute::DeferredPresent(_) => MediaEligibility::Deferred,
    }
}

pub(super) fn mime_eligibility(mime: &DeferredAttribute<'_>) -> MimeEligibility {
    let value = match mime {
        DeferredAttribute::Missing => return MimeEligibility::Missing,
        DeferredAttribute::DeferredEmpty => return MimeEligibility::Empty,
        DeferredAttribute::DeferredPresent(value) => value.trim_matches(http_whitespace),
    };
    let (essence, parameters) = value
        .split_once(';')
        .map_or((value, false), |(essence, _)| (essence, true));
    let Some((kind, subtype)) = essence.split_once('/') else {
        return MimeEligibility::Invalid;
    };
    let subtype = subtype.trim_end_matches(http_whitespace);
    if !http_token(kind) || !http_token(subtype) {
        return MimeEligibility::Invalid;
    }
    if parameters {
        return MimeEligibility::ParametersDeferred;
    }
    if kind.eq_ignore_ascii_case("image") {
        if subtype.eq_ignore_ascii_case("png") {
            return MimeEligibility::Png;
        }
        if subtype.eq_ignore_ascii_case("jpeg") {
            return MimeEligibility::Jpeg;
        }
    }
    MimeEligibility::Unsupported
}

fn http_whitespace(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\r' | ' ')
}

fn http_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^`_|~".contains(&byte))
}
