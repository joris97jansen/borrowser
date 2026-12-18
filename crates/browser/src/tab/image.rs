pub(crate) mod bindings;
use super::Tab;
use crate::page::image_discovery::debug::{ImageDiscoverySnapshot, ImageDiscoverySnapshotError};
use crate::rendering::{IntrinsicRenderInvalidationSource, render_intrinsic_invalidation_request};
use crate::resources::acquisition::Failure;
pub(super) use bindings::Bindings;
use bindings::InventoryError;
use bus::CoreCommand;
use core_types::RequestId;
use net::{BodyProgress, NetworkErrorKind, NetworkResponseInfo};

impl Tab {
    pub(super) fn retire_document_images(&mut self) {
        self.resources.retire_images();
        self.image_bindings = Bindings::default();
        self.page.image_sources.clear();
    }

    pub(super) fn discover_images(&mut self, replaced: bool) {
        let prior = self.image_bindings.epoch;
        let epoch = prior.checked_add(u64::from(replaced));
        let result = epoch.ok_or(InventoryError::Epoch).and_then(|epoch| {
            let publication = Bindings::stage(self, epoch)?;
            let owners = publication
                .bindings
                .rows
                .iter()
                .filter_map(|a| Some((a.operation.ok()?, a.presents())));
            self.resources
                .install(publication.operations, owners, epoch)
                .map_err(|_| InventoryError::Allocation)?;
            let changed = self.page.image_sources != publication.sources;
            self.page.image_sources = publication.sources;
            self.image_bindings = publication.bindings;
            Ok(changed)
        });
        let changed = result.unwrap_or_else(|failure| {
            let removed = !self.page.image_sources.is_empty();
            self.page.image_sources.clear();
            self.resources.discard_associations();
            self.image_bindings = Bindings::failed(epoch.unwrap_or(prior), failure);
            removed
        });
        if changed {
            self.image_resource_state_changed();
        }
        self.dispatch_images();
    }

    pub(super) fn dispatch_images(&mut self) {
        let changed = self.dispatch_image_requests();
        // Also runs after pumping a completion, even when a failed document
        // can only present already acquired preview images.
        self.reconcile_image_decodes(changed);
    }

    fn dispatch_image_requests(&mut self) -> bool {
        let Some(generation) = self.active_document_request_id() else {
            return false;
        };
        if self.document_load.failure().is_some()
            || !self.image_bindings.current(self.tab_id, generation)
        {
            return false;
        }
        let Some(addresses) = &self.page.addresses else {
            return false;
        };
        let tab_id = self.tab_id;
        let tx = self.cmd_tx.as_ref();
        self.resources.dispatch(
            generation,
            self.image_bindings.epoch,
            addresses.document_origin(),
            |request| {
                let command = CoreCommand::try_fetch_stream(
                    tab_id,
                    None,
                    core_types::ResourceKind::Image,
                    request,
                )
                .map_err(Failure::Admission)?;
                tx.ok_or(Failure::NoSender)?
                    .send(command)
                    .map_err(|_| Failure::Disconnected)
            },
        )
    }

