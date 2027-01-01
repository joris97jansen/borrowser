pub(crate) mod addressing;
pub(crate) mod css_resources;
mod debug;
pub(crate) use addressing::{DocumentAddressError, DocumentAddressState};
mod dom_mutation;
pub(crate) mod html_resources;
pub(crate) mod image_discovery;
pub(crate) mod stylesheet_discovery;
pub(crate) use html_resources::{HtmlReferenceOutcome, HtmlResourceReference};
mod image_sources;
mod retained_render_state;
mod style_cache;
mod style_phase;
mod stylesheets;
pub(crate) use image_sources::{ImageSourceBinding, selected_image_source};

pub(crate) use dom_mutation::{DomMutationFacts, PendingDomMutationFacts};
#[cfg(test)]
pub(crate) use style_cache::{PageStyleGenerations, StyleRecalcKind};
#[cfg(test)]
pub(crate) use style_cache::{
    dependency_artifact_build_count, reset_rule_collection_build_count,
    rule_collection_build_count, style_execution_build_count,
};
#[allow(unused_imports)]
pub(crate) use stylesheets::PageStylesheetReconcile;

use crate::form_controls::{FormControlIndex, reconcile_input_state_from_dom};
use crate::input_state::DocumentInputState;
use crate::rendering::environment::{EnvironmentUpdateError, RenderingEnvironment};
use crate::rendering::{
    CssStyleInvalidationSource, IntrinsicRenderInvalidationSource, PendingRenderWork,
    RenderInvalidationRequest, RenderWorkPlan, RenderWorkPlanInput, RetainedPaintArtifactKeySeed,
    RetainedPaintFrameResult, render_css_style_invalidation_request,
    render_dom_attribute_invalidation_request, render_intrinsic_invalidation_request,
};
use crate::tab::image_intrinsic::{ImageChanges, ImageInputs};
use gfx::input::ActiveTarget;
#[cfg(any(test, feature = "conformance-observation"))]
use gfx::paint::PaintArtifact;
use html::{
    Node,
    dom_utils::outline_from_dom,
    head::{HeadMetadata, extract_head_metadata},
};
#[cfg(test)]
use layout::RetainedLayoutArtifact;
use layout::{RetainedLayoutFrameResult, RetainedLayoutKeySeed};

/// Read-only status of AF metadata for later invalidation. The current style
/// artifact is validated independently of this index.
#[cfg(feature = "conformance-observation")]
pub enum StyleDependencyEvidence<'a> {
    Current(&'a css::StyleDependencyArtifact),
    Missing,
    IncompatibleKey,
    IncompatibleEnvironment,
}

pub(crate) use retained_render_state::AppliedCssStyleInvalidation;
use retained_render_state::RetainedRenderState;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct DomPublicationRenderInvalidation {
    intrinsic_requests: Vec<RenderInvalidationRequest>,
    css_style_request: Option<RenderInvalidationRequest>,
}

impl DomPublicationRenderInvalidation {
    #[cfg(test)]
    pub(crate) fn intrinsic_requests(&self) -> &[RenderInvalidationRequest] {
        &self.intrinsic_requests
    }

    #[cfg(test)]
    pub(crate) fn css_style_request(&self) -> Option<RenderInvalidationRequest> {
        self.css_style_request
    }

    /// Iterates intrinsic causes first, followed by the optional single
    /// publication-level CSS Style authorization.
    pub(crate) fn requests(&self) -> impl Iterator<Item = RenderInvalidationRequest> + '_ {
        self.intrinsic_requests
            .iter()
            .copied()
            .chain(self.css_style_request)
    }
}

pub struct PageState {
    pub(crate) addresses: Option<DocumentAddressState>,
    pub dom: Option<Box<Node>>,
    pub(crate) document_mode: Option<html::DocumentMode>,
    pub head: HeadMetadata,

    pub visible_text_cache: String,
    pub form_controls: FormControlIndex,

    pub(crate) image_sources: std::collections::HashMap<html::internal::Id, ImageSourceBinding>,
    pub(crate) image_inputs: ImageInputs,
    rendering: RetainedRenderState,
}

