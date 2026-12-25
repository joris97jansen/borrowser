use core_types::RequestId;
use net::{BodyProgress, NetworkErrorKind, NetworkResponseInfo};
pub(crate) mod acquisition;
use acquisition::{
    Acquisition, BODY_POOL, Failure, OPERATIONS, Phase, PreparedOperations, TRANSFERS, URL_LIMIT,
    body_available,
};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Weak, mpsc};

#[cfg(test)]
use addressing::BrowserUrl;
use app_api::RepaintHandle;
use egui::epaint::{TextureManager, mutex::RwLock};
use egui::{ColorImage, TextureHandle, TextureId, TextureOptions};
use tools::common::MAX_IMAGE_BYTES;

mod decode_worker;
pub(crate) mod decoder;
use decode_worker::{Job, Worker};
use decoder::{DecodeError, DecodeInput, DecodeOutcome, DecodedImage, MAX_RGBA, Selection};

const RETAINED: usize = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceStateKind {
    Loading,
    Decoding,
    Ready,
    Error,
}

#[derive(Clone, Debug)]
pub struct ReadyImage {
    pub id: ImageId,
    pub texture_id: TextureId,
    pub size_px: [usize; 2],
}

#[derive(Clone, Debug)]
pub enum ImageState {
    Missing,
    Loading { id: ImageId },
    Decoding { id: ImageId },
    Ready(ReadyImage),
    Error { id: ImageId, error: String },
}

struct DecodeResult {
    lease: Lease,
    outcome: DecodeOutcome,
}

#[cfg(test)]
struct DecodeGate {
    ready: mpsc::Sender<std::thread::ThreadId>,
    release: mpsc::Receiver<()>,
}

#[cfg(test)]
impl DecodeGate {
    fn wait(self) -> bool {
        let timeout = std::time::Duration::from_secs(10);
        self.ready.send(std::thread::current().id()).is_ok()
            && self.release.recv_timeout(timeout).is_ok()
    }
}

// Managed texture IDs are local to one manager. The texture handle owns
// the manager for its lifetime, so identity alone needs no additional lease.
pub(crate) type TextureManagerId = Weak<RwLock<TextureManager>>;

pub(crate) fn texture_manager_id(ctx: &egui::Context) -> TextureManagerId {
    Arc::downgrade(&ctx.tex_manager())
}

enum Presentation {
    Dormant,
    Decoding,
    Ready {
        texture: TextureHandle,
        manager: TextureManagerId,
        size_px: [usize; 2],
    },
    DecodeFailed(DecodeError),
    RetainedLimit,
    TextureLimit,
    InvalidDimensions,
    WorkerUnavailable,
    RestartExhausted,
}

