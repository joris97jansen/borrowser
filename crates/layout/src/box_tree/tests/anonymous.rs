use crate::BoxKind;
use css::Display;
use html::internal::Id;

use super::super::*;
use super::support::*;

#[test]
fn anonymous_blocks_establish_containing_blocks_for_wrapped_inline_runs() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![
            text(3, "before"),
            element(4, "p", Vec::new(), vec![text(5, "block")]),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let tree = BoxTree::generate(&styled, None);

    let div = box_by_node_id(&tree, Id(2));
    let anonymous = tree.node(div.children()[0]);
    let wrapped_text = box_by_node_id(&tree, Id(3));
    let paragraph = box_by_node_id(&tree, Id(4));
    let paragraph_text = box_by_node_id(&tree, Id(5));

    assert_eq!(containing_block_box_id(anonymous), Some(div.id()));
    assert!(anonymous.establishes_containing_block());

    assert_eq!(containing_block_box_id(wrapped_text), Some(anonymous.id()));
    assert!(!wrapped_text.establishes_containing_block());

    assert_eq!(containing_block_box_id(paragraph), Some(div.id()));
    assert!(paragraph.establishes_containing_block());

    assert_eq!(
        containing_block_box_id(paragraph_text),
        Some(paragraph.id())
    );
    assert!(!paragraph_text.establishes_containing_block());
}

#[test]
fn anonymous_blocks_participate_without_establishing_block_formatting_contexts() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![
            text(3, "before"),
            element(4, "p", Vec::new(), vec![text(5, "block")]),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let tree = BoxTree::generate(&styled, None);

    let document_element = box_by_node_id(&tree, Id(2));
    let anonymous = tree.node(document_element.children()[0]);
    let wrapped_text = box_by_node_id(&tree, Id(3));
    let paragraph = box_by_node_id(&tree, Id(4));
    let paragraph_text = box_by_node_id(&tree, Id(5));

    assert_eq!(
        formatting_context_box_id(anonymous),
        Some(document_element.id())
    );
    assert_eq!(anonymous.establishes_formatting_context(), None);
    assert_eq!(
        anonymous.block_formatting_participation(),
        BlockFormattingParticipation::BlockLevel
    );

    assert_eq!(
        formatting_context_box_id(wrapped_text),
        Some(document_element.id())
    );
    assert_eq!(wrapped_text.establishes_formatting_context(), None);
    assert_eq!(
        wrapped_text.block_formatting_participation(),
        BlockFormattingParticipation::InlineLevel
    );

    assert_eq!(
        formatting_context_box_id(paragraph),
        Some(document_element.id())
    );
    assert_eq!(paragraph.establishes_formatting_context(), None);
    assert_eq!(
        paragraph.block_formatting_participation(),
        BlockFormattingParticipation::BlockLevel
    );

    assert_eq!(
        formatting_context_box_id(paragraph_text),
        Some(document_element.id())
    );
    assert_eq!(paragraph_text.establishes_formatting_context(), None);
}

#[test]
fn anonymous_blocks_establish_inline_formatting_contexts_for_wrapped_runs() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![
            text(3, "before"),
            element(4, "p", Vec::new(), vec![text(5, "block")]),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let tree = BoxTree::generate(&styled, None);

    let document_element = box_by_node_id(&tree, Id(2));
    let anonymous = tree.node(document_element.children()[0]);
    let wrapped_text = box_by_node_id(&tree, Id(3));
    let paragraph = box_by_node_id(&tree, Id(4));
    let paragraph_text = box_by_node_id(&tree, Id(5));

    assert!(!document_element.establishes_inline_formatting_context());

    assert!(anonymous.establishes_inline_formatting_context());
    assert_eq!(inline_formatting_context_box_id(anonymous), None);
    assert_eq!(
        anonymous.inline_formatting_participation(),
        InlineFormattingParticipation::None
    );

    assert_eq!(
        inline_formatting_context_box_id(wrapped_text),
        Some(anonymous.id())
    );
    assert_eq!(
        wrapped_text.inline_formatting_participation(),
        InlineFormattingParticipation::TextRun
    );

    assert!(paragraph.establishes_inline_formatting_context());
    assert_eq!(inline_formatting_context_box_id(paragraph), None);
    assert_eq!(
        paragraph.inline_formatting_participation(),
        InlineFormattingParticipation::None
    );

    assert_eq!(
        inline_formatting_context_box_id(paragraph_text),
        Some(paragraph.id())
    );
    assert_eq!(
        paragraph_text.inline_formatting_participation(),
        InlineFormattingParticipation::TextRun
    );
}

