use crate::document_style::DocumentStyleSet;
use crate::rendering::environment::{
    EnvironmentChange, EnvironmentChanges, EnvironmentUpdateError, EnvironmentWork,
    RenderingEnvironment, RenderingTarget, RetainedEnvironment,
};
use crate::rendering::{
    DirtyEntry, DirtyPhase, DirtyReason, DirtyScope, DirtyStateDebugSnapshot,
    FrameLocalIdentityState, RenderArtifactState, RenderDirtyState, RenderEpoch,
    RenderInvalidationEntryPoint, RenderPipelineDebugSnapshot, RetainedLayoutArtifactAction,
    RetainedLayoutArtifactDebugSnapshot, RetainedLayoutArtifactState, RetainedLayoutArtifactStats,
    RetainedPaintArtifactAction, RetainedPaintArtifactDebugSnapshot, RetainedPaintArtifactKey,
    RetainedPaintArtifactKeySeed, RetainedPaintArtifactState, RetainedPaintArtifactStats,
    RetainedPaintFrameAction, RetainedPaintFrameResult, RetainedRenderGenerationDebugSnapshot,
    RetainedRenderIdentityMap, RetainedRenderStateDebugSnapshot, RetainedStyleArtifactAction,
    RetainedStyleArtifactDebugSnapshot, RetainedStyleArtifactKey, RetainedStyleArtifactState,
    RetainedStyleArtifactStats,
};
use crate::rendering::{
    IntrinsicRenderInvalidationSource, RenderInvalidationRequest,
    render_intrinsic_invalidation_request,
};
use css::{
    ComputedDocumentStyleInvalidationImpact, ComputedStyleReuseStats, StyleChangeFacts,
    StyleInvalidationDecision, StyleInvalidationPlan, classify_style_invalidation,
    merge_style_invalidation_plans,
};
use gfx::paint::PaintArtifact;
use html::Node;
use layout::{
    RetainedLayoutArtifact, RetainedLayoutFallbackReason, RetainedLayoutFrameAction,
    RetainedLayoutFrameResult, RetainedLayoutKeySeed,
};

use super::style_cache::{
    PageStyleCache, PageStyleDependencyCache, PageStyleDependencyKey, PageStyleGenerations,
    StyleRecalcKind,
};

/// One-shot proof that CSS classified and the retained-style owner applied a
/// non-empty invalidation plan. Only this module can construct it.
pub(crate) struct AppliedCssStyleInvalidation {
    _private: (),
}

fn initial_document_style_change() -> StyleChangeFacts {
    StyleChangeFacts::dom_publication(
        css::DomStyleChangeFacts::builder()
            .document_replaced()
            .build(),
    )
}

/// Retained rendering state owned by `PageState`.
///
/// This groups the page-local rendering artifacts and invalidation metadata
/// that survive across updates. Borrow-backed style trees, layout trees, and
/// paint output remain outside this struct by contract.
#[derive(Debug)]
pub(super) struct RetainedRenderState {
    pub(super) render_epoch: RenderEpoch,
    pub(super) environment: Option<RetainedEnvironment>,
    atlas_width: Option<usize>,
    pending_environment: EnvironmentChanges,
    environment_updated: bool,
    pub(super) document_styles: DocumentStyleSet,
    pub(super) generations: PageStyleGenerations,
    pub(super) style_cache: Option<PageStyleCache>,
    pub(super) native_style_dirty: bool,
    pub(super) style_dependency_cache: Option<PageStyleDependencyCache>,
    pub(super) last_style_invalidation_decision: Option<String>,
    pub(super) dirty_state: RenderDirtyState,
    pub(super) last_dom_mutation_facts: Option<super::DomMutationFacts>,
    pub(super) pending_style_invalidation: Option<StyleInvalidationPlan>,
    pub(super) last_style_recalc: Option<StyleRecalcKind>,
    pub(super) last_style_reuse: Option<ComputedStyleReuseStats>,
    pub(super) style_artifact_stats: RetainedStyleArtifactStats,
    pub(super) last_style_artifact_action: RetainedStyleArtifactAction,
    pub(super) layout_cache: Option<RetainedLayoutArtifact>,
    pub(super) layout_artifact_stats: RetainedLayoutArtifactStats,
    pub(super) last_layout_artifact_action: RetainedLayoutArtifactAction,
    pub(super) paint_cache: Option<RetainedPaintArtifactEntry>,
    pub(super) paint_artifact_stats: RetainedPaintArtifactStats,
    pub(super) last_paint_artifact_action: RetainedPaintArtifactAction,
    pub(super) identities: RetainedRenderIdentityMap,
}

#[derive(Clone, Debug)]
pub(super) struct RetainedPaintArtifactEntry {
    pub(super) key: RetainedPaintArtifactKey,
    pub(super) artifact: PaintArtifact,
}

impl RetainedRenderState {
    pub(super) fn new() -> Self {
        Self {
            render_epoch: RenderEpoch::initial(),
            environment: None,
            atlas_width: None,
            pending_environment: EnvironmentChanges::default(),
            environment_updated: false,
            document_styles: DocumentStyleSet::default(),
            generations: PageStyleGenerations::default(),
            style_cache: None,
            native_style_dirty: false,
            style_dependency_cache: None,
            last_style_invalidation_decision: None,
            dirty_state: RenderDirtyState::document_initial(),
            last_dom_mutation_facts: None,
            pending_style_invalidation: Some(
                classify_style_invalidation(&initial_document_style_change())
                    .expect("document replacement must invalidate style"),
            ),
            last_style_recalc: None,
            last_style_reuse: None,
            style_artifact_stats: RetainedStyleArtifactStats::default(),
            last_style_artifact_action: RetainedStyleArtifactAction::None,
            layout_cache: None,
            layout_artifact_stats: RetainedLayoutArtifactStats::default(),
            last_layout_artifact_action: RetainedLayoutArtifactAction::None,
            paint_cache: None,
            paint_artifact_stats: RetainedPaintArtifactStats::default(),
            last_paint_artifact_action: RetainedPaintArtifactAction::None,
            identities: RetainedRenderIdentityMap::new(),
        }
    }

