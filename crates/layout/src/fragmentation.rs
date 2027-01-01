//! Physical fragment output and candidate break boundaries.

use std::{collections::HashSet, ops::Range};

use css::{
    BreakBetween, BreakInside,
    values::{ColumnFill, ColumnRuleStyle},
};

use crate::inline::{InlineFragment, LineBox, layout_document_fragments};
use crate::{
    BlockFormattingParticipation, BoxId, BoxSource, CssPx, FlexFormattingParticipation,
    InitialContainingBlock, LayoutBox, LayoutPhaseOutput, OverflowClip, Rectangle, SignedCssPx,
    TextMeasurer,
    multicol::{self, ColumnFlow, ColumnLayout},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FragmentationContext {
    /// The viewport provides a containing block without limiting flow extent.
    #[default]
    Continuous,
    /// Print media is active but no usable page geometry is available.
    PrintWithoutPage,
    /// All projected flow fragments belong to this single page. Content may
    /// overflow its available block extent because breaks are metadata only.
    SinglePage(PageFragment),
}

/// One page box and its sole fragmentainer. Both rectangles are expressed in
/// page coordinates. Document box and line geometry starts at the page area's
/// origin, with AN9's existing local coordinates for descendants of atomics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageFragment {
    page_box: Rectangle,
    content_area: Rectangle,
}

impl FragmentationContext {
    /// Resolve a supplied page box and signed top/right/bottom/left margins.
    /// A missing box or unrepresentable area keeps the print-media fallback.
    pub fn for_print(page_box: Option<[CssPx; 2]>, margins: [SignedCssPx; 4]) -> Self {
        let Some([width, height]) = page_box else {
            return Self::PrintWithoutPage;
        };
        let [top, right, bottom, left] = margins.map(SignedCssPx::get);
        let width = width.get();
        let height = height.get();
        let area_width = (f64::from(width) - f64::from(left) - f64::from(right)).max(0.0) as f32;
        let area_height = (f64::from(height) - f64::from(top) - f64::from(bottom)).max(0.0) as f32;
        if !(left + area_width).is_finite() || !(top + area_height).is_finite() {
            return Self::PrintWithoutPage;
        }
        Self::SinglePage(PageFragment {
            page_box: Rectangle {
                x: 0.0,
                y: 0.0,
                width,
                height,
            },
            content_area: Rectangle {
                x: left,
                y: top,
                width: area_width,
                height: area_height,
            },
        })
    }

    pub fn page(self) -> Option<PageFragment> {
        match self {
            Self::SinglePage(page) => Some(page),
            Self::Continuous | Self::PrintWithoutPage => None,
        }
    }
}

impl PageFragment {
    pub fn page_box(self) -> Rectangle {
        self.page_box
    }

    pub fn content_area(self) -> Rectangle {
        self.content_area
    }

    pub(crate) fn initial_containing_block(self) -> InitialContainingBlock {
        InitialContainingBlock::new(
            self.content_area.width,
            CssPx::new(self.content_area.height),
        )
    }
}

/// Layout's applicable computed break controls, before propagation or resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BreakControls {
    pub before: BreakBetween,
    pub after: BreakBetween,
    pub inside: BreakInside,
}

/// A candidate boundary in block-and-inline flow. A future break solver
/// will determine eligibility and forced-break precedence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakOpportunity {
    BetweenBlocks { previous: BoxId, next: BoxId },
    BetweenLines { owner: BoxId, next_line: usize },
}

/// A physical border-box placement. The same generated box can own several
/// fragments, for example when an inline container spans several lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxFragment {
    pub source: BoxId,
    /// The enclosing line-placed atomic box whose prelayout coordinates apply.
    /// The atomic's line fragment supplies the placement anchor. Otherwise
    /// the rectangle is in document layout coordinates.
    pub coordinate_space: Option<BoxId>,
    pub geometry: BoxFragmentGeometry,
    pub break_controls: Option<BreakControls>,
}

/// Border placement and its own contents clip in the same coordinate space.
/// Consumers compose ancestor clips separately.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxFragmentGeometry {
    pub border_rect: Rectangle,
    pub overflow_clip: Option<OverflowClip>,
}

impl BoxFragmentGeometry {
    fn at(layout: &LayoutBox<'_, '_>, border_rect: Rectangle) -> Self {
        Self {
            border_rect,
            overflow_clip: layout.overflow_clip_at(border_rect),
        }
    }
}