/// Passive operation facts. A checked raster can outlive display entitlement
/// or fail GPU admission. Neither case gives the observer access to pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ImageIntrinsicEvidence {
    pub(crate) phase: Phase,
    pub(crate) visible: bool,
    pub(crate) disposition: RasterDisposition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RasterDisposition {
    NotAcquired,
    Dormant,
    Waiting,
    Decoding,
    Discarded,
    RestartExhausted,
    WorkerUnavailable,
    UnsupportedFormat,
    UnsupportedFeature,
    Malformed,
    Dimensions,
    ResourceLimit,
    Allocation,
    InconsistentOutput,
    Validated {
        pixels: [u32; 2],
        presentation: RasterPresentation,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RasterPresentation {
    Ready,
    TextureLimit,
    RetainedLimit,
    ConversionAllocation,
}

// A Tab can have no repaint handle yet. Only Tab dispatch knows the
// current value, including after a platform resume.
enum Admission<'a> {
    Direct,
    Tab(Option<&'a RepaintHandle>),
}

struct ImageEntry {
    key: Arc<str>,
    request_id: RequestId,
    epoch: u64,
    attached: bool,
    visible: bool,
    load: Acquisition,
    presentation: Presentation,
    attempts: u8,
    completion: Option<(Selection, Option<[usize; 2]>)>,
    direct_repaint: Option<RepaintHandle>,
    #[cfg(test)]
    completion_gate: Option<DecodeGate>,
}

impl ImageEntry {
    fn raster_disposition(&self) -> RasterDisposition {
        use RasterDisposition as D;
        if self.load.phase != Phase::Acquired {
            return D::NotAcquired;
        }
        // consume() records a size only after checking the exact RGBA length.
        // Discard and restart states must ignore any old completion.
        let checked = self.completion.and_then(|(_, size)| size);
        let presentation = match &self.presentation {
            Presentation::Dormant if self.eligible() => return D::Waiting,
            Presentation::Dormant if self.attempts > 0 => return D::Discarded,
            Presentation::Dormant => return D::Dormant,
            Presentation::Decoding => return D::Decoding,
            Presentation::RestartExhausted => return D::RestartExhausted,
            Presentation::WorkerUnavailable => return D::WorkerUnavailable,
            Presentation::InvalidDimensions => return D::Dimensions,
            Presentation::Ready { size_px, .. } => {
                if Some(*size_px) != checked {
                    return D::InconsistentOutput;
                }
                RasterPresentation::Ready
            }
            Presentation::TextureLimit => RasterPresentation::TextureLimit,
            Presentation::RetainedLimit => RasterPresentation::RetainedLimit,
            Presentation::DecodeFailed(DecodeError::Allocation) if checked.is_some() => {
                RasterPresentation::ConversionAllocation
            }
            Presentation::DecodeFailed(error) => {
                return match error {
                    DecodeError::UnsupportedFormat => D::UnsupportedFormat,
                    DecodeError::Animation | DecodeError::UnsupportedFeature(_) => {
                        D::UnsupportedFeature
                    }
                    DecodeError::Empty
                    | DecodeError::BadSignature
                    | DecodeError::CorruptStructure
                    | DecodeError::CorruptFrame => D::Malformed,
                    DecodeError::InvalidDimensions
                    | DecodeError::Limit(decoder::Stage::Dimensions) => D::Dimensions,
                    DecodeError::Limit(_) => D::ResourceLimit,
                    DecodeError::Allocation => D::Allocation,
                    DecodeError::InconsistentOutput => D::InconsistentOutput,
                };
            }
        };
        let Some([w, h]) = checked.filter(|size| decoder::rgba_len(*size).is_ok()) else {
            return D::InconsistentOutput;
        };
        // rgba_len bounds each axis to the decoder's 8192-pixel limit.
        D::Validated {
            pixels: [w as u32, h as u32],
            presentation,
        }
    }

    fn new(key: Arc<str>, request_id: RequestId, epoch: u64, load: Acquisition) -> Self {
        Self {
            key,
            request_id,
            epoch,
            attached: false,
            visible: false,
            load,
            presentation: Presentation::Dormant,
            attempts: 0,
            completion: None,
            direct_repaint: None,
            #[cfg(test)]
            completion_gate: None,
        }
    }

    fn retire(&mut self) {
        self.load = Acquisition::new(None, Phase::Failed(Failure::Retired), self.key.len());
        self.presentation = Presentation::Dormant;
        self.completion = None;
        self.direct_repaint = None;
    }

    fn eligible(&self) -> bool {
        self.visible
            && self.load.phase == Phase::Acquired
            && matches!(self.presentation, Presentation::Dormant)
    }

    fn input(&self) -> Option<DecodeInput<'_>> {
        Some(DecodeInput {
            bytes: self.load.bytes()?,
            declared: self.load.selected.as_ref()?.content_type().into(),
        })
    }

    fn ready_bytes(&self) -> usize {
        match self.presentation {
            Presentation::Ready { size_px, .. } => decoder::rgba_len(size_px).unwrap_or(RETAINED),
            _ => 0,
        }
    }
}

// This lease can outlive its document and includes any unconsumed result.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Lease {
    id: ImageId,
    generation: RequestId,
    attempt: u8,
    capacity: usize,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum FlightState {
    Active,
    DrainOnly,
    Terminal,
}

struct Flight {
    id: ImageId,
    generation: RequestId,
    key: Arc<str>,
    state: FlightState,
    // Transport may keep delivering after local retention stops.
    discarded: usize,
}

/// Tab-local ledger. Tombstones exclude ambiguous retries on the URL-only bus.
pub struct ResourceManager {
    body_pool: usize,
    next_image_id: u64,
    image_id_by_url: HashMap<Arc<str>, ImageId>,
    images: HashMap<ImageId, ImageEntry>,
    queue: VecDeque<ImageId>,
    flights: VecDeque<Flight>,
    lease: Option<Lease>,
    worker: Option<Worker>,
    #[cfg(feature = "conformance-observation")]
    pub(crate) retirement: Option<DecoderRetirement>,
    retained_limit: usize,
    #[cfg(test)]
    held: Option<DecodeResult>,
}

impl ResourceManager {
    pub fn new() -> Self {
        Self {
            body_pool: BODY_POOL,
            next_image_id: 1,
            image_id_by_url: HashMap::new(),
            images: HashMap::new(),
            queue: VecDeque::new(),
            flights: VecDeque::new(),
            lease: None,
            worker: None,
            #[cfg(feature = "conformance-observation")]
            retirement: None,
            retained_limit: RETAINED,
            #[cfg(test)]
            held: None,
        }
    }

    pub(crate) fn load(&self, id: ImageId) -> Option<&Acquisition> {
        self.images.get(&id).map(|e| &e.load)
    }

    pub(crate) fn intrinsic_evidence(
        &self,
        id: ImageId,
        generation: RequestId,
        epoch: u64,
    ) -> Option<ImageIntrinsicEvidence> {
        let entry = self.images.get(&id)?;
        if !entry.attached || entry.request_id != generation || entry.epoch != epoch {
            return None;
        }
        Some(ImageIntrinsicEvidence {
            phase: entry.load.phase,
            visible: entry.visible,
            disposition: entry.raster_disposition(),
        })
    }

    pub(crate) fn install(
        &mut self,
        operations: PreparedOperations,
        owners: impl Iterator<Item = (ImageId, bool)>,
        epoch: u64,
    ) -> Result<(), Failure> {
        let PreparedOperations {
            retained,
            additions: new,
        } = operations;
        if new.len() > self.available_operations(&retained) {
            return Err(Failure::OperationLimit);
        }
        self.images
            .try_reserve(new.len())
            .map_err(|_| Failure::Allocation)?;
        self.image_id_by_url
            .try_reserve(new.len())
            .map_err(|_| Failure::Allocation)?;
        self.queue
            .try_reserve(new.len())
            .map_err(|_| Failure::Allocation)?;
        self.flights
            .try_reserve(TRANSFERS - self.flights.len())
            .map_err(|_| Failure::Allocation)?;
        // All reservations succeeded. Keep surviving jobs in their original
        // FIFO positions and reclaim obsolete slots before inserting new ones.
        self.retain_queued(|id| retained.contains(id));
        for p in new {
            self.next_image_id = p.id.0 + 1;
            if p.load.phase == Phase::Queued {
                self.queue.push_back(p.id);
            }
            self.image_id_by_url.insert(p.key.clone(), p.id);
            self.images
                .insert(p.id, ImageEntry::new(p.key, p.generation, p.epoch, p.load));
        }
        self.reset_image_entitlements();
        for (id, presents) in owners {
            if let Some(entry) = self.images.get_mut(&id) {
                entry.attached = true;
                entry.visible |= presents;
            }
        }
        self.retire_unattached_images(epoch);
        Ok(())
    }

    fn reset_image_entitlements(&mut self) {
        for entry in self.images.values_mut() {
            entry.attached = false;
            entry.visible = false;
        }
    }

    fn retire_unattached_images(&mut self, epoch: u64) {
        for entry in self.images.values_mut() {
            if !entry.attached && (entry.epoch != epoch || entry.load.phase != Phase::AwaitingStart)
            {
                entry.retire();
            }
        }
    }

    pub(crate) fn retain_verified_image_owners<'a>(
        &mut self,
        owners: impl Iterator<Item = (ImageId, bool, &'a str)>,
        generation: RequestId,
        epoch: u64,
    ) {
        self.reset_image_entitlements();
        for (id, presents, key) in owners {
            if let Some(entry) = self.images.get_mut(&id)
                && entry.request_id == generation
                && entry.epoch == epoch
                && entry.key.as_ref() == key
            {
                entry.attached = true;
                entry.visible |= presents;
            }
        }
        // Never-issued orphan keys have no event identity to preserve.
        self.queue.retain(|id| {
            if self.images[id].attached {
                return true;
            }
            self.images.remove(id);
            false
        });
        self.image_id_by_url
            .retain(|_, id| self.images.contains_key(id));
        self.retire_unattached_images(epoch);
    }

    // A queued key has no transport events to disambiguate. Prune both
    // indexes by ID so even failed staging needs no further URL work.
    fn retain_queued(&mut self, keep: impl Fn(&ImageId) -> bool) {
        self.queue.retain(|id| {
            if keep(id) {
                return true;
            }
            self.images.remove(id);
            false
        });
        self.image_id_by_url
            .retain(|_, id| self.images.contains_key(id));
    }

    // Every outstanding transfer reserves the full maximum. Keep completed
    // flights in issue order so arrival order cannot select the next job.
    pub(crate) fn charged_bytes(&self) -> usize {
        let mut total = 0usize;
        for (id, entry) in &self.images {
            let reserved = self.flights.iter().any(|f| f.id == *id);
            let charge = if reserved
                && (entry.load.phase.pending() || entry.load.phase == Phase::Acquired)
            {
                MAX_IMAGE_BYTES
            } else {
                entry.load.sealed.as_ref().map_or(0, |v| v.capacity())
            };
            total = total.saturating_add(charge);
        }
        if let Some(lease) = self.retired_lease() {
            total = total.saturating_add(lease.capacity);
        }
        total
    }

    pub(crate) fn dispatch(
        &mut self,
        generation: RequestId,
        epoch: u64,
        origin: &addressing::Origin,
        mut send: impl FnMut(net::FetchRequest) -> Result<(), Failure>,
    ) -> bool {
        let mut changed = false;
        while let Some(&id) = self.queue.front() {
            if self.flights.len() >= TRANSFERS {
                break;
            }
            let full = !body_available(self.charged_bytes(), self.body_pool);
            if full && (!self.flights.is_empty() || self.retired_lease().is_some()) {
                break;
            }
            self.queue.pop_front();
            let e = self.images.get_mut(&id).expect("queued operation");
            if e.load.phase != Phase::Queued {
                continue;
            }
            let result = if full {
                Err(Failure::BodyPool)
            } else if let Some(request) = &e.load.request
                && e.attached
                && e.request_id == generation
                && e.epoch == epoch
                && request.request_id() == generation
                && request.original_url().as_str() == e.key.as_ref()
                && request
                    .requesting_origin()
                    .is_some_and(|o| o.is_same_origin(origin))
            {
                send(request.clone())
            } else {
                Err(Failure::Identity)
            };
            match result {
                Ok(()) => {
                    e.load.phase = Phase::AwaitingStart;
                    self.flights.push_back(Flight {
                        id,
                        generation,
                        key: e.key.clone(),
                        state: FlightState::Active,
                        discarded: 0,
                    });
                }
                Err(f) => {
                    e.load.fail(f);
                    changed |= e.visible;
                }
            }
        }
        changed
    }

    pub(crate) fn discard_associations(&mut self) {
        for entry in self.images.values_mut() {
            entry.attached = false;
            entry.visible = false;
            if entry.load.phase != Phase::Queued {
                entry.retire();
            }
        }
        self.retain_queued(|_| false);
    }

    // A committed preview can retain a representation rejection while its
    // transport is still running. Freeze even supplemental terminal evidence.
    fn drain_image_flights(&mut self) {
        for flight in &mut self.flights {
            if flight.state == FlightState::Active {
                flight.state = FlightState::DrainOnly;
            }
        }
    }

    pub(crate) fn abort_images(&mut self) -> bool {
        self.drain_image_flights();
        self.queue.clear();
        let mut changed = false;
        for entry in self.images.values_mut() {
            if entry.load.phase.pending() {
                changed |= entry.visible;
                entry.load.fail(Failure::DocumentAborted);
            }
        }
        changed
    }

    pub(crate) fn retire_images(&mut self) {
        self.drain_image_flights();
        self.queue.clear();
        self.image_id_by_url.clear();
        self.images.clear();
    }

    // A terminal can release an old transport credit, but only the exact
    // issued operation may receive evidence. Never reopen an aborted preview.
    fn terminal(
        &mut self,
        generation: RequestId,
        key: &str,
        response: Option<&NetworkResponseInfo>,
        progress: Option<BodyProgress>,
        error: Option<NetworkErrorKind>,
    ) -> Option<ImageId> {
        let flight = self.flights.iter_mut().find(|f| {
            f.state != FlightState::Terminal && f.generation == generation && f.key.as_ref() == key
        })?;
        let state = std::mem::replace(&mut flight.state, FlightState::Terminal);
        let id = flight.id;
        let discarded = flight.discarded;
        while self
            .flights
            .front()
            .is_some_and(|f| f.state == FlightState::Terminal)
        {
            self.flights.pop_front();
        }
        if state == FlightState::DrainOnly {
            return None;
        }
        let entry = self.images.get_mut(&id)?;
        let load = &mut entry.load;
        if entry.attached && matches!(load.phase, Phase::Failed(_)) {
            load.rejected_terminal(key, response, progress, error, discarded);
            return None;
        }
        self.active(generation, key).filter(|active| *active == id)
    }

    /// Direct consumer adapter for callers which already own command issuance.
    pub fn request_image<F>(
        &mut self,
        request_id: RequestId,
        url: String,
        start_fetch: F,
    ) -> ImageId
    where
        F: FnOnce() -> Result<(), &'static str>,
    {
        if let Some(id) = self.image_id_by_url.get(url.as_str()) {
            return *id;
        }
        let Some(next) = self.next_image_id.checked_add(1) else {
            return ImageId(0);
        };
        if self.images.len() >= OPERATIONS || url.len() > URL_LIMIT {
            return ImageId(0);
        }
        let id = ImageId(self.next_image_id);
        self.next_image_id = next;
        let key: Arc<str> = url.into();
        let mut load = Acquisition::new(None, Phase::AwaitingStart, key.len());
        if self.flights.len() >= TRANSFERS || !body_available(self.charged_bytes(), self.body_pool)
        {
            load.fail(Failure::BodyPool)
        } else if start_fetch().is_err() {
            load.fail(Failure::Disconnected)
        } else {
            self.flights.push_back(Flight {
                id,
                generation: request_id,
                key: key.clone(),
                state: FlightState::Active,
                discarded: 0,
            });
        }
        let mut entry = ImageEntry::new(key.clone(), request_id, 0, load);
        entry.attached = true;
        entry.visible = true;
        self.image_id_by_url.insert(key, id);
        self.images.insert(id, entry);
        id
    }

    pub fn image_state(&self, id: ImageId) -> ImageState {
        let Some(e) = self.images.get(&id).filter(|e| e.visible) else {
            return ImageState::Missing;
        };
        let error = |s: &str| ImageState::Error {
            id,
            error: s.to_owned(),
        };
        match e.load.phase {
            Phase::Queued | Phase::AwaitingStart | Phase::Receiving => ImageState::Loading { id },
            Phase::Cancelled => ImageState::Missing,
            Phase::Failed(reason) => error(match reason {
                Failure::Network(NetworkErrorKind::ResourceLimit(_)) => {
                    "image response exceeded byte limit"
                }
                Failure::BodyLimit => "image too large",
                Failure::Admission(_) => "Image request rejected",
                Failure::NoSender | Failure::Disconnected => "Image request delivery failed",
                _ => "image acquisition failed",
            }),
            Phase::Acquired => match &e.presentation {
                Presentation::Ready {
                    texture, size_px, ..
                } => ImageState::Ready(ReadyImage {
                    id,
                    texture_id: texture.id(),
                    size_px: *size_px,
                }),
                Presentation::Decoding | Presentation::Dormant => ImageState::Decoding { id },
                Presentation::DecodeFailed(
                    DecodeError::InvalidDimensions | DecodeError::Limit(decoder::Stage::Dimensions),
                )
                | Presentation::TextureLimit
                | Presentation::InvalidDimensions => error("decoded image size is not supported"),
                Presentation::DecodeFailed(_) => error("image decoding failed"),
                Presentation::RetainedLimit => error("image retention limit reached"),
                Presentation::WorkerUnavailable => error("image worker unavailable"),
                Presentation::RestartExhausted => error("image presentation restart limit reached"),
            },
        }
    }
    pub fn image_state_by_url(&self, url: &str) -> ImageState {
        self.image_id_by_url
            .get(url)
            .map_or(ImageState::Missing, |id| self.image_state(*id))
    }

    pub fn image_intrinsic_size_px(&self, url: &str) -> Option<(u32, u32)> {
        let e = self.images.get(self.image_id_by_url.get(url)?)?;
        if e.visible
            && let Presentation::Ready { size_px, .. } = &e.presentation
        {
            Some((size_px[0] as u32, size_px[1] as u32))
        } else {
            None
        }
    }

    fn active(&mut self, generation: RequestId, url: &str) -> Option<ImageId> {
        let id = *self.image_id_by_url.get(url)?;
        let e = self.images.get_mut(&id)?;
        if e.request_id != generation
            || !matches!(e.load.phase, Phase::AwaitingStart | Phase::Receiving)
        {
            return None;
        }
        if !e.attached {
            e.retire();
            return None;
        }
        Some(id)
    }

    pub fn on_network_start(
        &mut self,
        request_id: RequestId,
        response: NetworkResponseInfo,
    ) -> bool {
        let Some(id) = self.active(request_id, response.requested_url()) else {
            return false;
        };
        let e = self.images.get_mut(&id).expect("active");
        if e.load.phase == Phase::AwaitingStart
            && let Err(f) = e.load.start(&e.key, response)
        {
            e.load.fail(f);
            let visible = e.visible;
            return self.schedule(Admission::Direct) || visible;
        }
        false
    }

    pub fn on_network_chunk(&mut self, request_id: RequestId, url: &str, bytes: &[u8]) -> bool {
        let Some(id) = self.active(request_id, url) else {
            // Count skipped bytes on the live flight only. The acquisition's
            // observed count freezes at the first local failure.
            let key = (request_id, url);
            if let Some(flight) = self
                .flights
                .iter_mut()
                .find(|f| f.state == FlightState::Active && (f.generation, f.key.as_ref()) == key)
            {
                flight.discarded = flight.discarded.saturating_add(bytes.len());
            }
            return false;
        };
        let e = self.images.get_mut(&id).expect("active");
        if let Err(f) = e.load.append(bytes) {
            e.load.fail(f);
            let visible = e.visible;
            return self.schedule(Admission::Direct) || visible;
        }
        false
    }

    pub fn on_network_done(
        &mut self,
        request_id: RequestId,
        response: NetworkResponseInfo,
        body: BodyProgress,
        repaint: Option<RepaintHandle>,
    ) -> bool {
        let Some(id) = self.terminal(
            request_id,
            response.requested_url(),
            Some(&response),
            Some(body),
            None,
        ) else {
            return false;
        };
        let e = self.images.get_mut(&id).expect("active");
        if let Err(f) = e.load.finish(response, body) {
            e.load.fail(f);
            let visible = e.visible;
            return self.schedule(Admission::Direct) || visible;
        }
        if e.load.request.is_none() {
            e.direct_repaint = repaint;
        }
        self.schedule(Admission::Direct)
    }

    pub fn on_network_error(
        &mut self,
        request_id: RequestId,
        url: &str,
        kind: NetworkErrorKind,
        _error: String,
    ) -> bool {
        self.image_error(request_id, url, kind, None, None)
    }

    pub(crate) fn image_error(
        &mut self,
        request_id: RequestId,
        url: &str,
        kind: NetworkErrorKind,
        response: Option<NetworkResponseInfo>,
        body: Option<BodyProgress>,
    ) -> bool {
        let Some(id) = self.terminal(request_id, url, response.as_ref(), body, Some(kind)) else {
            return false;
        };
        let e = self.images.get_mut(&id).expect("active");
        e.load.error(url, kind, response, body);
        let visible = e.visible;
        self.schedule(Admission::Direct) || visible
    }

    fn retired_lease(&self) -> Option<Lease> {
        self.lease.filter(|lease| {
            self.images
                .get(&lease.id)
                .is_none_or(|e| e.load.sealed.is_none())
        })
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        self.images
            .values()
            .map(ImageEntry::ready_bytes)
            .fold(0, usize::saturating_add)
    }

    // Earlier unresolved owners may still win up to MAX_RGBA each. Bypass
    // them only when their admission cannot be affected by this result.
    fn next_decode(&self) -> Option<ImageId> {
        let id = self
            .images
            .iter()
            .filter(|(_, e)| e.eligible())
            .map(|(id, _)| *id)
            .min_by_key(|id| id.0)?;
        let earlier = self
            .images
            .iter()
            .filter(|(other, e)| other.0 < id.0 && e.visible && e.load.phase.pending())
            .count();
        let free = self.retained_limit.saturating_sub(self.retained_bytes());
        (earlier == 0 || earlier < free / MAX_RGBA).then_some(id)
    }

    pub(crate) fn schedule_tab(&mut self, repaint: Option<&RepaintHandle>) -> bool {
        self.schedule(Admission::Tab(repaint))
    }

    fn schedule(&mut self, admission: Admission<'_>) -> bool {
        let mut changed = false;
        while self.lease.is_none() {
            let Some(id) = self.next_decode() else {
                break;
            };
            let entry = self.images.get_mut(&id).expect("eligible entry");
            // Acquired Tab entries retain the frozen request. Direct callers
            // issue their own requests and supply their wake on completion.
            let repaint = if entry.load.request.is_some() {
                let Admission::Tab(current) = admission else {
                    break;
                };
                current.cloned()
            } else {
                entry.direct_repaint.take()
            };
            if entry.attempts >= 2 {
                entry.presentation = Presentation::RestartExhausted;
                changed = true;
                continue;
            }
            let Some((bytes, declared)) = entry
                .load
                .sealed
                .clone()
                .zip(entry.input().map(|input| input.declared))
            else {
                entry.presentation = Presentation::DecodeFailed(DecodeError::InconsistentOutput);
                changed = true;
                continue;
            };
            entry.completion = None;
            entry.attempts += 1;
            let lease = Lease {
                id,
                generation: entry.request_id,
                attempt: entry.attempts,
                capacity: bytes.capacity(),
            };
            let job = Job {
                lease,
                bytes,
                declared,
                repaint,
                #[cfg(test)]
                gate: entry.completion_gate.take(),
            };
            if self.worker.is_none() {
                #[cfg(feature = "conformance-observation")]
                if let Some(record) = &mut self.retirement
                    && record.handle.is_some()
                {
                    record.failed = true;
                    entry.presentation = Presentation::WorkerUnavailable;
                    changed = true;
                    continue;
                }
                self.worker = Worker::start().ok();
                #[cfg(feature = "conformance-observation")]
                {
                    let handle = self.worker.as_mut().and_then(|worker| worker.handle.take());
                    if let Some(record) = &mut self.retirement {
                        record.failed = handle.is_none();
                        record.handle = handle;
                    }
                }
            }
            if self
                .worker
                .as_ref()
                .is_some_and(|worker| worker.submit(job))
            {
                entry.presentation = Presentation::Decoding;
                self.lease = Some(lease);
            } else {
                self.worker = None;
                entry.presentation = Presentation::WorkerUnavailable;
                changed = true;
            }
        }
        changed
    }

    fn consume(&mut self, ctx: &egui::Context, result: DecodeResult) -> bool {
        let lease = result.lease;
        if self.lease != Some(lease) {
            return false;
        }
        self.lease = None;
        let free = self.retained_limit.saturating_sub(self.retained_bytes());
        let Some(e) = self.images.get_mut(&lease.id) else {
            return false;
        };
        if e.request_id != lease.generation
            || e.attempts != lease.attempt
            || !matches!(e.presentation, Presentation::Decoding)
        {
            return false;
        }
        let size = result.outcome.decoded.as_ref().ok().and_then(|image| {
            (decoder::rgba_len(image.size_px) == Ok(image.rgba.len())).then_some(image.size_px)
        });
        e.completion = Some((result.outcome.selection, size));
        e.presentation = match result.outcome.decoded {
            Err(error) => Presentation::DecodeFailed(error),
            Ok(decoded) => present(ctx, decoded, e.visible, lease.attempt, free),
        };
        e.visible
    }

    pub fn pump(&mut self, ctx: &egui::Context) -> bool {
        let mut changed = false;
        #[cfg(test)]
        if let Some(result) = self.held.take() {
            changed |= self.consume(ctx, result);
        }
        if let Some(worker) = &self.worker {
            match worker.results.try_recv() {
                Ok(result) => changed |= self.consume(ctx, result),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    // The worker has dropped its input and result sender.
                    self.worker = None;
                    if let Some(lease) = self.lease.take()
                        && let Some(e) = self.images.get_mut(&lease.id)
                        && e.request_id == lease.generation
                        && e.attempts == lease.attempt
                        && matches!(e.presentation, Presentation::Decoding)
                    {
                        e.presentation = Presentation::WorkerUnavailable;
                        changed |= e.visible;
                    }
                }
            }
        }
        self.schedule(Admission::Direct) || changed
    }

    pub(crate) fn decode_debug(&self, id: ImageId) -> Option<impl std::fmt::Display + '_> {
        self.images.get(&id).map(DecodeDebug)
    }
}

