use std::ops::Range;

use super::declarations::declaration_inputs_from_model;
use super::limits::{StyleResolutionLimit, StyleResolutionLimits};
use super::source::{StylesheetCollectionInput, StylesheetConditionStatus};
use crate::cascade::contract::{
    CascadeDeclarationInput, CascadeDeclarationSource, CascadeOrigin, DeclarationOrder,
    DeclarationSourceIndex, RawRuleIndex, SourceCoordinateError, StyleRulePosition,
    StylesheetDeclarationRef, StylesheetOrder, StylesheetRuleOrder, StylesheetRuleRef,
    StylesheetSourceId,
};
use crate::media::{
    MediaCompatibility, MediaEnvironment, MediaEvaluation, MediaEvaluationError, MediaQueryList,
};
use crate::model;
use crate::selectors::{
    InvalidSelectorReason, SelectorList, SelectorNamespaceConstraint, UnsupportedSelectorFeature,
};
use crate::syntax::{CssInput, CssSpan};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StorageRange {
    start: u32,
    len: u32,
}

impl StorageRange {
    fn from_bounds(start: usize, end: usize) -> Result<Self, SourceCoordinateError> {
        let len = end
            .checked_sub(start)
            .ok_or(SourceCoordinateError::CounterExhausted {
                coordinate: "collection-storage-range",
            })?;
        Ok(Self {
            start: u32::try_from(start).map_err(|_| SourceCoordinateError::Unrepresentable {
                coordinate: "collection-storage-start",
                value: start,
                maximum: u32::MAX as usize,
            })?,
            len: u32::try_from(len).map_err(|_| SourceCoordinateError::Unrepresentable {
                coordinate: "collection-storage-length",
                value: len,
                maximum: u32::MAX as usize,
            })?,
        })
    }

