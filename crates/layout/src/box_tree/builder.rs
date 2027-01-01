//! Styled-tree to generated box-tree construction.

use crate::{
    BoxKind, FlowParticipation, ListMarker, PositionedContainingBlockStrategy, PositioningScheme,
    ReplacedElementInfoProvider, ReplacedElementPresentation, ReplacedKind,
    inline::text_can_be_elided, replaced_element_presentation, text::is_html_ascii_whitespace,
};
use css::{Display, StyledNode};
use html::Node;

use super::display::{
    AnonymousBoxKind, BoxGenerationRole, ChildBoxRules, DisplayBoxBehavior, DisplayBoxGeneration,
    ParentFlow, PrincipalBox, display_box_generation,
};
use super::formatting::{
    BlockFormattingParticipation, FlexFormattingParticipation, FormattingContextKind,
    InlineFormattingParticipation, principal_block_formatting_participation,
    principal_establishes_containing_block, principal_establishes_formatting_context,
    principal_inline_formatting_participation, table_formatting_context,
};
use super::ids::{
    BoxId, ContainingBlockId, FormattingContextId, InlineFormattingContextId,
    PositionedContainingBlockId,
};
use super::model::{BoxNode, BoxTree};
use super::source::BoxSource;
use super::table::{GeneratedChild, TableBoxKind, fix_table_children};

pub(super) fn generate_box_tree<'style_tree, 'dom>(
    root: &'style_tree StyledNode<'dom>,
    replaced_info: Option<&dyn ReplacedElementInfoProvider>,
) -> BoxTree<'style_tree, 'dom> {
    let mut builder = BoxTreeBuilder { nodes: Vec::new() };
    let root = builder.build_root(root, replaced_info);

    BoxTree::new(root, builder.nodes)
}

fn is_video(presentation: Option<&ReplacedElementPresentation>) -> bool {
    matches!(presentation, Some(ReplacedElementPresentation::Image(p)) if p.is_video_poster())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DirectChildFlow {
    NoInline,
    InlineOnly,
    Mixed,
}

#[derive(Clone, Copy)]
enum InlineRun {
    Closed,
    Omitted,
    Open(BoxId),
}

fn generated_children<'style_tree, 'dom>(
    styled: &'style_tree StyledNode<'dom>,
    parent_role: BoxGenerationRole,
    child_rules: ChildBoxRules,
) -> impl Iterator<Item = GeneratedChild<'style_tree, 'dom>> + Clone {
    styled.children.iter().filter_map(move |child| {
        match display_box_generation(child, Some(parent_role), child_rules) {
            DisplayBoxGeneration::GeneratePrincipalBox(principal) => {
                Some(GeneratedChild::Styled(child, principal))
            }
            DisplayBoxGeneration::SuppressSubtree(_) => None,
        }
    })
}

fn is_collapsible_text(child: &GeneratedChild<'_, '_>) -> bool {
    matches!(child, GeneratedChild::Styled(styled, _)
        if matches!(styled.node, Node::Text { text, .. }
            if text_can_be_elided(text, styled.style.white_space())))
}

fn is_whitespace_only_text(child: &GeneratedChild<'_, '_>) -> bool {
    matches!(child.text_source(), Some(Node::Text { text, .. })
        if text.chars().all(is_html_ascii_whitespace))
}

fn direct_child_flow<'style_tree, 'dom: 'style_tree>(
    children: impl Iterator<Item = GeneratedChild<'style_tree, 'dom>>,
    elide_collapsible_text: bool,
) -> DirectChildFlow {
    let mut has_inline = false;
    let mut has_block = false;

    for child in children {
        match child.parent_flow() {
            ParentFlow::Inline if !(elide_collapsible_text && is_collapsible_text(&child)) => {
                has_inline = true;
            }
            ParentFlow::Block | ParentFlow::Float => has_block = true,
            ParentFlow::Inline | ParentFlow::OutOfFlow => {}
        }

        if has_inline && has_block {
            return DirectChildFlow::Mixed;
        }
    }

    if has_inline {
        DirectChildFlow::InlineOnly
    } else {
        DirectChildFlow::NoInline
    }
}