struct DecodeDebug<'a>(&'a ImageEntry);

impl std::fmt::Display for DecodeDebug<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let e = self.0;
        write!(
            f,
            "acquisition={:?} entitled={} attempt={}",
            e.load.phase, e.visible, e.attempts
        )?;
        if let Some((s, size)) = e.completion {
            if let Some([w, h]) = size {
                write!(f, " decoded={w}x{h}")?;
            }
            write!(
                f,
                " declared={:?} signature={:?} selected={:?} mismatch={:?}",
                s.declared, s.signature, s.selected, s.mismatch
            )?;
        } else if let Some(input) = e.input() {
            write!(f, " declared={:?}", input.declared)?;
        }
        let state = match &e.presentation {
            Presentation::Dormant if e.eligible() => "waiting",
            Presentation::Dormant if e.attempts > 0 => "discarded",
            Presentation::Dormant => "unissued",
            Presentation::Decoding => "running",
            Presentation::Ready { size_px, .. } => {
                return write!(f, " result=ready size={}x{}", size_px[0], size_px[1]);
            }
            Presentation::DecodeFailed(error) => {
                return write!(f, " result=failed reason={error:?}");
            }
            Presentation::WorkerUnavailable => "worker-unavailable",
            Presentation::RestartExhausted => "restart-exhausted",
            Presentation::InvalidDimensions => "invalid-dimensions",
            Presentation::TextureLimit => "texture-limit",
            Presentation::RetainedLimit => "retained-limit",
        };
        write!(f, " result={state}")
    }
}

