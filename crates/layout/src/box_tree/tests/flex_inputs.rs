use html::{DocumentMode, ElementNamespace, Node, internal::Id};

use super::support::{
    TestMeasurer, comment, doc, doc_with_body, element_with_attributes,
    find_layout_by_direct_node_id, text,
};
use crate::{
    BlockFormattingParticipation, BoxKind, CssPx, FlexFormattingParticipation,
    FormattingContextKind, LayoutPhaseInput, RetainedLayoutArtifact, RetainedLayoutKeySeed,
    layout_document,
};

fn element(id: u32, name: &str, declarations: Vec<(&str, &str)>, children: Vec<Node>) -> Node {
    let style: String = declarations
        .into_iter()
        .map(|(name, value)| format!("{name}:{value};"))
        .collect();
    element_with_attributes(
        id,
        ElementNamespace::Html,
        name,
        vec![("style", &style)],
        vec![],
        children,
    )
}

fn computed_styles(dom: &Node) -> css::StyledNode<'_> {
    let sheet = css::parse_stylesheet_with_options(
        "html, body, div { display: block }",
        &css::ParseOptions::stylesheet(),
    );
    css::build_style_tree_with_stylesheets(
        dom,
        css::SelectorMatchingEnvironment::new(DocumentMode::NoQuirks),
        &[sheet],
    )
    .unwrap()
}

#[test]
fn ao3_row_uses_order_and_gutters_for_sizing_and_placement() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![
            ("display", "flex"),
            ("width", "100px"),
            ("height", "30px"),
            ("gap", "16px 10%"),
        ],
        vec![
            element(3, "div", vec![("width", "40px"), ("order", "2")], vec![]),
            element(
                4,
                "aside",
                vec![
                    ("position", "absolute"),
                    ("width", "12px"),
                    ("order", "-10"),
                ],
                vec![],
            ),
            element(
                5,
                "div",
                vec![
                    ("width", "30px"),
                    ("order", "-3"),
                    ("flex", "2 4 25%"),
                    ("min-width", "10%"),
                    ("max-width", "50px"),
                ],
                vec![],
            ),
            element(6, "div", vec![("width", "30px"), ("order", "-3")], vec![]),
            element(
                7,
                "aside",
                vec![("position", "fixed"), ("order", "-10")],
                vec![],
            ),
            element(8, "div", vec![("display", "none")], vec![]),
        ],
    )]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let container = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();

    assert_eq!(
        container
            .children
            .iter()
            .map(|child| child.direct_node_id().unwrap().0)
            .collect::<Vec<_>>(),
        [3, 4, 5, 6, 7],
    );
    let main = container.flex_container_main_axis.unwrap();
    assert_eq!(main.item_gap().get(), 10.0);
    assert_eq!(main.free_space().get(), -15.0);
    for (id, x, width) in [
        (5, 0.0, 25.0 - 1500.0 / 170.0),
        (6, 35.0 - 1500.0 / 170.0, 30.0 - 450.0 / 170.0),
        (3, 75.0 - 1950.0 / 170.0, 40.0 - 600.0 / 170.0),
    ] {
        let item = find_layout_by_direct_node_id(container, Id(id)).unwrap();
        assert!((item.rect.x - container.rect.x - x).abs() < 0.00001);
        assert!(
            (item.flex_item_main_axis.unwrap().target_main_size().get() - width).abs() < 0.00001
        );
    }
    for id in [4, 7] {
        let child = find_layout_by_direct_node_id(container, Id(id)).unwrap();
        assert_eq!(
            child.flex_formatting_participation(),
            FlexFormattingParticipation::None
        );
        assert!(child.has_absolute_placement());
    }

    let snapshot = output.to_flex_debug_snapshot();
    let inputs_only: Vec<_> = snapshot
        .lines()
        .skip(4)
        .take(4)
        .map(|line| line.split_once(" main=").unwrap().0)
        .collect();
    assert_eq!(
        inputs_only,
        [
            "container[0]: box-id=b3 source=dom(2) node=element(\"section\") outer=block direction=row wrap=nowrap item-gap=10% line-gap=16px used-item-gap=10.00px",
            "  item[0]: box-id=b6 source=dom(5) node=element(\"div\") source-index=2 order=-3 grow=2 shrink=4 basis=25% min-width=10% max-width=50px",
            "  item[1]: box-id=b7 source=dom(6) node=element(\"div\") source-index=3 order=-3 grow=0 shrink=1 basis=auto min-width=auto max-width=none",
            "  item[2]: box-id=b4 source=dom(3) node=element(\"div\") source-index=0 order=2 grow=0 shrink=1 basis=auto min-width=auto max-width=none",
        ]
    );

    let key = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    }
    .for_viewport_width(500.0);
    let retained = RetainedLayoutArtifact::from_layout_output(key, &output);
    let equivalent_style = computed_styles(&dom);
    let reused = retained.materialize(&equivalent_style).unwrap();
    assert_eq!(reused.to_flex_debug_snapshot(), snapshot);
}

