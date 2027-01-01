//! Tab-level orchestration and streaming state.
//!
//! Invariants:
//! - Active request identity comes exclusively from the installed FetchRequest.
//!   A checked Tab-owned counter reserves every navigation identity exactly once.
//!   Pending navigation events are routed independently until response admission;
//!   only the active request can publish document/parser/subresource events.
//! - Loading combines parser completion with pending stylesheet work. Network
//!   completion and intermediate publications do not establish parser success.
//!   Document failure stays latched until navigation replaces the document.
//! - Each navigation accepts one HTML response start, after redirects resolve.
//!   Duplicate starts preserve streaming state; late HTML network events cannot
//!   reopen a terminal parser lifecycle.
//! - Each `Tab` owns its `PageState`, `ResourceManager`, and `DocumentInputState`.
//!   There is no cross-tab sharing of DOM, resources, or input state; any
//!   shared work must go through the bus/runtime layers.

mod css;
mod discovery;
mod dom_style;
mod events;
mod focus;
mod form_activation;
mod html;
mod image;
pub(crate) mod image_intrinsic;
mod load_observation;
mod static_stylesheet_observation;
mod stylesheet_fetch_observation;
mod text_edit;
#[cfg(feature = "conformance-observation")]
pub use crate::document_style::{
    CssRuntimeReceipt, HostEligibility, InlineType, SheetTitle, StylesheetDecodingOutcome,
    StylesheetSourceObservation,
};
#[cfg(feature = "conformance-observation")]
pub use crate::stylesheet_fetch::{
    StylesheetBodyEvidence, StylesheetCollectionStop, StylesheetErrorContext,
    StylesheetEvidenceOmission, StylesheetFetchFailure, StylesheetFetchOutcome,
    StylesheetFetchResult, StylesheetInstallationFailure, StylesheetInventoryError,
    StylesheetInventoryStorage, StylesheetProtocolFailure, StylesheetRequestEvidence,
    StylesheetResponseEvidence, StylesheetResponsePolicy, StylesheetResponseRejection,
    StylesheetRetentionFailure, StylesheetSourceFailure,
};
pub use form_activation::ControlActivationTarget;
#[cfg(feature = "conformance-observation")]
pub use state::CssRuntimeProgress;
pub use static_stylesheet_observation::{
    StaticStylesheetEntry, StaticStylesheetObservation, StaticStylesheetObservationError,
};
pub use stylesheet_fetch_observation::StylesheetFetchSnapshotError;
#[cfg(feature = "conformance-observation")]
pub use stylesheet_fetch_observation::{
    StylesheetFetchEntry, StylesheetFetchObservation, StylesheetFetchObservationError,
    StylesheetLiveAcquisition,
};
pub use text_edit::TextEditTarget;
mod parsed_document_observation;
pub use crate::page::image_discovery::debug::ImageDiscoverySnapshotError;
pub use crate::page::stylesheet_discovery::StylesheetDiscoverySnapshotError;
#[cfg(feature = "conformance-observation")]
pub use crate::page::stylesheet_discovery::{
    AlternateFact, AlternateTitleFact, DisabledFact, HrefObservation, InlineStyleText,
    LinkDiscovery, LinkPolicyFacts, LinkTypeFact, MediaFact, OccurrenceIndex, PolicyFact,
    RelationFacts, RelationKind, SetSelectionFact, StyleBlockDiscovery, StyleBlockLinkAttributes,
    StyleTextChunks, StyleTypeFact, StylesheetDependencyOrder, StylesheetDiscovery,
    StylesheetDiscoveryError, StylesheetDiscoveryLimit, StylesheetDiscoveryStorage,
    StylesheetHrefOutcome, StylesheetIndexDomain, StylesheetOccurrence, StylesheetSource,
    TitleFact,
};
pub use parsed_document_observation::ParsedDocumentSnapshotError;
#[cfg(feature = "conformance-observation")]
pub use parsed_document_observation::{
    DiagnosticAvailability, ParsedAddressScope, ParsedDocumentObservation, ParsedDocumentPhase,
    ParsedTreeScope,
};
mod nav;
mod state;
mod status;
#[cfg(test)]
pub(crate) mod tests;
mod ui;

#[cfg(feature = "conformance-observation")]
mod addressing_observation;
#[cfg(feature = "conformance-observation")]
pub use crate::page::addressing::BaseOutcome;
#[cfg(feature = "conformance-observation")]
pub use crate::page::css_resources::{
    CssBase, CssReferenceOutcome, CssSource, CssSourceReferences,
};
#[cfg(feature = "conformance-observation")]
pub use crate::page::html_resources::{
    HtmlReferenceBase, HtmlReferenceOutcome, HtmlResourceReference,
};
#[cfg(feature = "conformance-observation")]
pub use addressing_observation::{
    AddressingObservationError, AddressingRequestState, BaseSelectionObservation,
    DocumentAddressObservation,
};

