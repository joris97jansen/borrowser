use css::build_style_tree;
use html::internal::Id;

use crate::{
    AvailableSize, BoxId, ContainingBlock, ContainingBlockReference, CssPx, LayoutBox,
    LayoutPhaseInput, LayoutPhaseOutput, RetainedLayoutArtifact, RetainedLayoutKeySeed,
    layout_document,
};

use super::support::{TestMeasurer, doc, element, find_layout_by_direct_node_id, text};

fn by_node<'a, 'style, 'dom>(
    output: &'a LayoutPhaseOutput<'style, 'dom>,
    id: u32,
) -> &'a LayoutBox<'style, 'dom> {
    find_layout_by_direct_node_id(output.root(), Id(id)).unwrap()
}

fn reference(output: &LayoutPhaseOutput<'_, '_>, id: u32) -> ContainingBlock {
    output
        .containing_block_for(by_node(output, id).box_id())
        .unwrap()
}

fn definite(size: f32) -> AvailableSize {
    AvailableSize::definite(size).unwrap()
}

#[test]
fn an3_initial_reference_uses_viewport_dimensions_and_sizes_the_root() {
    let dom = doc(vec![element(
        2,
        "html",
        vec![("display", "block"), ("width", "50%"), ("height", "50%")],
        vec![element(3, "div", vec![("position", "fixed")], vec![])],
    )]);
    let styled = build_style_tree(&dom, None);
    let input = || LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None);
    let output = layout_document(input().with_viewport_height(CssPx::new(200.0)));
    let initial = reference(&output, 2);
    assert_eq!(initial.id, ContainingBlockReference::Initial);
    assert_eq!(initial.origin, Some([0.0, 0.0]));
    assert_eq!(initial.inline_size, definite(320.0));
    assert_eq!(initial.block_size, definite(200.0));
    assert_eq!(initial.percentage_block_basis, definite(200.0));
    assert_eq!(by_node(&output, 2).rect.width, 160.0);
    assert_eq!(output.content_height(), 100.0);
    assert_eq!(
        reference(&output, 3),
        ContainingBlock {
            id: ContainingBlockReference::FixedViewport,
            ..initial
        }
    );
    assert!(by_node(&output, 3).border_box().is_none());

    let width_only = layout_document(input());
    assert_eq!(by_node(&width_only, 2).rect.width, 160.0);
    assert_eq!(width_only.content_height(), 0.0);
    assert_eq!(
        reference(&width_only, 3).block_size,
        AvailableSize::Indefinite
    );
    let zero = layout_document(input().with_viewport_height(Some(CssPx::ZERO)));
    assert_eq!(reference(&zero, 3).block_size, definite(0.0));
    assert!(output.containing_block_for(BoxId::from_index(99)).is_none());
}

#[test]
fn an3_flow_uses_content_edges_and_absolute_uses_nearest_positioned_padding_edge() {
    let dom = doc(vec![element(
        2,
        "html",
        vec![("display", "block")],
        vec![element(
            3,
            "main",
            vec![
                ("display", "block"),
                ("position", "relative"),
                ("width", "160px"),
                ("height", "80px"),
                ("margin-left", "12px"),
                ("padding-left", "5px"),
                ("padding-right", "5px"),
                ("padding-top", "5px"),
                ("padding-bottom", "5px"),
                ("border-left-width", "3px"),
                ("border-left-style", "solid"),
                ("border-top-width", "3px"),
                ("border-top-style", "solid"),
            ],
            vec![element(
                4,
                "section",
                vec![("display", "block"), ("width", "50%"), ("height", "50%")],
                vec![
                    element(
                        5,
                        "div",
                        vec![("position", "absolute"), ("left", "50%"), ("top", "25%")],
                        vec![element(6, "div", vec![("position", "absolute")], vec![])],
                    ),
                    element(7, "div", vec![("position", "fixed")], vec![]),
                    element(
                        8,
                        "div",
                        vec![("display", "block"), ("position", "sticky"), ("top", "25%")],
                        vec![],
                    ),
                ],
            )],
        )],
    )]);
    let styled = build_style_tree(&dom, None);
    let output = layout_document(
        LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None)
            .with_viewport_height(CssPx::new(200.0)),
    );
    let outer = by_node(&output, 3);
    let section = by_node(&output, 4);
    assert_eq!(
        reference(&output, 3).id,
        ContainingBlockReference::ContentBox(by_node(&output, 2).box_id())
    );
    let flow = reference(&output, 4);
    assert_eq!(
        flow.id,
        ContainingBlockReference::ContentBox(outer.box_id())
    );
    assert_eq!(flow.origin, Some([20.0, 8.0]));
    assert_eq!(flow.inline_size, definite(160.0));
    assert_eq!(flow.percentage_block_basis, definite(80.0));
    assert_eq!((section.rect.width, section.rect.height), (80.0, 40.0));

    let absolute = reference(&output, 5);
    assert_eq!(
        absolute.id,
        ContainingBlockReference::PaddingBox(outer.box_id())
    );
    assert_eq!(absolute.origin, Some([15.0, 3.0]));
    assert_eq!(absolute.inline_size, definite(170.0));
    assert_eq!(absolute.block_size, definite(90.0));
    assert_eq!(absolute.percentage_block_basis, definite(90.0));
    let positioned = by_node(&output, 5);
    assert_eq!(
        positioned.style.left(),
        css::Percentage::from_percent(50.0).map(css::LengthPercentage::Percentage)
    );
    assert_eq!(
        positioned.style.top(),
        css::Percentage::from_percent(25.0).map(css::LengthPercentage::Percentage)
    );
    assert_eq!([positioned.rect.x, positioned.rect.y], [100.0, 25.5]);
    assert!(positioned.has_absolute_placement());

    let nested = reference(&output, 6);
    assert_eq!(
        nested.id,
        ContainingBlockReference::PaddingBox(positioned.box_id())
    );
    assert_eq!(nested.origin, Some([100.0, 25.5]));
    assert_eq!(nested.inline_size, definite(0.0));
    assert_eq!(nested.block_size, definite(0.0));

    assert_eq!(
        reference(&output, 7).id,
        ContainingBlockReference::FixedViewport
    );
    let sticky = reference(&output, 8);
    assert_eq!(
        sticky.id,
        ContainingBlockReference::ContentBox(section.box_id())
    );
    assert_eq!(sticky.percentage_block_basis, definite(40.0));
    assert_eq!(by_node(&output, 8).rect.y, section.content_y());
}

