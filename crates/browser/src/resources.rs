use core_types::RequestId;
use net::{BodyProgress, NetworkErrorKind, NetworkResponseInfo};
pub(crate) mod acquisition;
use acquisition::{
    Acquisition, BODY_POOL, Failure, OPERATIONS, Phase, PreparedOperations, TRANSFERS, URL_LIMIT,
    body_available,
};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, mpsc};

#[cfg(test)]
use addressing::BrowserUrl;
use app_api::RepaintHandle;
use egui::{ColorImage, TextureHandle, TextureId, TextureOptions};
use gfx::paint::ImageProvider;
use tools::common::MAX_IMAGE_BYTES;

const MAX_IMAGE_PIXELS: usize = 16_777_216; // 4096 * 4096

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

struct DecodedImage {
    size_px: [usize; 2],
    rgba: Vec<u8>,
}

struct DecodeResult {
    id: ImageId,
    generation: RequestId,
    attempt: u8,
    decoded: Result<DecodedImage, image::ImageError>,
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

enum Presentation {
    Dormant,
    Decoding,
    Ready {
        texture: TextureHandle,
        size_px: [usize; 2],
    },
    DecodeFailed,
    InvalidDimensions,
    WorkerUnavailable,
    RestartExhausted,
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
    #[cfg(test)]
    completion_gate: Option<DecodeGate>,
}

impl ImageEntry {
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
            #[cfg(test)]
            completion_gate: None,
        }
    }

    fn retire(&mut self) {
        self.load = Acquisition::new(None, Phase::Failed(Failure::Retired), self.key.len());
        self.presentation = Presentation::Dormant;
    }

    fn launch(
        &mut self,
        id: ImageId,
        repaint: Option<RepaintHandle>,
        tx: &mpsc::Sender<DecodeResult>,
        leases: &mut HashMap<ImageId, Lease>,
    ) -> bool {
        if !self.visible || !matches!(self.presentation, Presentation::Dormant) {
            return false;
        }
        let Some(bytes) = self.load.sealed.clone() else {
            return false;
        };
        if self.attempts >= 2 {
            self.presentation = Presentation::RestartExhausted;
            return true;
        }
        let generation = self.request_id;
        self.attempts += 1;
        let attempt = self.attempts;
        if leases.try_reserve(1).is_err() {
            self.presentation = Presentation::WorkerUnavailable;
            return true;
        }
        leases.insert(
            id,
            Lease {
                generation,
                attempt,
                capacity: bytes.capacity(),
            },
        );
        self.presentation = Presentation::Decoding;
        let tx = tx.clone();
        let wake = repaint;
        #[cfg(test)]
        let gate = self.completion_gate.take();
        if std::thread::Builder::new()
            .spawn(move || {
                let decoded = decode_image(&bytes);
                drop(bytes);
                #[cfg(test)]
                if let Some(gate) = gate {
                    assert!(decoded.is_ok());
                    if !gate.wait() {
                        return;
                    }
                }
                let _ = tx.send(DecodeResult {
                    id,
                    generation,
                    attempt,
                    decoded,
                });
                if let Some(r) = wake {
                    r.request_now();
                }
            })
            .is_err()
        {
            leases.remove(&id);
            self.presentation = Presentation::WorkerUnavailable;
            return true;
        }
        false
    }
}

// A completion can outlive its document. Keep input capacity charged until
// the matching attempt has actually returned to the UI.
struct Lease {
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
    leases: HashMap<ImageId, Lease>,
    decode_done_rx: mpsc::Receiver<DecodeResult>,
    decode_done_tx: mpsc::Sender<DecodeResult>,
}

impl ResourceManager {
    pub fn new() -> Self {
        let (decode_done_tx, decode_done_rx) = mpsc::channel();
        Self {
            body_pool: BODY_POOL,
            next_image_id: 1,
            image_id_by_url: HashMap::new(),
            images: HashMap::new(),
            queue: VecDeque::new(),
            flights: VecDeque::new(),
            leases: HashMap::new(),
            decode_done_rx,
            decode_done_tx,
        }
    }

    pub(crate) fn load(&self, id: ImageId) -> Option<&Acquisition> {
        self.images.get(&id).map(|e| &e.load)
    }