// Anonymous boxes share the source parent's list sequence and inherited inputs.
struct ChildBuildContext<'style_tree, 'dom, 'runtime> {
    anchor: &'style_tree StyledNode<'dom>,
    replaced_info: Option<&'runtime dyn ReplacedElementInfoProvider>,
    preserve_button_label_text: bool,
    next_list_marker: Option<ListMarker>,
}

impl ChildBuildContext<'_, '_, '_> {
    fn advance_list_marker(&mut self) -> Option<ListMarker> {
        let marker = self.next_list_marker;
        if let Some(ListMarker::Ordered(index)) = &mut self.next_list_marker {
            *index += 1;
        }
        marker
    }
}

struct BoxTreeBuilder<'style_tree, 'dom> {
    nodes: Vec<BoxNode<'style_tree, 'dom>>,
}

impl<'style_tree, 'dom> BoxTreeBuilder<'style_tree, 'dom> {
    fn build_root(
        &mut self,
        styled: &'style_tree StyledNode<'dom>,
        replaced_info: Option<&dyn ReplacedElementInfoProvider>,
    ) -> BoxId {
        match display_box_generation(styled, None, ChildBoxRules::Normal) {
            DisplayBoxGeneration::GeneratePrincipalBox(principal) => {
                let child = GeneratedChild::Styled(styled, principal);
                if child.needs_table_parent() {
                    let wrapper = self.push_anonymous_box(
                        None,
                        styled,
                        AnonymousBoxKind::Table(TableBoxKind::Wrapper),
                        BoxKind::Block,
                    );
                    let mut context = ChildBuildContext {
                        anchor: styled,
                        replaced_info,
                        preserve_button_label_text: false,
                        next_list_marker: None,
                    };
                    self.build_children(wrapper, std::iter::once(child), &mut context);
                    wrapper
                } else {
                    self.build_styled_subtree(styled, None, principal, replaced_info, false)
                }
            }
            DisplayBoxGeneration::SuppressSubtree(_) => self.push_empty_root(),
        }
    }

    fn build_styled_subtree(
        &mut self,
        styled: &'style_tree StyledNode<'dom>,
        parent: Option<BoxId>,
        principal: PrincipalBox,
        replaced_info: Option<&dyn ReplacedElementInfoProvider>,
        preserve_button_label_text: bool,
    ) -> BoxId {
        let id = self.push_dom_backed_box(styled, parent, principal, replaced_info);

        let select_face = principal.kind() == BoxKind::ReplacedInline
            && principal.replaced_kind() == Some(ReplacedKind::Select);
        if matches!(styled.node, Node::Document { .. } | Node::Element { .. })
            && !select_face
            && !is_video(self.node(id).replaced_presentation())
        {
            // Native button sizing and Paint flatten the generated descendants for the label.
            let preserve_button_label_text = preserve_button_label_text
                || (principal.kind() == BoxKind::ReplacedInline
                    && principal.replaced_kind() == Some(ReplacedKind::Button));
            self.build_generated_children(id, styled, replaced_info, preserve_button_label_text);
        }

        id
    }

    fn build_generated_children(
        &mut self,
        parent_id: BoxId,
        styled: &'style_tree StyledNode<'dom>,
        replaced_info: Option<&dyn ReplacedElementInfoProvider>,
        preserve_button_label_text: bool,
    ) {
        let parent = self.node(parent_id);
        let child_rules =
            if parent.establishes_formatting_context() == Some(FormattingContextKind::Grid) {
                ChildBoxRules::GridItems
            } else if supports_anonymous_block_children(parent)
                || matches!(
                    parent.display_behavior(),
                    DisplayBoxBehavior::InlineBlock | DisplayBoxBehavior::Table(_)
                )
            {
                ChildBoxRules::AllowFloats
            } else {
                ChildBoxRules::Normal
            };
        let children = generated_children(styled, parent.role(), child_rules);
        let mut context = ChildBuildContext {
            anchor: styled,
            replaced_info,
            preserve_button_label_text,
            next_list_marker: first_list_marker(styled.node),
        };
        self.build_children(parent_id, children, &mut context);
    }