#[test]
fn an3_inline_fallback_is_distinct_from_absence_of_a_positioned_ancestor() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![("display", "block")],
        vec![
            element(
                3,
                "span",
                vec![("display", "inline"), ("position", "relative")],
                vec![
                    text(4, "inline"),
                    element(5, "div", vec![("position", "absolute")], vec![]),
                ],
            ),
            element(
                6,
                "div",
                vec![("display", "block"), ("height", "12px")],
                vec![element(7, "div", vec![("position", "absolute")], vec![])],
            ),
        ],
    )]);
    let styled = build_style_tree(&dom, None);
    let layout = || {
        layout_document(
            LayoutPhaseInput::new(&styled, 320.125, &TestMeasurer, None)
                .with_viewport_height(CssPx::new(180.0)),
        )
    };
    let output = layout();
    let main = by_node(&output, 2);
    let wrapper = &main.children[0];
    assert!(wrapper.is_anonymous());
    let inline = reference(&output, 4);
    assert_eq!(
        inline.id,
        ContainingBlockReference::ContentBox(wrapper.box_id())
    );
    assert_eq!(inline.percentage_block_basis, AvailableSize::Indefinite);
    assert!(inline.block_size.definite_value().unwrap().get() > 0.0);

    let fallback = reference(&output, 5);
    let no_ancestor = reference(&output, 7);
    assert_eq!(no_ancestor.id, ContainingBlockReference::Initial);
    assert_eq!(no_ancestor.unsupported_inline_ancestor, None);
    assert_eq!(
        fallback,
        ContainingBlock {
            unsupported_inline_ancestor: Some(by_node(&output, 3).box_id()),
            ..no_ancestor
        },
    );

    let snapshot = output.to_containing_block_debug_snapshot();
    assert!(snapshot.starts_with("version: 1\nlayout-containing-blocks\n"));
    assert!(snapshot.contains(
        "b5 position=absolute containing-block=initial origin=(0.00,0.00) width=320.12px height=180.00px percentage-height=180.00px unsupported-inline=b3\n"
    ));
    assert!(snapshot.contains("b7 position=absolute containing-block=initial"));
    assert_eq!(snapshot, layout().to_containing_block_debug_snapshot());

    let key = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    };
    let matching = key.for_viewport(320.125, CssPx::new(180.0));
    for height in [None, Some(CssPx::ZERO), CssPx::new(180.125)] {
        assert_ne!(matching, key.for_viewport(320.125, height));
    }
    let artifact = RetainedLayoutArtifact::from_layout_output(matching, &output);
    let restyled = build_style_tree(&dom, None);
    let materialized = artifact.materialize(&restyled).unwrap();
    assert_eq!(materialized.to_containing_block_debug_snapshot(), snapshot);
}

#[test]
fn an3_auto_content_height_is_not_a_normal_flow_percentage_height_basis() {
    let dom = element(
        1,
        "main",
        vec![
            ("display", "block"),
            ("position", "relative"),
            ("padding-top", "2px"),
            ("padding-bottom", "2px"),
        ],
        vec![
            element(
                2,
                "div",
                vec![("display", "block"), ("height", "25px")],
                vec![],
            ),
            element(
                3,
                "div",
                vec![("display", "block"), ("height", "50%")],
                vec![],
            ),
            element(4, "div", vec![("position", "absolute")], vec![]),
        ],
    );
    let styled = build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let in_flow = reference(&output, 3);
    assert_eq!(in_flow.block_size, definite(25.0));
    assert_eq!(in_flow.percentage_block_basis, AvailableSize::Indefinite);
    assert_eq!(by_node(&output, 3).rect.height, 0.0);
    let absolute = reference(&output, 4);
    assert_eq!(
        absolute.id,
        ContainingBlockReference::PaddingBox(output.root().box_id())
    );
    assert_eq!(absolute.block_size, definite(29.0));
    assert_eq!(absolute.percentage_block_basis, definite(29.0));
}

