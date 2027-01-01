use css::{
    ComputedDocumentStyle, ComputedStyleResolutionError, ComputedStyleReuseStats,
    ResolvedDocumentStyle, RuleCollection, SelectorMatchingEnvironment, StyleInvalidationPlan,
    StylePlanExecution, StyleResolutionError, StyleResolutionExecution, StyleResolutionLimits,
    StylesheetCollectionInput, compute_document_styles_from_resolved_styles_with_reuse_stats,
    try_compute_document_styles_for_invalidation_plan_from_execution_with_limits,
};
use html::Node;

use crate::rendering::{RetainedRenderIdentityDomain, RetainedStyleArtifactKey};

#[cfg(test)]
thread_local! {
    static RULE_COLLECTION_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static STYLE_EXECUTION_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static DEPENDENCY_ARTIFACT_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_rule_collection_build_count() {
    RULE_COLLECTION_BUILDS.set(0);
    STYLE_EXECUTION_BUILDS.set(0);
    DEPENDENCY_ARTIFACT_BUILDS.set(0);
}

#[cfg(test)]
pub(crate) fn rule_collection_build_count() -> usize {
    RULE_COLLECTION_BUILDS.get()
}

#[cfg(test)]
pub(crate) fn style_execution_build_count() -> usize {
    STYLE_EXECUTION_BUILDS.get()
}

#[cfg(test)]
pub(crate) fn dependency_artifact_build_count() -> usize {
    DEPENDENCY_ARTIFACT_BUILDS.get()
}

fn build_rule_collection<'source>(
    sheets: &[StylesheetCollectionInput<'source>],
    media: Option<css::MediaEnvironment>,
    limits: &StyleResolutionLimits,
) -> Result<RuleCollection<'source>, ComputedStyleResolutionError> {
    #[cfg(test)]
    RULE_COLLECTION_BUILDS.with(|count| count.set(count.get() + 1));
    RuleCollection::try_new_with_media(sheets, limits, media).map_err(|error| {
        ComputedStyleResolutionError::StyleResolution(StyleResolutionError::RuleCollectionBuild(
            error,
        ))
    })
}

fn build_style_execution<'dom, 'collection, 'source>(
    dom: &'dom Node,
    environment: SelectorMatchingEnvironment,
    collection: &'collection RuleCollection<'source>,
    limits: &StyleResolutionLimits,
) -> Result<StyleResolutionExecution<'dom, 'collection, 'source>, ComputedStyleResolutionError> {
    #[cfg(test)]
    STYLE_EXECUTION_BUILDS.with(|count| count.set(count.get() + 1));
    StyleResolutionExecution::try_new(dom, environment, collection, limits)
        .map_err(ComputedStyleResolutionError::StyleResolution)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PageStyleGenerations {
    pub(crate) dom: u64,
    pub(crate) style_inputs: u64,
    pub(crate) stylesheets: u64,
    pub(crate) layout_inputs: u64,
    pub(crate) layout_style: u64,
    pub(crate) paint_style: u64,
    pub(crate) paint_inputs: u64,
    pub(crate) text_measurement: u64,
    pub(crate) replaced_metadata: u64,
}

#[derive(Clone, Debug)]
pub(super) struct PageStyleCache {
    pub(super) key: RetainedStyleArtifactKey,
    pub(super) resolved: ResolvedDocumentStyle,
    pub(super) computed: ComputedDocumentStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PageStyleDependencyKey {
    pub(super) identity_domain: RetainedRenderIdentityDomain,
    pub(super) stylesheet_generation: u64,
}

#[derive(Clone, Debug)]
pub(super) struct PageStyleDependencyCache {
    pub(super) key: PageStyleDependencyKey,
    pub(super) artifact: css::StyleDependencyArtifact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StyleRecalcKind {
    ReusedCache,
    Full {
        elements: usize,
    },
    IncrementalSuffix {
        reused_prefix_len: usize,
        recomputed_len: usize,
    },
}

pub(super) struct StyleRecomputeState<'a> {
    pub(super) style_cache: &'a mut Option<PageStyleCache>,
    pub(super) style_dirty: &'a mut bool,
    pub(super) last_style_recalc: &'a mut Option<StyleRecalcKind>,
    pub(super) last_style_reuse: &'a mut Option<ComputedStyleReuseStats>,
    /// CSS authorized an incremental path, but the execution result did not
    /// necessarily invoke it. This is used only to label a later full
    /// recomputation as fallback from incremental eligibility.
    pub(super) last_style_incremental_eligible: &'a mut bool,
    pub(super) dependency_cache: &'a mut Option<PageStyleDependencyCache>,
}

pub(super) struct StyleRecomputeInput<'a, 'source> {
    pub(super) dom: &'a Node,
    pub(super) native_state: &'a dyn css::NativeSelectorStateProvider,
    pub(super) image_inputs: &'a super::ImageInputs,
    pub(super) environment: SelectorMatchingEnvironment,
    pub(super) media: Option<css::MediaEnvironment>,
    pub(super) sheets: &'a [StylesheetCollectionInput<'source>],
    pub(super) generations: PageStyleGenerations,
    pub(super) key: RetainedStyleArtifactKey,
    pub(super) pending: Option<&'a StyleInvalidationPlan>,
    pub(super) dependency_key: PageStyleDependencyKey,
}