#[test]
fn mixed_inline_and_block_children_generate_anonymous_block_runs() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![
            text(3, "before"),
            element(4, "span", Vec::new(), vec![text(5, "inline")]),
            element(6, "p", Vec::new(), vec![text(7, "block")]),
            text(8, "after"),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let tree = BoxTree::generate(&styled, None);

    assert_eq!(
        source_ids(&tree),
        vec![
            Some(Id(1)),
            Some(Id(2)),
            None,
            Some(Id(3)),
            Some(Id(4)),
            Some(Id(5)),
            Some(Id(6)),
            Some(Id(7)),
            None,
            Some(Id(8)),
        ]
    );

    let div = box_by_node_id(&tree, Id(2));
    assert_eq!(div.children(), &[BoxId(2), BoxId(6), BoxId(8)]);

    let first_anonymous = tree.node(BoxId(2));
    assert_eq!(
        first_anonymous.role(),
        BoxGenerationRole::Anonymous(AnonymousBoxKind::Block)
    );
    assert_eq!(first_anonymous.kind(), BoxKind::Block);
    assert_eq!(
        first_anonymous.display_behavior(),
        DisplayBoxBehavior::Anonymous
    );
    assert_eq!(first_anonymous.display(), Display::Block);
    assert_eq!(first_anonymous.direct_node_id(), None);
    assert_eq!(first_anonymous.anchor_node_id(), Id(2));
    assert_eq!(first_anonymous.children(), &[BoxId(3), BoxId(4)]);
    assert_eq!(tree.node(BoxId(3)).parent(), Some(BoxId(2)));
    assert_eq!(tree.node(BoxId(4)).parent(), Some(BoxId(2)));

    let second_anonymous = tree.node(BoxId(8));
    assert_eq!(
        second_anonymous.role(),
        BoxGenerationRole::Anonymous(AnonymousBoxKind::Block)
    );
    assert_eq!(second_anonymous.children(), &[BoxId(9)]);
    assert_eq!(tree.node(BoxId(9)).parent(), Some(BoxId(8)));
}

#[test]
fn all_inline_children_do_not_generate_anonymous_block_boxes() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![
            text(3, "before"),
            element(4, "span", Vec::new(), vec![text(5, "inline")]),
            element(6, "input", Vec::new(), Vec::new()),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let tree = BoxTree::generate(&styled, None);

    assert!(anonymous_boxes(&tree).is_empty());
    assert_eq!(
        box_by_node_id(&tree, Id(2)).children(),
        &[BoxId(2), BoxId(3), BoxId(5)]
    );
}

#[test]
fn all_block_children_do_not_generate_anonymous_block_boxes() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![
            element(3, "p", Vec::new(), vec![text(4, "one")]),
            element(5, "section", Vec::new(), vec![text(6, "two")]),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let tree = BoxTree::generate(&styled, None);

    assert!(anonymous_boxes(&tree).is_empty());
    assert_eq!(
        box_by_node_id(&tree, Id(2)).children(),
        &[BoxId(2), BoxId(4)]
    );
}