    fn build_children(
        &mut self,
        parent_id: BoxId,
        children: impl Iterator<Item = GeneratedChild<'style_tree, 'dom>> + Clone,
        context: &mut ChildBuildContext<'style_tree, 'dom, '_>,
    ) {
        let behavior = self.node(parent_id).display_behavior();
        let table_parent = match behavior {
            DisplayBoxBehavior::Table(TableBoxKind::Wrapper) => {
                // Repair the full sibling list before pulling captions out of the grid.
                let (captions, grid_children): (Vec<_>, Vec<_>) =
                    fix_table_children(Some(TableBoxKind::Grid), false, children)
                        .into_iter()
                        .partition(|child| child.part() == Some(TableBoxKind::Caption));
                for caption in captions {
                    self.build_child(parent_id, caption, context);
                }
                let grid = self.push_anonymous_box(
                    Some(parent_id),
                    context.anchor,
                    AnonymousBoxKind::Table(TableBoxKind::Grid),
                    BoxKind::Block,
                );
                for child in grid_children {
                    self.build_child(grid, child, context);
                }
                return;
            }
            DisplayBoxBehavior::Table(TableBoxKind::Cell | TableBoxKind::Caption) => None,
            DisplayBoxBehavior::Table(part) => Some(part),
            _ => None,
        };
        if let Some(part) = table_parent {
            for child in fix_table_children(Some(part), false, children) {
                self.build_child(parent_id, child, context);
            }
        } else if children.clone().any(|child| child.needs_table_parent()) {
            let inline_parent = behavior == DisplayBoxBehavior::Inline
                && self.node(parent_id).flex_formatting_participation()
                    != FlexFormattingParticipation::FlexItem;
            let repaired = fix_table_children(None, inline_parent, children);
            self.build_flow_children(parent_id, repaired.iter().cloned(), context);
        } else {
            self.build_flow_children(parent_id, children, context);
        }
    }

