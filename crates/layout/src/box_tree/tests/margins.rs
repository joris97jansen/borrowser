use crate::{LayoutPhaseInput, RetainedLayoutArtifact, RetainedLayoutKeySeed, layout_document};

use super::support::{TestMeasurer, doc, element, text};

#[test]
fn al5_nested_parent_edges_join_the_sibling_groups_with_both_signs() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![],
        vec![
            element(
                3,
                "div",
                vec![("height", "10px"), ("margin-bottom", "24px")],
                vec![],
            ),
            element(
                4,
                "section",
                vec![("margin-top", "12px"), ("margin-bottom", "5px")],
                vec![element(
                    5,
                    "div",
                    vec![("margin-top", "30px"), ("margin-bottom", "40px")],
                    vec![element(
                        6,
                        "div",
                        vec![
                            ("height", "11px"),
                            ("margin-top", "-18px"),
                            ("margin-bottom", "-14px"),
                        ],
                        vec![],
                    )],
                )],
            ),
            element(
                7,
                "div",
                vec![("height", "7px"), ("margin-top", "29px")],
                vec![],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = || layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let output = layout();
    let children = &output.root().children[0].children;
    let parent = &children[1];
    let child = &parent.children[0];
    let leaf = &child.children[0];
    for node in [parent, child, leaf] {
        assert_eq!((node.rect.y, node.rect.height), (22.0, 11.0));
    }
    assert_eq!(children[2].rect.y, 59.0);
    assert_eq!(output.document_rect().height, 66.0);

    let debug = output.to_advanced_flow_debug_snapshot();
    assert!(debug.contains("case=parent-block-start-with-first-in-flow-child value=12.00px positive=30.00px negative=-18.00px"));
    assert!(debug.contains("case=parent-block-end-with-last-in-flow-child value=26.00px positive=40.00px negative=-14.00px"));
    assert!(debug.contains("case=adjacent-block-siblings previous=26.00px next=29.00px collapsed=(value=26.00px positive=40.00px negative=-14.00px)"));
    assert_eq!(layout().to_advanced_flow_debug_snapshot(), debug);

    let key = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    }
    .for_viewport_width(100.0);
    let retained = RetainedLayoutArtifact::from_layout_output(key, &output);
    assert_eq!(
        retained
            .materialize(&styled)
            .unwrap()
            .to_advanced_flow_debug_snapshot(),
        debug
    );
}

