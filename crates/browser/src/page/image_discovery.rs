//! Passive image observations from one committed DOM and its authoritative AH base.

use addressing::{
    BrowserUrl, ResourceAddress, ResourceCapability, ResourceKind, ResourceOperation,
    UrlDiagnostic, UrlFailure, UrlParseOutcome,
};
use html::{AttributeNamespace, ElementNamespace, ElementNode, Node, internal::Id};
use std::ops::Range;

pub(crate) mod debug;
pub(crate) mod media;
pub(crate) mod selection;
mod srcset;
#[cfg(test)]
mod tests;

use srcset::{
    CandidateSyntaxError, ImageDescriptor, ParsedSrcsetEntry, SrcsetCursor, ascii_whitespace,
};

pub(crate) struct ImageDiscovery<'dom> {
    media: media::Inventory<'dom>,
    occurrences: Vec<ImageOccurrence<'dom>>,
    picture_sources: Vec<Vec<usize>>,
    srcset_entries: Vec<SrcsetEntry<'dom>>,
    counts: [usize; LIMIT_COUNT],
}

enum ImageOccurrence<'dom> {
    Img(ImageOwner<'dom>),
    PictureSource(PictureSource<'dom>),
}

struct ImageOwner<'dom> {
    element: Id,
    picture: Option<PictureAssociation>,
    fallback: ImgSrc<'dom>,
    responsive: ResponsiveAttributes<'dom>,
    alt: Authored<'dom>,
}

struct PictureSource<'dom> {
    element: Id,
    picture: Id,
    picture_order: usize,
    source_order: usize,
    responsive: ResponsiveAttributes<'dom>,
    media: DeferredAttribute<'dom>,
    mime_type: DeferredAttribute<'dom>,
}

struct PictureAssociation {
    element: Id,
    picture_order: usize,
    source_prefix: Option<SourcePrefix>,
}

struct SourcePrefix {
    group: usize,
    len: usize,
}

enum Authored<'dom> {
    Missing,
    Empty,
    Present(&'dom str),
}

impl<'dom> Authored<'dom> {
    fn new(value: Option<&'dom str>) -> Self {
        match value {
            None => Self::Missing,
            Some("") => Self::Empty,
            Some(value) => Self::Present(value),
        }
    }

    fn presence(&self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Empty => "empty",
            Self::Present(_) => "present",
        }
    }
}

enum DeferredAttribute<'dom> {
    Missing,
    DeferredEmpty,
    DeferredPresent(&'dom str),
}

impl<'dom> DeferredAttribute<'dom> {
    fn new(value: Option<&'dom str>) -> Self {
        match value {
            None => Self::Missing,
            Some("") => Self::DeferredEmpty,
            Some(value) => Self::DeferredPresent(value),
        }
    }

    fn authored(&self) -> Authored<'dom> {
        match self {
            Self::Missing => Authored::Missing,
            Self::DeferredEmpty => Authored::Empty,
            Self::DeferredPresent(value) => Authored::Present(value),
        }
    }
}

struct ResponsiveAttributes<'dom> {
    srcset: Authored<'dom>,
    entries: Range<usize>,
    sizes: DeferredAttribute<'dom>,
    width: Authored<'dom>,
    height: Authored<'dom>,
}

enum ImgSrc<'dom> {
    Missing,
    Empty,
    AsciiWhitespace(NonemptyImgSrc<'dom>),
    Present(NonemptyImgSrc<'dom>),
}

struct NonemptyImgSrc<'dom> {
    input: &'dom str,
    address: ImageAddress,
}

impl<'dom> NonemptyImgSrc<'dom> {
    fn classify(self) -> ImgSrc<'dom> {
        if self.input.bytes().all(ascii_whitespace) {
            ImgSrc::AsciiWhitespace(self)
        } else {
            ImgSrc::Present(self)
        }
    }
}

enum ImageAddress {
    Resolved {
        address: ResourceAddress,
        diagnostics: Vec<UrlDiagnostic>,
        retrieval: ResourceCapability,
    },
    Failed(UrlFailure),
}

impl ImageAddress {
    fn diagnostics(&self) -> &[UrlDiagnostic] {
        match self {
            Self::Resolved { diagnostics, .. } => diagnostics,
            Self::Failed(failure) => &failure.diagnostics,
        }
    }
}