#[test]
fn ao3_direction_and_wrap_do_not_change_item_sequence() {
    for (flow, configuration) in [
        (
            "row",
            "direction=row wrap=nowrap item-gap=9px line-gap=3px used-item-gap=9.00px",
        ),
        (
            "wrap row-reverse",
            "direction=row-reverse wrap=wrap item-gap=9px line-gap=3px used-item-gap=9.00px",
        ),
        (
            "column wrap",
            "direction=column wrap=wrap item-gap=3px line-gap=9px used-item-gap=3.00px",
        ),
        (
            "wrap-reverse column-reverse",
            "direction=column-reverse wrap=wrap-reverse item-gap=3px line-gap=9px used-item-gap=3.00px",
        ),
    ] {
        let dom = doc_with_body(vec![element(
            2,
            "section",
            vec![
                ("display", "flex"),
                ("flex-flow", flow),
                ("gap", "11px"),
                ("row-gap", "3px"),
                ("column-gap", "9px"),
            ],
            vec![
                element(3, "div", vec![("order", "1")], vec![]),
                element(4, "div", vec![], vec![]),
                element(5, "div", vec![("order", "1")], vec![]),
            ],
        )]);
        let styled = computed_styles(&dom);
        let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
        let snapshot = output.to_flex_debug_snapshot();
        assert!(snapshot.contains(configuration), "{snapshot}");
        let mut items = snapshot.lines().skip(5);
        for id in [4, 3, 5] {
            assert!(
                items.next().unwrap().contains(&format!("source=dom({id})")),
                "{snapshot}"
            );
        }
        assert!(items.next().unwrap().starts_with("  line[0]: items=0..3"));
        assert!(items.next().is_none());
    }
}

#[test]
fn ao3_text_sequences_get_anonymous_items_without_container_item_styles() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![
            ("display", "flex"),
            ("width", "250px"),
            ("font-size", "20px"),
            ("order", "9"),
            ("flex", "5 2 17px"),
            ("min-width", "150px"),
        ],
        vec![
            text(3, " "),
            text(4, "A"),
            comment(5, "ignored"),
            text(6, " B"),
            element(
                7,
                "span",
                vec![("float", "left"), ("order", "-1")],
                vec![text(8, "C")],
            ),
            text(9, " \n\t"),
            element(
                10,
                "img",
                vec![("width", "15px"), ("height", "10px")],
                vec![],
            ),
            text(11, "\u{a0}"),
        ],
    )]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let container = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
    let [first_text, span, image, nonbreaking_space] = container.children.as_slice() else {
        panic!("one box per text sequence and element that generates a flex item");
    };
    assert!(first_text.is_anonymous() && nonbreaking_space.is_anonymous());
    assert_eq!(first_text.node_id(), Id(2));
    assert_eq!(
        first_text
            .children
            .iter()
            .map(|child| child.direct_node_id().unwrap())
            .collect::<Vec<_>>(),
        [Id(3), Id(4), Id(6)],
    );
    assert_eq!(first_text.rect.width, 30.0);
    assert_eq!(span.direct_node_id(), Some(Id(7)));
    assert_eq!(span.flow_participation(), crate::FlowParticipation::InFlow);
    assert_eq!(span.rect.width, 10.0);
    assert_eq!(image.direct_node_id(), Some(Id(10)));
    assert_eq!(image.rect.width, 15.0);
    assert_eq!(nonbreaking_space.children[0].direct_node_id(), Some(Id(11)));
    assert_eq!(nonbreaking_space.rect.width, 10.0);
    let snapshot = output.to_flex_debug_snapshot();
    assert!(snapshot.contains("source=anonymous-block(anchor=2) node=element(\"section\") source-index=0 order=0 grow=0 shrink=1 basis=auto min-width=auto max-width=none"));
    assert!(snapshot.lines().nth(5).unwrap().contains("source=dom(7)"));
}