    pub(super) fn reset_for_navigation(&mut self) {
        self.render_epoch = RenderEpoch::initial();
        self.environment = None;
        self.atlas_width = None;
        self.finish_environment_work();
        self.document_styles.clear();
        self.generations = PageStyleGenerations::default();
        self.style_cache = None;
        self.style_dependency_cache = None;
        self.last_style_invalidation_decision = None;
        self.dirty_state = RenderDirtyState::document_initial();
        self.last_dom_mutation_facts = None;
        self.pending_style_invalidation = Some(
            classify_style_invalidation(&initial_document_style_change())
                .expect("document replacement must invalidate style"),
        );
        self.last_style_recalc = None;
        self.last_style_reuse = None;
        self.style_artifact_stats = RetainedStyleArtifactStats::default();
        self.last_style_artifact_action = RetainedStyleArtifactAction::None;
        self.layout_cache = None;
        self.layout_artifact_stats = RetainedLayoutArtifactStats::default();
        self.last_layout_artifact_action = RetainedLayoutArtifactAction::None;
        self.paint_cache = None;
        self.paint_artifact_stats = RetainedPaintArtifactStats::default();
        self.last_paint_artifact_action = RetainedPaintArtifactAction::None;
        self.identities.reset_for_navigation();
    }

    /// Installs the facts and retains phase work. The returned request is the
    /// existing viewport notification for establishment or a size change.
    pub(super) fn update_environment(
        &mut self,
        facts: RenderingEnvironment,
        atlas_width: Option<usize>,
    ) -> Result<Option<RenderInvalidationRequest>, EnvironmentUpdateError> {
        use EnvironmentChange::*;

        let next = RetainedEnvironment::transition(self.environment, facts)?;
        let mut changes = next.map_or_else(EnvironmentChanges::default, |state| state.changes);
        let width = atlas_width.or(self.atlas_width);
        if self.environment.is_some() && self.atlas_width != width {
            changes.insert(Atlas);
        }
        if changes.is_empty() {
            self.environment_updated = false;
            return Ok(None);
        }

        let viewport_changed =
            changes.contains(Initial) || changes.contains(Width) || changes.contains(Height);
        let target_changed =
            changes.contains(Medium) || changes.contains(PageBox) || changes.contains(PageMargins);
        let dpr_changed = changes.contains(Dpr);
        let measurement_changed = dpr_changed || changes.contains(Atlas);

        // Reserve all identities before installing facts or marking work.
        let measurement = self
            .generations
            .text_measurement
            .checked_add(u64::from(measurement_changed))
            .ok_or(EnvironmentUpdateError::GenerationExhausted)?;
        let layout_inputs = self
            .generations
            .layout_inputs
            .checked_add(u64::from(viewport_changed || target_changed))
            .ok_or(EnvironmentUpdateError::GenerationExhausted)?;
        let epoch = self
            .render_epoch
            .checked_next()
            .ok_or(EnvironmentUpdateError::GenerationExhausted)?;

        self.environment = next.or(self.environment);
        self.atlas_width = width;
        self.generations.text_measurement = measurement;
        self.generations.layout_inputs = layout_inputs;
        self.render_epoch = epoch;
        self.pending_environment.merge(changes);
        self.environment_updated = true;

        if next.is_some() {
            self.dirty_state
                .remove_phase_reason(DirtyPhase::Style, DirtyReason::StyleEnvironmentChanged);
            let media = Some(facts.media_environment());
            if self
                .style_cache
                .as_ref()
                .is_some_and(|cache| !style_accepts_media(cache, media))
            {
                self.dirty_state.push(DirtyEntry::new(
                    DirtyPhase::Style,
                    DirtyReason::StyleEnvironmentChanged,
                    DirtyScope::Document,
                ));
            }
        }
        if target_changed {
            self.dirty_state.extend([
                DirtyEntry::new(
                    DirtyPhase::Layout,
                    DirtyReason::PageTargetChanged,
                    DirtyScope::Document,
                ),
                DirtyEntry::new(
                    DirtyPhase::Paint,
                    DirtyReason::PageTargetChanged,
                    DirtyScope::Document,
                ),
            ]);
        }
        if measurement_changed {
            let paint_reason = if dpr_changed {
                DirtyReason::DevicePixelRatioChanged
            } else {
                DirtyReason::TextMeasurementChanged
            };
            self.dirty_state.extend([
                DirtyEntry::new(
                    DirtyPhase::Layout,
                    DirtyReason::TextMeasurementChanged,
                    DirtyScope::Document,
                ),
                DirtyEntry::new(DirtyPhase::Paint, paint_reason, DirtyScope::Document),
            ]);
        }

        Ok(viewport_changed.then(|| {
            let request = render_intrinsic_invalidation_request(
                IntrinsicRenderInvalidationSource::ViewportChanged,
            );
            self.mark_dirty_for_request(request);
            request
        }))
    }

    pub(super) fn environment_work(&self) -> Option<EnvironmentWork> {
        self.environment.map(|_| EnvironmentWork {
            pending: self.pending_environment,
            updated: self.environment_updated,
            style_requested: self.dirty_state.entries().iter().any(|entry| {
                entry.phase == DirtyPhase::Style
                    && entry.reason == DirtyReason::StyleEnvironmentChanged
            }),
        })
    }

    pub(super) fn finish_environment_work(&mut self) {
        self.pending_environment = EnvironmentChanges::default();
        self.environment_updated = false;
    }

    pub(super) fn advance_render_epoch(&mut self) {
        self.render_epoch = self.render_epoch.next();
    }

    pub(super) fn mark_dom_generation_changed(&mut self) {
        self.generations.dom = self
            .generations
            .dom
            .checked_add(1)
            .expect("page DOM generation exhausted");
        self.advance_render_epoch();
    }

