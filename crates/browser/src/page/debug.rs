#[cfg(test)]
use crate::rendering::RenderInvalidationEntryPoint;
#[cfg(test)]
use crate::rendering::{
    CssStyleInvalidationSource, RenderInvalidationRequest, render_css_style_invalidation_request,
};
use crate::rendering::{RenderPipelineDebugSnapshot, RetainedRenderStateDebugSnapshot};
#[cfg(test)]
use css::ComputedStyleReuseStats;

use super::{DomMutationFacts, HtmlReferenceOutcome, PageState};
#[cfg(test)]
use super::{PageStyleGenerations, StyleRecalcKind};
use addressing::ResourceOperation;
use std::fmt::Write;

impl PageState {
    /// Passive observation of the current style artifact. AF5 carries rejected inputs.
    #[doc(hidden)]
    pub fn viewport_resolution_debug_snapshot(&self) -> Option<Result<String, std::fmt::Error>> {
        let mode = css::SelectorMatchingEnvironment::new(self.document_mode?);
        let cache = self.rendering.style_cache.as_ref()?;
        (self.dom.is_some()
            && !self.rendering.style_dirty()
            && self.rendering.style_cache_matches_current_key()
            && cache.resolved.matching_environment() == mode
            && cache.computed.matching_environment() == mode)
            .then(|| cache.computed.viewport_debug_snapshot())
    }

    pub(crate) fn document_address_debug_snapshot(&self) -> Option<String> {
        let mut snapshot = self.addresses.as_ref()?.debug_snapshot();
        if let Some(resources) = self.html_resource_address_debug_snapshot() {
            snapshot.push('\n');
            snapshot.push_str(&resources);
        }
        if let Some(resources) = self.css_resource_address_debug_snapshot() {
            snapshot.push('\n');
            snapshot.push_str(&resources);
        }
        Some(snapshot)
    }

    /// On-demand observation consumed by the document-address diagnostic. Labels
    /// are local to this snapshot; runtime IDs and authored contents stay private.
    pub(crate) fn html_resource_address_debug_snapshot(&self) -> Option<String> {
        let records = self.html_resource_references()?;
        let mut snapshot = String::from("HtmlResourceReferences {\n");
        let mut labels = std::collections::HashMap::new();
        for (index, record) in records.iter().enumerate() {
            let next_label = labels.len();
            let label = labels.entry(record.element).or_insert(next_label);
            write!(
                snapshot,
                "    [{index}] source=element[{label}] attribute={:?} kind={:?} outcome=",
                record.attribute, record.kind,
            )
            .expect("writing to String");
            match &record.outcome {
                HtmlReferenceOutcome::Resolved {
                    address,
                    diagnostics,
                } => {
                    writeln!(
                        snapshot,
                        "Resolved {{ address: {address:?}, diagnostics: {diagnostics:?} }}"
                    )
                    .expect("writing to String");
                    writeln!(
                        snapshot,
                        "        retrieval_scheme_capability={:?} navigation_scheme_capability={:?}",
                        address.capability(ResourceOperation::Retrieval),
                        address.capability(ResourceOperation::Navigation),
                    ).expect("writing to String");
                }
                HtmlReferenceOutcome::EmptyReference => snapshot.push_str("EmptyReference\n"),
                HtmlReferenceOutcome::Failed(failure) => {
                    writeln!(snapshot, "Failed({failure:?})").expect("writing to String");
                }
            }
        }
        snapshot.push('}');
        Some(snapshot)
    }

    /// Runs the bounded CSS-owned AF6 candidate/winner diagnostic through the
    /// same evaluator used by production style resolution.
    pub fn cascade_evaluation_debug_snapshot(
        &self,
        style_limits: &css::StyleResolutionLimits,
        diagnostic_limits: css::CascadeEvaluationDiagnosticLimits,
    ) -> Result<Option<css::CascadeEvaluationDiagnostic>, css::ComputedStyleResolutionError> {
        let Some(dom) = self.dom.as_deref() else {
            return Ok(None);
        };
        let Some(document_mode) = self.document_mode else {
            return Ok(None);
        };
        let inputs = self
            .rendering
            .document_styles
            .stylesheet_collection_inputs()
            .map_err(|error| {
                css::ComputedStyleResolutionError::StyleResolution(
                    css::StyleResolutionError::StylesheetInputBuild(error),
                )
            })?;
        Ok(Some(css::cascade_evaluation_diagnostic_with_media(
            dom,
            css::SelectorMatchingEnvironment::new(document_mode),
            &inputs,
            style_limits,
            diagnostic_limits,
            self.rendering.media_environment(),
        )))
    }

    /// Runs the bounded CSS-owned AF5 collection/match diagnostic over the
    /// exact stylesheet handoff used by production style resolution.
    pub fn rule_collection_debug_snapshot(
        &self,
        style_limits: &css::StyleResolutionLimits,
        diagnostic_limits: css::RuleCollectionDiagnosticLimits,
    ) -> Result<Option<css::RuleCollectionDiagnostic>, css::ComputedStyleResolutionError> {
        let Some(dom) = self.dom.as_deref() else {
            return Ok(None);
        };
        let Some(document_mode) = self.document_mode else {
            return Ok(None);
        };
        let inputs = self
            .rendering
            .document_styles
            .stylesheet_collection_inputs()
            .map_err(|error| {
                css::ComputedStyleResolutionError::StyleResolution(
                    css::StyleResolutionError::StylesheetInputBuild(error),
                )
            })?;
        Ok(Some(css::rule_collection_diagnostic_with_media(
            dom,
            css::SelectorMatchingEnvironment::new(document_mode),
            &inputs,
            style_limits,
            diagnostic_limits,
            self.rendering.media_environment(),
        )))
    }