    pub(crate) fn install(
        &mut self,
        operations: PreparedOperations,
        owners: impl Iterator<Item = (ImageId, bool)>,
        epoch: u64,
        repaint: Option<RepaintHandle>,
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
        for e in self.images.values_mut() {
            e.attached = false;
            e.visible = false;
        }
        for (id, presents) in owners {
            if let Some(e) = self.images.get_mut(&id) {
                e.attached = true;
                e.visible |= presents;
            }
        }
        for (id, e) in &mut self.images {
            if !e.attached {
                if e.epoch != epoch || e.load.phase != Phase::AwaitingStart {
                    e.retire();
                }
            } else if e.load.phase == Phase::Acquired {
                e.launch(*id, repaint.clone(), &self.decode_done_tx, &mut self.leases);
            }
        }
        Ok(())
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
        for (id, lease) in &self.leases {
            if self.images.get(id).is_none_or(|e| e.load.sealed.is_none()) {
                total = total.saturating_add(lease.capacity);
            }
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
            if full
                && (!self.flights.is_empty()
                    || self
                        .leases
                        .keys()
                        .any(|id| self.images.get(id).is_none_or(|e| e.load.sealed.is_none())))
            {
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
                Presentation::Ready { texture, size_px } => ImageState::Ready(ReadyImage {
                    id,
                    texture_id: texture.id(),
                    size_px: *size_px,
                }),
                Presentation::Decoding => ImageState::Decoding { id },
                Presentation::Dormant => ImageState::Missing,
                Presentation::DecodeFailed => error("image decoding failed"),
                Presentation::InvalidDimensions => error("decoded image size is not supported"),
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
            return e.visible;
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
            return e.visible;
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
            return e.visible;
        }
        e.launch(id, repaint, &self.decode_done_tx, &mut self.leases)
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
        e.visible
    }

    /// A matching completion may release a lease even when its document is gone.
    pub fn pump(&mut self, ctx: &egui::Context) -> bool {
        let mut changed = false;
        while let Ok(msg) = self.decode_done_rx.try_recv() {
            if self.leases.get(&msg.id).is_none_or(|lease| {
                lease.generation != msg.generation || lease.attempt != msg.attempt
            }) {
                continue;
            }
            self.leases.remove(&msg.id);
            let Some(e) = self.images.get_mut(&msg.id) else {
                continue;
            };
            if e.request_id != msg.generation
                || e.attempts != msg.attempt
                || !matches!(e.presentation, Presentation::Decoding)
            {
                continue;
            }
            e.presentation = match msg.decoded {
                Err(_) => Presentation::DecodeFailed,
                Ok(decoded) => {
                    let size = decoded.size_px;
                    let count = size[0].saturating_mul(size[1]);
                    if count == 0 || count > MAX_IMAGE_PIXELS {
                        Presentation::InvalidDimensions
                    } else if !e.visible {
                        if msg.attempt == 1 {
                            Presentation::Dormant
                        } else {
                            Presentation::RestartExhausted
                        }
                    } else {
                        let image = ColorImage::from_rgba_unmultiplied(size, &decoded.rgba);
                        let texture = ctx.load_texture("image", image, TextureOptions::LINEAR);
                        Presentation::Ready {
                            texture,
                            size_px: size,
                        }
                    }
                }
            };
            changed |= e.visible;
        }
        changed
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
    pub(crate) fn hold_completion(&self, invalid_size: bool, stale_first: bool) {
        let mut result = self
            .decode_done_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        if invalid_size {
            result.decoded.as_mut().unwrap().size_px = [0, 0];
        }
        if stale_first {
            assert_eq!(result.attempt, 2);
            self.decode_done_tx
                .send(DecodeResult {
                    id: result.id,
                    generation: result.generation,
                    attempt: 1,
                    decoded: Ok(DecodedImage {
                        size_px: [0, 0],
                        rgba: Vec::new(),
                    }),
                })
                .unwrap();
        }
        self.decode_done_tx.send(result).unwrap();
    }
}

impl Default for ResourceManager {
    fn default() -> Self {
        Self::new()
    }
}

fn decode_image(bytes: &[u8]) -> Result<DecodedImage, image::ImageError> {
    let img = image::load_from_memory(bytes)?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();

    Ok(DecodedImage {
        size_px: [w as usize, h as usize],
        rgba: rgba.into_raw(),
    })
}

impl ImageProvider for ResourceManager {
    fn image_state_by_url(&self, url: &str) -> gfx::paint::ImageState {
        match ResourceManager::image_state_by_url(self, url) {
            ImageState::Missing => gfx::paint::ImageState::Missing,
            ImageState::Loading { .. } => gfx::paint::ImageState::Loading,
            ImageState::Decoding { .. } => gfx::paint::ImageState::Decoding,
            ImageState::Ready(img) => gfx::paint::ImageState::Ready {
                texture_id: img.texture_id,
                size_px: img.size_px,
            },
            ImageState::Error { error, .. } => gfx::paint::ImageState::Error { error },
        }
    }

    fn image_intrinsic_size_px(&self, url: &str) -> Option<(u32, u32)> {
        ResourceManager::image_intrinsic_size_px(self, url)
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
        let done = resources
            .decode_done_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let cause = done.decoded.as_ref().err().expect("malformed PNG");
        assert!(matches!(cause, image::ImageError::Decoding(_)));
        assert!(
            cause.to_string().contains("PRIV"),
            "fixture must establish the original diagnostic leak"
        );
        assert!(resources.decode_done_tx.send(done).is_ok());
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
