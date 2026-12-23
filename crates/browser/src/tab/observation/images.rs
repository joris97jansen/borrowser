//! Passive AK evidence under the same accepted-frame borrow as AJ9.
//! Borrowed network records and texture identity are for correlation only.
use super::{CompletedPageFrame, Id, Tab};
use crate::resources::ObservedDecoder;
use std::thread::JoinHandle;

pub struct ObservedImages<'a> {
    pub owners: Vec<ObservedImage<'a>>,
    /// Current declaration order, independent of the frozen requests. A
    /// picture source has no image owner. Counts include deferred candidates.
    pub declarations: Vec<(Option<Id>, usize)>,
    pub media: Vec<ObservedMedia>,
    pub snapshots: [String; 6],
}

pub struct ObservedMedia {
    pub role: String,
    pub parent: Option<usize>,
    pub input: String,
    pub retrieval: Option<Result<addressing::ResourceCapability, addressing::UrlFailureKind>>,
    pub shadowed: bool,
    pub mime: String,
    pub condition: String,
    pub attachment: Option<usize>,
}

pub struct ObservedImage<'a> {
    pub owner: Id,
    pub source: String,
    pub occurrence: usize,
    pub candidate: Option<usize>,
    pub density: f64,
    pub presents: bool,
    pub operation: usize,
    pub visible: bool,
    pub dimensions: String,
    pub alt: String,
    pub natural: Option<[f64; 2]>,
    pub ratio: Option<[u32; 2]>,
    pub request: &'a net::FetchRequest,
    pub response: &'a net::NetworkResponseInfo,
    pub delivered: usize,
    pub retained: usize,
    pub failure: Option<net::NetworkErrorKind>,
    pub decoder: ObservedDecoder,
}

impl Tab {
    fn current_image_declarations(&self) -> Option<Vec<(Option<Id>, usize)>> {
        let batch = self.plan_image_fetches().ok()??;
        let mut selections = batch.selections().peekable();
        let mut rows = Vec::new();
        let mut remaining = 64usize;
        for declaration in batch.declarations() {
            let entries = declaration.entries().len();
            remaining = remaining.checked_sub(1)?.checked_sub(entries)?;
            let owner = selections
                .next_if(|item| item.declaration().occurrence() == declaration.occurrence())
                .map(|item| item.owner());
            rows.push((owner, entries));
        }
        selections.next().is_none().then_some(rows)
    }

    /// Enable single-worker accounting before the first navigation.
    pub fn track_image_decoder(&mut self) -> bool {
        if self.active_document_request_id().is_some() || self.resources.retirement.is_some() {
            return false;
        }
        self.resources.retirement = Some(Default::default());
        true
    }

    /// Consuming the Tab disconnects both channels before the owner can join.
    pub fn retire_observed_images(mut self) -> Option<(bool, Option<JoinHandle<()>>)> {
        let valid = self.resources.retirement_valid();
        self.resources
            .retirement
            .take()
            .map(|record| (valid, record.handle))
    }
}