impl PageState {
    pub fn new() -> Self {
        Self {
            addresses: None,
            dom: None,
            document_mode: None,
            head: HeadMetadata::default(),
            visible_text_cache: String::new(),
            form_controls: FormControlIndex::default(),
            image_sources: std::collections::HashMap::new(),
            image_inputs: ImageInputs::default(),
            rendering: RetainedRenderState::new(),
        }
    }

    // Clear all state for new navigation
    pub(crate) fn reset_for_navigation(&mut self) {
        self.addresses = None;
        self.image_sources.clear();
        self.image_inputs = ImageInputs::default();
        self.dom = None;
        self.document_mode = None;
        self.head = HeadMetadata::default();
        self.visible_text_cache.clear();
        self.form_controls = FormControlIndex::default();
        self.rendering.reset_for_navigation();
    }

    pub(crate) fn begin_document(&mut self, addresses: DocumentAddressState) {
        self.addresses = Some(addresses);
    }

    pub(crate) fn document_url(&self) -> Option<&::addressing::BrowserUrl> {
        self.addresses
            .as_ref()
            .map(DocumentAddressState::document_url)
    }
    #[cfg(test)]
    pub(crate) fn fallback_base_url(&self) -> Option<&::addressing::BrowserUrl> {
        self.addresses
            .as_ref()
            .map(DocumentAddressState::fallback_base_url)
    }
    pub(crate) fn active_base_url(&self) -> Option<&::addressing::BrowserUrl> {
        self.addresses
            .as_ref()
            .map(DocumentAddressState::active_base_url)
    }

    /// Observe the current committed DOM and active base, not previously selected
    /// image/stylesheet URLs. None means no managed document is observable.
    pub(crate) fn html_resource_references(&self) -> Option<Vec<HtmlResourceReference>> {
        Some(html_resources::collect_html_resource_references(
            self.dom.as_deref()?,
            self.addresses.as_ref()?,
        ))
    }

    #[cfg(test)]
    pub(crate) fn start_nav(&mut self, url: &str) {
        self.reset_for_navigation();
        self.begin_document(
            DocumentAddressState::new(
                ::addressing::BrowserUrl::parse(url)
                    .expect("explicit test document URL")
                    .url,
            )
            .expect("supported test document creation context"),
        );
    }

    pub fn update_head_metadata(&mut self) {
        if let Some(dom) = self.dom.as_deref() {
            self.head = extract_head_metadata(dom);
        } else {
            self.head = HeadMetadata::default();
        }
    }

    #[cfg(test)]
    pub(crate) fn replace_dom(
        &mut self,
        dom: Box<Node>,
        facts: DomMutationFacts,
    ) -> DomPublicationRenderInvalidation {
        self.dom = Some(dom);
        if facts.document_replaced() {
            self.image_sources.clear();
            self.image_inputs = ImageInputs::default();
            self.rendering.document_styles.clear();
            self.rendering
                .reset_retained_identities_for_document_replacement();
        }
        self.mark_dom_changed(facts)
    }

    pub(crate) fn install_dom_publication(
        &mut self,
        dom: Box<Node>,
        document_mode: html::DocumentMode,
        facts: &DomMutationFacts,
    ) {
        self.document_mode = Some(document_mode);
        self.dom = Some(dom);
        if facts.document_replaced() {
            self.image_sources.clear();
            self.image_inputs = ImageInputs::default();
            self.rendering.document_styles.clear();
            self.rendering
                .reset_retained_identities_for_document_replacement();
        }
    }

    /// Live input may change the result of compound selectors or combinators
    /// anywhere in the document. Ordinary paint-only pages retain their style.
    pub(crate) fn invalidate_native_style(&mut self) {
        if let Some(mode) = self.document_mode
            && self
                .rendering
                .style_dependency_artifact_for_current_context(
                    css::SelectorMatchingEnvironment::new(mode),
                )
                .is_some_and(css::StyleDependencyArtifact::depends_on_live_native_state)
        {
            self.rendering.mark_native_style_dirty();
        }
    }

    pub(crate) fn invalidate_image_resource(&mut self) -> RenderInvalidationRequest {
        let request = render_intrinsic_invalidation_request(
            IntrinsicRenderInvalidationSource::ResourceStateChanged,
        );
        self.rendering.mark_dirty_for_request(request);
        request
    }