    pub(super) fn take_style_invalidation_for_recompute(
        &mut self,
    ) -> Option<StyleInvalidationPlan> {
        let pending = self.pending_style_invalidation.take();
        if pending.is_some() {
            self.advance_render_epoch();
        }
        pending
    }

    pub(super) fn media_environment(&self) -> Option<css::MediaEnvironment> {
        self.environment
            .map(|environment| environment.facts.media_environment())
    }

    fn style_stale(&self) -> bool {
        self.style_dirty() || !self.style_cache_matches_current_key()
    }

    pub(super) fn style_dirty(&self) -> bool {
        self.dirty_state.is_phase_dirty(DirtyPhase::Style)
    }

    pub(super) fn layout_dirty(&self) -> bool {
        self.dirty_state.is_phase_dirty(DirtyPhase::Layout)
    }

    pub(super) fn paint_dirty(&self) -> bool {
        self.dirty_state.is_phase_dirty(DirtyPhase::Paint)
    }

    pub(super) fn dirty_state(&self) -> &RenderDirtyState {
        &self.dirty_state
    }

    pub(super) fn retained_style_artifact_state(&self) -> RetainedStyleArtifactState {
        match (&self.style_cache, self.style_stale()) {
            (None, _) => RetainedStyleArtifactState::Absent,
            (Some(_), true) => RetainedStyleArtifactState::Stale,
            (Some(_), false) => RetainedStyleArtifactState::Fresh,
        }
    }

    pub(super) fn retained_layout_artifact_state(&self) -> RetainedLayoutArtifactState {
        if self.reusable_layout_artifact().is_some() {
            RetainedLayoutArtifactState::Fresh
        } else if self.layout_cache.is_some() {
            RetainedLayoutArtifactState::Stale
        } else {
            RetainedLayoutArtifactState::Absent
        }
    }

    pub(super) fn layout_fragmentation(&self) -> layout::FragmentationContext {
        let Some(RenderingTarget::Print { page }) =
            self.environment.map(|environment| environment.facts.target)
        else {
            return layout::FragmentationContext::Continuous;
        };
        let page_box = page.page_box().map(|size| {
            [size.width(), size.height()]
                .map(|px| layout::CssPx::new(px).expect("validated page dimensions"))
        });
        let margins = page
            .margins()
            .map_or([layout::SignedCssPx::ZERO; 4], |margins| {
                margins
                    .sides()
                    .map(|px| layout::SignedCssPx::new(px).expect("validated page margins"))
            });
        layout::FragmentationContext::for_print(page_box, margins)
    }

    pub(super) fn reusable_layout_artifact(&self) -> Option<&RetainedLayoutArtifact> {
        self.layout_cache.as_ref().filter(|artifact| {
            !self.layout_dirty()
                && artifact.key()
                    == self.retained_layout_key_seed().for_fragmentation(
                        artifact.initial_containing_block(),
                        self.layout_fragmentation(),
                    )
        })
    }

    pub(super) fn retained_paint_artifact_state(&self) -> RetainedPaintArtifactState {
        if self.reusable_paint_artifact().is_some() {
            RetainedPaintArtifactState::Fresh
        } else if self.paint_cache.is_some() {
            RetainedPaintArtifactState::Stale
        } else {
            RetainedPaintArtifactState::Absent
        }
    }

    pub(super) fn reusable_paint_artifact(&self) -> Option<&PaintArtifact> {
        let layout = self.reusable_layout_artifact()?;
        let expected = self.retained_paint_key_seed().for_layout_key(layout.key());
        self.paint_cache
            .as_ref()
            .filter(|entry| !self.paint_dirty() && entry.key == expected)
            .map(|entry| &entry.artifact)
    }

    pub(super) fn retained_layout_key_seed(&self) -> RetainedLayoutKeySeed {
        RetainedLayoutKeySeed {
            identity_domain: self.identities.domain().value(),
            layout_input_generation: self.generations.layout_inputs,
            layout_style_generation: self.generations.layout_style,
            text_measurement_generation: self.generations.text_measurement,
            replaced_metadata_generation: self.generations.replaced_metadata,
        }
    }

    #[cfg(any(test, feature = "conformance-observation"))]
    pub(super) fn retained_layout_artifact(&self) -> Option<&RetainedLayoutArtifact> {
        self.layout_cache.as_ref()
    }

    #[cfg(any(test, feature = "conformance-observation"))]
    pub(super) fn retained_paint_artifact(&self) -> Option<&PaintArtifact> {
        self.paint_cache.as_ref().map(|entry| &entry.artifact)
    }

    pub(super) fn retained_paint_key_seed(&self) -> RetainedPaintArtifactKeySeed {
        RetainedPaintArtifactKeySeed {
            identity_domain: self.identities.domain(),
            paint_style_generation: self.generations.paint_style,
            paint_input_generation: self.generations.paint_inputs,
        }
    }

    pub(super) fn current_style_artifact_key(&self) -> RetainedStyleArtifactKey {
        RetainedStyleArtifactKey {
            identity_domain: self.identities.domain(),
            style_input_generation: self.generations.style_inputs,
            stylesheet_generation: self.generations.stylesheets,
        }
    }

    pub(super) fn style_cache_matches_current_key(&self) -> bool {
        self.style_cache.as_ref().is_some_and(|cache| {
            let media = self.media_environment();
            cache.key == self.current_style_artifact_key() && style_accepts_media(cache, media)
        })
    }

    pub(super) fn record_style_artifact_reuse(&mut self) {
        self.style_artifact_stats.reuse_count = self
            .style_artifact_stats
            .reuse_count
            .checked_add(1)
            .expect("retained style artifact reuse count exhausted");
        self.last_style_artifact_action = RetainedStyleArtifactAction::Reused;
    }

    pub(super) fn record_style_artifact_recompute(&mut self, action: RetainedStyleArtifactAction) {
        self.style_artifact_stats.recompute_count = self
            .style_artifact_stats
            .recompute_count
            .checked_add(1)
            .expect("retained style artifact recompute count exhausted");
        self.last_style_artifact_action = action;
    }