enum SrcsetEntry<'dom> {
    UnexpectedSeparator,
    Candidate {
        ordinal: usize,
        input: CandidateInput<'dom>,
        outcome: CandidateOutcome<'dom>,
    },
}

struct CandidateInput<'dom> {
    url_token: &'dom str,
    notices: CandidateNotices,
}

#[derive(Default)]
struct CandidateNotices {
    multiple_trailing_commas: bool,
    future_compat_height_count: usize,
}

enum CandidateOutcome<'dom> {
    Parsed {
        descriptor: ImageDescriptor<'dom>,
        address: ImageAddress,
    },
    Malformed(CandidateSyntaxError),
}

impl ImageOccurrence<'_> {
    fn element(&self) -> Id {
        match self {
            Self::Img(owner) => owner.element,
            Self::PictureSource(source) => source.element,
        }
    }

    fn responsive(&self) -> &ResponsiveAttributes<'_> {
        match self {
            Self::Img(owner) => &owner.responsive,
            Self::PictureSource(source) => &source.responsive,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Limit {
    Nodes,
    Depth,
    PictureChildren,
    Attributes,
    AttributeBytes,
    TotalAttributeBytes,
    ParserBytes,
    ImageOwners,
    PictureSources,
    SourceAssociations,
    EntriesPerDeclaration,
    Entries,
    SyntaxDiagnostics,
    AhInputBytes,
    TotalAhInputBytes,
    AhResultBytes,
    TotalAhResultBytes,
    AhDiagnostics,
}

const LIMIT_COUNT: usize = Limit::AhDiagnostics as usize + 1;
const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;

#[derive(Clone)]
pub(crate) struct ImageDiscoveryLimits([usize; LIMIT_COUNT]);

impl Default for ImageDiscoveryLimits {
    fn default() -> Self {
        use Limit::*;

        let mut values = [0; LIMIT_COUNT];
        for (limit, maximum) in [
            (Nodes, 65_537),
            (Depth, 1024),
            (PictureChildren, 65_536),
            (Attributes, 262_144),
            (AttributeBytes, 16 * KIB),
            (TotalAttributeBytes, 10 * MIB),
            (ParserBytes, 4 * MIB),
            (ImageOwners, 4096),
            (PictureSources, 4096),
            (SourceAssociations, 65_536),
            (EntriesPerDeclaration, 1024),
            (Entries, 16_384),
            (SyntaxDiagnostics, 16_384),
            (AhInputBytes, 64 * KIB),
            (TotalAhInputBytes, 10 * MIB),
            (AhResultBytes, 192 * KIB),
            (TotalAhResultBytes, 16 * MIB),
            (AhDiagnostics, 65_536),
        ] {
            values[limit as usize] = maximum;
        }
        Self(values)
    }
}

impl ImageDiscoveryLimits {
    fn maximum(&self, dimension: Limit) -> usize {
        self.0[dimension as usize]
    }

    fn admit(
        &self,
        dimension: Limit,
        current: usize,
        amount: usize,
    ) -> Result<usize, ImageDiscoveryError> {
        let total = current
            .checked_add(amount)
            .ok_or(ImageDiscoveryError::ArithmeticOverflow(dimension))?;
        let maximum = self.maximum(dimension);
        if total > maximum {
            return Err(ImageDiscoveryError::LimitExceeded { dimension, maximum });
        }
        Ok(total)
    }

    #[cfg(test)]
    pub(crate) fn for_test_without_node_budget() -> Self {
        let mut limits = Self::default();
        limits.0[Limit::Nodes as usize] = 0;
        limits
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Storage {
    Frames,
    Occurrences,
    PictureGroups,
    SourceIndices,
    Entries,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageDiscoveryError {
    CommittedStateInconsistent,
    IdentityInconsistent,
    LimitExceeded { dimension: Limit, maximum: usize },
    ArithmeticOverflow(Limit),
    ReservationFailed(Storage),
}

impl<'dom> ImageDiscovery<'dom> {
    fn new() -> Self {
        Self {
            media: Default::default(),
            occurrences: Vec::new(),
            picture_sources: Vec::new(),
            srcset_entries: Vec::new(),
            counts: [0; LIMIT_COUNT],
        }
    }

    fn checked_source_indices(&self, association: &PictureAssociation) -> Option<&[usize]> {
        let Some(prefix) = &association.source_prefix else {
            return Some(&[]);
        };
        self.picture_sources.get(prefix.group)?.get(..prefix.len)
    }

    fn entries(&self, responsive: &ResponsiveAttributes<'_>) -> &[SrcsetEntry<'dom>] {
        &self.srcset_entries[responsive.entries.clone()]
    }

    #[cfg(test)]
    pub(crate) fn fallback_addresses(
        &self,
    ) -> impl Iterator<Item = (Id, Option<&ResourceAddress>)> {
        self.occurrences.iter().filter_map(|record| {
            let ImageOccurrence::Img(owner) = record else {
                return None;
            };
            let address = match &owner.fallback {
                ImgSrc::AsciiWhitespace(source) | ImgSrc::Present(source) => {
                    match &source.address {
                        ImageAddress::Resolved { address, .. } => Some(address),
                        ImageAddress::Failed(_) => None,
                    }
                }
                ImgSrc::Missing | ImgSrc::Empty => None,
            };
            Some((owner.element, address))
        })
    }

    #[cfg(test)]
    pub(crate) fn responsive_addresses(&self) -> impl Iterator<Item = &ResourceAddress> {
        self.srcset_entries.iter().filter_map(|entry| match entry {
            SrcsetEntry::Candidate {
                outcome:
                    CandidateOutcome::Parsed {
                        address: ImageAddress::Resolved { address, .. },
                        ..
                    },
                ..
            } => Some(address),
            _ => None,
        })
    }
}

#[derive(Default)]
struct Attributes<'dom> {
    src: Option<&'dom str>,
    srcset: Option<&'dom str>,
    sizes: Option<&'dom str>,
    width: Option<&'dom str>,
    height: Option<&'dom str>,
    alt: Option<&'dom str>,
    media: Option<&'dom str>,
    mime_type: Option<&'dom str>,
}

struct PictureFrame {
    element: Id,
    order: usize,
    last_img_child: usize,
    source_group: Option<usize>,
}

struct Frame<'dom> {
    children: &'dom [Node],
    next_child: usize,
    picture: Option<PictureFrame>,
    media: Option<usize>,
}

struct Collector<'dom, 'policy> {
    active_base: &'dom BrowserUrl,
    limits: &'policy ImageDiscoveryLimits,
    inventory: ImageDiscovery<'dom>,
}

pub(crate) fn discover_html_images<'dom>(
    document: &'dom Node,
    active_base: &'dom BrowserUrl,
    limits: &ImageDiscoveryLimits,
) -> Result<ImageDiscovery<'dom>, ImageDiscoveryError> {
    let Node::Document { id, children, .. } = document else {
        return Err(ImageDiscoveryError::CommittedStateInconsistent);
    };
    check_identity(*id)?;

    let mut collector = Collector {
        active_base,
        limits,
        inventory: ImageDiscovery::new(),
    };
    collector.charge(Limit::Nodes, 1)?;
    let mut pending = media::Pending::default();
    let mut frames = Vec::new();
    reserve_one(&mut frames, collector.maximum_frames()?, Storage::Frames)?;
    frames.push(Frame {
        children,
        next_child: 0,
        picture: None,
        media: None,
    });
    while let Some(depth) = frames.len().checked_sub(1) {
        let parent = &mut frames[depth];
        let index = parent.next_child;
        let Some(node) = parent.children.get(index) else {
            frames.pop();
            continue;
        };
        parent.next_child += 1;
        collector.limits.admit(Limit::Depth, depth, 1)?;
        let order = collector.charge(Limit::Nodes, 1)? - 1;
        let Node::Element { element } = node else {
            continue;
        };

        let media = pending.observe(
            element,
            parent.media,
            collector.inventory.counts[Limit::ImageOwners as usize],
        );
        if element.expanded_name().is(ElementNamespace::Html, "img") {
            collector.record_img(element, parent.picture.as_ref())?;
        } else if element.expanded_name().is(ElementNamespace::Html, "source")
            && let Some(picture) = parent.picture.as_mut()
            && index < picture.last_img_child
        {
            collector.record_source(element, picture)?;
        }

        let children = element.children();
        if !children.is_empty() {
            let picture = if element
                .expanded_name()
                .is(ElementNamespace::Html, "picture")
            {
                collector.picture_frame(element, order)?
            } else {
                None
            };
            reserve_one(&mut frames, collector.maximum_frames()?, Storage::Frames)?;
            frames.push(Frame {
                children,
                next_child: 0,
                picture,
                media,
            });
        }
    }
    // Spend only the balance after AK2. Its projection counts stay image-only.
    let counts = collector.inventory.counts;
    let media = pending.resolve(&mut collector);
    collector.inventory.counts = counts;
    collector.inventory.media = media;
    Ok(collector.inventory)
}

