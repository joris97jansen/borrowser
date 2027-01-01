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
    principal_inline_formatting_participation,
};
use super::ids::{
    BoxId, ContainingBlockId, FormattingContextId, InlineFormattingContextId,
    PositionedContainingBlockId,
};
use super::model::{BoxNode, BoxTree};
use super::source::BoxSource;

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
) -> impl Iterator<Item = (&'style_tree StyledNode<'dom>, PrincipalBox)> + Clone {
    styled.children.iter().filter_map(move |child| {
        match display_box_generation(child, Some(parent_role), child_rules) {
            DisplayBoxGeneration::GeneratePrincipalBox(principal) => Some((child, principal)),
            DisplayBoxGeneration::SuppressSubtree(_) => None,
        }
    })
}

fn is_collapsible_text(styled: &StyledNode<'_>) -> bool {
    matches!(styled.node, Node::Text { text, .. } if text_can_be_elided(text, styled.style.white_space()))
}

fn is_whitespace_only_text(node: &Node) -> bool {
    matches!(node, Node::Text { text, .. } if text.chars().all(is_html_ascii_whitespace))
}

fn direct_child_flow<'style_tree, 'dom: 'style_tree>(
    children: impl Iterator<Item = (&'style_tree StyledNode<'dom>, PrincipalBox)>,
    elide_collapsible_text: bool,
) -> DirectChildFlow {
    let mut has_inline = false;
    let mut has_block = false;

    for (child, principal) in children {
        match principal.parent_flow() {
            ParentFlow::Inline if !(elide_collapsible_text && is_collapsible_text(child)) => {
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
                self.build_styled_subtree(styled, None, principal, replaced_info, false)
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

        if matches!(styled.node, Node::Document { .. } | Node::Element { .. })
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
        let context = parent.establishes_formatting_context();
        let wraps_text_as_items = matches!(
            context,
            Some(FormattingContextKind::Flex | FormattingContextKind::Grid)
        );
        let supports_wrapping = supports_anonymous_block_children(parent);
        let elide_collapsible_text = supports_wrapping && !preserve_button_label_text;
        let inline_block = parent.display_behavior() == DisplayBoxBehavior::InlineBlock;
        let supports_floats = supports_wrapping || inline_block;
        let child_rules = if context == Some(FormattingContextKind::Grid) {
            ChildBoxRules::GridItems
        } else if supports_floats {
            ChildBoxRules::AllowFloats
        } else {
            ChildBoxRules::Normal
        };
        let mut children = generated_children(styled, parent.role(), child_rules);
        let has_float = inline_block
            && children
                .clone()
                .any(|(_, child)| matches!(child.parent_flow(), ParentFlow::Float));
        let child_flow = if supports_floats {
            direct_child_flow(children.clone(), elide_collapsible_text)
        } else {
            DirectChildFlow::NoInline
        };
        self.node_mut(parent_id)
            .establishes_inline_formatting_context = child_flow == DirectChildFlow::InlineOnly;

        let (is_ul, is_ol) = list_container_kind(styled.node);
        let mut next_ol_index: u32 = 1;
        let wrap_inline_runs =
            (supports_wrapping || has_float) && child_flow == DirectChildFlow::Mixed;
        let mut run = InlineRun::Closed;

        while let Some((child, principal)) = children.next() {
            let flow = principal.parent_flow();
            if elide_collapsible_text
                && child_flow == DirectChildFlow::NoInline
                && matches!(flow, ParentFlow::Inline)
            {
                continue;
            }

            let target_parent = if wraps_text_as_items {
                if principal.role() != BoxGenerationRole::TextRun {
                    run = InlineRun::Closed;
                    if context == Some(FormattingContextKind::Grid)
                        && matches!(flow, ParentFlow::Inline)
                    {
                        // Keep inline-only projections (such as native controls)
                        // inside a block outer box in the Grid context.
                        self.push_anonymous_block_box(parent_id, styled, AnonymousBoxKind::GridItem)
                    } else {
                        parent_id
                    }
                } else {
                    if matches!(run, InlineRun::Closed) {
                        // Each generated text sequence gets a single anonymous
                        // item, with whitespace-only sequences omitted even
                        // when inline layout would preserve their spaces.
                        let omit = is_whitespace_only_text(child.node)
                            && !children
                                .clone()
                                .take_while(|(_, next)| next.role() == BoxGenerationRole::TextRun)
                                .any(|(text, _)| !is_whitespace_only_text(text.node));
                        run = if omit {
                            InlineRun::Omitted
                        } else {
                            InlineRun::Open(self.push_anonymous_block_box(
                                parent_id,
                                styled,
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
                                && is_collapsible_text(child)
                                && !children
                                    .clone()
                                    .take_while(|(_, next)| {
                                        !matches!(
                                            next.parent_flow(),
                                            ParentFlow::Block | ParentFlow::Float
                                        )
                                    })
                                    .any(|(next_child, next)| {
                                        matches!(next.parent_flow(), ParentFlow::Inline)
                                            && !is_collapsible_text(next_child)
                                    });
                            run = if omit {
                                InlineRun::Omitted
                            } else {
                                InlineRun::Open(self.push_anonymous_block_box(
                                    parent_id,
                                    styled,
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

            let child_id = self.build_styled_subtree(
                child,
                Some(target_parent),
                principal,
                replaced_info,
                preserve_button_label_text,
            );

            if principal.behavior() == DisplayBoxBehavior::ListItem {
                if is_ul {
                    self.node_mut(child_id).list_marker = Some(ListMarker::Unordered);
                } else if is_ol {
                    self.node_mut(child_id).list_marker = Some(ListMarker::Ordered(next_ol_index));
                    next_ol_index += 1;
                }
            }

            self.node_mut(target_parent).children.push(child_id);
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
            inline_formatting_context: self.inline_formatting_context_for_child(parent, principal),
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
        let id = BoxId(self.nodes.len());
        let containing_block = self.containing_block_for_child(Some(parent));
        let positioning_scheme = PositioningScheme::Static;
        let flow_participation = positioning_scheme.flow_participation();
        let positioned_containing_block = self.positioned_containing_block_for_child(
            Some(parent),
            containing_block,
            positioning_scheme,
        );
        self.nodes.push(BoxNode {
            id,
            parent: Some(parent),
            children: Vec::new(),
            role: BoxGenerationRole::Anonymous(kind),
            kind: BoxKind::Block,
            source: BoxSource::Anonymous {
                parent: parent_styled,
                kind,
            },
            style: &parent_styled.style,
            display: Display::Block,
            display_behavior: DisplayBoxBehavior::Anonymous,
            containing_block,
            establishes_containing_block: true,
            positioning_scheme,
            flow_participation,
            positioned_containing_block,
            establishes_positioned_containing_block: false,
            formatting_context: self.formatting_context_for_child(Some(parent)),
            establishes_formatting_context: None,
            block_formatting_participation: BlockFormattingParticipation::BlockLevel,
            flex_formatting_participation: self
                .flex_formatting_participation_for_child(Some(parent), flow_participation),
            inline_formatting_context: None,
            establishes_inline_formatting_context: true,
            inline_formatting_participation: InlineFormattingParticipation::None,
            list_marker: None,
            replaced: None,
            replaced_presentation: None,
            replaced_intrinsic: None,
        });
        self.node_mut(parent).children.push(id);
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
        principal: PrincipalBox,
    ) -> Option<InlineFormattingContextId> {
        if !matches!(principal.parent_flow(), ParentFlow::Inline) {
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
        | DisplayBoxBehavior::Block
        | DisplayBoxBehavior::ListItem
        | DisplayBoxBehavior::Anonymous => node.kind() == BoxKind::Block,
        DisplayBoxBehavior::Inline => {
            node.flex_formatting_participation() == FlexFormattingParticipation::FlexItem
        }
        _ => false,
    }
}

fn list_container_kind(node: &Node) -> (bool, bool) {
    match node {
        Node::Element { element } => {
            let name = element.name();
            let is_html = element.namespace() == html::ElementNamespace::Html;
            let is_ul = is_html && name == "ul";
            let is_ol = is_html && name == "ol";
            (is_ul, is_ol)
        }
        _ => (false, false),
    }
}