    fn build_flow_children(
        &mut self,
        parent_id: BoxId,
        mut children: impl Iterator<Item = GeneratedChild<'style_tree, 'dom>> + Clone,
        build_context: &mut ChildBuildContext<'style_tree, 'dom, '_>,
    ) {
        let parent = self.node(parent_id);
        let context = parent.establishes_formatting_context();
        let wraps_text_as_items = matches!(
            context,
            Some(FormattingContextKind::Flex | FormattingContextKind::Grid)
        );
        let supports_wrapping = supports_anonymous_block_children(parent);
        let elide_collapsible_text = supports_wrapping && !build_context.preserve_button_label_text;
        let inline_block = parent.display_behavior() == DisplayBoxBehavior::InlineBlock;
        let supports_floats = supports_wrapping || inline_block;
        let has_float = inline_block
            && children
                .clone()
                .any(|child| matches!(child.parent_flow(), ParentFlow::Float));
        let child_flow = if supports_floats {
            direct_child_flow(children.clone(), elide_collapsible_text)
        } else {
            DirectChildFlow::NoInline
        };
        self.node_mut(parent_id)
            .establishes_inline_formatting_context = child_flow == DirectChildFlow::InlineOnly;

        let wrap_inline_runs =
            (supports_wrapping || has_float) && child_flow == DirectChildFlow::Mixed;
        let mut run = InlineRun::Closed;

        while let Some(child) = children.next() {
            let flow = child.parent_flow();
            if elide_collapsible_text
                && child_flow == DirectChildFlow::NoInline
                && matches!(flow, ParentFlow::Inline)
            {
                continue;
            }

            let target_parent = if wraps_text_as_items {
                if child.text_source().is_none() {
                    run = InlineRun::Closed;
                    if context == Some(FormattingContextKind::Grid)
                        && matches!(flow, ParentFlow::Inline)
                    {
                        // Keep inline-only projections (such as native controls)
                        // inside a block outer box in the Grid context.
                        self.push_anonymous_block_box(
                            parent_id,
                            build_context.anchor,
                            AnonymousBoxKind::GridItem,
                        )
                    } else {
                        parent_id
                    }
                } else {
                    if matches!(run, InlineRun::Closed) {
                        // Each generated text sequence gets a single anonymous
                        // item, with whitespace-only sequences omitted even
                        // when inline layout would preserve their spaces.
                        let omit = is_whitespace_only_text(&child)
                            && !children
                                .clone()
                                .take_while(|next| next.text_source().is_some())
                                .any(|next| !is_whitespace_only_text(&next));
                        run = if omit {
                            InlineRun::Omitted
                        } else {
                            InlineRun::Open(self.push_anonymous_block_box(
                                parent_id,
                                build_context.anchor,
                                AnonymousBoxKind::Block,
                            ))
                        };
                    }
                    match run {
                        InlineRun::Open(wrapper) => wrapper,
                        InlineRun::Omitted => continue,
                        InlineRun::Closed => unreachable!("a text child decides its sequence"),
                    }
                }
            } else if wrap_inline_runs {
                match flow {
                    ParentFlow::Block | ParentFlow::Float => {
                        run = InlineRun::Closed;
                        parent_id
                    }
                    ParentFlow::Inline => {
                        if matches!(run, InlineRun::Closed) {
                            // Decide once per segment before allocating a wrapper. Leading
                            // text in a surviving segment opens it at the same place as AL2.
                            let omit = elide_collapsible_text
                                && is_collapsible_text(&child)
                                && !children
                                    .clone()
                                    .take_while(|next| {
                                        !matches!(
                                            next.parent_flow(),
                                            ParentFlow::Block | ParentFlow::Float
                                        )
                                    })
                                    .any(|next| {
                                        matches!(next.parent_flow(), ParentFlow::Inline)
                                            && !is_collapsible_text(&next)
                                    });
                            run = if omit {
                                InlineRun::Omitted
                            } else {
                                InlineRun::Open(self.push_anonymous_block_box(
                                    parent_id,
                                    build_context.anchor,
                                    AnonymousBoxKind::Block,
                                ))
                            };
                        }
                        match run {
                            InlineRun::Open(wrapper) => wrapper,
                            InlineRun::Omitted => continue,
                            InlineRun::Closed => {
                                unreachable!("an inline child decides its segment")
                            }
                        }
                    }
                    // Positioned children join only a wrapper that already exists.
                    ParentFlow::OutOfFlow => match run {
                        InlineRun::Open(wrapper) => wrapper,
                        InlineRun::Closed | InlineRun::Omitted => parent_id,
                    },
                }
            } else {
                parent_id
            };

            self.build_child(target_parent, child, build_context);
        }
    }

    fn build_child(
        &mut self,
        parent_id: BoxId,
        child: GeneratedChild<'style_tree, 'dom>,
        context: &mut ChildBuildContext<'style_tree, 'dom, '_>,
    ) {
        match child {
            GeneratedChild::Styled(styled, principal) => {
                let id = self.build_styled_subtree(
                    styled,
                    Some(parent_id),
                    principal,
                    context.replaced_info,
                    context.preserve_button_label_text,
                );
                if principal.behavior() == DisplayBoxBehavior::ListItem {
                    self.node_mut(id).list_marker = context.advance_list_marker();
                }
                self.node_mut(parent_id).children.push(id);
            }
            GeneratedChild::Anonymous(part, outer_kind, children) => {
                let id = self.push_anonymous_box(
                    Some(parent_id),
                    context.anchor,
                    AnonymousBoxKind::Table(part),
                    outer_kind,
                );
                self.build_children(id, children.iter().cloned(), context);
            }
        }
    }