    fn record_style_artifact_discard_for_full_invalidation(&mut self) {
        if self.style_cache.is_none() {
            return;
        }

        self.style_artifact_stats.discard_count = self
            .style_artifact_stats
            .discard_count
            .checked_add(1)
            .expect("retained style artifact discard count exhausted");
        self.last_style_artifact_action = RetainedStyleArtifactAction::DiscardedForFullInvalidation;
    }

    pub(super) fn record_computed_style_invalidation_impact(
        &mut self,
        impact: ComputedDocumentStyleInvalidationImpact,
    ) {
        match impact {
            ComputedDocumentStyleInvalidationImpact::NoVisualImpact
            | ComputedDocumentStyleInvalidationImpact::StyleOnly => {
                self.dirty_state
                    .remove_phase_reason(DirtyPhase::Layout, DirtyReason::CascadedFromStyle);
                if !self.layout_dirty() {
                    self.dirty_state
                        .remove_phase_reason(DirtyPhase::Paint, DirtyReason::CascadedFromLayout);
                }
            }
            ComputedDocumentStyleInvalidationImpact::PaintOnly => {
                self.generations.paint_style = self
                    .generations
                    .paint_style
                    .checked_add(1)
                    .expect("paint style generation exhausted");
                self.dirty_state
                    .remove_phase_reason(DirtyPhase::Layout, DirtyReason::CascadedFromStyle);
                if !self.layout_dirty() {
                    self.dirty_state
                        .remove_phase_reason(DirtyPhase::Paint, DirtyReason::CascadedFromLayout);
                }
                self.dirty_state.push(DirtyEntry::new(
                    DirtyPhase::Paint,
                    DirtyReason::PaintOnlyStyleChanged,
                    DirtyScope::Document,
                ));
            }
            ComputedDocumentStyleInvalidationImpact::LayoutAffecting
            | ComputedDocumentStyleInvalidationImpact::Unknown => {
                self.generations.layout_style = self
                    .generations
                    .layout_style
                    .checked_add(1)
                    .expect("layout style generation exhausted");
                self.generations.paint_style = self
                    .generations
                    .paint_style
                    .checked_add(1)
                    .expect("paint style generation exhausted");
                self.dirty_state.push(DirtyEntry::new(
                    DirtyPhase::Layout,
                    DirtyReason::LayoutAffectingStyleChanged,
                    DirtyScope::Document,
                ));
                self.dirty_state.push(DirtyEntry::new(
                    DirtyPhase::Paint,
                    DirtyReason::CascadedFromLayout,
                    DirtyScope::Document,
                ));
            }
        }
    }

    pub(super) fn record_layout_frame_result(&mut self, result: RetainedLayoutFrameResult) {
        match result.action {
            RetainedLayoutFrameAction::Reused => {
                self.layout_artifact_stats.reuse_count = self
                    .layout_artifact_stats
                    .reuse_count
                    .checked_add(1)
                    .expect("retained layout artifact reuse count exhausted");
                self.last_layout_artifact_action = RetainedLayoutArtifactAction::Reused;
            }
            RetainedLayoutFrameAction::Recomputed => {
                self.layout_artifact_stats.recompute_count = self
                    .layout_artifact_stats
                    .recompute_count
                    .checked_add(1)
                    .expect("retained layout artifact recompute count exhausted");
                self.last_layout_artifact_action = if self.layout_cache.is_none()
                    && self.layout_artifact_stats.recompute_count == 1
                {
                    RetainedLayoutArtifactAction::InitialCompute
                } else {
                    RetainedLayoutArtifactAction::FullDocumentRelayout
                };
                self.layout_cache = Some(result.artifact);
            }
            RetainedLayoutFrameAction::ConservativeFallback(reason) => {
                self.layout_artifact_stats.recompute_count = self
                    .layout_artifact_stats
                    .recompute_count
                    .checked_add(1)
                    .expect("retained layout artifact recompute count exhausted");
                self.last_layout_artifact_action = match reason {
                    RetainedLayoutFallbackReason::MaterializationFailed => {
                        RetainedLayoutArtifactAction::MaterializationFailedFallback
                    }
                    _ => RetainedLayoutArtifactAction::ConservativeDocumentFallback,
                };
                self.layout_cache = Some(result.artifact);
            }
        }
        self.dirty_state.clear_phase(DirtyPhase::Layout);
    }

    pub(super) fn record_paint_frame_result(&mut self, result: RetainedPaintFrameResult) {
        match result.action {
            RetainedPaintFrameAction::Reused => {
                self.paint_artifact_stats.reuse_count = self
                    .paint_artifact_stats
                    .reuse_count
                    .checked_add(1)
                    .expect("retained paint artifact reuse count exhausted");
                self.last_paint_artifact_action = RetainedPaintArtifactAction::Reused;
            }
            RetainedPaintFrameAction::Recomputed => {
                self.paint_artifact_stats.recompute_count = self
                    .paint_artifact_stats
                    .recompute_count
                    .checked_add(1)
                    .expect("retained paint artifact recompute count exhausted");
                self.last_paint_artifact_action = if self.paint_cache.is_none()
                    && self.paint_artifact_stats.recompute_count == 1
                {
                    RetainedPaintArtifactAction::InitialCompute
                } else {
                    RetainedPaintArtifactAction::Recomputed
                };
            }
            RetainedPaintFrameAction::ConservativeDocumentFallback => {
                self.paint_artifact_stats.recompute_count = self
                    .paint_artifact_stats
                    .recompute_count
                    .checked_add(1)
                    .expect("retained paint artifact recompute count exhausted");
                self.last_paint_artifact_action =
                    RetainedPaintArtifactAction::ConservativeDocumentFallback;
            }
            RetainedPaintFrameAction::ConservativeViewportFallback => {
                self.paint_artifact_stats.recompute_count = self
                    .paint_artifact_stats
                    .recompute_count
                    .checked_add(1)
                    .expect("retained paint artifact recompute count exhausted");
                self.last_paint_artifact_action =
                    RetainedPaintArtifactAction::ConservativeViewportFallback;
            }
        }
        self.paint_cache = Some(RetainedPaintArtifactEntry {
            key: result.key,
            artifact: result.artifact,
        });
        self.dirty_state.clear_phase(DirtyPhase::Paint);
    }