    /// Runs the bounded CSS-owned AF4 matching diagnostic over the currently
    /// retained document and its real cascade stylesheet inputs.
    pub fn selector_matching_debug_snapshot(
        &self,
        limits: css::DocumentSelectorMatchingDiagnosticLimits,
    ) -> Result<Option<css::DocumentSelectorMatchingDiagnostic>, css::ComputedStyleResolutionError>
    {
        let Some(dom) = self.dom.as_deref() else {
            return Ok(None);
        };
        let Some(document_mode) = self.document_mode else {
            return Ok(None);
        };
        let inputs = self
            .rendering
            .document_styles
            .stylesheet_collection_inputs()
            .map_err(|error| {
                css::ComputedStyleResolutionError::StyleResolution(
                    css::StyleResolutionError::StylesheetInputBuild(error),
                )
            })?;
        Ok(Some(css::document_selector_matching_diagnostic(
            dom,
            css::SelectorMatchingEnvironment::new(document_mode),
            &inputs,
            limits,
        )))
    }

    /// Stable neutral publication facts retained for Browser/runtime
    /// diagnostics. This does not expose or infer selector dependencies.
    pub fn last_dom_mutation_debug_snapshot(&self) -> Option<String> {
        self.rendering
            .last_dom_mutation_facts
            .as_ref()
            .map(DomMutationFacts::to_debug_snapshot)
    }

    /// Returns the CSS-owned retained selector/cascade dependency summary.
    /// Browser exposes the text without interpreting dependency categories.
    pub fn style_dependency_debug_snapshot(&self) -> Option<String> {
        self.rendering
            .style_dependency_artifact_for_current_context(css::SelectorMatchingEnvironment::new(
                self.document_mode?,
            ))
            .map(|artifact| artifact.to_debug_snapshot())
    }

    /// Returns CSS's last selector/cascade invalidation decision and selected
    /// execution scope without Browser reclassifying its semantic reason.
    pub fn last_style_invalidation_decision_debug_snapshot(&self) -> Option<&str> {
        self.rendering.last_style_invalidation_decision.as_deref()
    }

    /// Reports the retained/rebuilt policy for rendering artifacts owned or
    /// coordinated by the current page state.
    ///
    /// For retained layout and immediate paint output, this snapshot records
    /// the current retained layout artifact state and the immediate paint
    /// output policy. It does not imply retained paint artifacts.
    pub fn render_pipeline_debug_snapshot(&self) -> RenderPipelineDebugSnapshot {
        self.rendering.debug_snapshot(self.dom.is_some())
    }

    /// Reports browser/runtime-owned retained render state for incremental
    /// rendering contracts.
    ///
    /// The render epoch advances when retained runtime rendering state changes.
    /// It is not a frame counter, layout pass counter, paint pass counter,
    /// cache-hit proof, artifact-reuse proof, or stable layout/paint identity.
    pub fn retained_render_state_debug_snapshot(&self) -> RetainedRenderStateDebugSnapshot {
        self.rendering.retained_debug_snapshot(self.dom.is_some())
    }

    #[cfg(test)]
    pub(crate) fn style_generations(&self) -> PageStyleGenerations {
        self.rendering.generations
    }

    #[cfg(test)]
    pub(crate) fn style_dirty(&self) -> bool {
        self.rendering.style_dirty()
    }

    #[cfg(test)]
    pub(crate) fn layout_dirty(&self) -> bool {
        self.rendering.layout_dirty()
    }

    #[cfg(test)]
    pub(crate) fn clear_layout_dirty_for_tests(&mut self) {
        self.rendering.clear_layout_dirty_for_tests();
    }

    #[cfg(test)]
    pub(crate) fn clear_all_dirty_for_tests(&mut self) {
        self.rendering.clear_all_dirty_for_tests();
    }

    #[cfg(test)]
    pub(crate) fn clear_style_cache_for_tests(&mut self) {
        self.rendering.clear_style_cache_for_tests();
    }

    #[cfg(test)]
    pub(crate) fn mark_dom_changed_for_tests(&mut self, facts: DomMutationFacts) {
        let _ = self.mark_dom_changed(facts);
    }

    #[cfg(test)]
    pub(crate) fn mark_render_entry_point_for_tests(
        &mut self,
        entry_point: RenderInvalidationEntryPoint,
    ) {
        self.rendering.mark_dirty_for_entry_point(entry_point);
    }

    #[cfg(test)]
    pub(crate) fn last_dom_mutation_facts(&self) -> Option<&DomMutationFacts> {
        self.rendering.last_dom_mutation_facts.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn css_authorized_request_for_tests(
        &mut self,
        source: CssStyleInvalidationSource,
    ) -> RenderInvalidationRequest {
        match source {
            CssStyleInvalidationSource::DomPublication => {
                self.document_mode = Some(html::DocumentMode::NoQuirks);
                self.mark_dom_changed(DomMutationFacts::text_changed_for_tests(Vec::new()))
                    .requests()
                    .find(|request| {
                        request.entry_point()
                            == RenderInvalidationEntryPoint::DomPublicationStyleInvalidated
                    })
                    .expect("text publication must receive CSS Style authorization")
            }
            CssStyleInvalidationSource::StylesheetSetChanged => {
                let authorization = self.rendering.mark_stylesheets_changed();
                render_css_style_invalidation_request(source, authorization)
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn last_style_recalc(&self) -> Option<StyleRecalcKind> {
        self.rendering.last_style_recalc
    }

    #[cfg(test)]
    pub(crate) fn last_style_reuse(&self) -> Option<ComputedStyleReuseStats> {
        self.rendering.last_style_reuse
    }
}