    #[cfg(test)]
    pub(crate) fn mark_dom_changed(
        &mut self,
        facts: DomMutationFacts,
    ) -> DomPublicationRenderInvalidation {
        self.finalize_dom_publication(facts, ImageChanges::default())
    }

    pub(crate) fn finalize_dom_publication(
        &mut self,
        facts: DomMutationFacts,
        images: ImageChanges,
    ) -> DomPublicationRenderInvalidation {
        self.rendering.mark_dom_generation_changed();

        if let Some(dom) = self.dom.as_deref() {
            self.rendering.reconcile_retained_identities_from_dom(dom);
        }

        let mut intrinsic_requests = intrinsic_dom_mutation_requests(&facts);
        if images.resource
            || facts
                .image_alt_changed((!images.inventory_unavailable).then_some(&self.image_inputs))
        {
            intrinsic_requests.push(render_intrinsic_invalidation_request(
                IntrinsicRenderInvalidationSource::ResourceStateChanged,
            ));
        }
        let css_facts = facts.to_css_style_change_facts();
        let attribute_views = facts.css_attribute_mutation_views();
        let text_views = facts.css_text_mutation_views();
        let document_mode = self
            .document_mode
            .expect("a committed DOM publication must establish document mode before invalidation");
        let matching_environment = css::SelectorMatchingEnvironment::new(document_mode);
        let decision = css::classify_style_invalidation_with_dependencies(
            css::StyleInvalidationInput::new(
                &css_facts,
                self.rendering
                    .style_dependency_artifact_for_current_context(matching_environment),
                matching_environment,
            )
            .with_image_hints_changed(images.hints)
            .with_attribute_mutations(attribute_views.as_deref())
            .with_text_mutations(text_views.as_deref()),
        );
        let css_style_request = self
            .rendering
            .apply_style_invalidation_decision(decision)
            .map(|authorization| {
                render_css_style_invalidation_request(
                    CssStyleInvalidationSource::DomPublication,
                    authorization,
                )
            });
        for request in intrinsic_requests.iter().copied().chain(css_style_request) {
            self.rendering.mark_dirty_for_request(request);
        }
        self.rendering.last_dom_mutation_facts = Some(facts);
        DomPublicationRenderInvalidation {
            intrinsic_requests,
            css_style_request,
        }
    }

    pub(crate) fn update_frame_environment(
        &mut self,
        facts: RenderingEnvironment,
        atlas_width: usize,
    ) -> Result<Option<RenderInvalidationRequest>, EnvironmentUpdateError> {
        self.rendering.update_environment(facts, Some(atlas_width))
    }

    #[cfg(test)]
    pub(crate) fn update_environment(
        &mut self,
        facts: RenderingEnvironment,
    ) -> Result<Option<RenderInvalidationRequest>, EnvironmentUpdateError> {
        self.rendering.update_environment(facts, None)
    }

    pub(crate) fn image_environment(&self) -> Option<RenderingEnvironment> {
        self.rendering
            .environment
            .map(|environment| environment.facts)
    }

    pub(crate) fn invalidate_environment_image_hints(&mut self) {
        let _ = self.rendering.apply_style_invalidation_decision(
            css::StyleInvalidationDecision::image_dimensions_changed(),
        );
    }

    pub(crate) fn layout_fragmentation(&self) -> layout::FragmentationContext {
        self.rendering.layout_fragmentation()
    }

    pub(crate) fn environment_generation(
        &self,
    ) -> Option<crate::rendering::environment::EnvironmentGeneration> {
        self.rendering.environment.map(|state| state.generation)
    }

    pub(crate) fn derive_render_work_plan(
        &self,
        pending_work: &PendingRenderWork,
    ) -> RenderWorkPlan {
        RenderWorkPlan::derive(RenderWorkPlanInput {
            has_dom: self.dom.is_some(),
            retained_style_artifacts: self.rendering.retained_style_artifact_state(),
            retained_layout_artifacts: self.rendering.retained_layout_artifact_state(),
            retained_paint_artifacts: self.rendering.retained_paint_artifact_state(),
            retained_dirty_state: self.rendering.dirty_state(),
            pending_work,
        })
        .with_environment_work(self.environment_work())
    }