#[test]
fn an3_inline_flex_item_provides_its_content_box_for_block_sizing() {
    let dom = element(
        1,
        "main",
        vec![("display", "flex"), ("width", "300px")],
        vec![element(
            2,
            "div",
            vec![("display", "inline"), ("width", "100px")],
            vec![element(
                3,
                "div",
                vec![("display", "block"), ("width", "50%")],
                vec![],
            )],
        )],
    );
    let styled = build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let block = reference(&output, 3);
    assert_eq!(
        block.id,
        ContainingBlockReference::ContentBox(by_node(&output, 2).box_id())
    );
    assert_eq!(block.inline_size, definite(100.0));
    assert_eq!(by_node(&output, 3).rect.width, 50.0);
}

#[test]
fn an3_line_placement_is_required_for_atomic_inline_subtree_origins() {
    let dom = element(
        1,
        "main",
        vec![("display", "block")],
        vec![
            text(2, "text before"),
            element(
                3,
                "span",
                vec![
                    ("display", "inline-block"),
                    ("position", "relative"),
                    ("width", "100px"),
                    ("padding-left", "4px"),
                ],
                vec![
                    element(4, "div", vec![("position", "absolute")], vec![]),
                    element(
                        5,
                        "div",
                        vec![
                            ("display", "block"),
                            ("position", "relative"),
                            ("width", "50%"),
                        ],
                        vec![element(6, "div", vec![("position", "absolute")], vec![])],
                    ),
                ],
            ),
        ],
    );
    let styled = build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let inline_block = by_node(&output, 3);
    let lines = crate::layout_inline_for_paint(&TestMeasurer, output.root().rect, output.root());
    let atomic_fragment = lines
        .iter()
        .flat_map(|line| &line.fragments)
        .find(|fragment| {
            matches!(
                &fragment.kind,
                crate::inline::InlineFragment::Box { layout: Some(b), .. }
                    if b.box_id() == inline_block.box_id()
            )
        })
        .unwrap();
    assert!(atomic_fragment.paint_rect.rect().x > inline_block.rect.x);

    let padding = reference(&output, 4);
    assert_eq!(
        padding.id,
        ContainingBlockReference::PaddingBox(inline_block.box_id())
    );
    assert_eq!(padding.inline_size, definite(104.0));
    assert_eq!(padding.origin, None);

    let content = reference(&output, 5);
    assert_eq!(
        content.id,
        ContainingBlockReference::ContentBox(inline_block.box_id())
    );
    assert_eq!(content.inline_size, definite(100.0));
    assert_eq!(content.origin, None);

    let nested = reference(&output, 6);
    assert_eq!(
        nested.id,
        ContainingBlockReference::PaddingBox(by_node(&output, 5).box_id())
    );
    assert_eq!(nested.inline_size, definite(50.0));
    assert_eq!(nested.origin, None);
}

#[test]
fn an3_out_of_flow_inline_ancestors_preserve_box_references() {
    for position in ["absolute", "fixed"] {
        let dom = element(
            1,
            "main",
            vec![("display", "block")],
            vec![element(
                2,
                "span",
                vec![("display", "inline"), ("position", position)],
                vec![
                    element(3, "div", vec![("position", "absolute")], vec![]),
                    element(4, "div", vec![("display", "block")], vec![]),
                ],
            )],
        );
        let styled = build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
        let source = by_node(&output, 2).box_id();
        for (child, id) in [
            (3, ContainingBlockReference::PaddingBox(source)),
            (4, ContainingBlockReference::ContentBox(source)),
        ] {
            let block = reference(&output, child);
            assert_eq!(block.id, id, "{position} ancestor for child {child}");
            if position == "absolute" {
                assert_eq!(block.origin, Some([0.0, 0.0]));
                assert_eq!(block.inline_size, definite(0.0));
                assert_eq!(block.block_size, definite(0.0));
                assert_eq!(
                    block.percentage_block_basis,
                    if child == 3 {
                        definite(0.0)
                    } else {
                        AvailableSize::Indefinite
                    }
                );
            } else {
                assert_eq!(block.origin, None);
                assert_eq!(block.inline_size, AvailableSize::Indefinite);
                assert_eq!(block.block_size, AvailableSize::Indefinite);
                assert_eq!(block.percentage_block_basis, AvailableSize::Indefinite);
            }
        }
    }
}
