//! Browser's Image consumer. Only Fetch can supply response and redirect facts.
use super::{ImageId, ResourceManager};
use crate::stylesheet_fetch::{request_charge, request_charge_before_copy, response_charge};
use addressing::{BrowserUrl, Origin, ResourceAddress, ResourceKind as Purpose};
use core_types::{RequestId, ResourceKind};
use net::{
    BodyProgress, FetchRequest, HttpHeaders, NetworkErrorKind, NetworkResponseInfo,
    RequestAdmissionError, RequestMethod, ResponseContentType,
};
use std::{collections::HashSet, sync::Arc};
use tools::common::MAX_IMAGE_BYTES;

pub(crate) const OPERATIONS: usize = 128;
pub(crate) const TRANSFERS: usize = 4;
pub(crate) const BODY_POOL: usize = 96 * 1024 * 1024;
pub(crate) const URL_LIMIT: usize = 8192;
pub(crate) const CONTEXT_LIMIT: usize = 16384;
pub(crate) const METADATA: usize = 256 * 1024;

pub(crate) fn body_available(charged: usize, capacity: usize) -> bool {
    charged
        .checked_add(MAX_IMAGE_BYTES)
        .is_some_and(|n| n <= capacity)
}
pub(crate) fn metadata_total(before: usize, added: usize) -> Option<usize> {
    before.checked_add(added).filter(|n| *n <= METADATA)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    Admission(RequestAdmissionError),
    Capability(addressing::ResourceCapability),
    NoSender,
    Disconnected,
    Incompatible,
    Retired,
    DocumentAborted,
    OperationLimit,
    AddressLimit,
    MetadataLimit,
    Allocation,
    BodyLimit,
    BodyPool,
    Identity,
    Provenance,
    NullBody,
    Partial,
    Empty,
    BeforeStart,
    Completion,
    Network(NetworkErrorKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Queued,
    AwaitingStart,
    Receiving,
    Acquired,
    Failed(Failure),
    Cancelled,
}

impl Phase {
    pub(crate) fn pending(self) -> bool {
        matches!(self, Self::Queued | Self::AwaitingStart | Self::Receiving)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Declaration {
    Missing,
    Empty,
    Unusable,
    Png,
    Jpeg,
    Unsupported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Omission {
    MetadataLimit,
    ConflictingResponse,
    ConflictingProgress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResponseRole {
    Absent,
    Selected,
    InvalidContext,
    RedirectContext,
    AdmissionContext,
}

#[cfg(test)]
thread_local! {
    pub(crate) static REFUSE_BODY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) struct Acquisition {
    pub(crate) request: Option<FetchRequest>,
    // Admission may fail before Fetch can own the initiator and origin.
    rejected_context: Option<(BrowserUrl, Origin)>,
    pub(crate) phase: Phase,
    pub(crate) selected: Option<NetworkResponseInfo>,
    pub(crate) context: Option<NetworkResponseInfo>,
    pub(crate) progress: Option<BodyProgress>,
    pub(crate) observed: usize,
    pub(crate) omission: Option<Omission>,
    pub(crate) transport_error: Option<NetworkErrorKind>,
    pub(crate) metadata: usize,
    pub(crate) partial: Vec<u8>,
    pub(super) sealed: Option<Arc<Vec<u8>>>,
}

impl Acquisition {
    pub(super) fn new(request: Option<FetchRequest>, phase: Phase, metadata: usize) -> Self {
        Self {
            request,
            rejected_context: None,
            phase,
            selected: None,
            context: None,
            progress: None,
            observed: 0,
            omission: None,
            transport_error: None,
            metadata,
            partial: Vec::new(),
            sealed: None,
        }
    }

    pub(crate) fn bytes(&self) -> Option<&[u8]> {
        self.sealed.as_deref().map(Vec::as_slice)
    }

    pub(crate) fn response(&self) -> Option<&NetworkResponseInfo> {
        self.selected.as_ref().or(self.context.as_ref())
    }

    // A pre-Start response remains context even when its URL parses.
    // These labels do not resolve a Location or predict a redirect target.
    pub(crate) fn response_role(&self) -> ResponseRole {
        if self.selected.is_some() {
            return ResponseRole::Selected;
        }
        let Some(r) = &self.context else {
            return ResponseRole::Absent;
        };
        let usable = matches!(r.response_url(), Some(Ok(p)) if match r.status() {
            Some(_) => matches!(p.url.scheme(), "http" | "https"),
            None => p.url.scheme()=="file",
        });
        if !usable {
            return ResponseRole::InvalidContext;
        }
        if r.status().is_some_and(|s| s.is_redirect())
            && r.headers().values("location").next().is_some()
        {
            ResponseRole::RedirectContext
        } else {
            ResponseRole::AdmissionContext
        }
    }

    pub(crate) fn declaration(&self) -> Option<Declaration> {
        Some(match self.response()?.content_type() {
            ResponseContentType::Missing => Declaration::Missing,
            ResponseContentType::Empty => Declaration::Empty,
            ResponseContentType::Unusable => Declaration::Unusable,
            ResponseContentType::Parsed(m) => match m.mime_type() {
                "image/png" => Declaration::Png,
                "image/jpeg" => Declaration::Jpeg,
                _ => Declaration::Unsupported,
            },
        })
    }

    pub(super) fn fail(&mut self, reason: Failure) {
        self.partial = Vec::new();
        self.phase = Phase::Failed(reason);
    }

    fn response_budget(&self, key: &str, r: &NetworkResponseInfo) -> Result<usize, Omission> {
        if r.resource_kind() != Purpose::Image
            || r.original_url().as_str() != key
            || r.requested_url() != key
        {
            return Err(Omission::ConflictingResponse);
        }
        response_charge(r)
            .and_then(|n| metadata_total(self.metadata, n))
            .ok_or(Omission::MetadataLimit)
    }

    fn retain(
        &mut self,
        key: &str,
        response: NetworkResponseInfo,
        selected: bool,
    ) -> Result<(), Failure> {
        self.metadata = self.response_budget(key, &response).map_err(|reason| {
            self.omission = Some(reason);
            if reason == Omission::MetadataLimit {
                Failure::MetadataLimit
            } else {
                Failure::Identity
            }
        })?;
        if selected {
            self.selected = Some(response);
        } else {
            self.context = Some(response);
        }
        Ok(())
    }

    pub(super) fn start(
        &mut self,
        key: &str,
        response: NetworkResponseInfo,
    ) -> Result<(), Failure> {
        self.retain(key, response, true)?;
        let r = self.selected.as_ref().expect("retained start");
        let Some(Ok(parsed)) = r.response_url() else {
            return Err(Failure::Provenance);
        };
        if let Some(status) = r.status() {
            if !matches!(parsed.url.scheme(), "http" | "https")
                || !matches!(r.original_url().scheme(), "http" | "https")
            {
                return Err(Failure::Provenance);
            }
            if status.has_null_body() {
                return Err(Failure::NullBody);
            }
            if status.code() == 206 {
                return Err(Failure::Partial);
            }
        } else if parsed.url.scheme() != "file" || r.original_url().scheme() != "file" {
            return Err(Failure::Provenance);
        }
        self.phase = Phase::Receiving;
        Ok(())
    }

    pub(super) fn append(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        if self.phase != Phase::Receiving {
            return Err(Failure::BeforeStart);
        }
        let len = self
            .observed
            .checked_add(bytes.len())
            .filter(|n| *n <= MAX_IMAGE_BYTES)
            .ok_or(Failure::BodyLimit)?;
        self.observed = len;
        if len > self.partial.capacity() {
            #[cfg(test)]
            if REFUSE_BODY.with(|flag| flag.replace(false)) {
                return Err(Failure::Allocation);
            }
            let target = len
                .max(self.partial.capacity().saturating_mul(2))
                .min(MAX_IMAGE_BYTES);
            self.partial
                .try_reserve_exact(target - self.partial.len())
                .map_err(|_| Failure::Allocation)?;
            if self.partial.capacity() > MAX_IMAGE_BYTES {
                return Err(Failure::BodyLimit);
            }
        }
        self.partial.extend_from_slice(bytes);
        Ok(())
    }

    fn progress_matches(&self, p: BodyProgress) -> bool {
        p.matches_route(ResourceKind::Image) && p.delivered_bytes() == self.observed
    }

    pub(super) fn finish(
        &mut self,
        response: NetworkResponseInfo,
        body: BodyProgress,
    ) -> Result<(), Failure> {
        if self.phase != Phase::Receiving {
            return Err(Failure::BeforeStart);
        }
        if self.selected.as_ref() != Some(&response) {
            self.omission = Some(Omission::ConflictingResponse);
            return Err(Failure::Completion);
        }
        if !self.progress_matches(body) || self.partial.len() != self.observed {
            self.omission = Some(Omission::ConflictingProgress);
            return Err(Failure::Completion);
        }
        self.progress = Some(body);
        if self.observed == 0 {
            return Err(Failure::Empty);
        }
        self.sealed = Some(Arc::new(std::mem::take(&mut self.partial)));
        self.phase = Phase::Acquired;
        Ok(())
    }

    // The local failure stays primary. Only the first live terminal can
    // supplement it, without retaining another response or any body bytes.
    pub(super) fn rejected_terminal(
        &mut self,
        key: &str,
        response: Option<&NetworkResponseInfo>,
        progress: Option<BodyProgress>,
        error: Option<NetworkErrorKind>,
        discarded: usize,
    ) {
        if !matches!(
            self.phase,
            Phase::Failed(
                Failure::Allocation
                    | Failure::MetadataLimit
                    | Failure::NullBody
                    | Failure::Partial
                    | Failure::Provenance
            )
        ) {
            return;
        }
        self.transport_error = error;
        if let Some(r) = response {
            // An omitted Start leaves only the issued identity and budget
            // rejection to check. Never claim equality of unavailable facts.
            let coherent = match &self.selected {
                Some(start) => r == start,
                None => self.response_budget(key, r) == Err(Omission::MetadataLimit),
            };
            if !coherent {
                self.omission.get_or_insert(Omission::ConflictingResponse);
                return;
            }
        }
        if let Some(p) = progress {
            let delivered = self.observed.checked_add(discarded);
            let null_body = self
                .selected
                .as_ref()
                .or(response)
                .and_then(NetworkResponseInfo::status)
                .is_some_and(|status| status.has_null_body());
            if p.matches_route(ResourceKind::Image)
                && delivered == Some(p.delivered_bytes())
                && (!null_body || p.delivered_bytes() == 0)
            {
                self.progress = Some(p);
            } else {
                self.omission.get_or_insert(Omission::ConflictingProgress);
            }
        }
    }

    pub(super) fn error(
        &mut self,
        key: &str,
        kind: NetworkErrorKind,
        response: Option<NetworkResponseInfo>,
        body: Option<BodyProgress>,
    ) {
        self.transport_error = Some(kind);
        if let Some(r) = response {
            if let Some(admitted) = &self.selected {
                if admitted != &r {
                    self.omission = Some(Omission::ConflictingResponse);
                }
            } else {
                // An Error before Start may describe a redirect predecessor.
                // Keep it separate from a selected final response.
                let _ = self.retain(key, r, false);
            }
        }
        if let Some(p) = body {
            if self.progress_matches(p) {
                self.progress = Some(p)
            } else {
                self.omission.get_or_insert(Omission::ConflictingProgress);
            }
        }
        self.partial = Vec::new();
        self.phase = if kind == NetworkErrorKind::Cancelled {
            Phase::Cancelled
        } else {
            Phase::Failed(Failure::Network(kind))
        };
    }
}

// Staging is private to one publication. All requests and command copies
// are charged before the first command escapes to the dispatcher.
#[derive(Default)]
pub(crate) struct PreparedOperations {
    pub(crate) retained: HashSet<ImageId>,
    pub(crate) additions: Vec<Prepared>,
}

pub(crate) struct Prepared {
    pub(super) id: ImageId,
    pub(super) epoch: u64,
    pub(super) generation: RequestId,
    pub(super) key: Arc<str>,
    pub(super) load: Acquisition,
}

pub(crate) struct Preparation<'a> {
    pub(crate) generation: RequestId,
    pub(crate) epoch: u64,
    pub(crate) address: &'a ResourceAddress,
    pub(crate) initiator: &'a BrowserUrl,
    pub(crate) origin: &'a Origin,
    pub(crate) rejection: Option<Failure>,
}

impl Preparation<'_> {
    fn budget(&self) -> Option<usize> {
        request_budget(
            self.address.url().as_str().len(),
            self.initiator.as_str().len(),
            self.origin.is_opaque(),
            matches!(self.address.url().scheme(), "http" | "https"),
        )
    }

    fn compatible(&self, epoch: u64, generation: RequestId, load: &Acquisition) -> bool {
        if epoch != self.epoch || generation != self.generation {
            return false;
        }
        let Some(r) = load.request.as_ref() else {
            // Same complete key and fixed Image GET producer. Reuse a
            // pre-dispatch failure only for the same rejection path.
            let equivalent = match load.phase {
                Phase::Failed(Failure::Admission(_)) => self.rejection.is_none(),
                Phase::Failed(f @ Failure::Capability(_)) => self.rejection == Some(f),
                _ => false,
            };
            return equivalent
                && load.rejected_context.as_ref().is_some_and(|(url, origin)| {
                    url == self.initiator && origin.is_same_origin(self.origin)
                });
        };
        // Both sides use the same fixed AI GET producer with no user fields.
        let headers_match = match self.address.url().scheme() {
            "http" | "https" => r.headers().iter().eq([("accept", b"*/*".as_slice())]),
            "file" => r.headers().is_empty(),
            _ => false,
        };
        headers_match
            && r.original_url() == self.address.url()
            && r.current_url() == self.address.url()
            && r.address().kind() == self.address.kind()
            && r.initiator_url() == Some(self.initiator)
            && r.requesting_origin()
                .is_some_and(|o| o.is_same_origin(self.origin))
            && r.method() == RequestMethod::Get
            && r.redirect_policy() == net::RedirectPolicy::Follow
            && self.rejection.is_none()
    }
}

pub(crate) fn request_budget(
    url: usize,
    initiator: usize,
    opaque: bool,
    http: bool,
) -> Option<usize> {
    let origin = if opaque {
        0
    } else {
        initiator.checked_add(32)?
    };
    let request = url
        .checked_mul(2)?
        .checked_add(initiator)?
        .checked_add(origin)?
        .checked_add(if http { 9 } else { 0 })?;
    // Two complete requests, ledger and drain keys.
    request.checked_mul(2)?.checked_add(url.checked_mul(2)?)
}

impl ResourceManager {
    // Bound byte work independently of hash seeds and collisions. Allow
    // a lookup and insertion in each index, each probing every resident
    // key. Charge the live index here, including obsolete queued keys.
    // The second pass charges the additional probes of staged keys.
    // Charge a full request pair even on hits: it also covers comparing
    // both targets, header, initiator and origin on the sharing path.
    pub(crate) fn preparation_work(&self, input: &Preparation<'_>) -> Option<usize> {
        let url = input.address.url().as_str().len();
        let initiator = input.initiator.as_str().len();
        if url > URL_LIMIT || initiator > CONTEXT_LIMIT {
            return Some(0); // existing_operation rejects before either lookup
        }
        let passes = self.images.len().checked_mul(2)?.checked_add(4)?;
        let indexes = passes.checked_mul(url)?;
        // Dispatch rechecks the original key (covered by the spare drain
        // key in the request budget) and the frozen requesting origin.
        let origin = if input.origin.is_opaque() {
            0
        } else {
            initiator.checked_add(32)?
        };
        indexes.checked_add(input.budget()?)?.checked_add(origin)
    }

    // Reserve may rehash live keys. Each insertion can also compare against
    // earlier additions, independently of comparisons in the staging index.
    pub(crate) fn installation_work(&self, additions: &[Prepared]) -> Option<usize> {
        let rehash = self
            .image_id_by_url
            .keys()
            .try_fold(0usize, |n, key| n.checked_add(key.len()))?;
        additions.iter().enumerate().try_fold(rehash, |n, (i, p)| {
            n.checked_add(i.checked_mul(p.key.len())?)
        })
    }

    // Resolve occupied keys before admitting any new key. A compatible new
    // owner can keep a queued operation even when its original owner left.
    pub(crate) fn existing_operation(
        &self,
        input: &Preparation<'_>,
    ) -> Result<Option<ImageId>, Failure> {
        let key = input.address.url().as_str();
        if key.len() > URL_LIMIT || input.initiator.as_str().len() > CONTEXT_LIMIT {
            return Err(Failure::AddressLimit);
        }
        if let Some(id) = self.image_id_by_url.get(key) {
            let existing = &self.images[id];
            if matches!(
                existing.load.phase,
                Phase::Cancelled | Phase::Failed(Failure::Retired | Failure::DocumentAborted)
            ) {
                return Err(Failure::Retired);
            }
            return input
                .compatible(existing.epoch, existing.request_id, &existing.load)
                .then_some(Some(*id))
                .ok_or(Failure::Incompatible);
        }
        Ok(None)
    }

    pub(crate) fn available_operations(&self, retained: &HashSet<ImageId>) -> usize {
        let occupied = self
            .images
            .iter()
            .filter(|(id, entry)| entry.load.phase != Phase::Queued || retained.contains(*id))
            .count();
        OPERATIONS.saturating_sub(occupied)
    }

    pub(crate) fn prepare(
        &self,
        pending: &mut Vec<Prepared>,
        keys: &mut std::collections::HashMap<Arc<str>, usize>,
        available: usize,
        input: Preparation<'_>,
    ) -> Result<ImageId, Failure> {
        let target = input.address.url();
        let key = target.as_str();
        if let Some(index) = keys.get(key) {
            let p = &pending[*index];
            return input
                .compatible(p.epoch, p.generation, &p.load)
                .then_some(p.id)
                .ok_or(Failure::Incompatible);
        }
        if pending.len() >= available {
            return Err(Failure::OperationLimit);
        }
        let id = self
            .next_image_id
            .checked_add(pending.len() as u64)
            .filter(|n| *n < u64::MAX)
            .map(ImageId)
            .ok_or(Failure::OperationLimit)?;
        let opaque = input.origin.is_opaque();
        let cost = input
            .budget()
            .filter(|n| *n <= METADATA)
            .ok_or(Failure::MetadataLimit)?;
        let estimate = request_charge_before_copy(target, Some(input.initiator), opaque)
            .ok_or(Failure::MetadataLimit)?;
        if estimate > cost {
            return Err(Failure::MetadataLimit);
        }
        let request = match input.rejection {
            Some(f) => Err(f),
            None => FetchRequest::try_new(
                input.generation,
                input.address.clone(),
                RequestMethod::Get,
                HttpHeaders::new(),
                Some(input.initiator.clone()),
                Some(input.origin.clone()),
            )
            .map_err(Failure::Admission),
        };
        let load = match request {
            Ok(r) => {
                let allowance = if opaque {
                    0
                } else {
                    input.initiator.as_str().len() + 32
                };
                if request_charge(&r, allowance)
                    .and_then(|n| n.checked_mul(2))
                    .and_then(|n| n.checked_add(2 * key.len()))
                    != Some(cost)
                {
                    return Err(Failure::MetadataLimit);
                }
                Acquisition::new(Some(r), Phase::Queued, cost)
            }
            Err(reason) => {
                let mut failed = Acquisition::new(None, Phase::Failed(reason), cost);
                failed.rejected_context = Some((input.initiator.clone(), input.origin.clone()));
                failed
            }
        };
        let key: Arc<str> = Arc::from(key);
        keys.insert(key.clone(), pending.len());
        pending.push(Prepared {
            id,
            epoch: input.epoch,
            generation: input.generation,
            key,
            load,
        });
        Ok(id)
    }
}