#[test]
fn ao3_inline_flex_keeps_outer_line_participation_and_inner_flex_context() {
    let dom = doc_with_body(vec![element(
        2,
        "div",
        vec![],
        vec![
            text(3, "before"),
            element(
                4,
                "em",
                vec![],
                vec![element(
                    5,
                    "span",
                    vec![
                        ("display", "inline-flex"),
                        ("width", "80px"),
                        ("column-gap", "8px"),
                    ],
                    vec![
                        element(
                            6,
                            "div",
                            vec![("width", "14px"), ("height", "12px")],
                            vec![],
                        ),
                        element(
                            7,
                            "span",
                            vec![("display", "inline-flex"), ("width", "25px")],
                            vec![text(8, "x")],
                        ),
                    ],
                )],
            ),
            text(9, "after"),
        ],
    )]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let outer = find_layout_by_direct_node_id(output.root(), Id(5)).unwrap();
    let inner = find_layout_by_direct_node_id(output.root(), Id(7)).unwrap();
    assert_eq!(outer.kind, BoxKind::InlineBlock);
    assert_eq!(
        outer.block_formatting_participation(),
        BlockFormattingParticipation::AtomicInline
    );
    assert_eq!(
        outer.establishes_formatting_context(),
        Some(FormattingContextKind::Flex)
    );
    assert_eq!(outer.rect.width, 80.0);

    // AO2 computed blockification changes the nested container's outer role.
    assert_eq!(inner.kind, BoxKind::Block);
    assert_eq!(
        inner.flex_formatting_participation(),
        FlexFormattingParticipation::FlexItem
    );
    assert_eq!(
        inner.establishes_formatting_context(),
        Some(FormattingContextKind::Flex)
    );
    assert_eq!(inner.rect.x - outer.rect.x, 22.0);

    let fragments = output.fragments(&TestMeasurer);
    let inline_host = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
    let parent_line = &fragments
        .inline_fragments
        .iter()
        .find(|f| f.owner == inline_host.box_id())
        .unwrap()
        .lines[0];
    assert!(parent_line.fragments.iter().any(|fragment| {
        matches!(fragment.kind, crate::inline::InlineFragment::Box { layout: Some(b), .. } if b.box_id() == outer.box_id())
            && fragment.paint_rect.rect().width == 80.0
    }));
}

#[test]
fn ao3_inline_flex_on_the_document_element_establishes_a_block_flex_context() {
    let dom = doc(vec![element(
        2,
        "html",
        vec![("display", "inline-flex")],
        vec![element(3, "body", vec![], vec![])],
    )]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let root_element = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
    assert_eq!(root_element.kind, BoxKind::Block);
    assert_eq!(
        root_element.establishes_formatting_context(),
        Some(FormattingContextKind::Flex)
    );
    assert_eq!(
        root_element.children[0].flex_formatting_participation(),
        FlexFormattingParticipation::FlexItem
    );
}

#[test]
fn ao3_gap_does_not_consume_space_with_fewer_than_two_items() {
    for item_count in [0, 1] {
        let dom = doc_with_body(vec![element(
            2,
            "section",
            vec![("display", "flex"), ("width", "50px"), ("gap", "100%")],
            (0..item_count)
                .map(|id| element(3 + id, "div", vec![("width", "20px")], vec![]))
                .collect(),
        )]);
        let styled = computed_styles(&dom);
        let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
        let container = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
        let main = container.flex_container_main_axis.unwrap();
        assert_eq!(
            main.free_space().get(),
            if item_count == 0 { 50.0 } else { 30.0 }
        );
        if let Some(item) = container.children.first() {
            assert_eq!(item.rect.x, container.rect.x);
            assert_eq!(item.rect.width, 20.0);
        }
    }
}

#[test]
fn ao3_inline_flex_cyclic_row_item_gap_resolves_to_zero() {
    let dom = doc_with_body(vec![element(
        2,
        "span",
        vec![("display", "inline-flex"), ("gap", "50%")],
        vec![
            element(3, "div", vec![], vec![text(4, "A")]),
            element(5, "div", vec![], vec![text(6, "B")]),
        ],
    )]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let container = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
    assert!(container.rect.width > 0.0);
    assert_eq!(
        container.flex_container_main_axis.unwrap().item_gap(),
        CssPx::ZERO
    );
    assert!(
        output
            .to_flex_debug_snapshot()
            .contains("item-gap=50% line-gap=50% used-item-gap=0.00px")
    );
}

#[test]
fn ao3_auto_inline_flex_uses_text_items_and_gap_for_the_atomic_size() {
    use crate::inline::InlineFragment;

    let dom = doc_with_body(vec![
        element(
            2,
            "span",
            vec![
                ("display", "inline-flex"),
                ("gap", "6px"),
                ("font-size", "20px"),
                ("line-height", "24px"),
            ],
            vec![
                element(3, "span", vec![], vec![text(4, "A")]),
                element(5, "span", vec![], vec![text(6, "B")]),
            ],
        ),
        text(7, "C"),
    ]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let container = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
    let [first, second] = container.children.as_slice() else {
        panic!("each span should have its own flex item");
    };
    // The line engine adds 4px above and below the 24px line.
    assert_eq!((container.rect.width, container.rect.height), (26.0, 32.0));
    assert_eq!((first.rect.width, first.rect.height), (10.0, 32.0));
    assert_eq!((second.rect.width, second.rect.height), (10.0, 32.0));
    assert_eq!(second.rect.x - first.rect.x, 16.0);

    let body = find_layout_by_direct_node_id(output.root(), Id(90_001)).unwrap();
    let fragments = output.fragments(&TestMeasurer);
    let line = &fragments
        .inline_fragments
        .iter()
        .find(|f| f.owner == body.box_id())
        .unwrap()
        .lines[0];
    let [atomic, following] = line.fragments.as_slice() else {
        panic!("the parent line should contain the atomic box and following text");
    };
    assert!(
        matches!(atomic.kind, InlineFragment::Box { layout: Some(b), .. } if b.box_id() == container.box_id())
    );
    assert!(matches!(&following.kind, InlineFragment::Text { text, .. } if text == "C"));
    let atomic_rect = atomic.paint_rect.rect();
    assert_eq!(atomic_rect.width, 26.0);
    assert_eq!(
        following.paint_rect.rect().x,
        atomic_rect.x + atomic_rect.width
    );
}

#[test]
fn ao3_preformatted_flex_text_preserves_spaces_with_content() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![
            ("display", "inline-flex"),
            ("white-space", "pre"),
            ("text-transform", "uppercase"),
            ("font-size", "20px"),
            ("gap", "6px"),
        ],
        vec![
            text(3, " \n "),
            element(4, "span", vec![("width", "10px")], vec![]),
            text(5, " ß "),
        ],
    )]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let container = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();

    let [element, anonymous] = container.children.as_slice() else {
        panic!("whitespace-only text should be omitted and text with content should form one item");
    };
    assert_eq!(element.direct_node_id(), Some(Id(4)));
    assert!(anonymous.is_anonymous());
    assert_eq!(anonymous.children[0].direct_node_id(), Some(Id(5)));
    assert_eq!(anonymous.rect.width, 40.0);
    assert_eq!(anonymous.rect.x - element.rect.x, 16.0);
    assert_eq!(container.rect.width, 56.0);
}

fn ao4_layout(
    flex: Vec<(&str, &str)>,
    items: Vec<Node>,
    check: impl FnOnce(&crate::LayoutPhaseOutput<'_, '_>, &crate::LayoutBox<'_, '_>),
) {
    let mut style = vec![("display", "flex"), ("font-size", "20px")];
    style.extend(flex);
    let dom = doc_with_body(vec![element(2, "section", style, items)]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let container = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
    check(&output, container);
}

fn item_geometry(container: &crate::LayoutBox<'_, '_>) -> Vec<[f32; 4]> {
    container
        .children
        .iter()
        .map(|item| {
            [
                item.rect.x - container.rect.x,
                item.rect.y - container.rect.y,
                item.rect.width,
                item.rect.height,
            ]
        })
        .collect()
}

#[test]
fn ao4_grow_redistributes_max_violation_and_uses_length_percentage_and_auto_bases() {
    ao4_layout(
        vec![("width", "200px"), ("column-gap", "10px")],
        vec![
            element(
                3,
                "div",
                vec![
                    ("flex", "1 1 30px"),
                    ("width", "99px"),
                    ("max-width", "50px"),
                ],
                vec![],
            ),
            element(4, "div", vec![("flex", "2 1 20%")], vec![]),
            element(5, "div", vec![("width", "20px")], vec![]),
        ],
        |output, container| {
            assert_eq!(
                item_geometry(container),
                [[0., 0., 50., 0.], [60., 0., 110., 0.], [180., 0., 20., 0.]]
            );
            let main = container
                .children
                .iter()
                .map(|child| child.flex_item_main_axis.unwrap().base_main_size().get())
                .collect::<Vec<_>>();
            assert_eq!(main, [30., 40., 20.]);
            assert!(
                output
                    .to_flex_debug_snapshot()
                    .contains("initial-free=90.00px remaining=0.00px distribution=positive-grow")
            );
        },
    );
}

#[test]
fn ao4_shrink_redistributes_min_violation_and_preserves_inflexible_siblings() {
    ao4_layout(
        vec![("width", "120px")],
        vec![
            element(
                3,
                "div",
                vec![("flex", "0 1 80px"), ("min-width", "50%")],
                vec![],
            ),
            element(4, "div", vec![("flex", "0 1 80px")], vec![]),
            element(5, "div", vec![("flex", "0 0 40px")], vec![]),
        ],
        |_, container| {
            assert_eq!(
                item_geometry(container),
                [[0., 0., 60., 0.], [60., 0., 20., 0.], [80., 0., 40., 0.]]
            );
        },
    );
}

#[test]
fn ao4_fractional_factors_and_hypothetical_sizes_determine_lines_before_flexing() {
    ao4_layout(
        vec![
            ("width", "100px"),
            ("flex-wrap", "wrap"),
            ("row-gap", "4px"),
        ],
        vec![
            element(
                3,
                "div",
                vec![
                    ("flex", "0.5 1 10px"),
                    ("min-width", "60px"),
                    ("height", "10px"),
                ],
                vec![],
            ),
            element(
                4,
                "div",
                vec![("flex", "0 0.5 50px"), ("height", "20px")],
                vec![],
            ),
            element(
                5,
                "div",
                vec![("flex", "0 0.5 120px"), ("height", "30px")],
                vec![],
            ),
        ],
        |output, container| {
            assert_eq!(
                item_geometry(container),
                [
                    [0., 0., 60., 10.],
                    [0., 14., 50., 20.],
                    [0., 38., 110., 30.]
                ]
            );
            let snapshot = output.to_flex_debug_snapshot();
            for index in 0..3 {
                assert!(
                    snapshot.contains(&format!("line[{index}]: items={index}..{}", index + 1)),
                    "{snapshot}"
                );
            }
            assert!(
                snapshot.contains(
                    "initial-free=-20.00px remaining=-10.00px distribution=negative-shrink"
                )
            );
        },
    );
    ao4_layout(
        vec![("width", "100px")],
        vec![element(3, "div", vec![("flex", "0.25 1 20px")], vec![])],
        |_, container| assert_eq!(container.children[0].rect.width, 40.),
    );
}

#[test]
fn ao4_justifies_remaining_space_after_flex_and_gap() {
    for (justify, direction, expected) in [
        ("start", "row", [0., 30.]),
        ("center", "row", [24., 54.]),
        ("end", "row", [48., 78.]),
        ("space-between", "row", [0., 78.]),
        ("space-around", "row", [12., 66.]),
        ("space-evenly", "row", [16., 62.]),
        ("start", "row-reverse", [30., 0.]),
        ("flex-start", "row-reverse", [78., 48.]),
        ("end", "row-reverse", [78., 48.]),
        ("flex-end", "row-reverse", [30., 0.]),
    ] {
        ao4_layout(
            vec![
                ("width", "98px"),
                ("column-gap", "10px"),
                ("justify-content", justify),
                ("flex-direction", direction),
            ],
            (3..5)
                .map(|id| element(id, "div", vec![("width", "20px")], vec![]))
                .collect(),
            |_, container| {
                assert_eq!(
                    item_geometry(container)
                        .into_iter()
                        .map(|geometry| geometry[0])
                        .collect::<Vec<_>>(),
                    expected,
                    "{justify} {direction}"
                )
            },
        );
    }

    for (justify, expected) in [
        ("safe center", 0.),
        ("unsafe center", -10.),
        ("space-around", 0.),
    ] {
        ao4_layout(
            vec![("width", "20px"), ("justify-content", justify)],
            vec![element(
                3,
                "div",
                vec![("flex", "none"), ("width", "40px")],
                vec![],
            )],
            |_, container| assert_eq!(item_geometry(container)[0][0], expected, "{justify}"),
        );
    }
}

#[test]
fn ao4_aligns_items_with_margins_and_self_override() {
    for (align, height, y, used) in [
        ("flex-start", "20px", 5., 20.),
        ("center", "20px", 37.5, 20.),
        ("flex-end", "20px", 70., 20.),
        ("stretch", "auto", 5., 85.),
        ("stretch", "20px", 5., 20.),
    ] {
        ao4_layout(
            vec![
                ("width", "100px"),
                ("height", "100px"),
                ("align-items", align),
            ],
            vec![
                element(
                    3,
                    "div",
                    vec![
                        ("width", "20px"),
                        ("height", height),
                        ("margin-top", "5px"),
                        ("margin-bottom", "10px"),
                    ],
                    vec![],
                ),
                element(
                    4,
                    "div",
                    vec![("width", "20px"), ("height", "20px"), ("align-self", "end")],
                    vec![],
                ),
            ],
            |_, container| {
                assert_eq!(
                    item_geometry(container),
                    [[0., y, 20., used], [20., 80., 20., 20.]],
                    "{align}"
                )
            },
        );
    }
}

#[test]
fn ao4_wrap_reverse_keeps_line_order_and_packs_with_axis_specific_gaps() {
    ao4_layout(
        vec![
            ("width", "100px"),
            ("height", "100px"),
            ("flex-flow", "row-reverse wrap-reverse"),
            ("gap", "8px 10px"),
            ("align-content", "space-between"),
        ],
        vec![
            element(
                3,
                "div",
                vec![("flex", "none"), ("width", "45px"), ("height", "20px")],
                vec![],
            ),
            element(4, "div", vec![("flex", "none"), ("width", "45px")], vec![]),
            element(
                5,
                "div",
                vec![("flex", "none"), ("width", "50px"), ("height", "30px")],
                vec![],
            ),
        ],
        |output, container| {
            assert_eq!(
                item_geometry(container),
                [
                    [55., 80., 45., 20.],
                    [0., 80., 45., 20.],
                    [50., 0., 50., 30.]
                ]
            );
            let snapshot = output.to_flex_debug_snapshot();
            assert!(snapshot.contains("line[0]: items=0..2"));
            assert!(snapshot.contains("line[1]: items=2..3"));
            let retained = RetainedLayoutArtifact::from_layout_output(
                RetainedLayoutKeySeed {
                    identity_domain: 1,
                    layout_input_generation: 1,
                    layout_style_generation: 1,
                    text_measurement_generation: 0,
                    replaced_metadata_generation: 0,
                }
                .for_viewport_width(500.0),
                output,
            );
            let equivalent_style = output.root().node;
            let reused = retained.materialize(equivalent_style).unwrap();
            assert_eq!(reused.to_flex_debug_snapshot(), snapshot);
        },
    );
}

#[test]
fn ao4_stretches_wrapping_lines_and_respects_single_line_align_content_rules() {
    for (wrap, align, height, expected) in [
        (
            "nowrap",
            "center",
            30.,
            [[0., 0., 50., 30.], [50., 0., 50., 10.]],
        ),
        (
            "wrap",
            "center",
            30.,
            [[0., 10., 50., 10.], [50., 10., 50., 10.]],
        ),
        (
            "wrap",
            "stretch",
            60.,
            [[0., 0., 60., 25.], [0., 25., 60., 10.]],
        ),
    ] {
        let width = if height == 60. { "60px" } else { "50px" };
        let height = if height == 60. { "60px" } else { "30px" };
        ao4_layout(
            vec![
                ("width", "100px"),
                ("height", height),
                ("flex-wrap", wrap),
                ("align-content", align),
            ],
            vec![
                element(3, "div", vec![("width", width)], vec![]),
                element(4, "div", vec![("width", width), ("height", "10px")], vec![]),
            ],
            |_, container| assert_eq!(item_geometry(container), expected, "{wrap} {align}"),
        );
    }
}

#[test]
fn ao4_column_uses_block_basis_and_measures_content_when_percent_is_indefinite() {
    ao4_layout(
        vec![
            ("width", "24px"),
            ("flex-direction", "column-reverse"),
            ("row-gap", "5px"),
        ],
        vec![
            element(
                3,
                "div",
                vec![("flex", "0 1 50%"), ("height", "90px")],
                vec![text(6, "aa bb")],
            ),
            element(
                4,
                "div",
                vec![("flex", "0 1 content"), ("height", "90px")],
                vec![text(7, "cc")],
            ),
        ],
        |output, container| {
            assert_eq!(
                container.rect.height,
                93.,
                "{}",
                output.to_flex_debug_snapshot()
            );
            assert_eq!(
                item_geometry(container),
                [[0., 37., 24., 56.], [0., 0., 24., 32.]]
            );
        },
    );

    ao4_layout(
        vec![
            ("width", "50px"),
            ("height", "100px"),
            ("flex-direction", "column"),
            ("gap", "10%"),
        ],
        vec![
            element(3, "div", vec![("flex", "1 1 25%")], vec![]),
            element(
                4,
                "div",
                vec![("flex", "0 1 auto"), ("height", "25%"), ("width", "20px")],
                vec![],
            ),
        ],
        |_, container| {
            assert_eq!(
                item_geometry(container),
                [[0., 0., 50., 65.], [0., 75., 20., 25.]]
            )
        },
    );
}

#[test]
fn ao4_intrinsic_text_basis_and_inline_flex_column_cross_contribution() {
    ao4_layout(
        vec![("width", "150px"), ("column-gap", "4px")],
        vec![
            element(
                3,
                "div",
                vec![("width", "90px"), ("flex-basis", "content")],
                vec![text(6, "abc")],
            ),
            element(
                4,
                "div",
                vec![("flex-basis", "min-content")],
                vec![text(7, "ab c")],
            ),
            element(
                5,
                "div",
                vec![
                    ("display", "inline-flex"),
                    ("flex-direction", "column"),
                    ("align-items", "start"),
                ],
                vec![
                    element(8, "div", vec![], vec![text(10, "abcdef")]),
                    element(9, "div", vec![], vec![text(11, "ab")]),
                ],
            ),
        ],
        |_, container| {
            let items = item_geometry(container);
            assert_eq!([items[0][2], items[1][2], items[2][2]], [30., 20., 60.]);
            assert_eq!([items[0][0], items[1][0], items[2][0]], [0., 34., 58.]);
        },
    );
}