    pub(super) fn mark_native_style_dirty(&mut self) {
        self.native_style_dirty = true;
        self.generations.style_inputs = self
            .generations
            .style_inputs
            .checked_add(1)
            .expect("page style-input generation exhausted");
        self.dirty_state.push(DirtyEntry::new(
            DirtyPhase::Style,
            DirtyReason::StyleInputChanged,
            DirtyScope::Document,
        ));
    }

    pub(super) fn clear_style_dirty_after_recompute(&mut self) {
        self.native_style_dirty = false;
        self.dirty_state.clear_phase(DirtyPhase::Style);
    }

    #[cfg(test)]
    pub(super) fn clear_layout_dirty_for_tests(&mut self) {
        self.dirty_state.clear_phase(DirtyPhase::Layout);
    }

    #[cfg(test)]
    pub(super) fn clear_all_dirty_for_tests(&mut self) {
        self.dirty_state.clear();
    }

    #[cfg(test)]
    pub(super) fn clear_style_cache_for_tests(&mut self) {
        self.style_cache = None;
    }

    #[cfg(test)]
    pub(super) fn mark_dirty_for_entry_point(&mut self, entry_point: RenderInvalidationEntryPoint) {
        self.mark_dirty_for_request(crate::rendering::render_invalidation_request(entry_point));
    }

    pub(super) fn mark_dirty_for_request(
        &mut self,
        request: crate::rendering::RenderInvalidationRequest,
    ) {
        let entry_point = request.entry_point();
        if matches!(entry_point, RenderInvalidationEntryPoint::DocumentReplaced) {
            self.dirty_state.clear();
            self.discard_layout_for_full_invalidation();
            self.discard_paint_for_full_invalidation();
        }
        use crate::rendering::{PhaseRerunSource, RenderRebuildTrigger};
        if matches!(
            request.requested_work().layout(),
            PhaseRerunSource::Direct(
                RenderRebuildTrigger::DomReplaced
                    | RenderRebuildTrigger::DomStructureChanged
                    | RenderRebuildTrigger::DomTextChanged
                    | RenderRebuildTrigger::DomMutationUnclassified
                    | RenderRebuildTrigger::DomAttributesChanged
            )
        ) {
            self.generations.layout_inputs = self
                .generations
                .layout_inputs
                .checked_add(1)
                .expect("layout input generation exhausted");
        }
        match entry_point {
            RenderInvalidationEntryPoint::ResourceStateChanged => {
                self.generations.replaced_metadata = self
                    .generations
                    .replaced_metadata
                    .checked_add(1)
                    .expect("replaced metadata generation exhausted");
                self.generations.paint_inputs = self
                    .generations
                    .paint_inputs
                    .checked_add(1)
                    .expect("paint input generation exhausted");
            }
            RenderInvalidationEntryPoint::InputStateChanged => {
                self.generations.paint_inputs = self
                    .generations
                    .paint_inputs
                    .checked_add(1)
                    .expect("paint input generation exhausted");
            }
            RenderInvalidationEntryPoint::DocumentReplaced
            | RenderInvalidationEntryPoint::DomStructureChanged
            | RenderInvalidationEntryPoint::DomTextChanged
            | RenderInvalidationEntryPoint::DomMutationUnclassified
            | RenderInvalidationEntryPoint::ViewportChanged
            | RenderInvalidationEntryPoint::DomAttributesChanged
            | RenderInvalidationEntryPoint::DomPublicationStyleInvalidated
            | RenderInvalidationEntryPoint::StylesheetSetChanged => {}
        }
        self.dirty_state.extend(request.dirty_request().entries);
    }

    pub(super) fn debug_snapshot(&self, has_dom: bool) -> RenderPipelineDebugSnapshot {
        let style_cache_state = match (&self.style_cache, self.style_stale()) {
            (None, _) => RenderArtifactState::Absent,
            (Some(_), true) => RenderArtifactState::RetainedStale,
            (Some(_), false) => RenderArtifactState::RetainedFresh,
        };

        let (styled_tree, layout_tree, paint_output) = if has_dom {
            (
                RenderArtifactState::BorrowBackedRebuiltOnDemand,
                match self.retained_layout_artifact_state() {
                    RetainedLayoutArtifactState::Absent => RenderArtifactState::Absent,
                    RetainedLayoutArtifactState::Stale => RenderArtifactState::RetainedStale,
                    RetainedLayoutArtifactState::Fresh => RenderArtifactState::RetainedFresh,
                },
                match self.retained_paint_artifact_state() {
                    RetainedPaintArtifactState::Absent => RenderArtifactState::Absent,
                    RetainedPaintArtifactState::Stale => RenderArtifactState::RetainedStale,
                    RetainedPaintArtifactState::Fresh => RenderArtifactState::RetainedFresh,
                },
            )
        } else {
            (
                RenderArtifactState::Absent,
                RenderArtifactState::Absent,
                RenderArtifactState::Absent,
            )
        };

        let style_invalidation = self
            .pending_style_invalidation
            .as_ref()
            .map(StyleInvalidationPlan::to_debug_snapshot);

        RenderPipelineDebugSnapshot {
            has_dom,
            resolved_styles: style_cache_state,
            computed_styles: style_cache_state,
            styled_tree,
            layout_tree,
            paint_output,
            dirty_state: DirtyStateDebugSnapshot {
                entries: self.dirty_state.entries().to_vec(),
            },
            style_dirty: self.style_dirty(),
            layout_dirty: self.layout_dirty(),
            paint_dirty: self.paint_dirty(),
            style_invalidation,
            generations: self.generation_debug_snapshot(),
            style_artifacts: self.style_artifact_debug_snapshot(style_cache_state),
            layout_artifacts: self.layout_artifact_debug_snapshot(layout_tree),
            paint_artifacts: self.paint_artifact_debug_snapshot(paint_output),
        }
    }