impl LayoutBox<'_, '_> {
    /// Continuous box geometry before mapping through any enclosing line
    /// anchors. A line-placed atomic uses its prelayout origin here and
    /// obtains its physical placement from the formatting host's line.
    /// Deferred subtrees have no geometry.
    pub fn local_fragment_geometry(&self) -> Option<BoxFragmentGeometry> {
        self.border_box()
            .map(|border_rect| BoxFragmentGeometry::at(self, border_rect))
    }

    /// Rule geometry for populated column gaps, in the same coordinate
    /// space as this box's local fragments. Appearance comes from its
    /// current computed style, including after Layout is reused.
    pub fn column_rules(&self) -> Option<(ColumnRule, impl Iterator<Item = Rectangle>)> {
        let columns = self.column_layout.as_deref()?;
        let rule = multicol::rule(self.style);
        let content = self.visual_content_rect();
        let rectangles = (1..columns.columns.len()).filter_map(move |index| {
            let column = columns.column_rect(content, index);
            columns.rule_before(index, column, rule.width, rule.style)
        });
        Some((rule, rectangles))
    }
}

/// The original inline engine output grouped by formatting host, in line order.
pub struct InlineFragments<'layout, 'dom> {
    pub owner: BoxId,
    /// Uses the same coordinate-space convention as a box fragment.
    pub coordinate_space: Option<BoxId>,
    pub lines: Vec<LineBox<'layout, 'dom>>,
}

/// Why a column starts at its first assigned block or line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnBreak {
    Start,
    Forced,
    Capacity,
}

/// Source references within a column. Line ranges index the corresponding
/// `InlineFragments` for the multicol owner, in source order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnContents {
    Blocks(Vec<BoxId>),
    Lines(Range<usize>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnRule {
    pub width: CssPx,
    pub style: ColumnRuleStyle,
    pub color: (u8, u8, u8, u8),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColumnFragment {
    pub rect: Rectangle,
    pub contents: ColumnContents,
    pub start: ColumnBreak,
    pub is_overflow: bool,
    /// Rule geometry in the gap before this column, when it has a rule.
    pub rule_before: Option<Rectangle>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MultiColumnFragments {
    pub owner: BoxId,
    /// Uses the same coordinate-space convention as a box fragment.
    pub coordinate_space: Option<BoxId>,
    pub used_count: usize,
    pub width: CssPx,
    pub gap: CssPx,
    pub fill: ColumnFill,
    pub rule: ColumnRule,
    pub columns: Vec<ColumnFragment>,
}

impl MultiColumnFragments {
    fn project(
        layout: &LayoutBox<'_, '_>,
        used: &ColumnLayout,
        coordinate_space: Option<BoxId>,
    ) -> Self {
        let content_rect = layout.visual_content_rect();
        let rule = multicol::rule(layout.style);
        let columns = used
            .columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let rect = used.column_rect(content_rect, index);
                let contents = match &used.flow {
                    ColumnFlow::Blocks(children) => ColumnContents::Blocks(
                        children[column.units.clone()]
                            .iter()
                            .map(|&index| layout.children[index].box_id())
                            .collect(),
                    ),
                    ColumnFlow::Lines => ColumnContents::Lines(column.units.clone()),
                };
                ColumnFragment {
                    rect,
                    contents,
                    start: column.start,
                    is_overflow: index >= used.geometry.count,
                    rule_before: used.rule_before(index, rect, rule.width, rule.style),
                }
            })
            .collect();

        Self {
            owner: layout.box_id(),
            coordinate_space,
            used_count: used.geometry.count,
            width: used.geometry.width,
            gap: used.geometry.gap,
            fill: used.fill,
            rule,
            columns,
        }
    }
}

/// Physical box fragments and the original line fragments they accompany.
/// Text runs are represented by their line fragments and source IDs.
pub struct FragmentationOutput<'layout, 'dom> {
    pub context: FragmentationContext,
    pub box_fragments: Vec<BoxFragment>,
    pub inline_fragments: Vec<InlineFragments<'layout, 'dom>>,
    pub multi_columns: Vec<MultiColumnFragments>,
    pub break_opportunities: Vec<BreakOpportunity>,
}

impl<'dom> LayoutPhaseOutput<'_, 'dom> {
    /// Project fragments from final box geometry and replay the existing line
    /// engine on demand, using the same measurer as the layout pass.
    pub fn fragments(&self, measurer: &dyn TextMeasurer) -> FragmentationOutput<'_, 'dom> {
        let mut output = FragmentationOutput {
            context: self.fragmentation_context(),
            box_fragments: Vec::new(),
            inline_fragments: Vec::new(),
            multi_columns: Vec::new(),
            break_opportunities: Vec::new(),
        };
        output.collect(self.root(), measurer, None, true, &mut HashSet::new());
        output
    }
}