fn present(
    ctx: &egui::Context,
    decoded: DecodedImage,
    visible: bool,
    attempt: u8,
    free: usize,
) -> Presentation {
    let size = decoded.size_px;
    let Ok(len) = decoder::rgba_len(size) else {
        return Presentation::InvalidDimensions;
    };
    if len != decoded.rgba.len() {
        return Presentation::DecodeFailed(DecodeError::InconsistentOutput);
    }
    if !visible {
        return if attempt == 1 {
            Presentation::Dormant
        } else {
            Presentation::RestartExhausted
        };
    }
    let side = ctx.input(|i| i.max_texture_side);
    if size[0] > side || size[1] > side {
        return Presentation::TextureLimit;
    }
    if len > free {
        return Presentation::RetainedLimit;
    }
    let mut pixels = Vec::new();
    if pixels.try_reserve_exact(len / 4).is_err() || pixels.capacity() > len / 4 {
        return Presentation::DecodeFailed(DecodeError::Allocation);
    }
    pixels.extend(
        decoded
            .rgba
            .chunks_exact(4)
            .map(|p| egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3])),
    );
    let image = ColorImage::new(size, pixels);
    let texture = ctx.load_texture("image", image, TextureOptions::LINEAR);
    Presentation::Ready {
        texture,
        manager: texture_manager_id(ctx),
        size_px: size,
    }
}

