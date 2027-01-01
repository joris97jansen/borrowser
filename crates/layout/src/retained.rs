use std::{collections::HashMap, sync::Arc};

use css::StyledNode;
use html::internal::Id;

use crate::{
    AvailableSize, BlockFlowBlockPlacement, BlockFormattingParticipation, BoxId, BoxKind,
    BoxSource, ContainingBlockId, CssPx, DisplayBoxBehavior, FlexFormattingParticipation,
    FlowParticipation, FormattingContextId, FormattingContextKind, FragmentationContext,
    InitialContainingBlock, InlineFormattingContextId, InlineFormattingParticipation, LayoutBox,
    LayoutPhaseInput, LayoutPhaseOutput, ListMarker, OverflowPolicy, PositionedContainingBlockId,
    PositioningScheme, Rectangle, ReplacedElementPresentation, ReplacedKind, UsedContentSize,
    flex::{
        FlexContainerCrossAxisLayout, FlexContainerMainAxisLayout, FlexItemCrossAxisLayout,
        FlexItemMainAxisLayout,
    },
    replaced::intrinsic::IntrinsicSize,
};

use crate::box_tree::AnonymousBoxKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetainedViewportWidthKey(i64);

impl RetainedViewportWidthKey {
    pub fn from_css_px(width: f32) -> Self {
        Self((width * 2.0).round() as i64)
    }