    fn push_dom_backed_box(
        &mut self,
        styled: &'style_tree StyledNode<'dom>,
        parent: Option<BoxId>,
        principal: PrincipalBox,
        replaced_info: Option<&dyn ReplacedElementInfoProvider>,
    ) -> BoxId {
        let role = principal.role();
        let kind = principal.kind();
        let replaced_kind = principal.replaced_kind();
        let replaced = if matches!(kind, BoxKind::ReplacedInline) {
            debug_assert!(replaced_kind.is_some());
            replaced_kind
        } else {
            None
        };
        let replaced_presentation = replaced_kind
            .and_then(|kind| replaced_element_presentation(styled.node, kind, replaced_info));
        let replaced_intrinsic = match replaced_presentation.as_ref() {
            Some(ReplacedElementPresentation::Image(_)) => {
                replaced_info.and_then(|provider| provider.intrinsic_for_img(styled.node.id()))
            }
            _ => None,
        };

        let id = BoxId(self.nodes.len());
        let containing_block = self.containing_block_for_child(parent);
        let positioning_scheme = principal.positioning_scheme();
        let flow_participation = principal.flow_participation();
        let flex_formatting_participation =
            self.flex_formatting_participation_for_child(parent, flow_participation);
        let positioned_containing_block = self.positioned_containing_block_for_child(
            parent,
            containing_block,
            positioning_scheme,
        );
        let establishes_positioned_containing_block = positioning_scheme
            .establishes_positioned_containing_block()
            || matches!(principal.behavior(), DisplayBoxBehavior::DocumentRoot);
        self.nodes.push(BoxNode {
            id,
            parent,
            children: Vec::new(),
            role,
            kind,
            source: BoxSource::DomNode(styled),
            style: &styled.style,
            display: styled.style.display(),
            display_behavior: principal.behavior(),
            containing_block,
            establishes_containing_block: principal_establishes_containing_block(
                principal,
                flex_formatting_participation,
            ),
            positioning_scheme,
            flow_participation,
            positioned_containing_block,
            establishes_positioned_containing_block,
            formatting_context: if flow_participation.out_of_flow_kind().is_none() {
                self.formatting_context_for_child(parent)
            } else {
                None
            },
            establishes_formatting_context: principal_establishes_formatting_context(
                principal,
                styled,
                parent.is_none(),
            )
            .or_else(|| {
                (flow_participation.contributes_to_parent_flow()
                    && matches!(
                        principal.behavior(),
                        DisplayBoxBehavior::Block | DisplayBoxBehavior::ListItem
                    )
                    && parent.is_some_and(|parent| {
                        self.node(parent).establishes_formatting_context()
                            == Some(FormattingContextKind::Grid)
                    }))
                .then_some(FormattingContextKind::Block)
            }),
            block_formatting_participation: principal_block_formatting_participation(principal),
            flex_formatting_participation,
            inline_formatting_context: self
                .inline_formatting_context_for_child(parent, principal.parent_flow()),
            establishes_inline_formatting_context: false,
            inline_formatting_participation: principal_inline_formatting_participation(principal),
            list_marker: None,
            replaced,
            replaced_presentation,
            replaced_intrinsic,
        });
        id
    }

    fn push_anonymous_block_box(
        &mut self,
        parent: BoxId,
        parent_styled: &'style_tree StyledNode<'dom>,
        kind: AnonymousBoxKind,
    ) -> BoxId {
        self.push_anonymous_box(Some(parent), parent_styled, kind, BoxKind::Block)
    }