#[cfg(test)]
impl ResourceManager {
    pub(crate) fn gate_first_decode(
        &mut self,
        id: ImageId,
        ready: mpsc::Sender<std::thread::ThreadId>,
        release: mpsc::Receiver<()>,
    ) {
        let entry = self.images.get_mut(&id).unwrap();
        assert_eq!(entry.attempts, 0);
        assert!(entry.completion_gate.is_none());
        entry.completion_gate = Some(DecodeGate { ready, release });
    }

    pub(crate) fn restrict_body_pool(&mut self, capacity: usize) {
        assert!(capacity <= self.body_pool && capacity >= self.charged_bytes());
        self.body_pool = capacity;
    }

    pub(crate) fn flights(&self) -> usize {
        self.flights
            .iter()
            .filter(|f| f.state != FlightState::Terminal)
            .count()
    }
    pub(crate) fn attempts(&self, id: ImageId) -> u8 {
        self.images[&id].attempts
    }
    pub(crate) fn restrict_retained(&mut self, limit: usize) {
        assert!(limit <= RETAINED && limit >= self.retained_bytes());
        self.retained_limit = limit;
    }
    pub(crate) fn hold_completion(&mut self, invalid_size: bool, stale_first: bool) {
        let mut result = self
            .worker
            .as_ref()
            .unwrap()
            .results
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        if invalid_size {
            result.outcome.decoded.as_mut().unwrap().size_px = [0, 0];
        }
        if stale_first {
            assert_eq!(result.lease.attempt, 2);
            let mut lease = result.lease;
            lease.attempt = 1;
            let stale = DecodeResult {
                lease,
                outcome: DecodeOutcome {
                    selection: result.outcome.selection,
                    decoded: Err(DecodeError::InvalidDimensions),
                },
            };
            assert!(!self.consume(&egui::Context::default(), stale));
            assert!(self.lease == Some(result.lease));
        }
        assert!(self.held.replace(result).is_none());
    }
}

impl Default for ResourceManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ResourceManager {
    /// Borrow the currently installed presentation for this exact operation.
    /// No URL lookup, scheduling, diagnostic strings or texture leases.
    pub(crate) fn paint_image(
        &self,
        id: ImageId,
        generation: RequestId,
        epoch: u64,
        key: &str,
        current_manager: &TextureManagerId,
    ) -> gfx::paint::ImageState {
        use RasterDisposition as D;
        use gfx::paint::{ImageFailure as F, ImageState as S};
        let Some(entry) = self.images.get(&id) else {
            return S::Missing;
        };
        if !entry.attached
            || !entry.visible
            || entry.request_id != generation
            || entry.epoch != epoch
            || entry.key.as_ref() != key
        {
            return S::Suppressed;
        }
        match entry.load.phase {
            Phase::Queued | Phase::AwaitingStart | Phase::Receiving => return S::Loading,
            Phase::Cancelled => return S::Missing,
            Phase::Failed(_) => return S::Error(F::Acquisition),
            Phase::Acquired => {}
        }
        match entry.raster_disposition() {
            D::Waiting | D::Decoding | D::Dormant => S::Decoding,
            D::Validated {
                pixels,
                presentation: RasterPresentation::Ready,
            } => match &entry.presentation {
                Presentation::Ready {
                    texture,
                    manager,
                    size_px,
                } if *size_px == pixels.map(|n| n as usize) => {
                    if !manager.ptr_eq(current_manager) {
                        return S::Error(F::ManagerMismatch);
                    }
                    S::Ready {
                        texture_id: texture.id(),
                        size_px: pixels,
                    }
                }
                _ => S::Error(F::InvalidOutput),
            },
            D::Validated { presentation, .. } => S::Error(match presentation {
                RasterPresentation::TextureLimit => F::TextureLimit,
                RasterPresentation::RetainedLimit => F::RetainedLimit,
                RasterPresentation::ConversionAllocation => F::Conversion,
                RasterPresentation::Ready => F::InvalidOutput,
            }),
            D::UnsupportedFormat | D::UnsupportedFeature => S::Error(F::Unsupported),
            D::Malformed => S::Error(F::Malformed),
            D::Dimensions | D::ResourceLimit | D::Allocation => S::Error(F::DecodeLimit),
            D::WorkerUnavailable => S::Error(F::Worker),
            D::Discarded | D::RestartExhausted => S::Error(F::Retired),
            D::InconsistentOutput | D::NotAcquired => S::Error(F::InvalidOutput),
        }
    }
}