    pub(super) fn retained_debug_snapshot(
        &self,
        has_dom: bool,
    ) -> RetainedRenderStateDebugSnapshot {
        let pipeline = self.debug_snapshot(has_dom);
        RetainedRenderStateDebugSnapshot {
            render_epoch: self.render_epoch,
            environment: self.environment,
            has_dom: pipeline.has_dom,
            resolved_styles: pipeline.resolved_styles,
            computed_styles: pipeline.computed_styles,
            styled_tree: pipeline.styled_tree,
            layout_tree: pipeline.layout_tree,
            paint_output: pipeline.paint_output,
            dirty_state: pipeline.dirty_state,
            style_dirty: pipeline.style_dirty,
            layout_dirty: pipeline.layout_dirty,
            paint_dirty: pipeline.paint_dirty,
            style_invalidation: pipeline.style_invalidation,
            generations: pipeline.generations,
            style_artifacts: pipeline.style_artifacts,
            layout_artifacts: pipeline.layout_artifacts,
            paint_artifacts: pipeline.paint_artifacts,
            retained_identity_domain: self.identities.domain(),
            retained_identities: self.identities.identities(),
            layout_identity: FrameLocalIdentityState::NotRetained,
            paint_identity: FrameLocalIdentityState::NotRetained,
            stacking_identity: FrameLocalIdentityState::NotRetained,
            traversal_source_order_identity: FrameLocalIdentityState::NotRetained,
        }
    }

    pub(super) fn reset_retained_identities_for_document_replacement(&mut self) {
        self.identities.reset_for_document_replacement();
        self.native_style_dirty = false;
        self.environment = None;
        self.atlas_width = None;
        self.finish_environment_work();
        self.style_dependency_cache = None;
    }

    pub(super) fn discard_layout_for_full_invalidation(&mut self) {
        if self.layout_cache.is_some() {
            self.layout_artifact_stats.discard_count = self
                .layout_artifact_stats
                .discard_count
                .checked_add(1)
                .expect("retained layout artifact discard count exhausted");
            self.last_layout_artifact_action =
                RetainedLayoutArtifactAction::DiscardedForInvalidation;
        }
        self.layout_cache = None;
    }

    pub(super) fn discard_paint_for_full_invalidation(&mut self) {
        if self.paint_cache.is_some() {
            self.paint_artifact_stats.discard_count = self
                .paint_artifact_stats
                .discard_count
                .checked_add(1)
                .expect("retained paint artifact discard count exhausted");
            self.last_paint_artifact_action = RetainedPaintArtifactAction::DiscardedForInvalidation;
        }
        self.paint_cache = None;
    }

    pub(super) fn reconcile_retained_identities_from_dom(&mut self, dom: &Node) {
        self.identities.reconcile_live_dom(dom);
    }

    pub(super) fn apply_style_invalidation_decision(
        &mut self,
        decision: StyleInvalidationDecision,
    ) -> Option<AppliedCssStyleInvalidation> {
        self.last_style_invalidation_decision = Some(decision.to_debug_snapshot());
        self.apply_classified_style_input_change(decision.into_plan())
    }

    #[cfg(test)]
    pub(super) fn apply_style_input_change(
        &mut self,
        change: &StyleChangeFacts,
    ) -> Option<AppliedCssStyleInvalidation> {
        self.apply_classified_style_input_change(classify_style_invalidation(change))
    }

    pub(super) fn style_dependency_artifact_for_current_context(
        &self,
        environment: css::SelectorMatchingEnvironment,
    ) -> Option<&css::StyleDependencyArtifact> {
        let expected_key = self.current_style_dependency_key();
        self.style_dependency_cache
            .as_ref()
            .filter(|entry| {
                entry.key == expected_key
                    && entry.artifact.matches_environment(environment)
                    && entry.artifact.matches_media(self.media_environment())
            })
            .map(|entry| &entry.artifact)
    }

    pub(super) fn mark_stylesheets_changed(&mut self) -> AppliedCssStyleInvalidation {
        let plan = classify_style_invalidation(&StyleChangeFacts::stylesheet_set_changed())
            .expect("effective stylesheet-set changes must produce Style invalidation");
        self.generations.stylesheets = self
            .generations
            .stylesheets
            .checked_add(1)
            .expect("page stylesheet generation exhausted");
        self.style_dependency_cache = None;
        self.advance_render_epoch();
        self.apply_nonempty_style_invalidation(plan)
    }

    fn apply_classified_style_input_change(
        &mut self,
        incoming: Option<StyleInvalidationPlan>,
    ) -> Option<AppliedCssStyleInvalidation> {
        let plan = incoming?;
        self.generations.style_inputs = self
            .generations
            .style_inputs
            .checked_add(1)
            .expect("page style-input generation exhausted");
        Some(self.apply_nonempty_style_invalidation(plan))
    }

    fn apply_nonempty_style_invalidation(
        &mut self,
        plan: StyleInvalidationPlan,
    ) -> AppliedCssStyleInvalidation {
        self.merge_classified_style_invalidation(Some(plan));
        AppliedCssStyleInvalidation { _private: () }
    }

    fn merge_classified_style_invalidation(&mut self, incoming: Option<StyleInvalidationPlan>) {
        let merged =
            merge_style_invalidation_plans(self.pending_style_invalidation.take(), incoming);

        if merged
            .as_ref()
            .is_some_and(StyleInvalidationPlan::invalidates_all_cached_style_artifacts)
        {
            self.record_style_artifact_discard_for_full_invalidation();
            self.style_cache = None;
        }
        self.pending_style_invalidation = merged;
    }

    pub(super) fn current_style_dependency_key(&self) -> PageStyleDependencyKey {
        PageStyleDependencyKey {
            identity_domain: self.identities.domain(),
            stylesheet_generation: self.generations.stylesheets,
        }
    }