    /// Internal regression evidence. This query never reconciles or drains work.
    pub fn image_fetch_debug_snapshot(&self) -> Result<String, ImageDiscoverySnapshotError> {
        let mut out = ImageDiscoverySnapshot::new()?;
        let bindings = &self.image_bindings;
        if bindings.stamp.is_none() {
            return out.unavailable_fetch(format_args!("{:?}", bindings.failure));
        }
        for (index, row) in bindings.rows.iter().enumerate() {
            let kind = row.source.map(|s| s.kind());
            let occurrence = row.source.map(|s| s.occurrence());
            let candidate = row.source.and_then(|s| s.candidate_ordinal());
            let density = row.density;
            let written = match row.operation {
                Err(reason) => out.structure(format_args!(
                    "owner={index} source={kind:?} occurrence={occurrence:?} candidate={candidate:?} \
                     density={density:?} unissued={reason:?}\n"
                )),
                Ok(id) => {
                    let Some(load) = self.resources.load(id) else {
                        return Err(ImageDiscoverySnapshotError::OutputLimit);
                    };
                    let shared = bindings.rows[..index]
                        .iter().position(|a| a.operation == Ok(id)).unwrap_or(index);
                    let response = load.response();
                    let status = response.and_then(|r| r.status_code());
                    let http_error = response.and_then(|r| r.status()).map(|s| s.is_http_error());
                    let hops = response.map(|r| r.redirect_chain().len());
                    let provenance = load.response_role();
                    out.structure(format_args!(
                        "owner={index} source={kind:?} occurrence={occurrence:?} candidate={candidate:?} \
                         density={density:?} operation={shared} phase={:?} response={provenance:?} \
                         status={status:?} http-error={http_error:?} hops={hops:?} mime={:?} \
                         observed={} delivered={:?} retained={} transport={:?} omission={:?}\n",
                        load.phase,
                        load.declaration(),
                        load.observed,
                        load.progress.map(|p| p.delivered_bytes()),
                        load.bytes().map_or(0, <[u8]>::len),
                        load.transport_error,
                        load.omission
                    ))
                }
            };
            if !written {
                break;
            }
        }
        out.finish_fetch(bindings.rows.len())
    }

    /// Internal evidence in binding order. Reading this never consumes a result.
    pub fn image_decode_debug_snapshot(&self) -> Result<String, ImageDiscoverySnapshotError> {
        let bindings = &self.image_bindings;
        let mut out = ImageDiscoverySnapshot::new()?;
        if bindings.stamp.is_none() {
            return out.unavailable_fetch(format_args!("{:?}", bindings.failure));
        }
        for (index, row) in bindings.rows.iter().enumerate() {
            let written = match row.operation {
                Err(reason) => out.structure(format_args!("owner={index} unissued={reason:?}\n")),
                Ok(id) => {
                    let first = bindings.rows[..index]
                        .iter()
                        .position(|a| a.operation == Ok(id))
                        .unwrap_or(index);
                    let evidence = self
                        .resources
                        .decode_debug(id)
                        .ok_or(ImageDiscoverySnapshotError::OutputLimit)?;
                    out.structure(format_args!(
                        "owner={index} operation={first} presents={} {evidence}\n",
                        row.presents()
                    ))
                }
            };
            if !written {
                break;
            }
        }
        out.finish_fetch(bindings.rows.len())
    }

    pub(super) fn on_image_network_start(
        &mut self,
        request_id: RequestId,
        response: NetworkResponseInfo,
    ) {
        if self.resources.on_network_start(request_id, response) {
            self.image_resource_state_changed();
        }
    }
    pub(super) fn on_image_network_chunk(
        &mut self,
        request_id: RequestId,
        url: String,
        bytes: Vec<u8>,
    ) {
        if self.resources.on_network_chunk(request_id, &url, &bytes) {
            self.image_resource_state_changed();
        }
    }
    pub(super) fn on_image_network_done(
        &mut self,
        request_id: RequestId,
        response: NetworkResponseInfo,
        body: BodyProgress,
    ) {
        if self
            .resources
            .on_network_done(request_id, response, body, None)
        {
            self.image_resource_state_changed();
        }
        self.dispatch_images();
    }
    pub(super) fn on_image_network_error(
        &mut self,
        request_id: RequestId,
        url: String,
        kind: NetworkErrorKind,
        response: Option<NetworkResponseInfo>,
        body: Option<BodyProgress>,
    ) {
        if self
            .resources
            .image_error(request_id, &url, kind, response, body)
        {
            self.image_resource_state_changed();
        }
        self.dispatch_images();
    }

    pub(super) fn image_resource_state_changed(&mut self) {
        // A terminal start/chunk failure or abort can unblock a waiter.
        self.reconcile_image_decodes(true);
    }

    fn reconcile_image_decodes(&mut self, changed: bool) {
        if self.resources.schedule_tab(self.repaint.as_ref()) || changed {
            self.request_render_work(render_intrinsic_invalidation_request(
                IntrinsicRenderInvalidationSource::ResourceStateChanged,
            ));
        }
    }
}
