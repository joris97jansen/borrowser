//! An accepted publication owns attachments. The Fetch ledger owns operations.
use super::Tab;
use crate::page::image_discovery::media;
use crate::page::{
    ImageSourceBinding,
    image_discovery::selection::{
        AltPresence, FallbackInput, ImageSelectionError, ImageSelectionOutcome, ImageSourceKind,
        OCCURRENCES, SelectedAddress, SelectedImage, SelectedSource,
    },
};
use crate::resources::{
    ImageId,
    acquisition::{CONTEXT_LIMIT, Failure, OPERATIONS, Preparation, PreparedOperations, URL_LIMIT},
};
use crate::tab::image_intrinsic::{AuthoredImageFacts, DimensionPair, DimensionSource};
use addressing::{BrowserUrl, ResourceCapability, UrlFailureKind};
use core_types::{DomHandle, DomVersion, RequestId, TabId};
use html::internal::Id;
use std::{collections::HashMap, sync::Arc};

pub(super) type Stamp = (TabId, RequestId, DomHandle, DomVersion);
pub(crate) const STORAGE: usize = 16 * 1024 * 1024;
pub(crate) const WORK: usize = 64 * 1024 * 1024;
const OWNERS: usize = 4096;
// Fixed owner proof payload is separate from the variable token and URL budget.
const _: () = assert!(std::mem::size_of::<AuthoredImageFacts>() <= 64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unissued {
    NoCandidate,
    PendingEnvironment,
    ResponsiveRefused(InventoryError),
    Address(UrlFailureKind),
    Capability(ResourceCapability),
    Whitespace,
    ResponsiveFile,
    PosterFile,
    Rejected(Failure),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InventoryError {
    Selection(ImageSelectionError),
    Unavailable,
    Storage,
    Work,
    Allocation,
    Epoch,
}

pub(crate) struct Attachment {
    pub(crate) owner: Id,
    pub(crate) authored: AuthoredImageFacts,
    own_facts: AuthoredImageFacts,
    pub(super) sensitive: bool,
    responsive_ready: bool,
    pub(crate) source: Option<SelectedSource>,
    pub(crate) density: f64,
    token: Arc<str>,
    url: Option<Arc<BrowserUrl>>,
    base: Arc<BrowserUrl>,
    accepted: Stamp,
    pub(crate) operation: Result<ImageId, Unissued>,
}
impl Attachment {
    fn fresh(
        owner: Id,
        owner_facts: OwnerFacts,
        winner: &SelectedImage<'_>,
        base: &Arc<BrowserUrl>,
        accepted: Stamp,
        operation: Result<ImageId, Unissued>,
    ) -> Self {
        let url = match winner.address() {
            SelectedAddress::Resolved { address, .. }
                if address.url().as_str().len() <= URL_LIMIT =>
            {
                Some(Arc::new(address.url().clone()))
            }
            _ => None,
        };
        Self {
            owner,
            authored: owner_facts.authored,
            own_facts: owner_facts.own,
            sensitive: owner_facts.sensitive,
            responsive_ready: owner_facts.responsive_ready,
            source: Some(winner.source()),
            density: winner.density(),
            token: Arc::from(winner.token()),
            url,
            base: base.clone(),
            accepted,
            operation,
        }
    }

    pub(super) fn uses_other_base(&self, current: Option<&BrowserUrl>) -> bool {
        Some(self.base.as_ref()) != current
    }

    pub(crate) fn presents(&self) -> bool {
        self.source.is_some_and(|s| {
            s.kind().presents() || (self.responsive_ready && s.kind().is_responsive())
        })
    }
    pub(super) fn needs_environment_reconciliation(&self) -> bool {
        self.sensitive
            || (!self.responsive_ready && self.source.is_some_and(|s| s.kind().is_responsive()))
    }

    pub(super) fn entitlement(&self) -> Option<(ImageId, bool, &str)> {
        Some((
            self.operation.ok()?,
            self.presents(),
            self.url.as_ref()?.as_str(),
        ))
    }

    pub(super) fn revoke(&mut self, failure: InventoryError) {
        self.authored = self.own_facts;
        self.source = None;
        self.density = 0.0;
        self.url = None;
        self.operation = Err(Unissued::ResponsiveRefused(failure));
        self.responsive_ready = false;
    }
}

#[derive(Default)]
pub(crate) struct Bindings {
    pub(crate) epoch: u64,
    pub(crate) stamp: Option<Stamp>,
    pub(crate) rows: Vec<Attachment>,
    pub(crate) media: media::Evidence,
    index: HashMap<Id, usize>,
    pub(crate) failure: Option<InventoryError>,
    pub(super) environment_refusal:
        Option<(Stamp, crate::rendering::environment::EnvironmentGeneration)>,
}
#[derive(Clone, Copy)]
pub(super) enum ReconcileCause {
    Dom,
    Environment,
}

#[derive(Clone, Copy)]
struct OwnerFacts {
    authored: AuthoredImageFacts,
    own: AuthoredImageFacts,
    sensitive: bool,
    responsive_ready: bool,
}

pub(super) struct Publication {
    pub(super) bindings: Bindings,
    pub(super) sources: HashMap<Id, ImageSourceBinding>,
    pub(super) operations: PreparedOperations,
    pub(super) fresh_responsive: bool,
}

// Keep new requests borrowed until all owners of live queued keys are known.
// Neither pass mutates the ledger or issues commands.
enum StagedRow<'a> {
    Bound(Attachment),
    New {
        owner: Id,
        owner_facts: OwnerFacts,
        winner: SelectedImage<'a>,
        input: Preparation<'a>,
    },
}

fn debit(
    remaining: &mut usize,
    amount: usize,
    reason: InventoryError,
) -> Result<(), InventoryError> {
    *remaining = remaining.checked_sub(amount).ok_or(reason)?;
    Ok(())
}

#[cfg(test)]
thread_local! {
    pub(crate) static REFUSE_STAGING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Bindings {
    pub(super) fn failed(epoch: u64, failure: InventoryError) -> Self {
        Self {
            epoch,
            failure: Some(failure),
            ..Default::default()
        }
    }
    pub(super) fn current(&self, tab: TabId, generation: RequestId) -> bool {
        self.stamp.is_some_and(|s| s.0 == tab && s.1 == generation)
    }
    pub(super) fn stage(
        tab: &Tab,
        epoch: u64,
        cause: ReconcileCause,
    ) -> Result<Publication, InventoryError> {
        use InventoryError::*;
        let mut batch = tab
            .plan_image_fetches()
            .map_err(Selection)?
            .ok_or(Unavailable)?;
        let mut inventory = batch.take_media();
        let stamp = batch.document().identity();
        let addresses = batch.document().addresses();
        let base = addresses.active_base_url();
        let count = batch.selections().len();
        if count > OWNERS || base.as_str().len() > CONTEXT_LIMIT {
            return Err(Storage);
        }
        if inventory.videos.len() > OWNERS - count {
            inventory.videos.clear();
            inventory.evidence.failure = Some(media::Refusal::Attachments);
            for row in &mut inventory.evidence.rows {
                row.attachment = None;
            }
        }
        let count = count + inventory.videos.len();
        #[cfg(test)]
        if REFUSE_STAGING.with(|flag| flag.get()) {
            return Err(Allocation);
        }
        // A picture declaration may feed thousands of owners. Scan each value
        // once, before expanding the declaration into fixed-size owner facts.
        let declarations = batch.declarations();
        let mut dimensions = Vec::new();
        if declarations.len() > OCCURRENCES {
            return Err(Storage);
        }
        dimensions
            .try_reserve_exact(declarations.len())
            .map_err(|_| Allocation)?;
        for declaration in declarations {
            dimensions.push(DimensionPair::parse(declaration.dimensions()));
        }
        let mut storage = STORAGE;
        let mut work = WORK;
        debit(&mut storage, base.as_str().len(), Storage)?;
        debit(&mut work, base.as_str().len(), Work)?;
        let base = Arc::new(base.clone());
        let mut next = Bindings {
            epoch,
            stamp: Some(stamp),
            media: inventory.evidence,
            ..Default::default()
        };
        let mut sources = HashMap::new();
        let mut operations = PreparedOperations::default();
        let mut staged = Vec::new();
        staged.try_reserve_exact(count).map_err(|_| Allocation)?;
        let mut staged_keys = HashMap::new();
        let mut bases = std::collections::HashSet::new();
        bases.try_reserve(count + 1).map_err(|_| Allocation)?;
        bases.insert(Arc::as_ptr(&base));
        next.rows.try_reserve_exact(count).map_err(|_| Allocation)?;
        next.index.try_reserve(count).map_err(|_| Allocation)?;
        sources.try_reserve(count).map_err(|_| Allocation)?;
        operations
            .retained
            .try_reserve(count.min(OPERATIONS))
            .map_err(|_| Allocation)?;
        operations
            .additions
            .try_reserve_exact(count.min(OPERATIONS))
            .map_err(|_| Allocation)?;
        staged_keys
            .try_reserve(count.min(OPERATIONS))
            .map_err(|_| Allocation)?;
        let mut jobs = batch.jobs();
        let old = &tab.image_bindings;
        let mut fresh_responsive = false;
        let responsive_ready = tab.page.image_environment().is_some();
        let same_inputs = matches!(cause, ReconcileCause::Environment) && old.stamp == Some(stamp);
        let mut images = batch.selections();
        let mut videos = inventory.videos.iter().peekable();
        let mut preceding = 0;
        for _ in 0..count {
            let (mut authored, outcome, whitespace, sensitive) =
                if let Some(video) = videos.next_if(|v| v.before == preceding) {
                    if next
                        .media
                        .rows
                        .get(video.occurrence)
                        .filter(|r| r.element == video.owner && r.role == media::Role::Video)
                        .and_then(|r| r.attachment)
                        != Some(staged.len())
                    {
                        return Err(Unavailable);
                    }
                    (
                        AuthoredImageFacts {
                            source: DimensionSource::Video,
                            element: video.owner,
                            occurrence: video.occurrence,
                            dimensions: DimensionPair::parse(video.dimensions),
                            alt: AltPresence::Missing,
                        },
                        SelectedImage::poster(video),
                        false,
                        false,
                    )
                } else {
                    let row = images.next().ok_or(Unavailable)?;
                    preceding += 1;
                    let img = row.declaration();
                    if img.element() != row.owner() {
                        return Err(Unavailable);
                    }
                    (
                        AuthoredImageFacts {
                            source: DimensionSource::Img,
                            element: row.owner(),
                            occurrence: img.occurrence(),
                            dimensions: *dimensions.get(img.occurrence()).ok_or(Unavailable)?,
                            alt: row.alt_presence(),
                        },
                        row.outcome(),
                        row.fallback().input == FallbackInput::AsciiWhitespace,
                        row.environment_sensitive(),
                    )
                };
            let own = authored;
            let owner = authored.element;
            if next.index.insert(owner, staged.len()).is_some() {
                return Err(Unavailable);
            }
            let ImageSelectionOutcome::Selected(winner) = outcome else {
                staged.push(StagedRow::Bound(Attachment {
                    owner,
                    authored,
                    own_facts: own,
                    sensitive,
                    responsive_ready,
                    source: None,
                    density: 0.,
                    token: Arc::from(""),
                    url: None,
                    base: base.clone(),
                    accepted: stamp,
                    operation: Err(
                        if matches!(outcome, ImageSelectionOutcome::PendingEnvironment) {
                            Unissued::PendingEnvironment
                        } else {
                            Unissued::NoCandidate
                        },
                    ),
                }));
                continue;
            };
            let source = winner.source();
            if source.kind() == ImageSourceKind::PictureSource {
                let occurrence = source.occurrence();
                let declaration = batch.declaration(occurrence).ok_or(Unavailable)?;
                if declaration.element() != source.element()
                    || batch.source_decision(occurrence).is_none()
                {
                    return Err(Unavailable);
                }
                let pair = *dimensions.get(occurrence).ok_or(Unavailable)?;
                if pair.has_attribute() {
                    authored.source = DimensionSource::Picture;
                    authored.element = source.element();
                    authored.occurrence = occurrence;
                    authored.dimensions = pair;
                }
            } else if source.element() != owner || source.occurrence() != authored.occurrence {
                return Err(Unavailable);
            }
            let token = winner.token();
            let density = winner.density();
            let (address, disposition) = match winner.address() {
                SelectedAddress::Failed(f) => (None, Some(Unissued::Address(f.kind))),
                SelectedAddress::Resolved {
                    address,
                    retrieval: ResourceCapability::Supported,
                    ..
                } => {
                    if source.kind() != ImageSourceKind::VideoPoster {
                        let job = jobs.next().ok_or(Unavailable)?;
                        if job.owner() != owner
                            || job.source() != source
                            || job.density() != density
                            || job.document().identity() != stamp
                            || !std::ptr::eq(job.address(), address)
                            || !std::ptr::eq(job.document().addresses(), addresses)
                        {
                            return Err(Unavailable);
                        }
                    }
                    (Some(address), None)
                }
                SelectedAddress::Resolved {
                    address, retrieval, ..
                } => (Some(address), Some(Unissued::Capability(retrieval))),
            };
            debit(&mut work, token.len(), Work)?;
            let previous = old.index.get(&owner).map(|i| &old.rows[*i]).filter(|a| {
                a.owner == owner
                    && old.epoch == epoch
                    && a.source.is_some_and(|s| {
                        s.kind() == source.kind()
                            && s.element() == source.element()
                            && s.candidate_ordinal() == source.candidate_ordinal()
                    })
                    && (a.density == density || same_inputs)
                    && a.token.as_ref() == token
            });
            let owner_facts = OwnerFacts {
                authored,
                own,
                sensitive,
                responsive_ready,
            };
            let presents =
                source.kind().presents() || (responsive_ready && source.kind().is_responsive());
            // A new winner can share the previous operation or rejection reason.
            fresh_responsive |= source.kind().is_responsive() && previous.is_none();
            // A retained association keeps its original resolution, including failures.
            let frozen_base = previous.map_or(&base, |a| &a.base);
            let url = match previous {
                Some(a) => a.url.as_deref(),
                None => address.map(|a| a.url()),
            };
            let url_len = url.map_or(0, |u| u.as_str().len());
            let copies = if presents { 2 } else { 1 };
            let cost = token
                .len()
                .checked_add(url_len.checked_mul(copies).ok_or(Storage)?)
                .ok_or(Storage)?;
            debit(&mut storage, cost, Storage)?;
            if bases.insert(Arc::as_ptr(frozen_base)) {
                // Base allocations can survive from multiple older publications.
                debit(&mut storage, frozen_base.as_str().len(), Storage)?;
            }
            debit(&mut work, cost, Work)?;
            if presents {
                // Tab compares the projected source map before replacing it.
                debit(&mut work, token.len(), Work)?;
                debit(&mut work, url_len, Work)?;
            }
            let attachment = if let Some(a) = previous {
                Attachment {
                    owner,
                    authored,
                    own_facts: own,
                    sensitive,
                    responsive_ready,
                    source: Some(source),
                    density,
                    token: a.token.clone(),
                    url: a.url.clone(),
                    base: a.base.clone(),
                    accepted: a.accepted,
                    operation: a.operation,
                }
            } else {
                let operation = if source.kind() == ImageSourceKind::ImgSrc && whitespace {
                    Err(Unissued::Whitespace)
                } else if url_len > URL_LIMIT {
                    Err(Unissued::Rejected(Failure::AddressLimit))
                } else if let Some(address) = address {
                    // A legacy img operation must never confer file access to
                    // a poster or responsive winner, even on a matching key.
                    if source.kind() != ImageSourceKind::ImgSrc
                        && address.url().scheme() == "file"
                        && addresses.document_url().scheme() != "file"
                    {
                        Err(if source.kind() == ImageSourceKind::VideoPoster {
                            Unissued::PosterFile
                        } else {
                            Unissued::ResponsiveFile
                        })
                    } else if let Some(reason) = disposition
                        && source.kind() != ImageSourceKind::ImgSrc
                    {
                        Err(reason)
                    } else {
                        let input = Preparation {
                            generation: stamp.1,
                            epoch,
                            address,
                            initiator: addresses.document_url(),
                            origin: addresses.document_origin(),
                            rejection: match disposition {
                                Some(Unissued::Capability(c)) => Some(Failure::Capability(c)),
                                _ => None,
                            },
                        };
                        let charge = tab.resources.preparation_work(&input);
                        debit(&mut work, charge.ok_or(Work)?, Work)?;
                        match tab.resources.existing_operation(&input) {
                            Ok(Some(id)) => Ok(id),
                            Err(reason) => Err(Unissued::Rejected(reason)),
                            Ok(None) => {
                                staged.push(StagedRow::New {
                                    owner,
                                    owner_facts,
                                    winner,
                                    input,
                                });
                                continue;
                            }
                        }
                    }
                } else {
                    Err(disposition.ok_or(Unavailable)?)
                };
                Attachment::fresh(owner, owner_facts, &winner, &base, stamp, operation)
            };
            if let Ok(id) = attachment.operation {
                operations.retained.insert(id);
            }
            staged.push(StagedRow::Bound(attachment));
        }
        if images.next().is_some() || videos.next().is_some() || jobs.next().is_some() {
            return Err(Unavailable);
        }

        let available = tab.resources.available_operations(&operations.retained);
        for row in staged {
            let attachment = match row {
                StagedRow::Bound(attachment) => attachment,
                StagedRow::New {
                    owner,
                    owner_facts,
                    winner,
                    input,
                } => {
                    // Hashes and the request pair were charged in pass one.
                    // Bound both lookup and insertion comparisons with earlier additions.
                    let probes = operations
                        .additions
                        .len()
                        .checked_mul(2)
                        .and_then(|n| n.checked_mul(input.address.url().as_str().len()))
                        .ok_or(Work)?;
                    debit(&mut work, probes, Work)?;
                    let operation = tab
                        .resources
                        .prepare(
                            &mut operations.additions,
                            &mut staged_keys,
                            available,
                            input,
                        )
                        .map_err(Unissued::Rejected);
                    Attachment::fresh(owner, owner_facts, &winner, &base, stamp, operation)
                }
            };
            if attachment.presents() {
                let resolved_url = attachment
                    .operation
                    .ok()
                    .and_then(|_| attachment.url.clone());
                sources.insert(
                    attachment.owner,
                    ImageSourceBinding {
                        authored_source: attachment.token.clone(),
                        resolved_url,
                        responsive: attachment
                            .source
                            .is_some_and(|source| source.kind().is_responsive()),
                    },
                );
            }
            next.rows.push(attachment);
        }
        if !operations.additions.is_empty() {
            let charge = tab.resources.installation_work(&operations.additions);
            debit(&mut work, charge.ok_or(Work)?, Work)?;
        }
        Ok(Publication {
            bindings: next,
            sources,
            operations,
            fresh_responsive,
        })
    }
}