#[cfg(test)]
pub(crate) fn resolve_image_source(
    base_url: Option<&BrowserUrl>,
    source: &str,
) -> Option<BrowserUrl> {
    let source = strip_surrounding_html_ascii_whitespace(source);
    if source.is_empty() {
        return None;
    }
    match base_url {
        Some(base) => base.resolve(source).ok().map(|parsed| parsed.url),
        None => BrowserUrl::parse(source).ok().map(|parsed| parsed.url),
    }
}

#[cfg(test)]
fn strip_surrounding_html_ascii_whitespace(value: &str) -> &str {
    value.trim_matches(|character| {
        matches!(
            character,
            '\u{0009}' | '\u{000A}' | '\u{000C}' | '\u{000D}' | '\u{0020}'
        )
    })
}

// Opt-in for bounded, single-navigation observations. Separate from Worker
// so a disconnected channel cannot drop the only join handle.
#[cfg(feature = "conformance-observation")]
#[derive(Default)]
pub(crate) struct DecoderRetirement {
    pub(crate) handle: Option<std::thread::JoinHandle<()>>,
    pub(crate) failed: bool,
}

#[cfg(feature = "conformance-observation")]
impl ResourceManager {
    pub(crate) fn observe_pending(&self) -> bool {
        !self.queue.is_empty()
            || !self.flights.is_empty()
            || self.lease.is_some()
            || self.images.values().any(|e| {
                e.attached
                    && matches!(
                        e.raster_disposition(),
                        RasterDisposition::Waiting | RasterDisposition::Decoding
                    )
            })
    }
    pub(crate) fn observe_decoder(&self, id: ImageId) -> Option<ObservedDecoder> {
        let entry = self.images.get(&id)?;
        let texture = match &entry.presentation {
            Presentation::Ready { texture, .. } => Some(texture.id()),
            _ => None,
        };

        let selection = entry.completion.map(|v| v.0);
        let outcome = match &entry.presentation {
            Presentation::Ready { .. } => "Ready".into(),
            Presentation::DecodeFailed(reason) => format!("{reason:?}"),
            Presentation::Dormant => "Unissued".into(),
            _ => return None,
        };
        Some(ObservedDecoder {
            attempts: entry.attempts,
            signature: selection
                .and_then(|s| s.signature)
                .map(|v| format!("{v:?}")),
            selected: selection.and_then(|s| s.selected).map(|v| format!("{v:?}")),
            outcome,
            texture,
        })
    }
    pub(crate) fn observed_count(&self) -> usize {
        self.images.values().filter(|e| e.attached).count()
    }
    pub(crate) fn retirement_valid(&self) -> bool {
        self.retirement.as_ref().is_some_and(|r| {
            !r.failed
                && r.handle.is_some() == self.worker.is_some()
                && self
                    .images
                    .values()
                    .all(|e| e.attempts == 0 || r.handle.is_some())
        })
    }
}

#[cfg(feature = "conformance-observation")]
pub struct ObservedDecoder {
    pub attempts: u8,
    pub signature: Option<String>,
    pub selected: Option<String>,
    pub outcome: String,
    pub texture: Option<egui::TextureId>,
}

#[cfg(test)]
mod tests {
    use super::{ImageState, Phase, ResourceManager, strip_surrounding_html_ascii_whitespace};
    use addressing::BrowserUrl;
    use net::{BodyProgress, NetworkErrorKind, NetworkResponseInfo};
    use tools::common::MAX_IMAGE_BYTES;

