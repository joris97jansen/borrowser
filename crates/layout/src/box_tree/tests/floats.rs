use super::support::*;
use crate::inline::layout_inline_paint_fragments;
use crate::{
    FloatSide, FlowParticipation, LayoutBox, LayoutPhaseInput, Rectangle,
    ReplacedElementInfoProvider, RetainedLayoutArtifact, RetainedLayoutKeySeed, layout_document,
};
use html::internal::Id;

fn host(children: Vec<html::Node>) -> html::Node {
    element(
        2,
        "div",
        vec![("width", "100px"), ("font-size", "10px")],
        children,
    )
}

fn float(id: u32, side: &str, width: &str, height: &str) -> html::Node {
    element(
        id,
        "span",
        vec![("float", side), ("width", width), ("height", height)],
        vec![],
    )
}

fn find<'a, 's, 'd>(root: &'a LayoutBox<'s, 'd>, id: u32) -> &'a LayoutBox<'s, 'd> {
    find_layout_by_direct_node_id(root, Id(id)).expect("fixture box")
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
    Rectangle {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn an8_block_clear_selects_earlier_float_sides_before_laying_out_lines() {
    for (clear, y, available) in [
        ("none", 0.0, Some(rect(40.0, 4.0, 25.0, 12.0))),
        ("left", 30.0, Some(rect(0.0, 34.0, 65.0, 12.0))),
        ("right", 55.0, None),
        ("both", 55.0, None),
    ] {
        let dom = doc(vec![host(vec![
            element(
                3,
                "div",
                vec![
                    ("float", "left"),
                    ("width", "30px"),
                    ("height", "25px"),
                    ("margin-bottom", "5px"),
                ],
                vec![],
            ),
            float(4, "left", "10px", "10px"),
            float(5, "right", "35px", "55px"),
            element(6, "div", vec![("clear", clear)], vec![text(7, "one")]),
            float(8, "left", "20px", "100px"),
        ])]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        let retained = RetainedLayoutArtifact::from_layout_output(
            RetainedLayoutKeySeed {
                identity_domain: 1,
                layout_input_generation: 1,
                layout_style_generation: 1,
                text_measurement_generation: 0,
                replaced_metadata_generation: 0,
            }
            .for_viewport_width(100.0),
            &output,
        );
        let materialized = retained.materialize(&styled).unwrap();
        let snapshot = output.to_advanced_flow_debug_snapshot();
        assert_eq!(snapshot, materialized.to_advanced_flow_debug_snapshot());
        if clear == "none" {
            assert!(!snapshot.contains("clearance="));
        } else {
            assert!(snapshot.contains(&format!(
                "clearance=(clear={clear} decision=applied amount={y:.2}px)"
            )));
        }
        for layout in [&output, &materialized] {
            let block = find(layout.root(), 6);
            assert_eq!(block.flow_border_box(), Some(rect(0.0, y, 100.0, 20.0)));
            let lines = layout_inline_paint_fragments(&TestMeasurer, block);
            assert_eq!(lines[0].float_available, available, "{clear}");
        }
    }
}

#[test]
fn an8_signed_clearance_breaks_sibling_collapse_only_when_needed() {
    for (margin_top, border_y, amount) in [
        ("8px", 45.0, Some(7.0)),
        ("15px", 45.0, Some(0.0)),
        ("30px", 45.0, Some(-15.0)),
        ("35px", 45.0, None),
        ("40px", 50.0, None),
    ] {
        let dom = doc(vec![host(vec![
            element(
                3,
                "div",
                vec![("height", "10px"), ("margin-bottom", "20px")],
                vec![],
            ),
            float(4, "left", "30px", "15px"),
            element(
                5,
                "div",
                vec![
                    ("clear", "left"),
                    ("margin-top", margin_top),
                    ("height", "5px"),
                    ("margin-bottom", "10px"),
                ],
                vec![],
            ),
            element(
                6,
                "div",
                vec![("height", "1px"), ("margin-top", "15px")],
                vec![],
            ),
        ])]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        let block = find(output.root(), 5);
        assert_eq!(block.rect.y, border_y);
        assert_eq!(find(output.root(), 6).rect.y, border_y + 20.0);
        assert_eq!(
            block
                .block_flow_placement()
                .unwrap()
                .margin_collapse()
                .is_none(),
            amount.is_some()
        );
        let expected = amount.map_or_else(
            || "decision=not-needed amount=0.00px".to_owned(),
            |amount| format!("decision=applied amount={amount:.2}px"),
        );
        assert!(output.to_advanced_flow_debug_snapshot().contains(&expected));
    }
}

#[test]
fn an8_empty_clearer_extends_its_parent_and_collapses_forward() {
    let dom = doc(vec![host(vec![
        element(
            3,
            "section",
            vec![],
            vec![
                float(4, "left", "30px", "40px"),
                element(
                    5,
                    "div",
                    vec![
                        ("clear", "both"),
                        ("margin-top", "10px"),
                        ("margin-bottom", "20px"),
                    ],
                    vec![],
                ),
            ],
        ),
        element(6, "div", vec![("height", "5px")], vec![]),
        element(
            7,
            "section",
            vec![],
            vec![
                float(8, "left", "30px", "40px"),
                element(
                    9,
                    "div",
                    vec![
                        ("clear", "both"),
                        ("margin-top", "10px"),
                        ("margin-bottom", "20px"),
                    ],
                    vec![],
                ),
                element(
                    10,
                    "div",
                    vec![("height", "5px"), ("margin-top", "25px")],
                    vec![],
                ),
            ],
        ),
    ])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let root = output.root();
    assert_eq!(find(root, 5).rect.y, 40.0);
    assert_eq!(find(root, 3).rect.height, 50.0);
    assert_eq!(find(root, 6).rect.y, 50.0);
    let other_float = find(root, 8).rect.y;
    assert_eq!(find(root, 9).rect.y, other_float + 40.0);
    assert_eq!(find(root, 10).rect.y, other_float + 55.0);
}

#[test]
fn an8_independent_block_avoids_outer_float_and_isolates_inner_clearance() {
    for (width, clear, x, y) in [
        ("30px", "none", 60.0, 0.0),
        ("70px", "none", 0.0, 40.0),
        ("30px", "left", 0.0, 40.0),
    ] {
        let dom = doc(vec![host(vec![
            float(3, "left", "60px", "40px"),
            element(
                4,
                "div",
                vec![
                    ("overflow", "hidden"),
                    ("width", width),
                    ("height", "20px"),
                    ("clear", clear),
                ],
                vec![
                    float(5, "right", "10px", "50px"),
                    element(6, "div", vec![("clear", "left"), ("height", "3px")], vec![]),
                    element(
                        7,
                        "div",
                        vec![("clear", "right"), ("height", "3px")],
                        vec![],
                    ),
                ],
            ),
            element(
                8,
                "div",
                vec![("clear", "right"), ("height", "2px")],
                vec![],
            ),
        ])]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        let root = output.root();
        assert_eq!((find(root, 4).rect.x, find(root, 4).rect.y), (x, y));
        assert_eq!(find(root, 6).rect.y, y);
        assert_eq!(find(root, 7).rect.y, y + 50.0);
        assert_eq!(find(root, 8).rect.y, y + 20.0);
    }
}

#[test]
fn an8_nested_block_shares_earlier_floats_on_the_requested_side() {
    for (clear, parent_y, child_y) in [("left", 5.0, 40.0), ("right", 8.0, 8.0)] {
        let dom = doc(vec![host(vec![
            float(3, "left", "40px", "40px"),
            element(
                4,
                "section",
                vec![("margin-top", "5px")],
                vec![element(
                    5,
                    "div",
                    vec![("margin-top", "8px"), ("clear", clear), ("height", "3px")],
                    vec![],
                )],
            ),
        ])]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        assert_eq!(find(output.root(), 4).rect.y, parent_y);
        assert_eq!(find(output.root(), 5).rect.y, child_y);
    }
}

#[test]
fn an8_clear_on_float_constrains_its_outer_top_and_inline_clear_is_ignored() {
    let dom = doc(vec![host(vec![
        float(3, "right", "30px", "40px"),
        element(
            4,
            "div",
            vec![
                ("float", "left"),
                ("clear", "right"),
                ("width", "20px"),
                ("height", "10px"),
                ("margin-top", "5px"),
            ],
            vec![],
        ),
        element(5, "span", vec![("clear", "both")], vec![text(6, "one")]),
    ])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let root = output.root();
    assert_eq!(find(root, 4).rect.y, 45.0);
    let inline_run = &find(root, 2).children[2];
    let lines = layout_inline_paint_fragments(&TestMeasurer, inline_run);
    assert_eq!(lines[0].float_available, Some(rect(0.0, 4.0, 70.0, 12.0)));
    let snapshot = output.to_advanced_flow_debug_snapshot();
    assert!(snapshot.contains("clearance=(clear=right decision=applied amount=40.00px)"));
    assert!(snapshot.contains("clearance=(clear=both decision=ignored amount=0.00px)"));
}

#[test]
fn an7_float_wraps_lines_inside_a_full_width_following_block() {
    for (side, expected_side, float_x, band_x) in [
        ("left", FloatSide::Left, 0.0, 55.0),
        ("right", FloatSide::Right, 45.0, 0.0),
    ] {
        let dom = doc(vec![host(vec![
            float(3, side, "55px", "22px"),
            element(4, "p", vec![], vec![text(5, "one two six ten red tan")]),
        ])]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        let key = RetainedLayoutKeySeed {
            identity_domain: 1,
            layout_input_generation: 1,
            layout_style_generation: 1,
            text_measurement_generation: 0,
            replaced_metadata_generation: 0,
        }
        .for_viewport_width(100.0);
        let retained = RetainedLayoutArtifact::from_layout_output(key, &output);
        let reused = retained.materialize(&styled).unwrap();
        assert_eq!(
            output.to_advanced_flow_debug_snapshot(),
            reused.to_advanced_flow_debug_snapshot()
        );
        let snapshot = output.to_inline_lines_debug_snapshot(&TestMeasurer);
        assert_eq!(
            snapshot,
            reused.to_inline_lines_debug_snapshot(&TestMeasurer)
        );
        assert!(snapshot.contains(&format!("available=(x={band_x:.2} y=4.00 w=45.00 h=12.00)")));
        assert!(
            output
                .to_advanced_flow_debug_snapshot()
                .contains("float-band=(x=0.00 y=0.00 w=100.00 h=22.00)")
        );

        for layout in [&output, &reused] {
            let floated = find(layout.root(), 3);
            let paragraph = find(layout.root(), 4);
            assert_eq!(
                floated.flow_participation(),
                FlowParticipation::Float(expected_side)
            );
            assert_eq!(
                floated.flow_border_box(),
                Some(rect(float_x, 0.0, 55.0, 22.0))
            );
            assert!(floated.has_float_placement());
            assert!(floated.block_flow_placement().is_none());
            assert!(layout.out_of_flow_participants().is_empty());
            assert_eq!(
                paragraph.flow_border_box(),
                Some(rect(0.0, 0.0, 100.0, 44.0))
            );
            let lines = layout_inline_paint_fragments(&TestMeasurer, paragraph);
            let bands: Vec<_> = lines
                .iter()
                .map(|line| line.float_available.unwrap())
                .collect();
            assert_eq!(
                bands,
                [
                    rect(band_x, 4.0, 45.0, 12.0),
                    rect(band_x, 16.0, 45.0, 12.0),
                    rect(0.0, 28.0, 100.0, 12.0),
                ]
            );
            assert_eq!(lines[0].rect.x, band_x + 4.0);
            assert_eq!(lines[0].rect.width, 35.0);
        }
    }
}

#[test]
fn an7_float_uses_margins_and_advances_to_the_first_usable_band() {
    let dom = doc(vec![host(vec![
        element(
            3,
            "div",
            vec![
                ("float", "left"),
                ("width", "40px"),
                ("height", "30px"),
                ("margin-top", "2px"),
                ("margin-right", "6px"),
                ("margin-bottom", "3px"),
                ("margin-left", "4px"),
            ],
            vec![],
        ),
        float(4, "right", "40px", "50px"),
        float(5, "left", "20px", "10px"),
        float(6, "right", "15px", "10px"),
        element(
            7,
            "div",
            vec![
                ("width", "38px"),
                ("height", "15px"),
                ("overflow", "hidden"),
            ],
            vec![],
        ),
        element(8, "div", vec![("float", "none"), ("height", "3px")], vec![]),
    ])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    for (id, expected) in [
        (3, rect(4.0, 2.0, 40.0, 30.0)),
        (4, rect(60.0, 0.0, 40.0, 50.0)),
        (5, rect(0.0, 35.0, 20.0, 10.0)),
        (6, rect(45.0, 35.0, 15.0, 10.0)),
        (7, rect(0.0, 45.0, 38.0, 15.0)),
        (8, rect(0.0, 60.0, 100.0, 3.0)),
    ] {
        assert_eq!(
            find(output.root(), id).flow_border_box(),
            Some(expected),
            "node {id}"
        );
    }
    assert_eq!(
        find(output.root(), 8).flow_participation(),
        FlowParticipation::InFlow
    );
}

#[test]
fn an7_oversized_float_overflows_away_from_its_edge_and_lines_resume_below() {
    for (side, x) in [("left", 0.0), ("right", -30.0)] {
        let dom = doc(vec![host(vec![
            float(3, side, "130px", "31px"),
            text(4, "a"),
        ])]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        let owner = find(output.root(), 2);
        let wrapper = &owner.children[1];
        assert!(wrapper.is_anonymous());
        assert_eq!(
            owner.children[0].flow_border_box(),
            Some(rect(x, 0.0, 130.0, 31.0))
        );
        assert_eq!(
            layout_inline_paint_fragments(&TestMeasurer, wrapper)[0].rect,
            rect(4.0, 31.0, 5.0, 12.0)
        );
    }
}

#[test]
fn an7_nested_float_is_enclosed_by_its_own_context_and_anonymous_runs_keep_order() {
    let dom = doc(vec![host(vec![
        text(3, "before"),
        element(
            4,
            "section",
            vec![("float", "left"), ("width", "60px")],
            vec![float(5, "right", "20px", "29px"), text(6, "x")],
        ),
        text(7, "after"),
        element(8, "div", vec![("height", "5px")], vec![]),
    ])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let owner = find(output.root(), 2);
    let [before, outer, after, following] = owner.children.as_slice() else {
        panic!("expected two anonymous runs, a float, and a block");
    };
    let inner = find(output.root(), 5);
    assert!(before.is_anonymous() && after.is_anonymous());
    assert_eq!(outer.flow_border_box(), Some(rect(0.0, 20.0, 60.0, 29.0)));
    assert_eq!(inner.flow_border_box(), Some(rect(40.0, 20.0, 20.0, 29.0)));
    assert_eq!(
        inner.formatting_context().map(|context| context.box_id()),
        Some(outer.box_id())
    );
    assert_eq!(after.formatting_context(), outer.formatting_context());
    let lines = layout_inline_paint_fragments(&TestMeasurer, after);
    assert_eq!(lines[0].float_available, Some(rect(60.0, 24.0, 40.0, 12.0)));
    assert_eq!(following.rect.y, 40.0);
}

#[test]
fn an7_float_from_ordinary_nested_block_reaches_following_sibling() {
    let dom = doc(vec![host(vec![
        element(
            3,
            "div",
            vec![("width", "80px")],
            vec![float(4, "right", "30px", "25px")],
        ),
        element(5, "div", vec![], vec![text(6, "one two")]),
    ])]);
    let styled = css::build_style_tree(&dom, None);
    let layout = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    assert_eq!(find(layout.root(), 3).rect.height, 0.0);
    assert_eq!(
        find(layout.root(), 4).flow_border_box(),
        Some(rect(50.0, 0.0, 30.0, 25.0))
    );
    let lines = layout_inline_paint_fragments(&TestMeasurer, find(layout.root(), 5));
    assert_eq!(lines[0].float_available, Some(rect(0.0, 4.0, 50.0, 12.0)));
}

#[test]
fn an7_floated_image_uses_intrinsic_metadata() {
    struct Images;
    impl ReplacedElementInfoProvider for Images {
        fn resolve_image_source(&self, _: Id, source: &str) -> Option<String> {
            Some(source.to_owned())
        }
        fn intrinsic_for_img(
            &self,
            owner: Id,
        ) -> Option<crate::replaced::intrinsic::IntrinsicSize> {
            (owner == Id(3)).then_some(crate::replaced::intrinsic::IntrinsicSize::raster([40, 24]))
        }
    }
    let dom = doc(vec![host(vec![
        element_with_attributes(
            3,
            html::ElementNamespace::Html,
            "img",
            vec![("src", "https://example.test/float.png")],
            vec![("float", "right")],
            vec![],
        ),
        text(4, "a"),
    ])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(
        &styled,
        100.0,
        &TestMeasurer,
        Some(&Images),
    ));
    let image = find(output.root(), 3);
    assert!(image.is_image() && image.has_float_placement());
    assert_eq!(image.flow_border_box(), Some(rect(60.0, 0.0, 40.0, 24.0)));
    assert_eq!(
        image.inline_formatting_participation(),
        crate::InlineFormattingParticipation::None
    );
}

#[test]
fn an7_float_shrink_to_fit_and_positioning_precedence() {
    let dom = doc(vec![host(vec![
        element(3, "span", vec![("float", "left")], vec![text(4, "four")]),
        element(
            5,
            "div",
            vec![
                ("position", "absolute"),
                ("float", "right"),
                ("height", "10px"),
            ],
            vec![],
        ),
        element(
            6,
            "div",
            vec![("display", "flex")],
            vec![element(
                7,
                "span",
                vec![("float", "right")],
                vec![text(8, "one")],
            )],
        ),
    ])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let float = find(output.root(), 3);
    assert_eq!(float.rect.width, 20.0);
    assert!(find(output.root(), 5).has_absolute_placement());
    let flex_item = find(output.root(), 7);
    assert_eq!(
        flex_item.flex_formatting_participation(),
        crate::FlexFormattingParticipation::FlexItem
    );
    assert_eq!(flex_item.flow_participation(), FlowParticipation::InFlow);
}

#[test]
fn an7_float_relative_offsets_leave_the_flow_exclusion_in_place() {
    let dom = doc(vec![host(vec![
        element(
            3,
            "div",
            vec![
                ("float", "left"),
                ("width", "45px"),
                ("height", "30px"),
                ("position", "relative"),
                ("left", "10px"),
                ("top", "4px"),
            ],
            vec![],
        ),
        element(
            4,
            "div",
            vec![("overflow", "hidden"), ("width", "50%"), ("height", "10px")],
            vec![],
        ),
        text(5, "abcd"),
    ])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let floated = find(output.root(), 3);
    assert_eq!(floated.flow_border_box(), Some(rect(0.0, 0.0, 45.0, 30.0)));
    assert_eq!(floated.border_box(), Some(rect(10.0, 4.0, 45.0, 30.0)));
    assert_eq!(
        find(output.root(), 4).flow_border_box(),
        Some(rect(45.0, 0.0, 50.0, 10.0))
    );
    let owner = find(output.root(), 2);
    let lines = layout_inline_paint_fragments(&TestMeasurer, &owner.children[2]);
    assert_eq!(lines[0].float_available, Some(rect(45.0, 14.0, 55.0, 12.0)));
}

#[test]
fn an7_float_avoidance_checks_overflow_beyond_the_containing_block() {
    for (earlier_side, later_side, left_margin, x) in [
        ("right", "left", "0px", 0.0),
        ("left", "right", "50px", 20.0),
    ] {
        let dom = doc(vec![host(vec![
            float(3, earlier_side, "40px", "25px"),
            element(
                4,
                "div",
                vec![("width", "50px"), ("margin-left", left_margin)],
                vec![float(5, later_side, "80px", "10px")],
            ),
        ])]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        assert_eq!(
            find(output.root(), 5).flow_border_box(),
            Some(rect(x, 25.0, 80.0, 10.0))
        );
    }

    let dom = doc(vec![host(vec![
        float(3, "right", "40px", "25px"),
        element(
            4,
            "div",
            vec![("width", "50px")],
            vec![element(
                5,
                "div",
                vec![
                    ("overflow", "hidden"),
                    ("width", "80px"),
                    ("height", "10px"),
                ],
                vec![],
            )],
        ),
    ])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    assert_eq!(
        find(output.root(), 5).flow_border_box(),
        Some(rect(0.0, 25.0, 80.0, 10.0))
    );
}

#[test]
fn an7_float_exclusions_share_storage_and_replay_only_earlier_floats() {
    let dom = doc(vec![host(vec![
        float(3, "left", "25px", "50px"),
        element(4, "p", vec![], vec![text(5, "one two")]),
        float(6, "right", "40px", "30px"),
        element(7, "p", vec![], vec![text(8, "one two")]),
    ])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let key = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    }
    .for_viewport_width(100.0);
    let reused = RetainedLayoutArtifact::from_layout_output(key, &output)
        .materialize(&styled)
        .unwrap();
    let first = find(output.root(), 4);
    let first_areas = first.line_floats.as_ref().unwrap();
    for layout in [&output, &reused] {
        let before = find(layout.root(), 4);
        let after = find(layout.root(), 7);
        for block in [before, after] {
            assert!(first_areas.shares_storage_with(block.line_floats.as_ref().unwrap()));
        }
        let before = layout_inline_paint_fragments(&TestMeasurer, before);
        let after = layout_inline_paint_fragments(&TestMeasurer, after);
        assert_eq!(before[0].float_available, Some(rect(25.0, 4.0, 75.0, 12.0)));
        assert_eq!(after[0].float_available, Some(rect(25.0, 24.0, 35.0, 12.0)));
        assert_eq!((before.len(), after.len()), (1, 2));
    }
}

#[test]
fn am7_emergency_breaks_use_the_line_width_available_next_to_a_float() {
    let dom = doc(vec![host(vec![
        float(3, "left", "82px", "50px"),
        element(
            4,
            "p",
            vec![("overflow-wrap", "anywhere")],
            vec![text(5, "abcdef")],
        ),
    ])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let block = find(output.root(), 4);
    let lines = layout_inline_paint_fragments(&TestMeasurer, block);
    assert_eq!(lines.len(), 3);
    for line in &lines {
        assert_eq!(line.float_available.unwrap().width, 18.0);
        assert_eq!(line.rect.width, 10.0);
    }
}

#[test]
fn am8_center_alignment_uses_the_float_band_on_each_line() {
    let dom = doc(vec![host(vec![
        float(3, "left", "55px", "18px"),
        element(
            4,
            "p",
            vec![("text-align", "center"), ("white-space", "pre")],
            vec![text(5, "one\ntwo\nthree")],
        ),
    ])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let lines = layout_inline_paint_fragments(&TestMeasurer, find(output.root(), 4));
    let [first, second, third] = lines.as_slice() else {
        panic!("expected three lines")
    };
    assert_eq!(first.float_available, Some(rect(55.0, 4.0, 45.0, 12.0)));
    assert_eq!(second.float_available, Some(rect(55.0, 16.0, 45.0, 12.0)));
    assert_eq!(third.float_available, Some(rect(0.0, 28.0, 100.0, 12.0)));
    assert_eq!(
        [first.rect.x, second.rect.x, third.rect.x],
        [70.0, 70.0, 37.5]
    );
}