pub(super) fn recompute_styles(
    input: StyleRecomputeInput<'_, '_>,
    state: StyleRecomputeState<'_>,
) -> Result<(), ComputedStyleResolutionError> {
    let limits = StyleResolutionLimits::default();
    let collection = build_rule_collection(input.sheets, input.media, &limits)?;
    let replacement_dependency = (!state.dependency_cache.as_ref().is_some_and(|entry| {
        entry.key == input.dependency_key
            && entry.artifact.matches_environment(input.environment)
            && entry.artifact.matches_media(input.media)
    }))
    .then(|| {
        #[cfg(test)]
        DEPENDENCY_ARTIFACT_BUILDS.with(|count| count.set(count.get() + 1));
        css::StyleDependencyArtifact::from_rule_collection(&collection, input.environment, &limits)
    });
    let style_execution =
        build_style_execution(input.dom, input.environment, &collection, &limits)?
            .with_image_hints(input.image_inputs)
            .with_native_state(input.native_state);
    let execution = input
        .pending
        .map(|plan| {
            let previous = state
                .style_cache
                .as_ref()
                .filter(|cache| cache.key.stylesheet_generation == input.generations.stylesheets)
                .map(|cache| (&cache.resolved, &cache.computed));
            try_compute_document_styles_for_invalidation_plan_from_execution_with_limits(
                plan,
                &style_execution,
                previous,
            )
        })
        .transpose()?;
    *state.last_style_incremental_eligible = execution
        .as_ref()
        .is_some_and(StylePlanExecution::is_incremental_eligible);

    if let Some(StylePlanExecution::IncrementalComputed(incremental)) = execution {
        *state.last_style_recalc = Some(StyleRecalcKind::IncrementalSuffix {
            reused_prefix_len: incremental.reused_prefix_len,
            recomputed_len: incremental.recomputed_len,
        });
        *state.last_style_reuse = Some(incremental.reuse_stats);
        *state.style_cache = Some(PageStyleCache {
            key: input.key,
            resolved: incremental.resolved,
            computed: incremental.computed,
        });
        if let Some(artifact) = replacement_dependency {
            *state.dependency_cache = Some(PageStyleDependencyCache {
                key: input.dependency_key,
                artifact,
            });
        }
        *state.style_dirty = false;
        return Ok(());
    }

    let resolved = style_execution
        .resolve_document_styles()
        .map_err(ComputedStyleResolutionError::StyleResolution)?;
    let computed =
        compute_document_styles_from_resolved_styles_with_reuse_stats(input.dom, &resolved)?;
    let elements = computed.computed.entries().len();
    *state.last_style_recalc = Some(StyleRecalcKind::Full { elements });
    *state.last_style_reuse = Some(computed.reuse_stats);
    *state.style_cache = Some(PageStyleCache {
        key: input.key,
        resolved,
        computed: computed.computed,
    });
    if let Some(artifact) = replacement_dependency {
        *state.dependency_cache = Some(PageStyleDependencyCache {
            key: input.dependency_key,
            artifact,
        });
    }
    *state.style_dirty = false;
    Ok(())
}

#[cfg(test)]
mod af6_tests {
    use super::*;

    #[test]
    fn browser_style_execution_preserves_css_owned_cascade_failure() {
        let dom = html::parse_document(
            "<!doctype html><html></html>",
            html::HtmlParseOptions::default(),
        )
        .unwrap()
        .document;
        let limits = StyleResolutionLimits {
            max_declaration_inputs_per_element: usize::MAX,
            max_inline_declarations_per_element: 1,
            ..StyleResolutionLimits::default()
        };
        let collection = RuleCollection::try_new(&[], &limits).unwrap();
        assert_eq!(
            build_style_execution(
                &dom,
                SelectorMatchingEnvironment::new(html::DocumentMode::NoQuirks),
                &collection,
                &limits,
            )
            .err()
            .expect("browser helper must propagate cascade budget failure"),
            ComputedStyleResolutionError::StyleResolution(StyleResolutionError::CascadeResolution(
                css::CascadeResolutionError::CandidateCeilingOverflow {
                    stylesheet_limit: usize::MAX,
                    inline_limit: 1,
                }
            ))
        );
    }
}
