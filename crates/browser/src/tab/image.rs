pub(crate) mod bindings;
use super::Tab;
use super::image_intrinsic::{ImageChanges, ImageInputs};
use crate::page::image_discovery::debug::{ImageDiscoverySnapshot, ImageDiscoverySnapshotError};
use crate::resources::acquisition::Failure;
pub(super) use bindings::Bindings;
use bindings::{InventoryError, ReconcileCause};
use bus::CoreCommand;
use core_types::RequestId;
use net::{BodyProgress, NetworkErrorKind, NetworkResponseInfo};

impl Tab {
    pub(super) fn retire_document_images(&mut self) {
        self.resources.retire_images();
        self.image_bindings = Bindings::default();
        self.page.image_sources.clear();
        self.page.image_inputs = ImageInputs::default();
    }

    pub(super) fn reconcile_image_publication(&mut self, replaced: bool) -> ImageChanges {
        let prior = self.image_bindings.epoch;
        let epoch = prior.checked_add(u64::from(replaced));
        let result = epoch
            .ok_or(InventoryError::Epoch)
            .and_then(|epoch| self.install_image_selection(epoch, ReconcileCause::Dom));
        result
            .unwrap_or_else(|failure| self.discard_image_selection(epoch.unwrap_or(prior), failure))
    }

    fn install_image_selection(
        &mut self,
        epoch: u64,
        cause: ReconcileCause,
    ) -> Result<ImageChanges, InventoryError> {
        let publication = Bindings::stage(self, epoch, cause)?;
        let mut next = ImageInputs::stage(&publication.bindings.rows)?;
        let owners = publication
            .bindings
            .rows
            .iter()
            .filter_map(|row| Some((row.operation.ok()?, row.presents())));
        self.resources
            .install(publication.operations, owners, epoch)
            .map_err(|_| InventoryError::Allocation)?;
        let sources_changed =
            publication.fresh_responsive || self.page.image_sources != publication.sources;
        self.page.image_sources = publication.sources;
        self.image_bindings = publication.bindings;
        next.refresh(self);
        let mut delta = next.changes(&self.page.image_inputs);
        delta.resource |= sources_changed;
        self.page.image_inputs = next;
        Ok(delta)
    }

    fn discard_image_selection(&mut self, epoch: u64, failure: InventoryError) -> ImageChanges {
        let next = ImageInputs::default();
        let mut delta = next.changes(&self.page.image_inputs);
        delta.inventory_unavailable = true;
        delta.resource |= !self.page.image_sources.is_empty();
        self.page.image_sources.clear();
        self.resources.discard_associations();
        self.image_bindings = Bindings::failed(epoch, failure);
        self.page.image_inputs = next;
        delta
    }

    pub(super) fn reconcile_environment_images(&mut self) {
        if self.document_load.failure().is_some() {
            return;
        }
        let Some(environment) = self.page.environment_generation() else {
            return;
        };
        if !self
            .image_bindings
            .rows
            .iter()
            .any(bindings::Attachment::needs_environment_reconciliation)
            && self.image_bindings.environment_refusal.is_none()
        {
            return;
        }
        let stamp = self
            .admitted_image_inputs()
            .ok()
            .flatten()
            .map(|input| input.identity());
        if let Some(stamp) = stamp
            && self.image_bindings.environment_refusal == Some((stamp, environment))
        {
            return;
        }
        let epoch = self.image_bindings.epoch;
        let delta = match self.install_image_selection(epoch, ReconcileCause::Environment) {
            Ok(delta) => delta,
            Err(failure) => match stamp {
                Some(stamp) if self.image_bindings.stamp == Some(stamp) => {
                    let mut delta = ImageChanges::default();
                    for row in &mut self.image_bindings.rows {
                        if row.sensitive {
                            row.revoke(failure);
                            delta.resource |= self.page.image_sources.remove(&row.owner).is_some();
                            self.page
                                .image_inputs
                                .revoke_responsive_owner(row, &mut delta);
                        }
                    }
                    self.resources.retain_verified_image_owners(
                        self.image_bindings
                            .rows
                            .iter()
                            .filter_map(bindings::Attachment::entitlement),
                        stamp.1,
                        epoch,
                    );
                    self.image_bindings.environment_refusal = Some((stamp, environment));
                    delta
                }
                _ => {
                    let delta = self.discard_image_selection(epoch, failure);
                    self.image_bindings.environment_refusal =
                        stamp.map(|stamp| (stamp, environment));
                    delta
                }
            },
        };
        if delta.hints {
            self.page.invalidate_environment_image_hints();
        }
        if delta.resource {
            let request = self.page.invalidate_image_resource();
            self.pending_render_work.push(request);
        }
    }

    pub(super) fn dispatch_images(&mut self) {
        self.dispatch_images_after_pump(false);
    }

    pub(super) fn dispatch_images_after_pump(&mut self, consumed: bool) {
        let changed = self.dispatch_image_requests();
        self.reconcile_image_decodes(changed || consumed);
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
        let storage_session = &self.storage_session;
        self.resources.dispatch(
            generation,
            self.image_bindings.epoch,
            addresses.document_origin(),
            |request| {
                let request = request.with_storage_context(
                    storage_session.capture(),
                    net::StorageRequestContext::TopLevelDocument,
                );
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

    /// Accepted media inventory, paired with the frozen attachment rather
    /// than re-resolving a source or pumping worker events on observation.
    pub fn media_resource_debug_snapshot(&self) -> Result<String, ImageDiscoverySnapshotError> {
        use crate::page::image_discovery::debug::MediaLabel;
        let mut out = ImageDiscoverySnapshot::new()?;
        let bindings = &self.image_bindings;
        if bindings.stamp.is_none() {
            return match bindings.failure {
                Some(reason) => out.unavailable_fetch(format_args!("media {reason:?}")),
                None => out.unavailable_fetch(format_args!("media NoDocument")),
            };
        }
        let evidence = &bindings.media;
        for (index, row) in evidence.rows.iter().enumerate() {
            let label = MediaLabel(row);
            let written = if let Some(ordinal) = row.attachment {
                let attached = bindings
                    .rows
                    .get(ordinal)
                    .ok_or(ImageDiscoverySnapshotError::OutputLimit)?;
                let different_base = attached.uses_other_base(self.page.active_base_url());
                match attached.operation {
                    Err(reason) => out.structure(format_args!(
                        "media[{index}] {label} frozen-base-differs={different_base} unissued={reason:?}\n"
                    )),
                    Ok(id) => {
                        let phase = &self
                            .resources
                            .load(id)
                            .ok_or(ImageDiscoverySnapshotError::OutputLimit)?
                            .phase;
                        let decode = self
                            .resources
                            .decode_debug(id)
                            .ok_or(ImageDiscoverySnapshotError::OutputLimit)?;
                        out.structure(format_args!(
                            "media[{index}] {label} frozen-base-differs={different_base} phase={phase:?} {decode}\n"
                        ))
                    }
                }
            } else {
                out.structure(format_args!("media[{index}] {label}\n"))
            };
            if !written || !out.media_notices(evidence, index) {
                break;
            }
        }
        out.finish_media(evidence)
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
        let scheduled = self.resources.schedule_tab(self.repaint.as_ref());
        let mut inputs = std::mem::take(&mut self.page.image_inputs);
        let metadata_changed = inputs.refresh(self);
        self.page.image_inputs = inputs;
        if scheduled || changed || metadata_changed {
            let request = self.page.invalidate_image_resource();
            self.request_render_work(request);
        }
    }
}