#[test]
fn al5_empty_siblings_extend_one_pending_group_without_advancing_it() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![],
        vec![
            element(
                3,
                "div",
                vec![("height", "10px"), ("margin-bottom", "12px")],
                vec![],
            ),
            element(
                4,
                "div",
                vec![
                    ("height", "0px"),
                    ("margin-top", "8px"),
                    ("margin-bottom", "30px"),
                    ("padding-left", "2px"),
                ],
                vec![],
            ),
            element(
                5,
                "div",
                vec![("margin-top", "-20px"), ("margin-bottom", "-7px")],
                vec![],
            ),
            element(
                6,
                "div",
                vec![("height", "5px"), ("margin-top", "26px")],
                vec![],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let children = &output.root().children[0].children;
    assert_eq!((children[1].rect.y, children[1].rect.height), (22.0, 0.0));
    assert_eq!((children[2].rect.y, children[2].rect.height), (20.0, 0.0));
    assert_eq!(children[3].rect.y, 20.0);
    assert_eq!(output.document_rect().height, 25.0);
    let debug = output.to_advanced_flow_debug_snapshot();
    assert!(
        debug.contains(
            "case=empty-block-self-collapse value=30.00px positive=30.00px negative=0.00px"
        )
    );
    assert!(debug.contains("case=adjacent-block-siblings previous=10.00px next=26.00px collapsed=(value=10.00px positive=30.00px negative=-20.00px)"));
}

#[test]
fn al5_leading_and_trailing_empty_children_escape_at_the_correct_edges() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![],
        vec![
            element(
                3,
                "section",
                vec![("margin-top", "12px"), ("margin-bottom", "4px")],
                vec![
                    element(4, "div", vec![("margin-bottom", "20px")], vec![]),
                    element(
                        5,
                        "div",
                        vec![
                            ("height", "10px"),
                            ("margin-top", "30px"),
                            ("margin-bottom", "11px"),
                        ],
                        vec![],
                    ),
                    element(
                        6,
                        "div",
                        vec![("margin-top", "7px"), ("margin-bottom", "-15px")],
                        vec![],
                    ),
                ],
            ),
            element(
                7,
                "section",
                vec![("margin-top", "8px"), ("margin-bottom", "10px")],
                vec![element(
                    8,
                    "div",
                    vec![("margin-top", "26px"), ("margin-bottom", "-7px")],
                    vec![],
                )],
            ),
            element(
                9,
                "div",
                vec![("height", "6px"), ("margin-top", "24px")],
                vec![],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let children = &output.root().children[0].children;
    let parent = &children[0];
    assert_eq!((parent.rect.y, parent.rect.height), (30.0, 10.0));
    assert_eq!(parent.children[0].rect.y, 30.0);
    assert_eq!(parent.children[1].rect.y, 30.0);
    assert_eq!(parent.children[2].rect.y, 51.0);
    let empty_parent = &children[1];
    assert_eq!((empty_parent.rect.y, empty_parent.rect.height), (51.0, 0.0));
    assert_eq!(empty_parent.children[0].rect.y, 51.0);
    assert_eq!(children[2].rect.y, 51.0);
}

#[test]
fn al5_vertical_padding_and_borders_stop_only_the_edges_they_separate() {
    for (edges, parent_y, child_y, parent_height, document_height) in [
        (vec![("padding-top", "3px")], 10.0, 33.0, 33.0, 73.0),
        (
            vec![("border-top-width", "3px"), ("border-top-style", "solid")],
            10.0,
            33.0,
            33.0,
            73.0,
        ),
        (vec![("padding-bottom", "2px")], 20.0, 20.0, 42.0, 67.0),
        (
            vec![
                ("border-bottom-width", "2px"),
                ("border-bottom-style", "solid"),
            ],
            20.0,
            20.0,
            42.0,
            67.0,
        ),
    ] {
        let dom = doc(vec![element(
            2,
            "main",
            vec![],
            vec![element(
                3,
                "section",
                [
                    edges,
                    vec![("margin-top", "10px"), ("margin-bottom", "5px")],
                ]
                .concat(),
                vec![element(
                    4,
                    "div",
                    vec![
                        ("height", "10px"),
                        ("margin-top", "20px"),
                        ("margin-bottom", "30px"),
                    ],
                    vec![],
                )],
            )],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        let parent = &output.root().children[0].children[0];
        assert_eq!(
            (parent.rect.y, parent.rect.height),
            (parent_y, parent_height)
        );
        assert_eq!(parent.children[0].rect.y, child_y);
        assert_eq!(output.document_rect().height, document_height);
    }
}

#[test]
fn al5_flex_item_keeps_its_in_flow_child_margins_inside() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![],
        vec![element(
            3,
            "div",
            vec![("display", "flex")],
            vec![element(
                4,
                "section",
                vec![
                    ("width", "20px"),
                    ("margin-top", "7px"),
                    ("margin-bottom", "8px"),
                ],
                vec![element(
                    5,
                    "div",
                    vec![
                        ("height", "10px"),
                        ("margin-top", "12px"),
                        ("margin-bottom", "15px"),
                    ],
                    vec![],
                )],
            )],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let flex = &output.root().children[0].children[0];
    let item = &flex.children[0];
    assert_eq!(flex.rect.height, 52.0);
    assert_eq!((item.rect.y, item.rect.height), (7.0, 37.0));
    assert_eq!(item.children[0].rect.y, 19.0);
}

#[test]
fn al5_root_and_overflow_contexts_keep_child_margins_inside() {
    for (overflow, offset, height, next) in [
        ("hidden", 25.0, 57.0, 81.0),
        ("auto", 25.0, 57.0, 81.0),
        ("scroll", 25.0, 57.0, 81.0),
        ("clip", 0.0, 10.0, 57.0),
    ] {
        let dom = doc(vec![element(
            2,
            "main",
            vec![("margin-top", "3px")],
            vec![
                element(
                    3,
                    "section",
                    vec![
                        ("overflow", overflow),
                        ("margin-top", "10px"),
                        ("margin-bottom", "6px"),
                    ],
                    vec![element(
                        4,
                        "div",
                        vec![
                            ("height", "10px"),
                            ("margin-top", "25px"),
                            ("margin-bottom", "22px"),
                        ],
                        vec![],
                    )],
                ),
                element(
                    5,
                    "div",
                    vec![("height", "10px"), ("margin-top", "14px")],
                    vec![],
                ),
            ],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        let root = &output.root().children[0];
        let parent = &root.children[0];
        let expected_y = if overflow == "clip" { 28.0 } else { 13.0 };
        assert_eq!(root.rect.y, 3.0);
        assert_eq!(
            (parent.rect.y, parent.rect.height),
            (expected_y, height),
            "{overflow}"
        );
        assert_eq!(parent.children[0].rect.y, expected_y + offset, "{overflow}");
        assert_eq!(root.children[1].rect.y, next + 3.0, "{overflow}");
        assert_eq!(parent.overflow_clip().unwrap().rect(), parent.rect);
    }
}

#[test]
fn al5_inline_content_and_a_zero_height_replaced_box_separate_groups() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![],
        vec![
            element(
                3,
                "div",
                vec![("height", "10px"), ("margin-bottom", "16px")],
                vec![],
            ),
            text(4, "A line between the blocks"),
            element(
                5,
                "img",
                vec![
                    ("display", "block"),
                    ("width", "20px"),
                    ("height", "0px"),
                    ("margin-top", "20px"),
                    ("margin-bottom", "21px"),
                ],
                vec![],
            ),
            element(
                6,
                "div",
                vec![("height", "10px"), ("margin-top", "13px")],
                vec![],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 300.0, &TestMeasurer, None));
    let children = &output.root().children[0].children;
    let line = &children[1];
    let image = &children[2];
    assert!(line.is_anonymous());
    assert_eq!(line.rect.y, 26.0);
    assert!(line.rect.height > 0.0);
    assert_eq!(image.rect.y, 46.0 + line.rect.height);
    assert_eq!(image.rect.height, 0.0);
    assert_eq!(children[3].rect.y, image.rect.y + 21.0);
}

#[test]
fn al5_specified_height_stops_end_collapse_and_positioned_children_do_not_intervene() {
    for (height, parent_height, sibling_y) in [("40px", 40.0, 65.0), ("50%", 32.0, 57.0)] {
        let dom = doc(vec![element(
            2,
            "main",
            vec![],
            vec![
                element(
                    3,
                    "section",
                    vec![("height", height), ("margin-bottom", "5px")],
                    vec![
                        element(
                            4,
                            "div",
                            vec![("position", "absolute"), ("margin-top", "90px")],
                            vec![],
                        ),
                        element(
                            5,
                            "div",
                            vec![
                                ("height", "10px"),
                                ("margin-top", "18px"),
                                ("margin-bottom", "22px"),
                            ],
                            vec![],
                        ),
                    ],
                ),
                element(
                    6,
                    "div",
                    vec![("height", "10px"), ("margin-top", "7px")],
                    vec![],
                ),
            ],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        let children = &output.root().children[0].children;
        let parent = &children[0];
        assert_eq!((parent.rect.y, parent.rect.height), (18.0, parent_height));
        assert_eq!(parent.children[0].border_box().unwrap().y, 108.0);
        assert_eq!(parent.children[1].rect.y, 18.0);
        assert_eq!(children[1].rect.y, sibling_y);
    }
}