    pub fn value(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetainedLayoutKeySeed {
    pub identity_domain: u64,
    pub layout_input_generation: u64,
    pub layout_style_generation: u64,
    pub text_measurement_generation: u64,
    pub replaced_metadata_generation: u64,
}

impl RetainedLayoutKeySeed {
    pub fn for_viewport_width(self, width: f32) -> RetainedLayoutKey {
        self.for_viewport(width, None)
    }

    pub fn for_initial_containing_block(self, block: InitialContainingBlock) -> RetainedLayoutKey {
        self.for_viewport(block.width().get(), block.height().definite_value())
    }

    pub fn for_layout_input(self, input: &LayoutPhaseInput<'_, '_, '_>) -> RetainedLayoutKey {
        self.for_fragmentation(
            input.initial_containing_block(),
            input.fragmentation_context(),
        )
    }

    pub fn for_fragmentation(
        self,
        block: InitialContainingBlock,
        fragmentation: FragmentationContext,
    ) -> RetainedLayoutKey {
        let mut key = self.for_initial_containing_block(block);
        key.fragmentation = match fragmentation {
            FragmentationContext::Continuous => RetainedFragmentationKey::Continuous,
            FragmentationContext::PrintWithoutPage => RetainedFragmentationKey::PrintWithoutPage,
            FragmentationContext::SinglePage(page) => {
                let sheet = page.page_box();
                let area = page.content_area();
                RetainedFragmentationKey::SinglePage(
                    [
                        sheet.width,
                        sheet.height,
                        area.x,
                        area.y,
                        area.width,
                        area.height,
                    ]
                    .map(f32::to_bits),
                )
            }
        };
        key
    }

    pub fn for_viewport(self, width: f32, height: Option<CssPx>) -> RetainedLayoutKey {
        RetainedLayoutKey {
            identity_domain: self.identity_domain,
            layout_input_generation: self.layout_input_generation,
            layout_style_generation: self.layout_style_generation,
            viewport_width: RetainedViewportWidthKey::from_css_px(width),
            viewport_height_bits: height.map(|h| h.get().to_bits()),
            fragmentation: RetainedFragmentationKey::Continuous,
            text_measurement_generation: self.text_measurement_generation,
            replaced_metadata_generation: self.replaced_metadata_generation,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetainedLayoutKey {
    pub identity_domain: u64,
    pub layout_input_generation: u64,
    pub layout_style_generation: u64,
    pub viewport_width: RetainedViewportWidthKey,
    viewport_height_bits: Option<u32>,
    fragmentation: RetainedFragmentationKey,
    pub text_measurement_generation: u64,
    pub replaced_metadata_generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RetainedFragmentationKey {
    Continuous,
    PrintWithoutPage,
    SinglePage([u32; 6]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetainedLayoutFallbackReason {
    MissingRetainedArtifact,
    KeyMismatch,
    MaterializationFailed,
    DirtyLayout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetainedLayoutFrameAction {
    Reused,
    Recomputed,
    ConservativeFallback(RetainedLayoutFallbackReason),
}

#[derive(Clone, Debug)]
pub struct RetainedLayoutFrameResult {
    pub key: RetainedLayoutKey,
    pub action: RetainedLayoutFrameAction,
    pub artifact: RetainedLayoutArtifact,
}

#[derive(Clone, Debug)]
pub struct RetainedLayoutArtifact {
    initial_containing_block: InitialContainingBlock,
    fragmentation: FragmentationContext,
    key: RetainedLayoutKey,
    root: RetainedLayoutBox,
}

impl RetainedLayoutArtifact {
    /// Immutable geometry from this retained production artifact. Anonymous
    /// anchors are deliberately not presented as DOM box identity.
    pub fn root(&self) -> RetainedBoxView<'_> {
        RetainedBoxView(&self.root)
    }

    pub fn from_layout_output(key: RetainedLayoutKey, output: &LayoutPhaseOutput<'_, '_>) -> Self {
        Self {
            key,
            root: RetainedLayoutBox::from_layout(output.root()),
            initial_containing_block: output.initial_containing_block(),
            fragmentation: output.fragmentation_context(),
        }
    }

    /// Unquantized constraint used when this geometry was computed.
    pub fn source_viewport_width(&self) -> f32 {
        self.initial_containing_block.width().get()
    }

    pub fn initial_containing_block(&self) -> InitialContainingBlock {
        self.initial_containing_block
    }

    pub fn fragmentation_context(&self) -> FragmentationContext {
        self.fragmentation
    }

    pub fn key(&self) -> RetainedLayoutKey {
        self.key
    }

    pub fn materialize<'style_tree, 'dom>(
        &self,
        style_root: &'style_tree StyledNode<'dom>,
    ) -> Result<LayoutPhaseOutput<'style_tree, 'dom>, RetainedLayoutMaterializationError> {
        let mut anchors = HashMap::new();
        collect_styled_nodes(style_root, &mut anchors);
        let root = self.root.materialize(&anchors)?;
        Ok(LayoutPhaseOutput::with_initial_containing_block(
            root,
            self.fragmentation.page().map_or_else(
                || self.key.viewport_width.value() as f32 / 2.0,
                |page| page.content_area().width,
            ),
            self.initial_containing_block,
            self.fragmentation,
        ))
    }

    #[cfg(test)]
    pub fn contains_frame_local_box_id_debug_text(&self) -> bool {
        format!("{self:?}").contains("BoxId")
    }

    #[cfg(test)]
    pub fn contains_artifact_local_box_ordinal_debug_text(&self) -> bool {
        format!("{self:?}").contains("RetainedLayoutArtifactBoxOrdinal")
    }
}

#[derive(Clone, Copy)]
pub struct RetainedBoxView<'a>(&'a RetainedLayoutBox);

impl<'a> RetainedBoxView<'a> {
    pub fn direct_node_id(&self) -> Option<Id> {
        match self.0.source {
            RetainedBoxSource::DomNode { node_id } => Some(node_id),
            _ => None,
        }
    }

    pub fn border_box(&self) -> Option<Rectangle> {
        (!self.0.positioning_deferred).then(|| self.0.relative_placement.translate(self.0.rect))
    }

    pub fn children(&self) -> impl ExactSizeIterator<Item = RetainedBoxView<'a>> + 'a {
        self.0.children.iter().map(RetainedBoxView)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RetainedLayoutMaterializationError {
    MissingAnchor { node_id: Id },
}

#[derive(Clone, Debug)]
struct RetainedLayoutBox {
    box_ordinal: RetainedLayoutArtifactBoxOrdinal,
    kind: BoxKind,
    display_behavior: DisplayBoxBehavior,
    source: RetainedBoxSource,
    rect: Rectangle,
    relative_placement: crate::relative::RelativePlacement,
    positioning_deferred: bool,
    absolute_position: Option<crate::absolute::AbsolutePosition>,
    children: Vec<RetainedLayoutBox>,
    containing_block: Option<RetainedLayoutArtifactBoxOrdinal>,
    establishes_containing_block: bool,
    positioning_scheme: PositioningScheme,
    flow_participation: FlowParticipation,
    positioned_containing_block: Option<RetainedLayoutArtifactBoxOrdinal>,
    establishes_positioned_containing_block: bool,
    formatting_context: Option<RetainedLayoutArtifactBoxOrdinal>,
    establishes_formatting_context: Option<FormattingContextKind>,
    block_formatting_participation: BlockFormattingParticipation,
    flex_formatting_participation: FlexFormattingParticipation,
    inline_formatting_context: Option<RetainedLayoutArtifactBoxOrdinal>,
    establishes_inline_formatting_context: bool,
    inline_formatting_participation: InlineFormattingParticipation,
    flex_container_main_axis: Option<FlexContainerMainAxisLayout>,
    flex_item_main_axis: Option<FlexItemMainAxisLayout>,
    flex_container_cross_axis: Option<FlexContainerCrossAxisLayout>,
    flex_item_cross_axis: Option<FlexItemCrossAxisLayout>,
    grid: Option<Arc<crate::grid::GridFormattingContext>>,
    grid_layout: Option<Arc<crate::grid::GridLayout>>,
    grid_area: Option<Rectangle>,
    table_layout: Option<Arc<crate::table::TableLayout>>,
    column_layout: Option<Arc<crate::multicol::ColumnLayout>>,
    styled_table_grid: bool,
    table_cell_inset: f32,
    first_flow_baseline: Option<f32>,
    flex_lines: Box<[crate::flex::lines::FlexLine]>,
    list_marker: Option<ListMarker>,
    replaced: Option<ReplacedKind>,
    replaced_presentation: Option<ReplacedElementPresentation>,
    replaced_intrinsic: Option<IntrinsicSize>,
    used_content_size: Option<UsedContentSize>,
    child_block_percentage_basis: AvailableSize,
    image_sizing: Option<crate::replaced::size::ImageSizing>,
    contains_image: bool,
    line_floats: Option<Box<crate::float::InlineFloatAreas>>,
    float_band: Option<Rectangle>,
    clearance: Option<crate::float::Clearance>,
    block_flow_placement: Option<BlockFlowBlockPlacement>,
    block_margin_collapse: crate::margin_collapse::BlockMarginCollapse,
    overflow_policy: OverflowPolicy,
}

impl RetainedLayoutBox {
    fn from_layout(layout: &LayoutBox<'_, '_>) -> Self {
        Self {
            box_ordinal: RetainedLayoutArtifactBoxOrdinal::from_frame_local_box_index(
                layout.box_id,
            ),
            kind: layout.kind,
            display_behavior: layout.display_behavior,
            source: RetainedBoxSource::from_box_source(layout.source),
            rect: layout.rect,
            relative_placement: layout.relative_placement,
            positioning_deferred: layout.positioning_deferred,
            absolute_position: layout.absolute_position.clone(),
            children: layout.children.iter().map(Self::from_layout).collect(),
            containing_block: layout
                .containing_block
                .map(RetainedLayoutArtifactBoxOrdinal::from_frame_local_box_index),
            establishes_containing_block: layout.establishes_containing_block,
            positioning_scheme: layout.positioning_scheme,
            flow_participation: layout.flow_participation,
            positioned_containing_block: layout
                .positioned_containing_block
                .map(RetainedLayoutArtifactBoxOrdinal::from_frame_local_box_index),
            establishes_positioned_containing_block: layout.establishes_positioned_containing_block,
            formatting_context: layout
                .formatting_context
                .map(RetainedLayoutArtifactBoxOrdinal::from_frame_local_box_index),
            establishes_formatting_context: layout.establishes_formatting_context,
            block_formatting_participation: layout.block_formatting_participation,
            flex_formatting_participation: layout.flex_formatting_participation,
            inline_formatting_context: layout
                .inline_formatting_context
                .map(RetainedLayoutArtifactBoxOrdinal::from_frame_local_box_index),
            establishes_inline_formatting_context: layout.establishes_inline_formatting_context,
            inline_formatting_participation: layout.inline_formatting_participation,
            flex_container_main_axis: layout.flex_container_main_axis,
            flex_item_main_axis: layout.flex_item_main_axis,
            flex_container_cross_axis: layout.flex_container_cross_axis,
            flex_item_cross_axis: layout.flex_item_cross_axis,
            flex_lines: layout.flex_lines.clone(),
            grid: layout.grid.clone(),
            grid_layout: layout.grid_layout.clone(),
            grid_area: layout.grid_area,
            table_layout: layout.table_layout.clone(),
            column_layout: layout.column_layout.clone(),
            styled_table_grid: layout.styled_table_grid,
            table_cell_inset: layout.table_cell_inset,
            first_flow_baseline: layout.first_flow_baseline,
            list_marker: layout.list_marker,
            replaced: layout.replaced,
            replaced_presentation: layout.replaced_presentation.clone(),
            replaced_intrinsic: layout.replaced_intrinsic,
            used_content_size: layout.used_content_size,
            child_block_percentage_basis: layout.child_block_percentage_basis,
            image_sizing: layout.image_sizing,
            contains_image: layout.contains_image,
            line_floats: layout.line_floats.clone(),
            float_band: layout.float_band,
            clearance: layout.clearance,
            block_flow_placement: layout.block_flow_placement,
            block_margin_collapse: layout.block_margin_collapse,
            overflow_policy: layout.overflow_policy,
        }
    }

    fn materialize<'style_tree, 'dom>(
        &self,
        anchors: &HashMap<Id, &'style_tree StyledNode<'dom>>,
    ) -> Result<LayoutBox<'style_tree, 'dom>, RetainedLayoutMaterializationError> {
        let source = self.source.materialize(anchors)?;
        let anchor = source.anchor_styled_node();
        let children = self
            .children
            .iter()
            .map(|child| child.materialize(anchors))
            .collect::<Result<Vec<_>, _>>()?;

        Ok(LayoutBox {
            box_id: self.box_ordinal.to_frame_local_box_id(),
            kind: self.kind,
            display_behavior: self.display_behavior,
            style: &anchor.style,
            source,
            node: anchor,
            rect: self.rect,
            relative_placement: self.relative_placement,
            positioning_deferred: self.positioning_deferred,
            absolute_position: self.absolute_position.clone(),
            children,
            containing_block: self
                .containing_block
                .map(RetainedLayoutArtifactBoxOrdinal::to_frame_local_containing_block),
            establishes_containing_block: self.establishes_containing_block,
            positioning_scheme: self.positioning_scheme,
            flow_participation: self.flow_participation,
            positioned_containing_block: self
                .positioned_containing_block
                .map(RetainedLayoutArtifactBoxOrdinal::to_frame_local_positioned_containing_block),
            establishes_positioned_containing_block: self.establishes_positioned_containing_block,
            formatting_context: self
                .formatting_context
                .map(RetainedLayoutArtifactBoxOrdinal::to_frame_local_formatting),
            establishes_formatting_context: self.establishes_formatting_context,
            block_formatting_participation: self.block_formatting_participation,
            flex_formatting_participation: self.flex_formatting_participation,
            inline_formatting_context: self
                .inline_formatting_context
                .map(RetainedLayoutArtifactBoxOrdinal::to_frame_local_inline_formatting),
            establishes_inline_formatting_context: self.establishes_inline_formatting_context,
            inline_formatting_participation: self.inline_formatting_participation,
            flex_container_main_axis: self.flex_container_main_axis,
            flex_item_main_axis: self.flex_item_main_axis,
            flex_container_cross_axis: self.flex_container_cross_axis,
            flex_item_cross_axis: self.flex_item_cross_axis,
            flex_lines: self.flex_lines.clone(),
            grid: self.grid.clone(),
            grid_layout: self.grid_layout.clone(),
            grid_area: self.grid_area,
            table_layout: self.table_layout.clone(),
            column_layout: self.column_layout.clone(),
            styled_table_grid: self.styled_table_grid,
            table_cell_inset: self.table_cell_inset,
            first_flow_baseline: self.first_flow_baseline,
            list_marker: self.list_marker,
            replaced: self.replaced,
            replaced_presentation: self.replaced_presentation.clone(),
            replaced_intrinsic: self.replaced_intrinsic,
            used_content_size: self.used_content_size,
            child_block_percentage_basis: self.child_block_percentage_basis,
            image_sizing: self.image_sizing,
            contains_image: self.contains_image,
            line_floats: self.line_floats.clone(),
            float_band: self.float_band,
            clearance: self.clearance,
            block_flow_placement: self.block_flow_placement,
            block_margin_collapse: self.block_margin_collapse,
            overflow_policy: self.overflow_policy,
        })
    }
}

/// Artifact-local structural ordinal used to reconstruct a `LayoutBox` tree.
///
/// This value is copied from the frame-local layout box index when the artifact
/// is captured and converted back into frame-local layout IDs only while
/// materializing a borrowed `LayoutPhaseOutput` for the current frame. It is
/// not a retained identity, not stable across separately captured artifacts,
/// and not part of the browser/runtime retained render identity domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RetainedLayoutArtifactBoxOrdinal(u64);

impl RetainedLayoutArtifactBoxOrdinal {
    fn from_frame_local_box_index<T: FrameLocalBoxIndex>(id: T) -> Self {
        Self(id.index() as u64)
    }

    fn to_frame_local_box_id(self) -> BoxId {
        BoxId::from_index(self.0 as usize)
    }

    fn to_frame_local_containing_block(self) -> ContainingBlockId {
        ContainingBlockId::from_box_id(self.to_frame_local_box_id())
    }

    fn to_frame_local_positioned_containing_block(self) -> PositionedContainingBlockId {
        PositionedContainingBlockId::from_box_id(self.to_frame_local_box_id())
    }

    fn to_frame_local_formatting(self) -> FormattingContextId {
        FormattingContextId::from_box_id(self.to_frame_local_box_id())
    }

    fn to_frame_local_inline_formatting(self) -> InlineFormattingContextId {
        InlineFormattingContextId::from_box_id(self.to_frame_local_box_id())
    }
}

trait FrameLocalBoxIndex {
    fn index(self) -> usize;
}

impl FrameLocalBoxIndex for BoxId {
    fn index(self) -> usize {
        self.index()
    }
}

impl FrameLocalBoxIndex for ContainingBlockId {
    fn index(self) -> usize {
        self.index()
    }
}

impl FrameLocalBoxIndex for PositionedContainingBlockId {
    fn index(self) -> usize {
        self.index()
    }
}

impl FrameLocalBoxIndex for FormattingContextId {
    fn index(self) -> usize {
        self.index()
    }
}

impl FrameLocalBoxIndex for InlineFormattingContextId {
    fn index(self) -> usize {
        self.index()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RetainedBoxSource {
    EmptyRoot,
    DomNode {
        node_id: Id,
    },
    Anonymous {
        parent_node_id: Id,
        kind: AnonymousBoxKind,
    },
    Marker {
        list_item_node_id: Id,
    },
}

impl RetainedBoxSource {
    fn from_box_source(source: BoxSource<'_, '_>) -> Self {
        match source {
            BoxSource::EmptyRoot => Self::EmptyRoot,
            BoxSource::DomNode(node) => Self::DomNode {
                node_id: node.node_id,
            },
            BoxSource::Anonymous { parent, kind } => Self::Anonymous {
                parent_node_id: parent.node_id,
                kind,
            },
            BoxSource::Marker { list_item } => Self::Marker {
                list_item_node_id: list_item.node_id,
            },
        }
    }

    fn materialize<'style_tree, 'dom>(
        self,
        anchors: &HashMap<Id, &'style_tree StyledNode<'dom>>,
    ) -> Result<BoxSource<'style_tree, 'dom>, RetainedLayoutMaterializationError> {
        let anchor = |node_id: Id| {
            anchors
                .get(&node_id)
                .copied()
                .ok_or(RetainedLayoutMaterializationError::MissingAnchor { node_id })
        };
        Ok(match self {
            Self::EmptyRoot => BoxSource::EmptyRoot,
            Self::DomNode { node_id } => BoxSource::DomNode(anchor(node_id)?),
            Self::Anonymous {
                parent_node_id,
                kind,
            } => BoxSource::Anonymous {
                parent: anchor(parent_node_id)?,
                kind,
            },
            Self::Marker { list_item_node_id } => BoxSource::Marker {
                list_item: anchor(list_item_node_id)?,
            },
        })
    }
}

fn collect_styled_nodes<'style_tree, 'dom>(
    node: &'style_tree StyledNode<'dom>,
    nodes: &mut HashMap<Id, &'style_tree StyledNode<'dom>>,
) {
    nodes.insert(node.node_id, node);
    for child in &node.children {
        collect_styled_nodes(child, nodes);
    }
}

#[cfg(test)]
mod tests {

    use css::{ComputedStyle, Length, build_style_tree};
    use html::{Node, internal::Id};

    use super::*;
    use crate::{
        LayoutPhaseInput, ReplacedElementInfoProvider, ReplacedElementPresentation, TextMeasurer,
        layout_document,
    };

    struct TestMeasurer;

    impl TextMeasurer for TestMeasurer {
        fn measure(&self, text: &str, style: &ComputedStyle) -> f32 {
            let Length::Px(font_px) = style.font_size();
            text.chars().count() as f32 * font_px * 0.5
        }

        fn line_height(&self, style: &ComputedStyle) -> f32 {
            let Length::Px(font_px) = style.font_size();
            font_px * 1.2
        }
    }

    struct TestReplacedInfo;

    impl ReplacedElementInfoProvider for TestReplacedInfo {
        fn resolve_image_source(
            &self,
            _node_id: html::internal::Id,
            source: &str,
        ) -> Option<String> {
            assert_eq!(source, " hero.png ");
            Some("https://example.test/assets/hero.png".to_string())
        }

        fn intrinsic_for_img(&self, _owner: html::internal::Id) -> Option<IntrinsicSize> {
            Some(IntrinsicSize::raster([80, 40]))
        }
    }

    #[test]
    fn al2_empty_root_round_trips_without_a_styled_anchor_lookup() {
        let hidden = element(
            10,
            "div",
            vec![
                ("display", "none"),
                ("height", "50px"),
                ("background-color", "red"),
            ],
            vec![text(11, "hidden")],
        );
        let styled = build_style_tree(&hidden, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
        let key = RetainedLayoutKeySeed {
            identity_domain: 1,
            layout_input_generation: 1,
            layout_style_generation: 1,
            text_measurement_generation: 0,
            replaced_metadata_generation: 0,
        }
        .for_viewport_width(320.0);
        let artifact = RetainedLayoutArtifact::from_layout_output(key, &output);
        assert_eq!(artifact.root().direct_node_id(), None);
        assert!(!artifact.contains_frame_local_box_id_debug_text());

        let compatibility_dom = element(
            Id::INVALID.0,
            "div",
            vec![("background-color", "blue")],
            Vec::new(),
        );
        let compatibility_style = build_style_tree(&compatibility_dom, None);
        for anchor in [&styled, &compatibility_style] {
            let materialized = artifact.materialize(anchor).unwrap();
            let root = materialized.root();
            assert!(matches!(root.source, BoxSource::EmptyRoot));
            assert_eq!(root.direct_node_id(), None);
            assert_eq!(root.style.background_color().3, 0);
            assert!(root.children.is_empty());
            assert_eq!(materialized.document_rect(), output.document_rect());
            assert_eq!(materialized.to_debug_snapshot(), output.to_debug_snapshot());
        }
    }

    #[test]
    fn retained_observation_keeps_original_width_and_direct_identity() {
        let dom = element(
            1,
            "div",
            vec![("display", "block")],
            vec![text(2, "inline text")],
        );
        let styled = build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.125, &TestMeasurer, None));
        let key = RetainedLayoutKeySeed {
            identity_domain: 1,
            layout_input_generation: 1,
            layout_style_generation: 1,
            text_measurement_generation: 0,
            replaced_metadata_generation: 0,
        }
        .for_viewport_width(320.125);
        let artifact = RetainedLayoutArtifact::from_layout_output(key, &output);
        assert_eq!(artifact.source_viewport_width(), 320.125);
        assert_ne!(
            artifact.source_viewport_width(),
            artifact.key().viewport_width.value() as f32 / 2.0
        );
        assert_eq!(artifact.root().direct_node_id(), Some(Id(1)));
        fn compare_view(view: RetainedBoxView<'_>, original: &crate::LayoutBox<'_, '_>) {
            assert_eq!(view.direct_node_id(), original.direct_node_id());
            let rect = view.border_box().unwrap();
            assert_eq!(rect.x.to_bits(), original.rect.x.to_bits());
            assert_eq!(rect.width.to_bits(), original.rect.width.to_bits());
            assert_eq!(view.children().len(), original.children.len());
            for (view, original) in view.children().zip(&original.children) {
                compare_view(view, original);
            }
        }
        compare_view(artifact.root(), output.root());
    }

    #[test]
    fn retained_layout_artifact_materializes_with_current_style_tree_refs() {
        let dom = element(
            1,
            "div",
            vec![("display", "block"), ("width", "100px")],
            vec![text(2, "hello")],
        );
        let styled = build_style_tree(&dom, None);
        let layout = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
        let key = RetainedLayoutKeySeed {
            identity_domain: 1,
            layout_input_generation: 1,
            layout_style_generation: 1,
            text_measurement_generation: 0,
            replaced_metadata_generation: 0,
        }
        .for_viewport_width(320.0);
        let artifact = RetainedLayoutArtifact::from_layout_output(key, &layout);

        let updated_dom = element(
            1,
            "div",
            vec![
                ("display", "block"),
                ("width", "100px"),
                ("background-color", "red"),
            ],
            vec![text(2, "hello")],
        );
        let updated_styled = build_style_tree(&updated_dom, None);
        let materialized = artifact
            .materialize(&updated_styled)
            .expect("retained layout should materialize");

        assert_eq!(materialized.document_rect(), layout.document_rect());
        assert_eq!(
            materialized.root().style.background_color(),
            (255, 0, 0, 255)
        );
        assert!(!artifact.contains_frame_local_box_id_debug_text());
        assert!(artifact.contains_artifact_local_box_ordinal_debug_text());
    }

    #[test]
    fn retained_layout_artifact_rejects_missing_anchors() {
        let dom = element(1, "div", vec![("display", "block")], vec![text(2, "hello")]);
        let styled = build_style_tree(&dom, None);
        let layout = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
        let key = RetainedLayoutKeySeed {
            identity_domain: 1,
            layout_input_generation: 1,
            layout_style_generation: 1,
            text_measurement_generation: 0,
            replaced_metadata_generation: 0,
        }
        .for_viewport_width(320.0);
        let artifact = RetainedLayoutArtifact::from_layout_output(key, &layout);
        let changed_dom = element(10, "div", vec![("display", "block")], Vec::new());
        let changed_styled = build_style_tree(&changed_dom, None);

        let Err(error) = artifact.materialize(&changed_styled) else {
            panic!("missing retained anchors should reject materialization");
        };
        assert_eq!(
            error,
            RetainedLayoutMaterializationError::MissingAnchor { node_id: Id(1) }
        );
    }

    #[test]
    fn retained_layout_preserves_resolved_replaced_presentation() {
        for alternative_text in [Some(" Hero "), Some(""), None] {
            let mut attributes = vec![html::internal::unqualified_attribute("src", " hero.png ")];
            if let Some(value) = alternative_text {
                attributes.push(html::internal::unqualified_attribute("alt", value));
            }
            let dom = html::internal::node_element_from_parts(
                Id(1),
                html::internal::html_name("img"),
                attributes,
                Vec::new(),
                Vec::new(),
            );
            let styled = build_style_tree(&dom, None);
            let layout = layout_document(LayoutPhaseInput::new(
                &styled,
                320.0,
                &TestMeasurer,
                Some(&TestReplacedInfo),
            ));
            let key = RetainedLayoutKeySeed {
                identity_domain: 1,
                layout_input_generation: 1,
                layout_style_generation: 1,
                text_measurement_generation: 0,
                replaced_metadata_generation: 1,
            }
            .for_viewport_width(320.0);
            let artifact = RetainedLayoutArtifact::from_layout_output(key, &layout);
            let materialized = artifact
                .materialize(&styled)
                .expect("retained image layout should materialize");

            let Some(ReplacedElementPresentation::Image(image)) =
                materialized.root().replaced_presentation()
            else {
                panic!("retained image box must preserve typed presentation");
            };
            assert_eq!(
                image.resolved_source(),
                Some("https://example.test/assets/hero.png")
            );
            assert_eq!(image.alternative_text(), alternative_text);
        }
    }

    #[test]
    fn retained_layout_preserves_exact_text_control_presentation_strings() {
        for name in ["input", "textarea"] {
            for placeholder in [Some(" Multi word "), Some(""), None] {
                let attributes = placeholder
                    .map(|value| html::internal::unqualified_attribute("placeholder", value))
                    .into_iter()
                    .collect();
                let dom = html::internal::node_element_from_parts(
                    Id(1),
                    html::internal::html_name(name),
                    attributes,
                    Vec::new(),
                    Vec::new(),
                );
                let styled = build_style_tree(&dom, None);
                let layout =
                    layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
                let key = RetainedLayoutKeySeed {
                    identity_domain: 1,
                    layout_input_generation: 1,
                    layout_style_generation: 1,
                    text_measurement_generation: 0,
                    replaced_metadata_generation: 1,
                }
                .for_viewport_width(320.0);
                let artifact = RetainedLayoutArtifact::from_layout_output(key, &layout);
                let materialized = artifact
                    .materialize(&styled)
                    .expect("retained text-control layout should materialize");

                let Some(ReplacedElementPresentation::TextControl(presentation)) =
                    materialized.root().replaced_presentation()
                else {
                    panic!("retained {name} box must preserve typed presentation");
                };
                assert_eq!(presentation.placeholder(), placeholder, "{name}");
            }
        }
    }

    fn element(id: u32, name: &str, style: Vec<(&str, &str)>, children: Vec<Node>) -> Node {
        html::internal::node_element_from_parts(
            Id(id),
            html::internal::html_name(name),
            Vec::new(),
            style
                .into_iter()
                .map(|(property, value)| (property.to_string(), value.to_string()))
                .collect(),
            children,
        )
    }

    fn text(id: u32, value: &str) -> Node {
        Node::Text {
            id: Id(id),
            text: value.to_string(),
        }
    }
}