    fn push_anonymous_box(
        &mut self,
        parent: Option<BoxId>,
        parent_styled: &'style_tree StyledNode<'dom>,
        kind: AnonymousBoxKind,
        outer_kind: BoxKind,
    ) -> BoxId {
        let id = BoxId(self.nodes.len());
        let (display, display_behavior, context, has_inline_content) = match kind {
            AnonymousBoxKind::Table(part) => (
                part.display(outer_kind),
                DisplayBoxBehavior::Table(part),
                table_formatting_context(part),
                false,
            ),
            _ => (Display::Block, DisplayBoxBehavior::Anonymous, None, true),
        };
        let (block_participation, inline_participation) = if outer_kind == BoxKind::InlineBlock {
            (
                BlockFormattingParticipation::AtomicInline,
                InlineFormattingParticipation::AtomicInline,
            )
        } else {
            (
                BlockFormattingParticipation::BlockLevel,
                InlineFormattingParticipation::None,
            )
        };
        let containing_block = self.containing_block_for_child(parent);
        let positioning_scheme = PositioningScheme::Static;
        let flow_participation = positioning_scheme.flow_participation();
        let positioned_containing_block = self.positioned_containing_block_for_child(
            parent,
            containing_block,
            positioning_scheme,
        );
        self.nodes.push(BoxNode {
            id,
            parent,
            children: Vec::new(),
            role: BoxGenerationRole::Anonymous(kind),
            kind: outer_kind,
            source: BoxSource::Anonymous {
                parent: parent_styled,
                kind,
            },
            style: &parent_styled.style,
            display,
            display_behavior,
            containing_block,
            establishes_containing_block: true,
            positioning_scheme,
            flow_participation,
            positioned_containing_block,
            establishes_positioned_containing_block: false,
            formatting_context: self.formatting_context_for_child(parent),
            establishes_formatting_context: context,
            block_formatting_participation: block_participation,
            flex_formatting_participation: self
                .flex_formatting_participation_for_child(parent, flow_participation),
            inline_formatting_context: self.inline_formatting_context_for_child(
                parent,
                if outer_kind == BoxKind::InlineBlock {
                    ParentFlow::Inline
                } else {
                    ParentFlow::Block
                },
            ),
            establishes_inline_formatting_context: has_inline_content,
            inline_formatting_participation: inline_participation,
            list_marker: None,
            replaced: None,
            replaced_presentation: None,
            replaced_intrinsic: None,
        });
        if let Some(parent) = parent {
            self.node_mut(parent).children.push(id);
        }
        id
    }

    fn push_empty_root(&mut self) -> BoxId {
        let source = BoxSource::EmptyRoot;
        let style = &source.anchor_styled_node().style;
        let id = BoxId(self.nodes.len());
        self.nodes.push(BoxNode {
            id,
            parent: None,
            children: Vec::new(),
            role: BoxGenerationRole::DocumentRoot,
            kind: BoxKind::Block,
            source,
            style,
            display: style.display(),
            display_behavior: DisplayBoxBehavior::DocumentRoot,
            containing_block: None,
            establishes_containing_block: true,
            positioning_scheme: PositioningScheme::Static,
            flow_participation: PositioningScheme::Static.flow_participation(),
            positioned_containing_block: None,
            establishes_positioned_containing_block: true,
            formatting_context: None,
            establishes_formatting_context: Some(FormattingContextKind::Block),
            block_formatting_participation: BlockFormattingParticipation::Root,
            flex_formatting_participation: FlexFormattingParticipation::None,
            inline_formatting_context: None,
            establishes_inline_formatting_context: false,
            inline_formatting_participation: InlineFormattingParticipation::None,
            list_marker: None,
            replaced: None,
            replaced_presentation: None,
            replaced_intrinsic: None,
        });
        id
    }

    fn node(&self, id: BoxId) -> &BoxNode<'style_tree, 'dom> {
        &self.nodes[id.index()]
    }

    fn node_mut(&mut self, id: BoxId) -> &mut BoxNode<'style_tree, 'dom> {
        &mut self.nodes[id.index()]
    }

    fn containing_block_for_child(&self, parent: Option<BoxId>) -> Option<ContainingBlockId> {
        let parent = parent?;
        let parent_node = self.node(parent);

        if parent_node.establishes_containing_block() {
            Some(ContainingBlockId(parent))
        } else {
            parent_node.containing_block()
        }
    }