    fn style_artifact_debug_snapshot(
        &self,
        state: RenderArtifactState,
    ) -> RetainedStyleArtifactDebugSnapshot {
        RetainedStyleArtifactDebugSnapshot {
            key: self.style_cache.as_ref().map(|cache| cache.key),
            state,
            last_action: self.last_style_artifact_action,
            stats: self.style_artifact_stats,
        }
    }

    fn layout_artifact_debug_snapshot(
        &self,
        state: RenderArtifactState,
    ) -> RetainedLayoutArtifactDebugSnapshot {
        RetainedLayoutArtifactDebugSnapshot {
            key_seed: self.retained_layout_key_seed(),
            key: self.layout_cache.as_ref().map(|cache| cache.key()),
            state,
            last_action: self.last_layout_artifact_action,
            stats: self.layout_artifact_stats,
        }
    }

    fn paint_artifact_debug_snapshot(
        &self,
        state: RenderArtifactState,
    ) -> RetainedPaintArtifactDebugSnapshot {
        RetainedPaintArtifactDebugSnapshot {
            key: self.paint_cache.as_ref().map(|cache| cache.key),
            state,
            last_action: self.last_paint_artifact_action,
            stats: self.paint_artifact_stats,
        }
    }

    fn generation_debug_snapshot(&self) -> RetainedRenderGenerationDebugSnapshot {
        RetainedRenderGenerationDebugSnapshot {
            dom_generation: self.generations.dom,
            style_input_generation: self.generations.style_inputs,
            stylesheet_generation: self.generations.stylesheets,
            layout_input_generation: self.generations.layout_inputs,
            layout_style_generation: self.generations.layout_style,
            paint_style_generation: self.generations.paint_style,
            paint_input_generation: self.generations.paint_inputs,
            text_measurement_generation: self.generations.text_measurement,
            replaced_metadata_generation: self.generations.replaced_metadata,
        }
    }
}

fn style_accepts_media(cache: &PageStyleCache, media: Option<css::MediaEnvironment>) -> bool {
    cache.resolved.matches_media(media) && cache.computed.matches_media(media)
}