pub use self::focus::FocusTarget;
pub use self::nav::NavigationError;
pub use self::state::{HistoryEntry, Tab};
pub use self::ui::PageFrameStatus;
pub use crate::focus::FocusDirection;
pub use dom_style::{inherited_color, page_background};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CommittedInputDocument {
    tab: core_types::TabId,
    request: core_types::RequestId,
    handle: core_types::DomHandle,
    version: core_types::DomVersion,
}

impl Tab {
    fn committed_input_document(&self) -> Option<CommittedInputDocument> {
        Some(CommittedInputDocument {
            tab: self.tab_id,
            request: self.active_document_request_id()?,
            handle: self.dom_handle?,
            version: self.dom_version,
        })
    }

    fn request_input_state_paint(&mut self) {
        use crate::rendering::{
            IntrinsicRenderInvalidationSource, render_intrinsic_invalidation_request,
        };

        self.request_render_work(render_intrinsic_invalidation_request(
            IntrinsicRenderInvalidationSource::InputStateChanged,
        ));
    }

    /// Pending native input and retained dirty work before frame preparation.
    #[cfg(feature = "conformance-observation")]
    pub fn pending_render_work_plan(&self) -> crate::rendering::RenderWorkPlan {
        self.page.derive_render_work_plan(&self.pending_render_work)
    }

    /// The last assigned domain. No identities are live during replacement
    /// until the new DOM is published.
    #[cfg(feature = "conformance-observation")]
    pub fn retained_identity_domain(&self) -> u64 {
        self.page.retained_layout_key_seed().identity_domain
    }

    /// Inspect committed document/base state and authored HTML/CSS references without
    /// issuing commands. Contents are redacted; this internal regression text is
    /// not a stable public schema or URL serialization interface.
    pub fn document_address_debug_snapshot(&self) -> Option<String> {
        self.page.document_address_debug_snapshot()
    }

    /// Observe committed form ownership with at most `max_rows` element rows.
    /// This internal diagnostic uses document-local node IDs and omits authored values.
    pub fn form_ownership_debug_snapshot(&self, max_rows: usize) -> Option<String> {
        self.page.dom.as_ref()?;
        Some(self.page.form_controls.ownership_debug_snapshot(max_rows))
    }

    /// Observe label and fieldset relationships without exposing authored captions or IDs.
    pub fn form_grouping_debug_snapshot(&self, max_rows: usize) -> Option<String> {
        self.page.dom.as_ref()?;
        Some(self.page.form_controls.grouping_debug_snapshot(max_rows))
    }

    /// Internal CSS match and paint-input diagnostics for committed controls.
    /// Authored values and option captions stay redacted.
    pub fn native_control_rendering_debug_snapshot(&self, max_rows: usize) -> Option<String> {
        self.page.dom.as_ref()?;
        Some(
            self.page
                .form_controls
                .native_rendering_debug_snapshot(&self.document_input, max_rows),
        )
    }

    /// Internal constraint validation diagnostics in committed tree order.
    /// Includes failure reasons and aggregate results without authored values.
    pub fn form_validity_debug_snapshot(&self, max_rows: usize) -> Option<String> {
        self.page.dom.as_ref()?;
        Some(
            self.page
                .form_controls
                .validity_debug_snapshot(&self.document_input, max_rows),
        )
    }

    /// Observe typed control state in tree order with at most `max_rows` rows.
    /// This internal diagnostic redacts names and values.
    pub fn form_control_state_debug_snapshot(&self, max_rows: usize) -> Option<String> {
        self.page.dom.as_ref()?;
        Some(
            self.page
                .form_controls
                .state_debug_snapshot(&self.document_input, max_rows),
        )
    }
}

#[cfg(feature = "conformance-observation")]
pub(crate) mod observation;
#[cfg(feature = "conformance-observation")]
pub use crate::page::StyleDependencyEvidence;
#[cfg(feature = "conformance-observation")]
pub use observation::{
    AssemblyEvidence, AssemblyObservationError, CompletedPageFrame, FrameElementStyle,
    FrameObservationError, StaticPageAssemblyObservation,
};

#[cfg(feature = "conformance-observation")]
pub use crate::resources::ObservedDecoder;
#[cfg(feature = "conformance-observation")]
pub use observation::images::{ObservedImage, ObservedImages, ObservedMedia};