#[test]
fn al3_collapsible_text_only_has_no_generated_run_or_ifc() {
    for with_positioned_child in [false, true] {
        let mut children = vec![text(11, ""), text(12, " \t\n\r\u{000c}")];
        if with_positioned_child {
            children.push(element(13, "span", vec![("position", "absolute")], vec![]));
        }
        children.push(text(14, "\n "));

        let dom = element(10, "div", vec![("display", "block")], children);
        let styled = css::build_style_tree(&dom, None);
        let tree = BoxTree::generate(&styled, None);
        let expected_text = [(Id(11), ""), (Id(12), " \t\n\r\u{000c}"), (Id(14), "\n ")];
        let text_contents = |children: &[html::Node]| {
            children
                .iter()
                .filter_map(|child| match child {
                    html::Node::Text { id, text } => Some((*id, text.clone())),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let expected = expected_text.map(|(id, text)| (id, text.to_owned()));
        assert_eq!(text_contents(dom.children().unwrap()), expected);
        let styled_text: Vec<_> = styled
            .children
            .iter()
            .filter_map(|child| match child.node {
                html::Node::Text { id, text } => Some((*id, text.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(styled_text, expected);

        let expected_sources = if with_positioned_child {
            vec![Some(Id(10)), Some(Id(13))]
        } else {
            vec![Some(Id(10))]
        };
        assert_eq!(source_ids(&tree), expected_sources);
        assert!(!tree.root().establishes_inline_formatting_context());
        assert!(anonymous_boxes(&tree).is_empty());
        if with_positioned_child {
            let positioned = box_by_node_id(&tree, Id(13));
            assert_eq!(positioned.parent(), Some(tree.root_id()));
            assert_eq!(inline_formatting_context_box_id(positioned), None);
        }
    }
}

#[test]
fn al3_mixed_runs_keep_substantive_and_positioned_children_in_source_order() {
    let fixture = || {
        doc_with_body(vec![element(
            10,
            "li",
            vec![("display", "list-item"), ("position", "relative")],
            vec![
                element(11, "div", vec![], vec![]),
                text(12, "\n"),
                element(13, "span", vec![("position", "absolute")], vec![]),
                element(
                    14,
                    "div",
                    vec![("display", "none")],
                    vec![text(15, "Hidden")],
                ),
                text(16, "\t "),
                element(17, "span", vec![("position", "fixed")], vec![]),
                element(18, "div", vec![], vec![]),
                element(19, "span", vec![("position", "absolute")], vec![]),
                text(20, " "),
                element(21, "span", vec![("position", "fixed")], vec![]),
                comment(22, "ignored"),
                element(23, "span", vec![], vec![text(24, "Content")]),
                element(25, "span", vec![("position", "absolute")], vec![]),
                text(26, " "),
                element(27, "div", vec![], vec![]),
            ],
        )])
    };

    let dom = fixture();
    let styled = css::build_style_tree(&dom, None);
    let tree = BoxTree::generate(&styled, None);
    let host = box_by_node_id(&tree, Id(10));
    let wrappers = anonymous_boxes(&tree);
    assert_eq!(wrappers.len(), 1);
    let wrapper = wrappers[0];

    let child_sources = |node: &BoxNode<'_, '_>| {
        node.children()
            .iter()
            .map(|id| tree.node(*id).direct_node_id())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        child_sources(host),
        [
            Some(Id(11)),
            Some(Id(13)),
            Some(Id(17)),
            Some(Id(18)),
            Some(Id(19)),
            None,
            Some(Id(27))
        ]
    );
    assert_eq!(
        child_sources(wrapper),
        [
            Some(Id(20)),
            Some(Id(21)),
            Some(Id(23)),
            Some(Id(25)),
            Some(Id(26))
        ]
    );
    assert_eq!(wrapper.parent(), Some(host.id()));
    assert_eq!(wrapper.direct_node_id(), None);
    assert_eq!(wrapper.anchor_node_id(), Id(10));
    assert!(wrapper.establishes_inline_formatting_context());
    assert!(!host.establishes_inline_formatting_context());
    assert_eq!(
        inline_formatting_context_box_id(box_by_node_id(&tree, Id(20))),
        Some(wrapper.id())
    );

    for (id, parent, target) in [
        (13, host.id(), host.id()),
        (17, host.id(), tree.root_id()),
        (19, host.id(), host.id()),
        (21, wrapper.id(), tree.root_id()),
        (25, wrapper.id(), host.id()),
    ] {
        let node = box_by_node_id(&tree, Id(id));
        assert_eq!(node.parent(), Some(parent));
        assert_eq!(containing_block_box_id(node), Some(parent));
        assert_eq!(positioned_containing_block_box_id(node), Some(target));
        assert_eq!(inline_formatting_context_box_id(node), None);
    }

    fn assert_preorder(tree: &BoxTree<'_, '_>, id: BoxId, parent: Option<BoxId>, next: &mut usize) {
        let node = tree.node(id);
        assert_eq!(node.id().index(), *next);
        assert_eq!(node.parent(), parent);
        *next += 1;
        for child in node.children() {
            assert_preorder(tree, *child, Some(id), next);
        }
    }
    let mut next = 0;
    assert_preorder(&tree, tree.root_id(), None, &mut next);
    assert_eq!(next, tree.len());

    let snapshot = tree.to_debug_snapshot();
    assert!(snapshot.contains("source-id=none source=element(\"li\") role=anonymous-block"));
    for omitted in [12, 14, 15, 16, 22] {
        assert!(!snapshot.contains(&format!("source-id={omitted} ")));
    }
    let other_dom = fixture();
    let other_styled = css::build_style_tree(&other_dom, None);
    assert_eq!(
        snapshot,
        BoxTree::generate(&other_styled, None).to_debug_snapshot()
    );
}

#[test]
fn al3_authored_and_noncollapsible_inline_content_keeps_runs() {
    for (inline, participation) in [
        (
            element(11, "span", vec![], vec![]),
            InlineFormattingParticipation::InlineContainer,
        ),
        (
            element(11, "span", vec![], vec![text(14, " \t")]),
            InlineFormattingParticipation::InlineContainer,
        ),
        (text(11, "\u{00a0}"), InlineFormattingParticipation::TextRun),
        (text(11, "\u{2003}"), InlineFormattingParticipation::TextRun),
        (text(11, "\u{000b}"), InlineFormattingParticipation::TextRun),
        (
            element(11, "img", vec![("display", "inline")], vec![]),
            InlineFormattingParticipation::AtomicInline,
        ),
    ] {
        let dom = doc(vec![element(
            10,
            "div",
            vec![],
            vec![
                text(12, " "),
                inline,
                text(13, ""),
                element(15, "div", vec![], vec![]),
            ],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let tree = BoxTree::generate(&styled, None);
        let wrappers = anonymous_boxes(&tree);
        assert_eq!(wrappers.len(), 1);
        let wrapper = wrappers[0];
        let inline = box_by_node_id(&tree, Id(11));
        assert!(wrapper.establishes_inline_formatting_context());
        assert_eq!(inline.inline_formatting_participation(), participation);
        assert_eq!(inline_formatting_context_box_id(inline), Some(wrapper.id()));
        let sources: Vec<_> = wrapper
            .children()
            .iter()
            .map(|id| tree.node(*id).direct_node_id())
            .collect();
        assert_eq!(sources, [Some(Id(12)), Some(Id(11)), Some(Id(13))]);
    }
}