    #[test]
    fn ai5f_decoder_cause_is_typed_but_attacker_chunk_names_never_reach_image_status() {
        let mut valid = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::new(1, 1))
            .write_to(&mut valid, image::ImageFormat::Png)
            .unwrap();
        // Insert an unknown critical chunk after the valid IHDR. Its CRC32
        // covers the four attacker-selected type bytes "PRIV".
        let mut bytes = valid.get_ref()[..33].to_vec();
        bytes.extend_from_slice(b"\0\0\0\0PRIV\x26\xc2\x2a\xed");
        bytes.extend_from_slice(&valid.get_ref()[33..]);
        let mut resources = ResourceManager::new();
        let url = "https://example.test/PRIVATE.png";
        let id = resources.request_image(1, url.into(), || Ok(()));
        resources.on_network_start(1, image_response(url));
        resources.on_network_chunk(1, url, &bytes);
        resources.on_network_done(
            1,
            image_response(url),
            BodyProgress::try_new(core_types::ResourceKind::Image, bytes.len()).unwrap(),
            None,
        );
        // Preserve the native disclosure proof independently of our earlier rejection.
        let cause = image::load_from_memory(&bytes).unwrap_err();
        assert!(matches!(cause, image::ImageError::Decoding(_)));
        assert!(
            cause.to_string().contains("PRIV"),
            "fixture must establish the original diagnostic leak"
        );
        resources.hold_completion(false, false);
        assert!(matches!(
            resources.held.as_ref().unwrap().outcome.decoded,
            Err(super::DecodeError::UnsupportedFeature(
                super::decoder::Feature::UnknownCriticalChunk
            ))
        ));
        assert!(resources.pump(&egui::Context::default()));
        assert!(
            matches!(resources.image_state(id), ImageState::Error { error, .. } if error == "image decoding failed")
        );
    }

    fn resolve_image_source(base: Option<&str>, source: &str) -> Option<String> {
        let base = base
            .and_then(|base| addressing::BrowserUrl::parse(base).ok())
            .map(|parsed| parsed.url);
        super::resolve_image_source(base.as_ref(), source).map(|url| url.as_str().to_owned())
    }

    fn image_response(url: &str) -> NetworkResponseInfo {
        NetworkResponseInfo::http(
            &addressing::ResourceAddress::new(
                BrowserUrl::parse(url).unwrap().url,
                addressing::ResourceKind::Image,
            ),
            url.into(),
            Some(url.into()),
            net::HttpStatus::try_from(200).unwrap(),
            net::HttpHeaders::new(),
        )
        .unwrap()
    }

    #[test]
    fn ak5_upload_checks_shape_length_side_and_capacity() {
        use super::{DecodedImage, Presentation, present};
        let ctx = egui::Context::default();
        let image = |size_px, len| DecodedImage {
            size_px,
            rgba: vec![0; len],
        };
        let side = ctx.input(|i| i.max_texture_side);
        assert!(side < 8192);
        assert!(matches!(
            present(
                &ctx,
                image([side + 1, 1], (side + 1) * 4),
                true,
                1,
                super::RETAINED
            ),
            Presentation::TextureLimit
        ));
        for n in [3, 5] {
            assert!(matches!(
                present(&ctx, image([1, 1], n), true, 1, 4),
                Presentation::DecodeFailed(super::DecodeError::InconsistentOutput)
            ));
        }
        assert!(matches!(
            present(&ctx, image([usize::MAX, 2], 0), true, 1, 4),
            Presentation::InvalidDimensions
        ));
        assert!(matches!(
            present(&ctx, image([1, 1], 4), true, 1, 3),
            Presentation::RetainedLimit
        ));
        assert!(matches!(
            present(&ctx, image([1, 1], 4), true, 1, 4),
            Presentation::Ready { .. }
        ));
    }

    fn raster_input(
        manager: &mut ResourceManager,
        url: &str,
        repaint: Option<app_api::RepaintHandle>,
    ) -> super::ImageId {
        let id = manager.request_image(7, url.into(), || Ok(()));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(1, 1)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        manager.on_network_start(7, image_response(url));
        manager.on_network_chunk(7, url, png.get_ref());
        manager.on_network_done(
            7,
            image_response(url),
            BodyProgress::try_new(core_types::ResourceKind::Image, png.get_ref().len()).unwrap(),
            repaint,
        );
        id
    }

    #[test]
    fn ak6_resource_evidence() {
        use super::{DecodeError, Presentation, RasterDisposition as D, RasterPresentation as P};
        let mut manager = ResourceManager::new();
        let id = raster_input(&mut manager, "https://example.test/ak6", None);
        let read = |m: &ResourceManager| m.intrinsic_evidence(id, 7, 0).unwrap().disposition;
        manager.hold_completion(false, false);
        assert_eq!(read(&manager), D::Decoding);
        assert!(manager.pump(&egui::Context::default()));
        assert!(manager.intrinsic_evidence(id, 6, 0).is_none());
        assert!(manager.intrinsic_evidence(id, 7, 1).is_none());
        let entry = manager.images.get_mut(&id).unwrap();
        entry.visible = false;
        let (selection, size) = entry.completion.unwrap();
        let validated = |presentation| D::Validated {
            pixels: [1, 1],
            presentation,
        };
        assert_eq!(entry.raster_disposition(), validated(P::Ready));
        for (state, expected) in [
            (Presentation::Dormant, D::Discarded),
            (Presentation::Decoding, D::Decoding),
            (Presentation::RestartExhausted, D::RestartExhausted),
            (Presentation::WorkerUnavailable, D::WorkerUnavailable),
            (Presentation::InvalidDimensions, D::Dimensions),
            (Presentation::TextureLimit, validated(P::TextureLimit)),
            (Presentation::RetainedLimit, validated(P::RetainedLimit)),
            (
                Presentation::DecodeFailed(DecodeError::Allocation),
                validated(P::ConversionAllocation),
            ),
        ] {
            entry.presentation = state;
            assert_eq!(entry.raster_disposition(), expected);
        }
        assert_eq!(size, Some([1, 1]));
        entry.completion = Some((selection, None));
        assert_eq!(entry.raster_disposition(), D::Allocation);
        entry.presentation = Presentation::DecodeFailed(DecodeError::InconsistentOutput);
        assert_eq!(entry.raster_disposition(), D::InconsistentOutput);
        entry.presentation = Presentation::TextureLimit;
        for bad in [None, Some([0, 1]), Some([8193, 1])] {
            entry.completion = Some((selection, bad));
            assert_eq!(entry.raster_disposition(), D::InconsistentOutput);
        }
        entry.attached = false;
        assert!(manager.intrinsic_evidence(id, 7, 0).is_none());
    }

    #[test]
    fn ak5_conservative_reservation_and_map_order() {
        let ctx = egui::Context::default();
        for capacity in [super::RETAINED - 1, super::RETAINED] {
            for reverse in [false, true] {
                let mut manager = ResourceManager::new();
                manager.restrict_retained(capacity);
                let first = "https://example.test/first";
                let second = "https://example.test/second";
                let a = manager.request_image(7, first.into(), || Ok(()));
                let b = manager.request_image(7, second.into(), || Ok(()));
                if reverse {
                    let one = manager.images.remove(&a).unwrap();
                    let two = manager.images.remove(&b).unwrap();
                    manager.images.insert(b, two);
                    manager.images.insert(a, one);
                }
                raster_input(&mut manager, second, None);
                let bypass = capacity == super::RETAINED;
                assert_eq!(manager.attempts(b), u8::from(bypass));
                raster_input(&mut manager, first, None);
                assert_eq!(manager.attempts(a), u8::from(!bypass));
                for id in if bypass { [b, a] } else { [a, b] } {
                    manager.hold_completion(false, false);
                    assert!(manager.pump(&ctx));
                    assert!(matches!(manager.image_state(id), ImageState::Ready(_)));
                }
                assert_eq!(manager.retained_bytes(), 8);
            }
        }
    }

    #[cfg(feature = "conformance-observation")]
    #[test]
    fn ak10_retains_handle_after_decoder_disconnect() {
        use std::{sync::mpsc, time::Duration};
        let mut manager = ResourceManager::new();
        manager.retirement = Some(Default::default());
        let url = "https://example.test/first";
        let id = manager.request_image(7, url.into(), || Ok(()));
        let (ready, rx) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        manager.gate_first_decode(id, ready, gate);
        assert_eq!(raster_input(&mut manager, url, None), id);
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(manager.observe_pending());
        drop(release);
        let handle = manager
            .retirement
            .as_ref()
            .unwrap()
            .handle
            .as_ref()
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !handle.is_finished() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::park_timeout(Duration::from_millis(1));
        }
        manager.pump(&egui::Context::default());
        assert!(!manager.retirement_valid());
        assert!(manager.worker.is_none());
        let handle = manager.retirement.take().unwrap().handle.unwrap();
        drop(manager);
        handle.join().unwrap();
    }

    #[test]
    fn ak5_worker_disconnect_releases_only_matching_credit_and_recovers() {
        for retire in [false, true] {
            disconnect_before_publication(retire);
        }
    }

    fn disconnect_before_publication(retire: bool) {
        use std::{
            sync::{Arc, mpsc},
            time::Duration,
        };
        const TIMEOUT: Duration = Duration::from_secs(5);
        struct Wake(mpsc::Sender<mpsc::Sender<()>>);
        impl app_api::Repaint for Wake {
            fn request_now(&self) {
                let (resume, wait) = mpsc::channel();
                if self.0.send(resume).is_ok() {
                    let _ = wait.recv_timeout(TIMEOUT);
                }
            }

            fn request_after(&self, _: Duration) {
                panic!("expected immediate wake");
            }
        }
        let (events, wakes) = mpsc::channel();
        let repaint: app_api::RepaintHandle = Arc::new(Wake(events));
        let mut manager = ResourceManager::new();
        let url = "https://example.test/first";
        let id = manager.request_image(7, url.into(), || Ok(()));
        let (ready, rx) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        manager.gate_first_decode(id, ready, gate);
        assert_eq!(raster_input(&mut manager, url, Some(repaint.clone())), id);
        rx.recv_timeout(TIMEOUT).unwrap();
        let ctx = egui::Context::default();
        let textures = super::texture_manager_id(&ctx);
        assert!(matches!(
            manager.paint_image(id, 7, 0, url, &textures),
            gfx::paint::ImageState::Decoding
        ));
        let input = Arc::downgrade(manager.images[&id].load.sealed.as_ref().unwrap());
        let lost = manager.lease.unwrap();
        if retire {
            manager.retire_images();
        }
        let sibling = raster_input(&mut manager, "https://example.test/sibling", Some(repaint));
        assert_eq!(manager.attempts(sibling), 0);
        let charged = manager.charged_bytes();
        assert!(wakes.try_recv().is_err());
        drop(release);
        // Drive exactly one pump per wake while the caller is still in its
        // callback. Neither loss nor publication may need another event.
        let resume = wakes.recv_timeout(TIMEOUT).expect("worker loss wake");
        assert_eq!(input.strong_count(), usize::from(!retire));
        assert!(manager.lease == Some(lost));
        assert_eq!(manager.pump(&ctx), !retire);
        if retire {
            assert_eq!(manager.charged_bytes(), charged - lost.capacity);
            assert!(matches!(manager.image_state(id), ImageState::Missing));
        } else {
            assert_eq!(manager.charged_bytes(), charged);
            assert!(matches!(
                manager.paint_image(id, 7, 0, url, &textures),
                gfx::paint::ImageState::Error(gfx::paint::ImageFailure::Worker)
            ));
            assert!(
                matches!(manager.image_state(id), ImageState::Error { error, .. } if error == "image worker unavailable")
            );
        }
        resume.send(()).unwrap();
        let current = manager.lease.unwrap();
        assert_eq!(current.id, sibling);
        let resume = wakes.recv_timeout(TIMEOUT).expect("sibling result wake");
        let mut stale = current;
        stale.generation += 1;
        let selection = manager.images[&sibling].input().unwrap().selection();
        assert!(!manager.consume(
            &ctx,
            super::DecodeResult {
                lease: stale,
                outcome: super::DecodeOutcome {
                    selection,
                    decoded: Err(super::DecodeError::Empty)
                }
            }
        ));
        assert!(manager.lease == Some(current));
        assert!(manager.pump(&ctx));
        assert!(manager.lease.is_none());
        assert!(matches!(manager.image_state(sibling), ImageState::Ready(_)));
        resume.send(()).unwrap();
        let worker = manager.worker.take().unwrap();
        drop(manager);
        worker.shutdown_for_test();
    }

    #[test]
    fn browser_resource_provider_resolves_typed_image_sources() {
        assert_eq!(
            resolve_image_source(
                Some("https://example.com/docs/page.html"),
                "\t\n\u{000C}\r ../hero.png \t\n\u{000C}\r"
            )
            .as_deref(),
            Some("https://example.com/hero.png")
        );
        assert_eq!(
            resolve_image_source(
                Some("https://ignored.example/"),
                " \thttps://cdn.example/hero.png\r\n"
            )
            .as_deref(),
            Some("https://cdn.example/hero.png")
        );
        assert_eq!(resolve_image_source(Some("https://example.com/"), ""), None);
        assert_eq!(
            resolve_image_source(Some("https://example.com/"), " \t\n\u{000C}\r"),
            None
        );
        assert_eq!(resolve_image_source(None, "relative.png"), None);
        assert_eq!(
            resolve_image_source(
                Some("https://ignored.example/base/"),
                "https://cdn.example/hero.png"
            )
            .as_deref(),
            Some("https://cdn.example/hero.png")
        );
    }

    #[test]
    fn image_source_url_boundary_preserves_resolution_and_failure_behavior() {
        for (base, source, expected) in [
            (
                Some("https://example.test/docs/page.html"),
                "../images/logo.png",
                Some("https://example.test/images/logo.png"),
            ),
            (
                Some("invalid base"),
                "HTTP://EXAMPLE.test:80/a/../b?q#f",
                Some("http://example.test/b?q#f"),
            ),
            (Some("invalid base"), "relative.png", None),
            (None, "https://example.test:70000/a.png", None),
            (
                Some("https://example.test/page"),
                "https://example.test:70000/a.png",
                None,
            ),
            (
                Some("https://example.test/docs/page"),
                "//cdn.test:443/a.png",
                Some("https://cdn.test/a.png"),
            ),
            (Some("about:blank"), "relative.png", None),
            (Some("about:blank"), "#image", Some("about:blank#image")),
            (None, "file:///tmp/image.png", Some("file:///tmp/image.png")),
            (None, "custom:image", Some("custom:image")),
            (
                Some("https://u:p@example.test/a/"),
                "../b.png?x=1&x=2#f",
                Some("https://u:p@example.test/b.png?x=1&x=2#f"),
            ),
        ] {
            assert_eq!(resolve_image_source(base, source).as_deref(), expected);
        }
    }

    #[test]
    fn qualified_url_resolution_matches_standard_expectations() {
        // Literal independent expectations; the production helper remains unchanged.
        for (source, expected) in [
            ("file://example.net/C:/", Some("file://example.net/C:/")),
            ("file:///w|/m", Some("file:///w:/m")),
            ("file://host//w|/m", Some("file://host//w|/m")),
            ("file:////w|/m", Some("file:////w|/m")),
            ("file://spider///", Some("file://spider///")),
            ("file:////foo", Some("file:////foo")),
            ("http://example.test/a^b", Some("http://example.test/a%5Eb")),
            (
                "http://example.test/a%5Eb",
                Some("http://example.test/a%5Eb"),
            ),
            ("non-special:opaque  ?hi", Some("non-special:opaque %20?hi")),
            ("https://xn--/", Some("https://xn--/")),
            ("a^b", Some("http://example.test/a%5Eb")),
        ] {
            assert_eq!(
                resolve_image_source(Some("http://example.test/page.html"), source).as_deref(),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn image_source_preprocessing_strips_only_html_ascii_whitespace() {
        let non_ascii_whitespace = "\u{00A0}https://cdn.example/hero.png\u{00A0}";
        assert_eq!(
            strip_surrounding_html_ascii_whitespace(non_ascii_whitespace),
            non_ascii_whitespace
        );
        assert_eq!(resolve_image_source(None, non_ascii_whitespace), None);
    }

    #[test]
    fn resource_limit_error_discards_buffered_image_bytes_and_blocks_decode() {
        let mut resources = ResourceManager::new();
        let url = "https://example.com/large.png".to_string();
        let image_id = resources.request_image(1, url.clone(), || Ok(()));
        resources.on_network_start(1, image_response(&url));

        resources.on_network_chunk(1, &url, &[1, 2, 3, 4]);
        let entry = resources.images.get(&image_id).expect("image entry");
        assert_eq!(entry.load.partial.len(), 4);
        assert!(matches!(entry.load.phase, Phase::Receiving));

        resources.on_network_error(
            1,
            &url,
            NetworkErrorKind::ResourceLimit(net::ResourceLimitKind::DecodedBody),
            format!(
                "image response exceeded byte limit of {} bytes",
                MAX_IMAGE_BYTES
            ),
        );

        let entry = resources
            .images
            .get(&image_id)
            .expect("image entry after error");
        assert!(
            entry.load.partial.capacity() == 0,
            "buffered bytes should be discarded"
        );
        assert!(matches!(
            resources.image_state(image_id),
            ImageState::Error { ref error, .. } if error.contains("exceeded byte limit")
        ));

        resources.on_network_done(
            1,
            image_response(&url),
            BodyProgress::try_new(core_types::ResourceKind::Image, 4).unwrap(),
            None,
        );
        assert!(matches!(
            resources.image_state(image_id),
            ImageState::Error { ref error, .. } if error.contains("exceeded byte limit")
        ));
    }

    #[test]
    fn on_network_chunk_over_local_limit_transitions_to_error_and_clears_buffer() {
        let mut resources = ResourceManager::new();
        let url = "https://example.com/too-large.png".to_string();
        let image_id = resources.request_image(1, url.clone(), || Ok(()));
        resources.on_network_start(1, image_response(&url));

        resources.on_network_chunk(1, &url, &vec![0_u8; MAX_IMAGE_BYTES]);
        resources.on_network_chunk(1, &url, &[1]);

        let entry = resources.images.get(&image_id).expect("image entry");
        assert!(
            entry.load.partial.capacity() == 0,
            "oversized image buffer should be cleared"
        );
        assert!(matches!(
            resources.image_state(image_id),
            ImageState::Error { ref error, .. } if error.contains("image too large")
        ));
    }
}