impl<'dom> Collector<'dom, '_> {
    fn maximum_frames(&self) -> Result<usize, ImageDiscoveryError> {
        self.limits
            .maximum(Limit::Depth)
            .checked_add(1)
            .ok_or(ImageDiscoveryError::ArithmeticOverflow(Limit::Depth))
    }

    fn charge(&mut self, dimension: Limit, amount: usize) -> Result<usize, ImageDiscoveryError> {
        let count = &mut self.inventory.counts[dimension as usize];
        *count = self.limits.admit(dimension, *count, amount)?;
        Ok(*count)
    }

    fn picture_frame(
        &mut self,
        element: &ElementNode,
        order: usize,
    ) -> Result<Option<PictureFrame>, ImageDiscoveryError> {
        let children = element.children();
        // Precharge the whole inspected slice even if the reverse search ends early.
        self.charge(Limit::PictureChildren, children.len())?;
        let last_img_child = children.iter().rposition(|child| {
            matches!(child, Node::Element { element } if element.expanded_name().is(ElementNamespace::Html, "img"))
        });
        let Some(last_img_child) = last_img_child else {
            return Ok(None);
        };
        check_identity(element.id())?;
        Ok(Some(PictureFrame {
            element: element.id(),
            order,
            last_img_child,
            source_group: None,
        }))
    }

    fn record_img(
        &mut self,
        element: &'dom ElementNode,
        picture: Option<&PictureFrame>,
    ) -> Result<(), ImageDiscoveryError> {
        self.charge(Limit::ImageOwners, 1)?;
        let picture = picture
            .map(|frame| self.capture_prefix(frame))
            .transpose()?;
        let attributes = self.attributes(element, true)?;
        let fallback = match attributes.src {
            None => ImgSrc::Missing,
            Some("") => ImgSrc::Empty,
            Some(input) => NonemptyImgSrc {
                input,
                address: self.resolve(input)?,
            }
            .classify(),
        };
        let responsive = self.responsive(&attributes)?;
        self.push_occurrence(ImageOccurrence::Img(ImageOwner {
            element: element.id(),
            picture,
            fallback,
            responsive,
            alt: Authored::new(attributes.alt),
        }))
    }

    fn capture_prefix(
        &mut self,
        frame: &PictureFrame,
    ) -> Result<PictureAssociation, ImageDiscoveryError> {
        let source_prefix = if let Some(group) = frame.source_group {
            let sources = self
                .inventory
                .picture_sources
                .get(group)
                .ok_or(ImageDiscoveryError::IdentityInconsistent)?;
            Some(SourcePrefix {
                group,
                len: sources.len(),
            })
        } else {
            None
        };
        let association = PictureAssociation {
            element: frame.element,
            picture_order: frame.order,
            source_prefix,
        };
        let sources = self
            .inventory
            .checked_source_indices(&association)
            .ok_or(ImageDiscoveryError::IdentityInconsistent)?;
        if let Some(&last) = sources.last()
            && !matches!(self.inventory.occurrences.get(last), Some(ImageOccurrence::PictureSource(source))
                if source.picture == association.element)
        {
            return Err(ImageDiscoveryError::IdentityInconsistent);
        }
        self.charge(Limit::SourceAssociations, sources.len())?;
        Ok(association)
    }

    fn record_source(
        &mut self,
        element: &'dom ElementNode,
        picture: &mut PictureFrame,
    ) -> Result<(), ImageDiscoveryError> {
        self.charge(Limit::PictureSources, 1)?;
        let attributes = self.attributes(element, false)?;
        let responsive = self.responsive(&attributes)?;
        let group = match picture.source_group {
            Some(group) => group,
            None => {
                reserve_one(
                    &mut self.inventory.picture_sources,
                    self.limits.maximum(Limit::PictureSources),
                    Storage::PictureGroups,
                )?;
                let group = self.inventory.picture_sources.len();
                self.inventory.picture_sources.push(Vec::new());
                picture.source_group = Some(group);
                group
            }
        };
        let sources = &mut self.inventory.picture_sources[group];
        reserve_one(
            sources,
            self.limits.maximum(Limit::PictureSources),
            Storage::SourceIndices,
        )?;
        let source_order = sources.len();
        sources.push(self.inventory.occurrences.len());
        self.push_occurrence(ImageOccurrence::PictureSource(PictureSource {
            element: element.id(),
            picture: picture.element,
            picture_order: picture.order,
            source_order,
            responsive,
            media: DeferredAttribute::new(attributes.media),
            mime_type: DeferredAttribute::new(attributes.mime_type),
        }))
    }

    fn push_occurrence(
        &mut self,
        occurrence: ImageOccurrence<'dom>,
    ) -> Result<(), ImageDiscoveryError> {
        check_identity(occurrence.element())?;
        let maximum = self
            .limits
            .maximum(Limit::ImageOwners)
            .checked_add(self.limits.maximum(Limit::PictureSources))
            .ok_or(ImageDiscoveryError::ArithmeticOverflow(Limit::ImageOwners))?;
        reserve_one(
            &mut self.inventory.occurrences,
            maximum,
            Storage::Occurrences,
        )?;
        self.inventory.occurrences.push(occurrence);
        Ok(())
    }

    fn attributes(
        &mut self,
        element: &'dom ElementNode,
        img: bool,
    ) -> Result<Attributes<'dom>, ImageDiscoveryError> {
        let mut attributes = Attributes::default();
        self.charge(Limit::Attributes, element.attributes().len())?;
        for attribute in element.attributes() {
            if attribute.name().namespace() != AttributeNamespace::None {
                continue;
            }
            // Parser-created unqualified HTML attribute names are canonical.
            let slot = match attribute.name().local_name() {
                "src" if img => &mut attributes.src,
                "alt" if img => &mut attributes.alt,
                "srcset" => &mut attributes.srcset,
                "sizes" => &mut attributes.sizes,
                "width" => &mut attributes.width,
                "height" => &mut attributes.height,
                "media" if !img => &mut attributes.media,
                "type" if !img => &mut attributes.mime_type,
                _ => continue,
            };
            let value = attribute.value();
            self.limits.admit(Limit::AttributeBytes, 0, value.len())?;
            self.charge(Limit::TotalAttributeBytes, value.len())?;
            slot.get_or_insert(value);
        }
        Ok(attributes)
    }

    fn responsive(
        &mut self,
        attributes: &Attributes<'dom>,
    ) -> Result<ResponsiveAttributes<'dom>, ImageDiscoveryError> {
        let srcset = Authored::new(attributes.srcset);
        let start = self.inventory.srcset_entries.len();
        if let Authored::Present(input) = srcset {
            self.charge(Limit::ParserBytes, input.len())?;
            let mut cursor = SrcsetCursor::new(input);
            let mut candidates = 0;
            while let Some(parsed) = cursor.next_entry() {
                self.limits.admit(
                    Limit::EntriesPerDeclaration,
                    self.inventory.srcset_entries.len() - start,
                    1,
                )?;
                self.charge(Limit::Entries, 1)?;
                reserve_one(
                    &mut self.inventory.srcset_entries,
                    self.limits.maximum(Limit::Entries),
                    Storage::Entries,
                )?;
                let entry = match parsed {
                    ParsedSrcsetEntry::UnexpectedSeparator => {
                        self.charge(Limit::SyntaxDiagnostics, 1)?;
                        SrcsetEntry::UnexpectedSeparator
                    }
                    ParsedSrcsetEntry::Candidate { input, descriptor } => {
                        self.charge(
                            Limit::SyntaxDiagnostics,
                            input.notices.future_compat_height_count,
                        )?;
                        self.charge(
                            Limit::SyntaxDiagnostics,
                            usize::from(input.notices.multiple_trailing_commas),
                        )?;
                        let outcome = match descriptor {
                            Ok(descriptor) => CandidateOutcome::Parsed {
                                descriptor,
                                address: self.resolve(input.url_token)?,
                            },
                            Err(error) => {
                                self.charge(Limit::SyntaxDiagnostics, 1)?;
                                CandidateOutcome::Malformed(error)
                            }
                        };
                        let ordinal = candidates;
                        // Each candidate is also an admitted declaration entry.
                        candidates += 1;
                        SrcsetEntry::Candidate {
                            ordinal,
                            input,
                            outcome,
                        }
                    }
                };
                self.inventory.srcset_entries.push(entry);
            }
        }
        Ok(ResponsiveAttributes {
            srcset,
            entries: start..self.inventory.srcset_entries.len(),
            sizes: DeferredAttribute::new(attributes.sizes),
            width: Authored::new(attributes.width),
            height: Authored::new(attributes.height),
        })
    }

    fn resolve(&mut self, input: &str) -> Result<ImageAddress, ImageDiscoveryError> {
        self.resolve_kind(input, ResourceKind::Image)
    }

    fn resolve_kind(
        &mut self,
        input: &str,
        kind: ResourceKind,
    ) -> Result<ImageAddress, ImageDiscoveryError> {
        let pair_bytes = self.limits.admit(
            Limit::AhInputBytes,
            input.len(),
            self.active_base.as_str().len(),
        )?;
        self.charge(Limit::TotalAhInputBytes, pair_bytes)?;
        self.retain_kind(self.active_base.resolve(input), kind)
    }

    #[cfg(test)]
    fn retain_address(
        &mut self,
        result: Result<UrlParseOutcome, UrlFailure>,
    ) -> Result<ImageAddress, ImageDiscoveryError> {
        self.retain_kind(result, ResourceKind::Image)
    }

    fn retain_kind(
        &mut self,
        result: Result<UrlParseOutcome, UrlFailure>,
        kind: ResourceKind,
    ) -> Result<ImageAddress, ImageDiscoveryError> {
        let (bytes, diagnostics) = match &result {
            Ok(outcome) => (outcome.url.as_str().len(), outcome.diagnostics.len()),
            Err(failure) => (
                failure.base.as_ref().map_or(0, |base| base.as_str().len()),
                failure.diagnostics.len(),
            ),
        };
        self.limits.admit(Limit::AhResultBytes, 0, bytes)?;
        self.charge(Limit::TotalAhResultBytes, bytes)?;
        self.charge(Limit::AhDiagnostics, diagnostics)?;
        Ok(match result {
            Ok(outcome) => {
                let address = ResourceAddress::new(outcome.url, kind);
                let retrieval = address.capability(ResourceOperation::Retrieval);
                ImageAddress::Resolved {
                    address,
                    diagnostics: outcome.diagnostics,
                    retrieval,
                }
            }
            Err(failure) => ImageAddress::Failed(failure),
        })
    }
}

fn check_identity(id: Id) -> Result<(), ImageDiscoveryError> {
    if id == Id::INVALID {
        return Err(ImageDiscoveryError::IdentityInconsistent);
    }
    Ok(())
}

fn reserve_one<T>(
    values: &mut Vec<T>,
    maximum: usize,
    storage: Storage,
) -> Result<(), ImageDiscoveryError> {
    let needed = values
        .len()
        .checked_add(1)
        .filter(|needed| *needed <= maximum)
        .ok_or(ImageDiscoveryError::ReservationFailed(storage))?;
    if needed > values.capacity() {
        let target = values
            .capacity()
            .checked_mul(2)
            .unwrap_or(maximum)
            .max(4)
            .max(needed)
            .min(maximum);
        values
            .try_reserve_exact(target - values.len())
            .map_err(|_| ImageDiscoveryError::ReservationFailed(storage))?;
    }
    Ok(())
}