impl Default for RetainedRenderState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render_page() -> crate::page::PageState {
        let mut page = crate::page::PageState::new();
        let parsed = html::parse_document(
            "<!doctype html><p>test</p>",
            html::HtmlParseOptions::default(),
        )
        .unwrap();
        page.document_mode = Some(parsed.document_mode);
        let _ = page.replace_dom(
            Box::new(parsed.document),
            crate::page::DomMutationFacts::document_replaced_for_tests(),
        );
        page
    }

    struct FrameHarness {
        ctx: egui::Context,
        input: crate::input_state::DocumentInputState,
        resources: crate::resources::ResourceManager,
        pending: crate::rendering::PendingRenderWork,
    }

    impl FrameHarness {
        fn new() -> Self {
            Self {
                ctx: egui::Context::default(),
                input: crate::input_state::DocumentInputState::new(),
                resources: crate::resources::ResourceManager::new(),
                pending: crate::rendering::PendingRenderWork::default(),
            }
        }

        fn frame(
            &mut self,
            page: &mut crate::page::PageState,
            width: f32,
            dpr: f32,
        ) -> crate::view::ViewContentOutcome {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 480.0),
                )),
                ..Default::default()
            };
            raw.viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(dpr);
            self.ctx.begin_pass(raw);
            if crate::view::prepare_screen_environment(&self.ctx, page, &mut self.pending).is_err()
            {
                let _ = self.ctx.end_pass();
                return crate::view::ViewContentOutcome::incomplete();
            }
            let result = crate::view::content(
                &self.ctx,
                page,
                &mut self.input,
                &self.resources,
                None,
                false,
                &mut self.pending,
                #[cfg(feature = "conformance-observation")]
                None,
            )
            .unwrap();
            let _ = self.ctx.end_pass();
            result
        }
    }

    #[test]
    fn aq6_stale_paint_key_recomputes_paint_with_compatible_layout() {
        use crate::rendering::{RelayoutExecution, RepaintExecution};
        use crate::tab::PageFrameStatus;

        let mut harness = FrameHarness::new();
        let mut page = render_page();
        assert_eq!(
            harness.frame(&mut page, 640.0, 1.0).status,
            PageFrameStatus::Rendered
        );
        let original = page.retained_render_state_debug_snapshot();
        page.rendering
            .paint_cache
            .as_mut()
            .unwrap()
            .key
            .paint_input_generation += 1;
        assert!(page.rendering.dirty_state.is_empty());
        assert_eq!(
            page.rendering.retained_layout_artifact_state(),
            RetainedLayoutArtifactState::Fresh
        );
        assert_eq!(
            page.rendering.retained_paint_artifact_state(),
            RetainedPaintArtifactState::Stale
        );

        let prepared = page
            .prepare_style_phase_for_frame(
                &harness.pending,
                &crate::input_state::DocumentInputState::default(),
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            prepared.work_plan.relayout_execution,
            RelayoutExecution::ReuseRetained
        );
        assert_eq!(
            prepared.work_plan.repaint_execution,
            RepaintExecution::FullDocument
        );
        assert!(prepared.retained_layout_artifact.is_some());
        assert!(prepared.retained_paint_artifact.is_none());
        drop(prepared);

        let result = harness.frame(&mut page, 640.0, 1.0);
        assert_eq!(result.status, PageFrameStatus::Rendered);
        let execution = result.trace.unwrap().environment.unwrap();
        assert_eq!(execution.layout, Some(RetainedLayoutFrameAction::Reused));
        assert_eq!(execution.paint, Some(RetainedPaintFrameAction::Recomputed));
        let repaired = page.retained_render_state_debug_snapshot();
        assert_eq!(repaired.environment, original.environment);
        assert_eq!(repaired.layout_artifacts.key, original.layout_artifacts.key);
        assert_eq!(repaired.paint_artifacts.key, original.paint_artifacts.key);
        assert_eq!(
            repaired.paint_artifacts.state,
            RenderArtifactState::RetainedFresh
        );
        let repeat = harness.frame(&mut page, 640.0, 1.0);
        assert_eq!(repeat.status, PageFrameStatus::Rendered);
        assert_eq!(
            repeat.trace.unwrap().environment.unwrap().paint,
            Some(RetainedPaintFrameAction::Reused)
        );
    }

    #[test]
    fn aq2_exhaustion_preserves_environment_artifacts_and_pending_work() {
        use crate::rendering::environment::{
            CssViewportSize, DevicePixelRatio, PageContext, PageMargins, RenderingTarget,
        };
        use crate::tab::PageFrameStatus;

        let mut page = render_page();
        let mut harness = FrameHarness::new();
        assert_eq!(
            harness.frame(&mut page, 640.0, 1.0).status,
            PageFrameStatus::Rendered
        );
        harness.pending.push(render_intrinsic_invalidation_request(
            IntrinsicRenderInvalidationSource::InputStateChanged,
        ));
        let original = harness.pending.clone();
        let baseline = page.retained_render_state_debug_snapshot();
        assert!(baseline.layout_artifacts.key.is_some() && baseline.paint_artifacts.key.is_some());
        for counter in 0..4 {
            match counter {
                0 => page.rendering.environment.as_mut().unwrap().generation.0 = u64::MAX,
                1 => page.rendering.generations.layout_inputs = u64::MAX,
                2 => page.rendering.generations.text_measurement = u64::MAX,
                _ => page.rendering.render_epoch = RenderEpoch::MAX,
            }
            let before = page.retained_render_state_debug_snapshot();
            let mut facts = before.environment.unwrap().facts;
            assert_eq!(page.update_environment(facts), Ok(None));
            facts.dpr = DevicePixelRatio::new(2.0).unwrap();
            facts.viewport =
                crate::rendering::environment::CssViewportSize::new(800.0, 480.0).unwrap();
            assert_eq!(
                page.update_environment(facts),
                Err(EnvironmentUpdateError::GenerationExhausted)
            );
            let rejected = harness.frame(&mut page, 800.0, 2.0);
            assert_eq!(rejected.status, PageFrameStatus::FollowupRequired);
            assert!(rejected.trace.is_none() && rejected.followup_render_request.is_none());
            assert_eq!(harness.pending, original);
            assert_eq!(page.retained_render_state_debug_snapshot(), before);
            page.rendering.environment = baseline.environment;
            page.rendering.generations.layout_inputs = baseline.generations.layout_input_generation;
            page.rendering.generations.text_measurement =
                baseline.generations.text_measurement_generation;
            page.rendering.render_epoch = baseline.render_epoch;
        }
        assert_eq!(
            harness.frame(&mut page, 800.0, 1.0).status,
            PageFrameStatus::Rendered
        );
        assert!(harness.pending.is_empty());

        let screen = page
            .retained_render_state_debug_snapshot()
            .environment
            .unwrap()
            .facts;
        let page_box = CssViewportSize::new(700.0, 500.0).unwrap();
        let print = RenderingEnvironment {
            target: RenderingTarget::Print {
                page: PageContext::new(Some(page_box), None),
            },
            ..screen
        };
        assert_eq!(page.update_environment(print), Ok(None));
        harness.pending = original.clone();
        page.rendering.generations.layout_inputs = u64::MAX;
        let before = page.retained_render_state_debug_snapshot();
        let pending = page.environment_work();
        assert_eq!(
            page.update_environment(RenderingEnvironment {
                target: RenderingTarget::Print {
                    page: PageContext::new(
                        Some(page_box),
                        Some(PageMargins::new(1.0, 2.0, 3.0, 4.0).unwrap()),
                    ),
                },
                ..print
            }),
            Err(EnvironmentUpdateError::GenerationExhausted),
        );
        assert_eq!(page.retained_render_state_debug_snapshot(), before);
        assert_eq!(page.environment_work(), pending);
        assert_eq!(harness.pending, original);
    }

    #[test]
    fn classified_none_preserves_style_generation_key_pending_plan_and_clean_style_state() {
        let mut retained = RetainedRenderState::new();
        retained.dirty_state.clear();
        let key_before = retained.current_style_artifact_key();
        let generation_before = retained.generations.style_inputs;
        let stats_before = retained.style_artifact_stats;
        let pending_before = retained
            .pending_style_invalidation
            .as_ref()
            .map(StyleInvalidationPlan::to_debug_snapshot);

        let requested = retained.apply_classified_style_input_change(None);

        assert!(requested.is_none());
        assert_eq!(retained.generations.style_inputs, generation_before);
        assert_eq!(retained.current_style_artifact_key(), key_before);
        assert_eq!(retained.style_artifact_stats, stats_before);
        assert!(!retained.style_dirty());
        assert_eq!(
            retained
                .pending_style_invalidation
                .as_ref()
                .map(StyleInvalidationPlan::to_debug_snapshot),
            pending_before
        );
    }

    #[test]
    fn css_some_authorizes_generation_and_plan_without_preapplying_dirty_state() {
        let mut retained = RetainedRenderState::new();
        retained.pending_style_invalidation = None;
        retained.dirty_state.clear();

        let facts = StyleChangeFacts::dom_publication(
            css::DomStyleChangeFacts::builder()
                .text(css::ChangedStyleNodeFacts::changed(Vec::new()))
                .build(),
        );
        let requested = retained.apply_style_input_change(&facts);

        assert!(requested.is_some());
        assert_eq!(retained.generations.style_inputs, 1);
        assert_eq!(
            retained
                .pending_style_invalidation
                .as_ref()
                .map(StyleInvalidationPlan::to_debug_snapshot)
                .as_deref(),
            Some("scope: full-document")
        );
        assert!(!retained.style_dirty());
        assert!(retained.dirty_state.entries().is_empty());
    }
}