    fn as_range(self) -> Option<Range<usize>> {
        let start = self.start as usize;
        let end = start.checked_add(self.len as usize)?;
        Some(start..end)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CollectedStylesheet<'source> {
    source_id: StylesheetSourceId,
    order: StylesheetOrder,
    origin: CascadeOrigin,
    namespace_constraint: SelectorNamespaceConstraint,
    condition: StylesheetConditionStatus<'source>,
    rules: StorageRange,
}

impl<'source> CollectedStylesheet<'source> {
    pub const fn source_id(&self) -> StylesheetSourceId {
        self.source_id
    }
    pub const fn order(&self) -> StylesheetOrder {
        self.order
    }
    pub const fn origin(&self) -> CascadeOrigin {
        self.origin
    }
    pub const fn namespace_constraint(&self) -> SelectorNamespaceConstraint {
        self.namespace_constraint
    }
    pub const fn condition(&self) -> StylesheetConditionStatus<'source> {
        self.condition
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CollectedRule<'source> {
    ActiveStyle(ActiveCollectedStyleRule<'source>),
    InactiveStyle(InactiveCollectedStyleRule<'source>),
    SkippedAtRule(CollectedAtRule<'source>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ActiveCollectedStyleRule<'source> {
    rule_ref: StylesheetRuleRef,
    origin: CascadeOrigin,
    namespace_constraint: SelectorNamespaceConstraint,
    style_position: StyleRulePosition,
    source_order: StylesheetRuleOrder,
    selectors: &'source SelectorList,
    declarations: StorageRange,
}

impl<'source> ActiveCollectedStyleRule<'source> {
    pub const fn rule_ref(&self) -> StylesheetRuleRef {
        self.rule_ref
    }
    pub const fn origin(&self) -> CascadeOrigin {
        self.origin
    }
    pub const fn namespace_constraint(&self) -> SelectorNamespaceConstraint {
        self.namespace_constraint
    }
    pub const fn style_position(&self) -> StyleRulePosition {
        self.style_position
    }
    pub const fn source_order(&self) -> StylesheetRuleOrder {
        self.source_order
    }
    pub const fn selectors(&self) -> &'source SelectorList {
        self.selectors
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InactiveCollectedStyleRule<'source> {
    rule_ref: StylesheetRuleRef,
    style_position: StyleRulePosition,
    reason: InactiveStyleRuleReason<'source>,
}

impl<'source> InactiveCollectedStyleRule<'source> {
    pub const fn rule_ref(&self) -> StylesheetRuleRef {
        self.rule_ref
    }
    pub const fn style_position(&self) -> StyleRulePosition {
        self.style_position
    }
    pub const fn reason(&self) -> &InactiveStyleRuleReason<'source> {
        &self.reason
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InactiveStyleRuleReason<'source> {
    InactiveMedia,
    StylesheetConditionDeferred {
        raw: &'source str,
    },
    InvalidSelector {
        reason: InvalidSelectorReason,
    },
    UnsupportedSelector {
        features: &'source [UnsupportedSelectorFeature],
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CollectedAtRule<'source> {
    rule_ref: StylesheetRuleRef,
    name: Option<&'source str>,
    reason: AtRuleSkipReason,
}

impl<'source> CollectedAtRule<'source> {
    pub const fn rule_ref(&self) -> StylesheetRuleRef {
        self.rule_ref
    }
    pub const fn name(&self) -> Option<&'source str> {
        self.name
    }
    pub const fn reason(&self) -> AtRuleSkipReason {
        self.reason
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtRuleSkipReason {
    MediaConditional,
    MediaWithoutBlock,
    PageRule,
    SupportsDeferred,
    ImportDeferred,
    LayerDeferred,
    ScopeDeferred,
    Unknown,
    UnresolvedName,
}

impl AtRuleSkipReason {
    /// Source-free label shared by CSS and passive engine observations.
    pub const fn stable_label(self) -> &'static str {
        match self {
            Self::MediaConditional => "media-conditional",
            Self::MediaWithoutBlock => "media-without-block",
            Self::PageRule => "page-rule",
            Self::SupportsDeferred => "supports-deferred",
            Self::ImportDeferred => "import-deferred",
            Self::LayerDeferred => "layer-deferred",
            Self::ScopeDeferred => "scope-deferred",
            Self::Unknown => "unknown",
            Self::UnresolvedName => "unresolved-name",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleCollectionStorage {
    Stylesheets,
    Rules,
    Declarations,
}

impl RuleCollectionStorage {
    pub const fn stable_label(self) -> &'static str {
        match self {
            Self::Stylesheets => "stylesheets",
            Self::Rules => "rules",
            Self::Declarations => "declarations",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleCollectionBuildError {
    IncompleteMedia,
    MediaStructureInvariant,
    UnsupportedConfiguration {
        limit: StyleResolutionLimit,
        configured: usize,
        maximum: usize,
    },
    LimitExceeded {
        limit: StyleResolutionLimit,
        configured: usize,
        observed: usize,
    },
    DuplicateSourceId {
        source_id: StylesheetSourceId,
    },
    DuplicateStylesheetOrder {
        order: StylesheetOrder,
    },
    NonMonotonicStylesheetOrder {
        previous: StylesheetOrder,
        current: StylesheetOrder,
    },
    SelectorStateInvariant {
        source_id: StylesheetSourceId,
        raw_rule_index: RawRuleIndex,
    },
    Coordinate(SourceCoordinateError),
    Reservation {
        storage: RuleCollectionStorage,
    },
}

impl RuleCollectionBuildError {
    pub const fn stable_label(&self) -> &'static str {
        match self {
            Self::IncompleteMedia => "incomplete-media",
            Self::MediaStructureInvariant => "media-structure-invariant",
            Self::UnsupportedConfiguration { .. } => "unsupported-configuration",
            Self::LimitExceeded { .. } => "limit-exceeded",
            Self::DuplicateSourceId { .. } => "duplicate-source-id",
            Self::DuplicateStylesheetOrder { .. } => "duplicate-stylesheet-order",
            Self::NonMonotonicStylesheetOrder { .. } => "non-monotonic-stylesheet-order",
            Self::SelectorStateInvariant { .. } => "selector-state-invariant",
            Self::Coordinate(error) => error.stable_label(),
            Self::Reservation { .. } => "reservation",
        }
    }
}

impl From<SourceCoordinateError> for RuleCollectionBuildError {
    fn from(error: SourceCoordinateError) -> Self {
        Self::Coordinate(error)
    }
}

impl std::fmt::Display for RuleCollectionBuildError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::IncompleteMedia | Self::MediaStructureInvariant => {
                formatter.write_str(self.stable_label())
            }
            Self::UnsupportedConfiguration {
                limit,
                configured,
                maximum,
            } => write!(
                formatter,
                "rule collection configured {} limit {configured} above representable maximum {maximum}",
                limit.stable_label()
            ),
            Self::LimitExceeded {
                limit,
                configured,
                observed,
            } => write!(
                formatter,
                "rule collection observed {observed} entries above {} limit {configured}",
                limit.stable_label()
            ),
            Self::DuplicateSourceId { source_id } => write!(
                formatter,
                "duplicate stylesheet source id {}",
                source_id.get()
            ),
            Self::DuplicateStylesheetOrder { order } => {
                write!(formatter, "duplicate stylesheet order {}", order.get())
            }
            Self::NonMonotonicStylesheetOrder { previous, current } => write!(
                formatter,
                "stylesheet order {} follows non-earlier order {}",
                current.get(),
                previous.get()
            ),
            Self::SelectorStateInvariant {
                source_id,
                raw_rule_index,
            } => write!(
                formatter,
                "stylesheet source {} raw rule {} has no classified selector state",
                source_id.get(),
                raw_rule_index.get()
            ),
            Self::Coordinate(error) => write!(formatter, "{error}"),
            Self::Reservation { storage } => write!(
                formatter,
                "failed to reserve rule collection {} storage",
                storage.stable_label()
            ),
        }
    }
}

impl std::error::Error for RuleCollectionBuildError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Coordinate(error) => Some(error),
            _ => None,
        }
    }
}

/// Cold provenance, kept out of the per-element matching records.
pub(super) struct MediaRecord<'a> {
    pub rule_ref: StylesheetRuleRef,
    pub parent: Option<RawRuleIndex>,
    pub span: CssSpan,
    pub input: &'a CssInput,
    pub query: Option<(&'a MediaQueryList, MediaEvaluation)>,
    pub members: Vec<MediaEvaluation>,
    pub suppression: Option<MediaSuppression>,
}

#[derive(Clone, Copy)]
pub(super) enum MediaSuppression {
    Sheet,
    Ancestor,
    Condition,
    MissingBlock,
}

impl MediaSuppression {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Sheet => "sheet",
            Self::Ancestor => "ancestor",
            Self::Condition => "condition",
            Self::MissingBlock => "missing-block",
        }
    }
}

struct MediaCollection<'a> {
    records: Vec<MediaRecord<'a>>,
    compatibility: MediaCompatibility,
    facts: Option<MediaEnvironment>,
    budget: usize,
    remaining: usize,
}

impl<'a> MediaCollection<'a> {
    /// Parent distances count every entry in this group's preorder, including
    /// rejected selectors and opaque at-rules. No active-only renumbering.
    fn observe(
        &mut self,
        parsed: &'a model::StylesheetParse,
        condition: StylesheetConditionStatus<'a>,
        rule_ref: StylesheetRuleRef,
        rule: &'a model::Rule,
        group_start: usize,
        distance: Option<usize>,
    ) -> Result<bool, RuleCollectionBuildError> {
        let parent = distance
            .map(|n| {
                let index = self
                    .records
                    .len()
                    .checked_sub(n)
                    .filter(|&i| i >= group_start)
                    .ok_or(RuleCollectionBuildError::MediaStructureInvariant)?;
                let record = self
                    .records
                    .get(index)
                    .filter(|r| r.query.is_some())
                    .ok_or(RuleCollectionBuildError::MediaStructureInvariant)?;
                Ok::<_, RuleCollectionBuildError>((
                    record.rule_ref.raw_rule_index(),
                    record.suppression.is_none(),
                ))
            })
            .transpose()?;
        let parent_active = parent.is_none_or(|(_, active)| active);
        let media = match rule {
            model::Rule::At(at) => at.media.as_ref().map(|list| (list, at.block.is_some())),
            _ => None,
        };
        if media.is_some() || parent.is_some() {
            if parsed.stats.had_invariant_violation {
                return Err(RuleCollectionBuildError::MediaStructureInvariant);
            }
            if parsed.stats.hit_limit {
                return Err(RuleCollectionBuildError::IncompleteMedia);
            }
            let mut members = Vec::new();
            let mut suppression = match condition {
                StylesheetConditionStatus::DeferredUnsupported { .. } => {
                    Some(MediaSuppression::Sheet)
                }
                _ if !parent_active => Some(MediaSuppression::Ancestor),
                _ => None,
            };
            let query = if let Some((list, has_block)) = media {
                if list.incomplete {
                    return Err(RuleCollectionBuildError::IncompleteMedia);
                }
                let budget = self.budget;
                let work_error = || RuleCollectionBuildError::LimitExceeded {
                    limit: StyleResolutionLimit::MediaWorkPerDocument,
                    configured: budget,
                    observed: budget.saturating_add(1),
                };
                if list.members.len() > self.remaining {
                    return Err(work_error());
                }
                try_reserve_collection_storage(
                    &mut members,
                    list.members.len(),
                    RuleCollectionStorage::Rules,
                )?;
                let outcome = list
                    .evaluate_bounded(self.facts, &mut self.remaining, |v| members.push(v))
                    .map_err(|e| match e {
                        MediaEvaluationError::Incomplete => {
                            RuleCollectionBuildError::IncompleteMedia
                        }
                        MediaEvaluationError::WorkLimit => work_error(),
                    })?;
                if has_block && matches!(condition, StylesheetConditionStatus::Active) {
                    self.compatibility = MediaCompatibility::Dependent(self.facts);
                }
                if !has_block {
                    suppression = Some(MediaSuppression::MissingBlock);
                } else if !outcome.matches() {
                    suppression = suppression.or(Some(MediaSuppression::Condition));
                }
                Some((list, outcome))
            } else {
                None
            };
            try_reserve_collection_storage(&mut self.records, 1, RuleCollectionStorage::Rules)?;
            self.records.push(MediaRecord {
                rule_ref,
                parent: parent.map(|(index, _)| index),
                span: rule.span(),
                input: &parsed.input,
                query,
                members,
                suppression,
            });
        }

        Ok(parent_active)
    }
}

/// Immutable, CSS-owned stylesheet collection for one style execution.
pub struct RuleCollection<'source> {
    pub(super) basis: crate::values::ViewportBasis,
    pub(crate) media_compatibility: MediaCompatibility,
    pub(super) media_records: Vec<MediaRecord<'source>>,
    stylesheets: Vec<CollectedStylesheet<'source>>,
    rules: Vec<CollectedRule<'source>>,
    declarations: Vec<CascadeDeclarationInput>,
}