impl<'layout, 'dom> FragmentationOutput<'layout, 'dom> {
    fn collect(
        &mut self,
        layout: &'layout LayoutBox<'layout, 'dom>,
        measurer: &dyn TextMeasurer,
        coordinate_space: Option<BoxId>,
        in_break_flow: bool,
        placed_atomics: &mut HashSet<BoxId>,
    ) {
        let Some(geometry) = layout.local_fragment_geometry() else {
            return;
        };
        let source = layout.box_id();
        let line_placed = coordinate_space == Some(source);
        if !line_placed
            && layout.used_content_size.is_some()
            && !matches!(layout.source, BoxSource::EmptyRoot)
        {
            self.box_fragments.push(BoxFragment {
                source,
                coordinate_space,
                geometry,
                break_controls: break_controls(layout),
            });
        }

        if let Some(columns) = &layout.column_layout {
            self.multi_columns.push(MultiColumnFragments::project(
                layout,
                columns,
                coordinate_space,
            ));
        }

        if layout.replaced.is_some() {
            return;
        }

        let in_break_flow = in_break_flow
            && !line_placed
            && layout.flow_participation().contributes_to_parent_flow();
        let lines = layout_document_fragments(measurer, layout);
        for fragment in lines.iter().flat_map(|line| &line.fragments) {
            let layout = match &fragment.kind {
                InlineFragment::Container { layout, .. } => *layout,
                InlineFragment::Box {
                    layout: Some(layout),
                    ..
                }
                | InlineFragment::Replaced {
                    layout: Some(layout),
                    ..
                } if uses_line_placement(layout) => {
                    placed_atomics.insert(layout.box_id());
                    *layout
                }
                _ => continue,
            };
            self.box_fragments.push(BoxFragment {
                source: layout.box_id(),
                coordinate_space,
                geometry: BoxFragmentGeometry::at(layout, fragment.paint_rect.rect()),
                break_controls: None,
            });
        }

        if in_break_flow {
            self.break_opportunities
                .extend(
                    (1..lines.len()).map(|next_line| BreakOpportunity::BetweenLines {
                        owner: source,
                        next_line,
                    }),
                );
        }
        if !lines.is_empty() {
            self.inline_fragments.push(InlineFragments {
                owner: source,
                coordinate_space,
                lines,
            });
        }

        let mut previous = None;
        for child in &layout.children {
            if in_break_flow && child.flow_participation().out_of_flow_kind().is_none() {
                let next = child
                    .block_flow_placement()
                    .filter(|_| child.flow_participation().contributes_to_parent_flow())
                    .map(|_| child.box_id());
                if let (Some(previous), Some(next)) = (previous, next) {
                    self.break_opportunities
                        .push(BreakOpportunity::BetweenBlocks { previous, next });
                }
                previous = next;
            }
            let child_space = if uses_line_placement(child) {
                // A pre-sized atomic may have been omitted by line placement.
                if !placed_atomics.remove(&child.box_id()) {
                    continue;
                }
                Some(child.box_id())
            } else {
                coordinate_space
            };
            self.collect(child, measurer, child_space, in_break_flow, placed_atomics);
        }
    }
}

fn uses_line_placement(layout: &LayoutBox<'_, '_>) -> bool {
    layout.is_line_placed_atomic()
        && !layout.has_absolute_placement()
        && !layout.has_float_placement()
}

pub(crate) fn break_controls(layout: &LayoutBox<'_, '_>) -> Option<BreakControls> {
    if layout.is_anonymous()
        || layout.flow_participation().out_of_flow_kind().is_some()
        || !(matches!(
            layout.block_formatting_participation(),
            BlockFormattingParticipation::BlockLevel
        ) || layout.flex_formatting_participation() == FlexFormattingParticipation::FlexItem)
    {
        return None;
    }
    Some(BreakControls {
        before: layout.style.break_before(),
        after: layout.style.break_after(),
        inside: layout.style.break_inside(),
    })
}