impl CompletedPageFrame<'_> {
    pub fn image_work_pending(&self) -> bool {
        self.tab.resources.observe_pending()
    }

    /// None means incomplete, stale or outside this bounded observation profile.
    pub fn terminal_images(&self) -> Option<ObservedImages<'_>> {
        let tab = self.tab;
        let bindings = &tab.image_bindings;
        let evidence = &bindings.media;
        if self.image_work_pending()
            || !tab.resources.retirement_valid()
            || bindings.rows.len() > 8
            || evidence.rows.len() > 16
            || evidence.failure.is_some()
            || evidence.deferred_failure.is_some()
        {
            return None;
        }
        let mut owners = Vec::new();
        let mut operations = 0;
        for (index, (owner, intrinsic)) in tab.image_intrinsics().ok()?.enumerate() {
            let row = intrinsic.ok()?;
            let source = row.source?;
            let id = bindings.rows.get(index)?.operation.ok()?;
            let operation = bindings
                .rows
                .iter()
                .position(|binding| binding.operation == Ok(id))?;
            operations += usize::from(operation == index);
            let load = tab.resources.load(id)?;
            let availability = row.availability.ok()?;
            let request = load.request.as_ref()?;
            let response = load.selected.as_ref()?;
            let delivered = load.progress?.delivered_bytes();
            let retained = load.bytes().map_or(0, <[u8]>::len);
            let decoder = tab.resources.observe_decoder(id)?;
            if load.omission.is_some()
                || load.phase.pending()
                || load.observed != delivered
                || !load.partial.is_empty()
                || delivered == 0
                || response.original_url() != request.original_url()
                || tab.active_document_request_id() != Some(request.request_id())
            {
                return None;
            }
            use crate::resources::acquisition::{Failure, Phase};
            match (load.phase, load.transport_error) {
                (Phase::Acquired, None)
                    if retained == delivered
                        && decoder.attempts == u8::from(availability.visible) => {}
                (Phase::Failed(Failure::Network(kind)), Some(failure))
                    if failure == kind && retained == 0 && decoder.attempts == 0 => {}
                _ => return None,
            }
            let facts = row.authored;
            owners.push(ObservedImage {
                owner,
                source: format!("{:?}", source.kind()),
                occurrence: source.occurrence(),
                candidate: source.candidate_ordinal(),
                density: row.density?,
                presents: row.presents,
                operation,
                visible: availability.visible,
                dimensions: format!(
                    "{:?} {:?} {:?}",
                    facts.source, facts.dimensions.width, facts.dimensions.height
                ),
                alt: format!("{:?}", facts.alt),
                ratio: row.natural_ratio().map(|r| [r.0, r.1]),
                natural: row.natural_css_px.ok(),
                request,
                response,
                delivered,
                retained,
                failure: load.transport_error,
                decoder,
            });
        }
        if operations != tab.resources.observed_count() {
            return None;
        }
        let mut media = Vec::new();
        for row in &evidence.rows {
            let d = row.deferred.as_ref()?;
            if let Some(index) = row.attachment
                && owners.get(index)?.owner != row.element
            {
                return None;
            }
            media.push(ObservedMedia {
                role: format!("{:?}", row.role),
                parent: row.parent,
                input: format!("{:?}", d.reference.input),
                retrieval: d.reference.outcome,
                shadowed: d.shadowed,
                mime: format!("{:?}", d.mime),
                condition: format!("{:?}", d.media),
                attachment: row.attachment,
            });
        }
        Some(ObservedImages {
            owners,
            declarations: tab.current_image_declarations()?,
            media,
            snapshots: [
                tab.image_discovery_debug_snapshot().ok()?,
                tab.image_selection_debug_snapshot().ok()?,
                tab.image_fetch_debug_snapshot().ok()?,
                tab.image_decode_debug_snapshot().ok()?,
                tab.image_intrinsic_debug_snapshot().ok()?,
                tab.media_resource_debug_snapshot().ok()?,
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decoder_retirement_is_opt_in_and_consuming() {
        assert!(Tab::new(1).retire_observed_images().is_none());
        let mut tab = Tab::new(1);
        assert!(tab.track_image_decoder());
        assert!(!tab.track_image_decoder());
        assert!(matches!(tab.retire_observed_images(), Some((true, None))));
    }
    #[test]
    fn ak10_current_discovery_does_not_replace_a_frozen_request() {
        use bus::{CoreCommand, CoreEvent, DocumentPublication, DocumentPublicationPayload};
        use core_types::{DomHandle, DomVersion, ResourceKind};
        use html::DomPatch;
        let mut tab = Tab::new(1);
        assert!(tab.track_image_decoder());
        let (tx, rx) = std::sync::mpsc::channel();
        tab.set_bus_sender(tx);
        let url = "https://example.test/doc";
        tab.navigate_to_new(url.into()).unwrap();
        let CoreCommand::FetchStream { request, .. } = rx.try_recv().unwrap() else {
            panic!("document request")
        };
        let request_id = request.request_id();
        let mut headers = net::HttpHeaders::new();
        headers.append("content-type", b"text/html").unwrap();
        let response = net::NetworkResponseInfo::http(
            request.address(),
            url.into(),
            Some(url.into()),
            net::HttpStatus::try_from(200).unwrap(),
            headers,
        )
        .unwrap();
        tab.on_core_event(CoreEvent::NetworkStart {
            tab_id: 1,
            request_id,
            stylesheet_slot_id: None,
            kind: ResourceKind::Html,
            response,
        })
        .unwrap();
        let html = "<!doctype html><base href='/first/'><img src=item>";
        tab.on_core_event(CoreEvent::NetworkChunk {
            tab_id: 1,
            request_id,
            stylesheet_slot_id: None,
            kind: ResourceKind::Html,
            url: url.into(),
            bytes: html.as_bytes().to_vec(),
        })
        .unwrap();
        rx.try_iter().for_each(drop);
        let output = html::parse_document(html, html::HtmlParseOptions::default()).unwrap();
        let key = output
            .patches
            .iter()
            .find_map(|patch| match patch {
                DomPatch::CreateElement {
                    key, attributes, ..
                } if attributes.iter().any(|a| a.local_name() == "href") => Some(*key),
                _ => None,
            })
            .unwrap();
        let publish = |tab: &mut Tab, patches| {
            let from = tab.dom_version;
            tab.on_core_event(CoreEvent::DomPatchUpdate {
                tab_id: 1,
                request_id,
                publication: DocumentPublication {
                    handle: DomHandle(501),
                    document_mode: output.document_mode,
                    payload: DocumentPublicationPayload::Patch {
                        from,
                        to: from.next(),
                        patches,
                    },
                },
            })
            .unwrap();
        };
        assert_eq!(tab.dom_version, DomVersion::INITIAL);
        publish(&mut tab, output.patches);
        let CoreCommand::FetchStream {
            request,
            kind: ResourceKind::Image,
            ..
        } = rx.try_recv().unwrap()
        else {
            panic!("image request")
        };
        let operation = tab.image_bindings.rows[0].operation.unwrap();
        let id = tab.image_bindings.rows[0].owner;
        assert_eq!(request.original_url().path(), "/first/item");
        publish(
            &mut tab,
            vec![DomPatch::SetAttributes {
                key,
                attributes: vec![html::internal::unqualified_attribute("href", "/second/")],
            }],
        );
        for _ in 0..2 {
            assert_eq!(tab.current_image_declarations().unwrap(), [(Some(id), 0)]);
            let current = tab.plan_image_fetches().unwrap().unwrap();
            let job = current.jobs().next().unwrap();
            assert_eq!(job.owner(), id);
            assert_eq!(job.address().url().path(), "/second/item");
            assert_eq!(tab.image_bindings.rows[0].operation, Ok(operation));
            let frozen = tab
                .resources
                .load(operation)
                .unwrap()
                .request
                .as_ref()
                .unwrap();
            assert_eq!(frozen.original_url(), request.original_url());
            assert!(rx.try_recv().is_err());
        }
    }
}