impl<'source> RuleCollection<'source> {
    pub fn try_new(
        inputs: &[StylesheetCollectionInput<'source>],
        limits: &StyleResolutionLimits,
    ) -> Result<Self, RuleCollectionBuildError> {
        Self::try_new_with_media(inputs, limits, None)
    }

    pub fn try_new_with_media(
        inputs: &[StylesheetCollectionInput<'source>],
        limits: &StyleResolutionLimits,
        facts: Option<MediaEnvironment>,
    ) -> Result<Self, RuleCollectionBuildError> {
        let basis = crate::values::ViewportBasis::from(facts);
        let mut media = MediaCollection {
            records: Vec::new(),
            compatibility: MediaCompatibility::Independent,
            facts,
            budget: limits.max_media_work_per_document,
            remaining: limits.max_media_work_per_document,
        };
        let mut top_count = 0usize;
        validate_collection_limit(
            StyleResolutionLimit::CollectedRulesPerDocument,
            limits.max_collected_rules_per_document,
        )?;
        validate_collection_limit(
            StyleResolutionLimit::StylesheetsPerStylePass,
            limits.max_stylesheets_per_style_pass,
        )?;
        validate_collection_limit(
            StyleResolutionLimit::TopLevelRulesPerDocument,
            limits.max_top_level_rules_per_document,
        )?;
        validate_collection_limit(
            StyleResolutionLimit::CollectedDeclarationInputsPerDocument,
            limits.max_collected_declaration_inputs_per_document,
        )?;
        if inputs.len() > limits.max_stylesheets_per_style_pass {
            return Err(RuleCollectionBuildError::LimitExceeded {
                limit: StyleResolutionLimit::StylesheetsPerStylePass,
                configured: limits.max_stylesheets_per_style_pass,
                observed: inputs.len(),
            });
        }

        let mut stylesheets = Vec::new();
        try_reserve_collection_storage(
            &mut stylesheets,
            inputs.len(),
            RuleCollectionStorage::Stylesheets,
        )?;
        let mut rules = Vec::new();
        let mut declarations = Vec::new();
        let mut previous_order = None;

        for input in inputs.iter().copied() {
            if stylesheets
                .iter()
                .any(|sheet: &CollectedStylesheet<'_>| sheet.source_id == input.source_id())
            {
                return Err(RuleCollectionBuildError::DuplicateSourceId {
                    source_id: input.source_id(),
                });
            }
            if let Some(previous) = previous_order {
                match input.order().cmp(&previous) {
                    std::cmp::Ordering::Less => {
                        return Err(RuleCollectionBuildError::NonMonotonicStylesheetOrder {
                            previous,
                            current: input.order(),
                        });
                    }
                    std::cmp::Ordering::Equal => {
                        return Err(RuleCollectionBuildError::DuplicateStylesheetOrder {
                            order: input.order(),
                        });
                    }
                    std::cmp::Ordering::Greater => {}
                }
            }
            previous_order = Some(input.order());

            let model_rules = &input.stylesheet().stylesheet.rules;
            let prospective = top_count.checked_add(model_rules.len()).ok_or(
                SourceCoordinateError::CounterExhausted {
                    coordinate: "top-level-rule-count",
                },
            )?;
            if prospective > limits.max_top_level_rules_per_document {
                return Err(RuleCollectionBuildError::LimitExceeded {
                    limit: StyleResolutionLimit::TopLevelRulesPerDocument,
                    configured: limits.max_top_level_rules_per_document,
                    observed: prospective,
                });
            }
            top_count = prospective;
            let count = model_rules
                .iter()
                .try_fold(model_rules.len(), |count, rule| {
                    let children = match rule {
                        model::Rule::At(at) => at.children.len(),
                        _ => 0,
                    };
                    count
                        .checked_add(children)
                        .ok_or(SourceCoordinateError::CounterExhausted {
                            coordinate: "collected-rule-count",
                        })
                })?;
            let observed =
                rules
                    .len()
                    .checked_add(count)
                    .ok_or(SourceCoordinateError::CounterExhausted {
                        coordinate: "collected-rule-count",
                    })?;
            let configured = limits
                .max_collected_rules_per_document
                .min(limits.max_top_level_rules_per_document);
            if observed > configured {
                return Err(RuleCollectionBuildError::LimitExceeded {
                    limit: StyleResolutionLimit::CollectedRulesPerDocument,
                    configured,
                    observed,
                });
            }
            try_reserve_collection_storage(&mut rules, count, RuleCollectionStorage::Rules)?;

            let rule_start = rules.len();
            let condition = input.condition().classify();
            let mut style_position = 0usize;

            let mut next_child = model_rules.len();
            for (root_index, root) in model_rules.iter().enumerate() {
                let children = match root {
                    model::Rule::At(at) => at.children.as_slice(),
                    _ => &[],
                };
                let group_start = media.records.len();
                let sequence = std::iter::once((root, None)).chain(
                    children
                        .iter()
                        .map(|child| (&child.rule, Some(child.parent_distance))),
                );
                for (rule, distance) in sequence {
                    let raw_index = if distance.is_some() {
                        let index = next_child;
                        next_child = next_child.checked_add(1).ok_or(
                            SourceCoordinateError::CounterExhausted {
                                coordinate: "child-rule-index",
                            },
                        )?;
                        index
                    } else {
                        root_index
                    };
                    let raw_rule_index = RawRuleIndex::from_usize(raw_index)?;
                    let rule_ref = StylesheetRuleRef::new(input.source_id(), raw_rule_index);
                    let parent_active = media.observe(
                        input.stylesheet(),
                        condition,
                        rule_ref,
                        rule,
                        group_start,
                        distance,
                    )?;
                    match rule {
                        model::Rule::At(at_rule) => {
                            rules.push(CollectedRule::SkippedAtRule(CollectedAtRule {
                                rule_ref,
                                name: at_rule.name.as_deref(),
                                reason: classify_at_rule(at_rule),
                            }))
                        }
                        model::Rule::Style(style_rule) => {
                            let current_style_position =
                                StyleRulePosition::from_usize(style_position)?;
                            style_position = style_position.checked_add(1).ok_or(
                                SourceCoordinateError::CounterExhausted {
                                    coordinate: "style-rule-position",
                                },
                            )?;

                            let inactive_reason =
                                if let StylesheetConditionStatus::DeferredUnsupported { raw } =
                                    condition
                                {
                                    Some(InactiveStyleRuleReason::StylesheetConditionDeferred {
                                        raw,
                                    })
                                } else if !parent_active {
                                    Some(InactiveStyleRuleReason::InactiveMedia)
                                } else if let Some(invalid) = style_rule.selectors.invalid() {
                                    Some(InactiveStyleRuleReason::InvalidSelector {
                                        reason: invalid.reason(),
                                    })
                                } else {
                                    style_rule.selectors.unsupported().map(|unsupported| {
                                        InactiveStyleRuleReason::UnsupportedSelector {
                                            features: unsupported.features(),
                                        }
                                    })
                                };

                            if let Some(reason) = inactive_reason {
                                rules.push(CollectedRule::InactiveStyle(
                                    InactiveCollectedStyleRule {
                                        rule_ref,
                                        style_position: current_style_position,
                                        reason,
                                    },
                                ));
                                continue;
                            }

                            let Some(selectors) = style_rule.selectors.parsed() else {
                                return Err(RuleCollectionBuildError::SelectorStateInvariant {
                                    source_id: input.source_id(),
                                    raw_rule_index,
                                });
                            };
                            let declaration_start = declarations.len();
                            for (index, declaration) in
                                style_rule.declarations.declarations.iter().enumerate()
                            {
                                let declaration_index = DeclarationSourceIndex::from_usize(index)?;
                                let declaration_order = DeclarationOrder::from_usize(index)?;
                                let inputs = declaration_inputs_from_model(
                                    CascadeDeclarationSource::Stylesheet(
                                        StylesheetDeclarationRef::new(
                                            input.source_id(),
                                            raw_rule_index,
                                            declaration_index,
                                        ),
                                    ),
                                    declaration_order,
                                    declaration,
                                    basis,
                                );
                                if media.compatibility == MediaCompatibility::Independent
                                    && inputs.iter().any(super::declarations::uses_viewport)
                                {
                                    media.compatibility = MediaCompatibility::ViewportEligibility(
                                        basis.unavailable(),
                                    );
                                }
                                let observed = declarations.len().checked_add(inputs.len()).ok_or(
                                    SourceCoordinateError::CounterExhausted {
                                        coordinate: "collected-declaration-count",
                                    },
                                )?;
                                if observed > limits.max_collected_declaration_inputs_per_document {
                                    return Err(RuleCollectionBuildError::LimitExceeded {
                                    limit:
                                        StyleResolutionLimit::CollectedDeclarationInputsPerDocument,
                                    configured: limits
                                        .max_collected_declaration_inputs_per_document,
                                    observed,
                                });
                                }
                                try_reserve_collection_storage(
                                    &mut declarations,
                                    inputs.len(),
                                    RuleCollectionStorage::Declarations,
                                )?;
                                declarations.extend(inputs);
                            }
                            let declaration_range =
                                StorageRange::from_bounds(declaration_start, declarations.len())?;
                            rules.push(CollectedRule::ActiveStyle(ActiveCollectedStyleRule {
                                rule_ref,
                                origin: input.origin(),
                                namespace_constraint: input.namespace_constraint(),
                                style_position: current_style_position,
                                source_order: StylesheetRuleOrder::new(
                                    input.order(),
                                    current_style_position,
                                ),
                                selectors,
                                declarations: declaration_range,
                            }));
                        }
                    }
                }
            }
            stylesheets.push(CollectedStylesheet {
                source_id: input.source_id(),
                order: input.order(),
                origin: input.origin(),
                namespace_constraint: input.namespace_constraint(),
                condition,
                rules: StorageRange::from_bounds(rule_start, rules.len())?,
            });
        }

        Ok(Self {
            basis,
            media_compatibility: media.compatibility,
            media_records: media.records,
            stylesheets,
            rules,
            declarations,
        })
    }

    pub(crate) fn stylesheets(&self) -> &[CollectedStylesheet<'source>] {
        &self.stylesheets
    }
    pub(crate) fn rules(&self) -> &[CollectedRule<'source>] {
        &self.rules
    }
    pub(crate) fn declarations(&self) -> &[CascadeDeclarationInput] {
        &self.declarations
    }

    pub(crate) fn declarations_for_rule(
        &self,
        rule: &ActiveCollectedStyleRule<'source>,
    ) -> &[CascadeDeclarationInput] {
        let range = rule
            .declarations
            .as_range()
            .expect("checked collection declaration range remains representable");
        self.declarations
            .get(range)
            .expect("active rule declaration range belongs to this collection")
    }
}

fn try_reserve_collection_storage<T>(
    storage: &mut Vec<T>,
    additional: usize,
    kind: RuleCollectionStorage,
) -> Result<(), RuleCollectionBuildError> {
    storage
        .try_reserve(additional)
        .map_err(|_| RuleCollectionBuildError::Reservation { storage: kind })
}

fn validate_collection_limit(
    limit: StyleResolutionLimit,
    configured: usize,
) -> Result<(), RuleCollectionBuildError> {
    let maximum = u32::MAX as usize;
    if configured > maximum {
        return Err(RuleCollectionBuildError::UnsupportedConfiguration {
            limit,
            configured,
            maximum,
        });
    }
    Ok(())
}

/// Classify a semantic model at-rule without matching, cascade execution, or reparsing.
pub fn classify_at_rule(rule: &model::AtRule) -> AtRuleSkipReason {
    if rule.media.is_some() && rule.block.is_none() {
        return AtRuleSkipReason::MediaWithoutBlock;
    }
    at_rule_skip_reason(rule.name.as_deref())
}

fn at_rule_skip_reason(name: Option<&str>) -> AtRuleSkipReason {
    let Some(name) = name else {
        return AtRuleSkipReason::UnresolvedName;
    };
    if name.eq_ignore_ascii_case("media") {
        AtRuleSkipReason::MediaConditional
    } else if name.eq_ignore_ascii_case("page") {
        AtRuleSkipReason::PageRule
    } else if name.eq_ignore_ascii_case("supports") {
        AtRuleSkipReason::SupportsDeferred
    } else if name.eq_ignore_ascii_case("import") {
        AtRuleSkipReason::ImportDeferred
    } else if name.eq_ignore_ascii_case("layer") {
        AtRuleSkipReason::LayerDeferred
    } else if name.eq_ignore_ascii_case("scope") {
        AtRuleSkipReason::ScopeDeferred
    } else {
        AtRuleSkipReason::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collection_container_reservation_failure_is_typed() {
        let mut storage = Vec::<u8>::new();
        assert_eq!(
            try_reserve_collection_storage(
                &mut storage,
                usize::MAX,
                RuleCollectionStorage::Declarations,
            ),
            Err(RuleCollectionBuildError::Reservation {
                storage: RuleCollectionStorage::Declarations,
            })
        );
    }
}