    pub(crate) fn environment_work(
        &self,
    ) -> Option<crate::rendering::environment::EnvironmentWork> {
        self.rendering.environment_work()
    }

    pub(crate) fn finish_environment_work(&mut self) {
        self.rendering.finish_environment_work();
    }

    pub(crate) fn retained_layout_key_seed(&self) -> RetainedLayoutKeySeed {
        self.rendering.retained_layout_key_seed()
    }

    #[cfg(test)]
    pub(crate) fn retained_layout_artifact(&self) -> Option<&RetainedLayoutArtifact> {
        self.rendering.retained_layout_artifact()
    }

    #[cfg(any(test, feature = "conformance-observation"))]
    pub(crate) fn retained_paint_artifact(&self) -> Option<&PaintArtifact> {
        self.rendering.retained_paint_artifact()
    }

    pub(crate) fn retained_paint_key_seed(&self) -> RetainedPaintArtifactKeySeed {
        self.rendering.retained_paint_key_seed()
    }

    pub(crate) fn record_layout_frame_result(&mut self, result: RetainedLayoutFrameResult) {
        self.rendering.record_layout_frame_result(result);
    }

    pub(crate) fn record_paint_frame_result(&mut self, result: RetainedPaintFrameResult) {
        self.rendering.record_paint_frame_result(result);
    }

    #[cfg(feature = "conformance-observation")]
    pub(crate) fn accepts_observed_artifacts(
        &self,
        draft: &crate::tab::observation::FrameDraft,
    ) -> bool {
        let retained = &self.rendering;
        let initial = draft.layout.initial_containing_block();
        let fragmentation = self.layout_fragmentation();
        let width_matches = if fragmentation.page().is_some() {
            draft.layout_viewport_width == initial.width().get()
        } else {
            layout::RetainedViewportWidthKey::from_css_px(draft.layout_viewport_width)
                == draft.layout.key().viewport_width
        };
        self.environment_generation() == Some(draft.environment_generation)
            && draft.layout.key()
                == retained
                    .retained_layout_key_seed()
                    .for_fragmentation(initial, fragmentation)
            && !retained.style_dirty()
            && !retained.layout_dirty()
            && !retained.paint_dirty()
            && retained.style_cache_matches_current_key()
            && draft.style_key == retained.current_style_artifact_key()
            && width_matches
            && retained
                .retained_layout_artifact()
                .is_some_and(|a| a.key() == draft.layout.key())
            && draft.paint_key
                == retained
                    .retained_paint_key_seed()
                    .for_layout_key(draft.layout.key())
            && retained
                .paint_cache
                .as_ref()
                .is_some_and(|a| a.key == draft.paint_key)
            && self.accepted_style_artifacts(draft).is_some()
    }

    #[cfg(feature = "conformance-observation")]
    pub(crate) fn accepted_style_artifacts(
        &self,
        draft: &crate::tab::observation::FrameDraft,
    ) -> Option<(&css::ResolvedDocumentStyle, &css::ComputedDocumentStyle)> {
        let cache = self.rendering.style_cache.as_ref()?;
        let environment = css::SelectorMatchingEnvironment::new(self.document_mode?);
        (self.rendering.style_cache_matches_current_key()
            && cache.key == draft.style_key
            && cache.key == self.rendering.current_style_artifact_key()
            && cache.resolved.matching_environment() == environment
            && cache.computed.matching_environment() == environment)
            .then_some((&cache.resolved, &cache.computed))
    }