    fn positioned_containing_block_for_child(
        &self,
        parent: Option<BoxId>,
        normal_flow_containing_block: Option<ContainingBlockId>,
        positioning_scheme: PositioningScheme,
    ) -> Option<PositionedContainingBlockId> {
        match positioning_scheme.positioned_containing_block_strategy() {
            PositionedContainingBlockStrategy::NormalFlowContainingBlock => {
                normal_flow_containing_block.map(|id| PositionedContainingBlockId(id.box_id()))
            }
            PositionedContainingBlockStrategy::NearestPositionedAncestor => self
                .nearest_positioned_ancestor(parent)
                .or_else(|| self.initial_positioned_containing_block()),
            PositionedContainingBlockStrategy::InitialContainingBlock => {
                self.initial_positioned_containing_block()
            }
        }
    }

    fn nearest_positioned_ancestor(
        &self,
        mut ancestor: Option<BoxId>,
    ) -> Option<PositionedContainingBlockId> {
        while let Some(id) = ancestor {
            let node = self.node(id);
            if node.establishes_positioned_containing_block() {
                return Some(PositionedContainingBlockId(id));
            }
            ancestor = node.parent();
        }

        None
    }

    fn initial_positioned_containing_block(&self) -> Option<PositionedContainingBlockId> {
        self.nodes
            .first()
            .map(|node| PositionedContainingBlockId(node.id()))
    }

    fn formatting_context_for_child(&self, parent: Option<BoxId>) -> Option<FormattingContextId> {
        let parent = parent?;
        let parent_node = self.node(parent);

        if parent_node.establishes_formatting_context().is_some() {
            Some(FormattingContextId(parent))
        } else {
            parent_node.formatting_context()
        }
    }

    fn flex_formatting_participation_for_child(
        &self,
        parent: Option<BoxId>,
        flow_participation: FlowParticipation,
    ) -> FlexFormattingParticipation {
        let Some(parent) = parent else {
            return FlexFormattingParticipation::None;
        };

        if self.node(parent).establishes_formatting_context() != Some(FormattingContextKind::Flex) {
            return FlexFormattingParticipation::None;
        }

        if flow_participation.contributes_to_parent_flow() {
            FlexFormattingParticipation::FlexItem
        } else {
            FlexFormattingParticipation::None
        }
    }

    fn inline_formatting_context_for_child(
        &self,
        parent: Option<BoxId>,
        flow: ParentFlow,
    ) -> Option<InlineFormattingContextId> {
        if !matches!(flow, ParentFlow::Inline) {
            return None;
        }

        let parent = parent?;
        let parent_node = self.node(parent);

        if parent_node.establishes_inline_formatting_context() {
            Some(InlineFormattingContextId(parent))
        } else if parent_node.block_formatting_participation()
            == BlockFormattingParticipation::AtomicInline
        {
            None
        } else {
            parent_node.inline_formatting_context()
        }
    }
}

fn supports_anonymous_block_children(node: &BoxNode<'_, '_>) -> bool {
    match node.display_behavior() {
        DisplayBoxBehavior::DocumentElement
        | DisplayBoxBehavior::Table(TableBoxKind::Cell | TableBoxKind::Caption)
        | DisplayBoxBehavior::Block
        | DisplayBoxBehavior::ListItem
        | DisplayBoxBehavior::Anonymous => node.kind() == BoxKind::Block,
        DisplayBoxBehavior::Inline => {
            node.flex_formatting_participation() == FlexFormattingParticipation::FlexItem
        }
        _ => false,
    }
}

fn first_list_marker(node: &Node) -> Option<ListMarker> {
    let Node::Element { element } = node else {
        return None;
    };
    let name = element.expanded_name();
    if name.is_html("ul") {
        Some(ListMarker::Unordered)
    } else if name.is_html("ol") {
        Some(ListMarker::Ordered(1))
    } else {
        None
    }
}