    #[cfg(feature = "conformance-observation")]
    pub(crate) fn style_dependency_evidence(&self) -> StyleDependencyEvidence<'_> {
        let Some(entry) = self.rendering.style_dependency_cache.as_ref() else {
            return StyleDependencyEvidence::Missing;
        };
        if entry.key != self.rendering.current_style_dependency_key() {
            return StyleDependencyEvidence::IncompatibleKey;
        }
        let Some(mode) = self.document_mode else {
            return StyleDependencyEvidence::IncompatibleEnvironment;
        };
        if !entry
            .artifact
            .matches_environment(css::SelectorMatchingEnvironment::new(mode))
            || !entry
                .artifact
                .matches_media(self.rendering.media_environment())
        {
            return StyleDependencyEvidence::IncompatibleEnvironment;
        }
        StyleDependencyEvidence::Current(&entry.artifact)
    }

    #[cfg(all(test, feature = "conformance-observation"))]
    pub(crate) fn set_style_dependency_evidence_for_tests(
        &mut self,
        artifact: Option<css::StyleDependencyArtifact>,
        mismatch_key: bool,
    ) {
        let mut key = self.rendering.current_style_dependency_key();
        if mismatch_key {
            key.stylesheet_generation = key
                .stylesheet_generation
                .checked_add(1)
                .expect("test generation");
        }
        self.rendering.style_dependency_cache =
            artifact.map(|artifact| style_cache::PageStyleDependencyCache { key, artifact });
    }

    /// Corrupt only the retained CSS environment for a frame-observation
    /// regression. The artifact key remains current so the environment guard
    /// is exercised independently of ordinary stale-key rejection.
    #[cfg(all(test, feature = "conformance-observation"))]
    pub(crate) fn replace_style_artifacts_for_tests(
        &mut self,
        resolved: css::ResolvedDocumentStyle,
        computed: css::ComputedDocumentStyle,
    ) {
        let cache = self
            .rendering
            .style_cache
            .as_mut()
            .expect("retained style pair");
        cache.resolved = resolved;
        cache.computed = computed;
    }

    pub fn outline(&self, cap: usize) -> Vec<String> {
        if let Some(dom_ref) = self.dom.as_deref() {
            outline_from_dom(dom_ref, cap)
        } else {
            Vec::new()
        }
    }

    pub fn update_visible_text_cache(&mut self) {
        self.visible_text_cache.clear();
        if let Some(dom) = self.dom.as_deref() {
            html::dom_utils::collect_visible_text(dom, &mut self.visible_text_cache);
        }
    }

    pub(crate) fn reconcile_form_controls(&mut self, input: &mut DocumentInputState) -> bool {
        let Some(dom) = self.dom.as_deref() else {
            return false;
        };
        let old_focus = input.interaction.focused_node_id;
        if matches!(input.interaction.active, Some(ActiveTarget::Label(_))) {
            // A new publication can change which control the pressed label represents.
            input.interaction.active = None;
        }
        let (controls, presentation_changed) = reconcile_input_state_from_dom(
            &mut input.input_values,
            dom,
            Some(&self.form_controls),
            |id| input.interaction.retire_control(id),
        );
        let previous_pick_count = input.option_picks.len();
        controls.reconcile_option_picks(&mut input.option_picks);
        let caption_changed = previous_pick_count != input.option_picks.len()
            || controls.select_captions_changed(&self.form_controls, &input.option_picks);
        self.form_controls = controls;
        presentation_changed || caption_changed || old_focus != input.interaction.focused_node_id
    }
}

fn intrinsic_dom_mutation_requests(facts: &DomMutationFacts) -> Vec<RenderInvalidationRequest> {
    let mut requests = Vec::new();
    if facts.document_replaced() {
        requests.push(render_intrinsic_invalidation_request(
            IntrinsicRenderInvalidationSource::DocumentReplaced,
        ));
    }
    if facts.tree_topology_or_order_operation() {
        requests.push(render_intrinsic_invalidation_request(
            IntrinsicRenderInvalidationSource::DomStructureChanged,
        ));
    }
    if facts.attributes().changed() {
        requests.push(render_dom_attribute_invalidation_request(
            facts.layout_attributes_changed(),
        ));
    }
    if facts.text().changed() {
        requests.push(render_intrinsic_invalidation_request(
            IntrinsicRenderInvalidationSource::DomTextChanged,
        ));
    }
    if facts.unclassified_patch_count() > 0 {
        requests.push(render_intrinsic_invalidation_request(
            IntrinsicRenderInvalidationSource::DomMutationUnclassified,
        ));
    }
    requests
}

impl Default for PageState {
    fn default() -> Self {
        Self::new()
    }
}
