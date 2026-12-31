use super::super::*;
use super::support::*;
use crate::{
    FlowMargins, FlowParticipation, OutOfFlowKind, OverflowKeyword, OverflowPolicy,
    PositionedContainingBlockId, PositioningScheme,
};
use html::internal::Id;

#[test]
fn layout_projection_accepts_anonymous_boxes_as_layout_participants() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![
            text(3, "before"),
            element(4, "p", Vec::new(), vec![text(5, "block")]),
            text(6, "after"),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let div = find_layout_by_direct_node_id(&layout, Id(2)).expect("div layout box");

    assert_eq!(div.children.len(), 3);
    assert!(div.children[0].is_anonymous());
    assert_eq!(div.children[0].direct_node_id(), None);
    assert_eq!(div.children[0].node_id(), Id(2));
    assert_eq!(div.children[0].children[0].direct_node_id(), Some(Id(3)));
    assert_eq!(div.children[1].direct_node_id(), Some(Id(4)));
    assert!(div.children[2].is_anonymous());
    assert_eq!(div.children[2].children[0].direct_node_id(), Some(Id(6)));
}

#[test]
fn anonymous_layout_boxes_do_not_inherit_anchor_padding_for_sizing() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("width", "200px"),
            ("padding-left", "10px"),
            ("padding-right", "10px"),
        ],
        vec![
            text(3, "before"),
            element(4, "p", Vec::new(), vec![text(5, "block")]),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let div = find_layout_by_direct_node_id(&layout, Id(2)).expect("div layout box");
    let anonymous = &div.children[0];

    assert!(anonymous.is_anonymous());
    assert_eq!(div.content_x_and_width(), (10.0, 200.0));
    assert_eq!(anonymous.rect.x, 10.0);
    assert_eq!(anonymous.rect.width, 200.0);
    assert_eq!(anonymous.content_x_and_width(), (10.0, 200.0));
}

#[test]
fn layout_resolves_explicit_width_as_content_box_with_padding() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("width", "100px"),
            ("padding-left", "10px"),
            ("padding-right", "15px"),
        ],
        Vec::new(),
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let div = find_layout_by_direct_node_id(&layout, Id(2)).expect("div layout box");

    assert_eq!(div.rect.width, 125.0);
    assert_eq!(div.content_x_and_width(), (10.0, 100.0));
}

#[test]
fn layout_resolves_auto_width_as_available_border_box_after_padding() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![("padding-left", "10px"), ("padding-right", "15px")],
        Vec::new(),
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 200.0, &TestMeasurer, None);
    let div = find_layout_by_direct_node_id(&layout, Id(2)).expect("div layout box");

    assert_eq!(div.rect.width, 200.0);
    assert_eq!(div.content_x_and_width(), (10.0, 175.0));
}

#[test]
fn layout_ignores_outline_for_box_metrics_and_geometry() {
    let without_outline = doc(vec![element(
        2,
        "section",
        vec![
            ("width", "100px"),
            ("height", "20px"),
            ("padding-left", "10px"),
            ("padding-right", "5px"),
            ("border-top-width", "2px"),
            ("border-top-style", "solid"),
            ("border-top-color", "red"),
        ],
        vec![text(3, "Hello")],
    )]);
    let with_outline = doc(vec![element(
        2,
        "section",
        vec![
            ("width", "100px"),
            ("height", "20px"),
            ("padding-left", "10px"),
            ("padding-right", "5px"),
            ("border-top-width", "2px"),
            ("border-top-style", "solid"),
            ("border-top-color", "red"),
            ("outline-width", "8px"),
            ("outline-style", "solid"),
            ("outline-color", "blue"),
        ],
        vec![text(3, "Hello")],
    )]);

    let styled_without = css::build_style_tree(&without_outline, None);
    let styled_with = css::build_style_tree(&with_outline, None);
    let layout_without = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled_without,
        500.0,
        &TestMeasurer,
        None,
    ));
    let layout_with = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled_with,
        500.0,
        &TestMeasurer,
        None,
    ));

    assert_eq!(
        layout_with.to_sizing_debug_snapshot(),
        layout_without.to_sizing_debug_snapshot()
    );

    let section_without =
        find_layout_by_direct_node_id(layout_without.root(), Id(2)).expect("section layout box");
    let section_with =
        find_layout_by_direct_node_id(layout_with.root(), Id(2)).expect("section layout box");

    assert_eq!(section_with.rect, section_without.rect);
    assert_eq!(
        section_with.content_x_and_width(),
        section_without.content_x_and_width()
    );
    assert_eq!(section_with.content_y(), section_without.content_y());
    assert_eq!(
        section_with.content_height(),
        section_without.content_height()
    );
    assert_eq!(section_with.box_metrics(), section_without.box_metrics());
}

#[test]
fn layout_resolves_percentage_width_against_containing_content_box() {
    let dom = doc(vec![element(
        2,
        "section",
        vec![
            ("width", "200px"),
            ("padding-left", "10px"),
            ("padding-right", "10px"),
        ],
        vec![element(
            3,
            "div",
            vec![
                ("width", "50%"),
                ("padding-left", "5px"),
                ("padding-right", "5px"),
            ],
            Vec::new(),
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");
    let div = find_layout_by_direct_node_id(&layout, Id(3)).expect("div layout box");

    assert_eq!(section.content_x_and_width(), (10.0, 200.0));
    assert_eq!(div.rect.width, 110.0);
    assert_eq!(div.content_x_and_width(), (15.0, 100.0));
}

#[test]
fn layout_applies_max_width_to_content_box_before_padding() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("width", "200px"),
            ("max-width", "120px"),
            ("padding-left", "10px"),
            ("padding-right", "10px"),
        ],
        Vec::new(),
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let div = find_layout_by_direct_node_id(&layout, Id(2)).expect("div layout box");

    assert_eq!(div.rect.width, 140.0);
    assert_eq!(div.content_x_and_width(), (10.0, 120.0));
}

#[test]
fn layout_applies_percentage_min_max_width_constraints() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("width", "300px"),
            ("min-width", "25%"),
            ("max-width", "50%"),
            ("padding-left", "10px"),
            ("padding-right", "10px"),
        ],
        Vec::new(),
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 400.0, &TestMeasurer, None);
    let div = find_layout_by_direct_node_id(&layout, Id(2)).expect("div layout box");

    assert_eq!(div.rect.width, 220.0);
    assert_eq!(div.content_x_and_width(), (10.0, 200.0));
}

#[test]
fn layout_applies_min_width_to_content_box_before_padding() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("width", "80px"),
            ("min-width", "120px"),
            ("padding-left", "10px"),
            ("padding-right", "10px"),
        ],
        Vec::new(),
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let div = find_layout_by_direct_node_id(&layout, Id(2)).expect("div layout box");

    assert_eq!(div.rect.width, 140.0);
    assert_eq!(div.content_x_and_width(), (10.0, 120.0));
}

#[test]
fn layout_crossed_min_max_width_resolves_with_minimum_winning() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("width", "150px"),
            ("min-width", "200px"),
            ("max-width", "100px"),
            ("padding-left", "10px"),
            ("padding-right", "10px"),
        ],
        Vec::new(),
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let div = find_layout_by_direct_node_id(&layout, Id(2)).expect("div layout box");

    assert_eq!(div.rect.width, 220.0);
    assert_eq!(div.content_x_and_width(), (10.0, 200.0));
}

#[test]
fn layout_resolves_explicit_height_as_content_box_with_padding() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("height", "40px"),
            ("padding-top", "5px"),
            ("padding-bottom", "7px"),
        ],
        vec![text(3, "ignored by explicit height")],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let div = find_layout_by_direct_node_id(&layout, Id(2)).expect("div layout box");

    assert_eq!(div.rect.height, 52.0);
    assert_eq!(div.content_height(), 40.0);
}

#[test]
fn layout_derives_nested_auto_width_from_parent_content_box() {
    let dom = doc(vec![element(
        2,
        "section",
        vec![
            ("width", "200px"),
            ("padding-left", "10px"),
            ("padding-right", "10px"),
        ],
        vec![element(3, "div", Vec::new(), Vec::new())],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");
    let div = find_layout_by_direct_node_id(&layout, Id(3)).expect("div layout box");

    assert_eq!(section.rect.width, 220.0);
    assert_eq!(section.content_x_and_width(), (10.0, 200.0));
    assert_eq!(div.rect.x, 10.0);
    assert_eq!(div.rect.width, 200.0);
}

#[test]
fn layout_propagates_constrained_parent_content_width_to_descendant_flow() {
    let dom = doc(vec![element(
        2,
        "section",
        vec![
            ("width", "300px"),
            ("max-width", "120px"),
            ("padding-left", "10px"),
            ("padding-right", "10px"),
        ],
        vec![element(
            3,
            "div",
            vec![
                ("width", "50%"),
                ("padding-left", "5px"),
                ("padding-right", "5px"),
            ],
            Vec::new(),
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");
    let div = find_layout_by_direct_node_id(&layout, Id(3)).expect("div layout box");

    assert_eq!(section.rect.width, 140.0);
    assert_eq!(section.content_x_and_width(), (10.0, 120.0));
    assert_eq!(div.rect.x, 10.0);
    assert_eq!(div.rect.width, 70.0);
    assert_eq!(div.content_x_and_width(), (15.0, 60.0));
}

#[test]
fn layout_child_percentage_width_uses_parent_content_width_not_margin_reduced_available_width() {
    let dom = doc(vec![element(
        2,
        "section",
        vec![
            ("width", "200px"),
            ("padding-left", "10px"),
            ("padding-right", "10px"),
        ],
        vec![element(
            3,
            "div",
            vec![
                ("width", "50%"),
                ("margin-left", "20px"),
                ("margin-right", "30px"),
                ("padding-left", "5px"),
                ("padding-right", "5px"),
            ],
            Vec::new(),
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");
    let div = find_layout_by_direct_node_id(&layout, Id(3)).expect("div layout box");

    assert_eq!(section.content_x_and_width(), (10.0, 200.0));
    assert_eq!(div.rect.x, 30.0);
    assert_eq!(div.rect.width, 110.0);
    assert_eq!(div.content_x_and_width(), (35.0, 100.0));
}

#[test]
fn layout_collapses_adjacent_block_sibling_margins() {
    let dom = doc(vec![element(
        2,
        "section",
        Vec::new(),
        vec![
            element(
                3,
                "div",
                vec![
                    ("height", "10px"),
                    ("margin-top", "5px"),
                    ("margin-bottom", "7px"),
                ],
                Vec::new(),
            ),
            element(
                4,
                "div",
                vec![
                    ("height", "20px"),
                    ("margin-top", "11px"),
                    ("margin-bottom", "13px"),
                ],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");
    let first = find_layout_by_direct_node_id(&layout, Id(3)).expect("first child layout box");
    let second = find_layout_by_direct_node_id(&layout, Id(4)).expect("second child layout box");

    assert_eq!(first.rect.y, 5.0);
    assert_eq!(first.rect.height, 10.0);
    assert_eq!(second.rect.y, 26.0);
    assert_eq!(second.rect.height, 20.0);
    assert_eq!(section.rect.height, 59.0);
}

#[test]
fn layout_collapses_adjacent_block_sibling_margins_with_negative_values() {
    let dom = doc(vec![element(
        2,
        "section",
        Vec::new(),
        vec![
            element(
                3,
                "div",
                vec![("height", "10px"), ("margin-bottom", "8px")],
                Vec::new(),
            ),
            element(
                4,
                "div",
                vec![("height", "10px"), ("margin-top", "-13px")],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");
    let first = find_layout_by_direct_node_id(&layout, Id(3)).expect("first child layout box");
    let second = find_layout_by_direct_node_id(&layout, Id(4)).expect("second child layout box");

    assert_eq!(first.rect.y, 0.0);
    assert_eq!(first.rect.height, 10.0);
    assert_eq!(second.rect.y, 5.0);
    assert_eq!(second.rect.height, 10.0);
    assert_eq!(section.rect.height, 15.0);
}

#[test]
fn layout_collapses_adjacent_block_sibling_margins_with_all_negative_values() {
    let dom = doc(vec![element(
        2,
        "section",
        Vec::new(),
        vec![
            element(
                3,
                "div",
                vec![("height", "10px"), ("margin-bottom", "-4px")],
                Vec::new(),
            ),
            element(
                4,
                "div",
                vec![("height", "10px"), ("margin-top", "-13px")],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");
    let first = find_layout_by_direct_node_id(&layout, Id(3)).expect("first child layout box");
    let second = find_layout_by_direct_node_id(&layout, Id(4)).expect("second child layout box");

    assert_eq!(first.rect.y, 0.0);
    assert_eq!(first.rect.height, 10.0);
    assert_eq!(second.rect.y, -3.0);
    assert_eq!(second.rect.height, 10.0);
    assert_eq!(section.rect.height, 7.0);
}

#[test]
fn absolute_positioned_block_does_not_contribute_to_parent_auto_height() {
    let dom = doc(vec![element(
        2,
        "section",
        Vec::new(),
        vec![
            element(3, "div", vec![("height", "10px")], Vec::new()),
            element(
                4,
                "div",
                vec![("position", "absolute"), ("height", "100px")],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");
    let normal = find_layout_by_direct_node_id(&layout, Id(3)).expect("normal child layout box");
    let absolute =
        find_layout_by_direct_node_id(&layout, Id(4)).expect("absolute child layout box");

    assert_eq!(normal.rect.y, 0.0);
    assert_eq!(normal.rect.height, 10.0);
    assert_eq!(
        absolute.flow_participation(),
        FlowParticipation::OutOfFlow(OutOfFlowKind::AbsolutelyPositioned)
    );
    assert_eq!(section.rect.height, 10.0);
}

#[test]
fn absolute_positioned_block_does_not_participate_in_sibling_margin_collapse() {
    let dom = doc(vec![element(
        2,
        "section",
        Vec::new(),
        vec![
            element(
                3,
                "div",
                vec![("height", "10px"), ("margin-bottom", "30px")],
                Vec::new(),
            ),
            element(
                4,
                "div",
                vec![
                    ("position", "absolute"),
                    ("height", "100px"),
                    ("margin-top", "5px"),
                    ("margin-bottom", "80px"),
                ],
                Vec::new(),
            ),
            element(
                5,
                "div",
                vec![("height", "10px"), ("margin-top", "20px")],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");
    let first = find_layout_by_direct_node_id(&layout, Id(3)).expect("first child layout box");
    let absolute =
        find_layout_by_direct_node_id(&layout, Id(4)).expect("absolute child layout box");
    let second = find_layout_by_direct_node_id(&layout, Id(5)).expect("second child layout box");

    assert_eq!(first.rect.y, 0.0);
    assert_eq!(
        absolute.flow_participation(),
        FlowParticipation::OutOfFlow(OutOfFlowKind::AbsolutelyPositioned)
    );
    assert_eq!(second.rect.y, 40.0);
    assert_eq!(section.rect.height, 50.0);
}

#[test]
fn layout_applies_negative_inline_margins_to_position_and_available_space() {
    let dom = doc(vec![element(
        2,
        "section",
        vec![("width", "200px")],
        vec![element(
            3,
            "div",
            vec![("margin-left", "-20px"), ("margin-right", "30px")],
            Vec::new(),
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");
    let div = find_layout_by_direct_node_id(&layout, Id(3)).expect("div layout box");

    assert_eq!(section.content_x_and_width(), (0.0, 200.0));
    assert_eq!(div.rect.x, -20.0);
    assert_eq!(div.rect.width, 190.0);
    assert_eq!(div.content_x_and_width(), (-20.0, 190.0));
}

#[test]
fn layout_materializes_overflow_policy_and_clip_without_changing_size() {
    let dom = doc(vec![element(
        2,
        "section",
        vec![
            ("width", "100px"),
            ("height", "50px"),
            ("overflow", "hidden"),
        ],
        vec![element(3, "div", vec![("height", "80px")], Vec::new())],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");
    let child = find_layout_by_direct_node_id(&layout, Id(3)).expect("child layout box");

    assert_eq!(
        section.overflow_policy(),
        OverflowPolicy::uniform(OverflowKeyword::Hidden)
    );
    assert_eq!(
        section.establishes_formatting_context(),
        Some(FormattingContextKind::Block)
    );
    assert_eq!(
        child.formatting_context(),
        Some(FormattingContextId(section.box_id()))
    );
    assert_eq!(section.rect.height, 50.0);
    assert_eq!(child.rect.height, 80.0);

    let clip = section.overflow_clip().expect("hidden overflow clip");
    assert_eq!(clip.policy(), section.overflow_policy());
    assert_eq!(clip.rect(), section.rect);
}

#[test]
fn layout_materializes_scroll_and_auto_overflow_clips() {
    for (node_id, overflow, keyword) in [
        (3, "scroll", OverflowKeyword::Scroll),
        (4, "auto", OverflowKeyword::Auto),
    ] {
        let dom = doc(vec![element(
            2,
            "section",
            Vec::new(),
            vec![element(
                node_id,
                "div",
                vec![
                    ("width", "100px"),
                    ("height", "50px"),
                    ("overflow", overflow),
                ],
                Vec::new(),
            )],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
        let div = find_layout_by_direct_node_id(&layout, Id(node_id)).expect("layout box");

        assert_eq!(div.overflow_policy(), OverflowPolicy::uniform(keyword));
        assert!(div.overflow_clip().is_some());
        assert_eq!(
            div.establishes_formatting_context(),
            Some(FormattingContextKind::Block)
        );
    }
}

#[test]
fn layout_keeps_visible_overflow_unclipped() {
    let dom = doc(vec![element(
        2,
        "section",
        vec![("width", "100px"), ("height", "50px")],
        Vec::new(),
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");

    assert_eq!(
        section.overflow_policy(),
        OverflowPolicy::uniform(OverflowKeyword::Visible)
    );
    assert_eq!(section.overflow_clip(), None);
}

#[test]
fn layout_does_not_clip_ordinary_inline_overflow_hidden_boxes() {
    let dom = doc(vec![element(
        2,
        "section",
        Vec::new(),
        vec![element(
            3,
            "span",
            vec![("overflow", "hidden")],
            vec![text(4, "inline")],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let span = find_layout_by_direct_node_id(&layout, Id(3)).expect("span layout box");

    assert_eq!(
        span.overflow_policy(),
        OverflowPolicy::uniform(OverflowKeyword::Hidden)
    );
    assert_eq!(span.overflow_clip(), None);
    assert_eq!(span.establishes_formatting_context(), None);
}

#[test]
fn margin_and_overflow_hidden_compose_without_size_or_clip_drift() {
    let dom = doc(vec![element(
        2,
        "section",
        vec![("width", "200px")],
        vec![element(
            3,
            "div",
            vec![
                ("width", "100px"),
                ("height", "40px"),
                ("margin-top", "12px"),
                ("margin-right", "-5px"),
                ("margin-bottom", "18px"),
                ("margin-left", "15px"),
                ("overflow", "hidden"),
            ],
            vec![element(4, "p", vec![("height", "80px")], Vec::new())],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let section = find_layout_by_direct_node_id(&layout, Id(2)).expect("section layout box");
    let div = find_layout_by_direct_node_id(&layout, Id(3)).expect("div layout box");
    let overflowing_child =
        find_layout_by_direct_node_id(&layout, Id(4)).expect("overflowing child layout box");

    assert_eq!(div.rect.x, 15.0);
    assert_eq!(div.rect.y, 12.0);
    assert_eq!(div.rect.width, 100.0);
    assert_eq!(div.rect.height, 40.0);
    assert_eq!(overflowing_child.rect.height, 80.0);
    assert_eq!(section.rect.height, 70.0);

    assert_eq!(
        div.overflow_policy(),
        OverflowPolicy::uniform(OverflowKeyword::Hidden)
    );
    assert_eq!(
        div.establishes_formatting_context(),
        Some(FormattingContextKind::Block)
    );
    let clip = div.overflow_clip().expect("hidden overflow clip");
    assert_eq!(clip.policy(), div.overflow_policy());
    assert_eq!(clip.rect(), div.rect);
}

#[test]
fn overflow_hidden_positioned_ancestor_preserves_positioned_containing_block() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![
            ("position", "relative"),
            ("overflow", "hidden"),
            ("width", "200px"),
            ("height", "100px"),
        ],
        vec![element(
            3,
            "section",
            vec![("overflow", "hidden")],
            vec![element(
                4,
                "aside",
                vec![("position", "absolute"), ("height", "30px")],
                Vec::new(),
            )],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));
    let main = find_layout_by_direct_node_id(output.root(), Id(2)).expect("main layout box");
    let section = find_layout_by_direct_node_id(output.root(), Id(3)).expect("section layout box");
    let aside = find_layout_by_direct_node_id(output.root(), Id(4)).expect("aside layout box");

    assert_eq!(main.positioning_scheme(), PositioningScheme::Relative);
    assert!(main.establishes_positioned_containing_block());
    assert_eq!(
        main.overflow_policy(),
        OverflowPolicy::uniform(OverflowKeyword::Hidden)
    );
    assert!(main.overflow_clip().is_some());

    assert_eq!(
        section.overflow_policy(),
        OverflowPolicy::uniform(OverflowKeyword::Hidden)
    );
    assert_eq!(
        section.establishes_formatting_context(),
        Some(FormattingContextKind::Block)
    );
    assert!(!section.establishes_positioned_containing_block());

    assert_eq!(aside.positioning_scheme(), PositioningScheme::Absolute);
    assert_eq!(
        aside.flow_participation(),
        FlowParticipation::OutOfFlow(OutOfFlowKind::AbsolutelyPositioned)
    );
    assert_eq!(
        aside
            .positioned_containing_block()
            .map(PositionedContainingBlockId::box_id),
        Some(main.box_id())
    );
    assert_eq!(output.out_of_flow_participants().len(), 1);
    assert_eq!(
        output.out_of_flow_participants()[0].box_id(),
        aside.box_id()
    );
}

#[test]
fn anonymous_layout_boxes_do_not_inherit_anchor_margins_for_flow_placement() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("width", "120px"),
            ("margin-left", "30px"),
            ("margin-top", "10px"),
        ],
        vec![
            text(3, "before"),
            element(4, "p", Vec::new(), vec![text(5, "block")]),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let div = find_layout_by_direct_node_id(&layout, Id(2)).expect("div layout box");
    let anonymous = &div.children[0];

    assert!(anonymous.is_anonymous());
    assert_eq!(div.rect.x, 30.0);
    assert_eq!(div.rect.y, 10.0);
    assert_eq!(anonymous.rect.x, div.content_x_and_width().0);
    assert_eq!(anonymous.rect.y, div.content_y());
    assert_eq!(anonymous.flow_margins(), FlowMargins::zero());
}

#[test]
fn replaced_inline_margins_reduce_available_inline_size() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![("width", "100px")],
        vec![element(
            3,
            "input",
            vec![
                ("width", "100px"),
                ("margin-left", "20px"),
                ("margin-right", "30px"),
            ],
            Vec::new(),
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let input = find_layout_by_direct_node_id(&layout, Id(3)).expect("input layout box");

    assert_eq!(input.rect.x, 20.0);
    assert_eq!(input.rect.width, 50.0);
}

#[test]
fn layout_sizing_debug_snapshot_pins_flow_and_used_size_metadata() {
    let dom = doc(vec![element(
        2,
        "section",
        vec![
            ("width", "200px"),
            ("padding-left", "10px"),
            ("padding-right", "10px"),
        ],
        vec![element(
            3,
            "div",
            vec![
                ("width", "50%"),
                ("margin-left", "20px"),
                ("margin-right", "30px"),
                ("padding-left", "5px"),
                ("padding-right", "5px"),
            ],
            Vec::new(),
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    assert_eq!(
        output.to_sizing_debug_snapshot(),
        concat!(
            "version: 1\n",
            "layout-sizing-flow\n",
            "viewport-width: 500.00\n",
            "document-rect: x=0.00 y=0.00 w=500.00 h=0.00\n",
            "layout-boxes: 3\n",
            "box[0]: box-id=b0 source=dom(1) node=document kind=block cb=none position=static flow=in-flow positioned-cb=none block-participation=root inline-participation=none border-box=x=0.00 y=0.00 w=500.00 h=0.00 content-box=x=0.00 y=0.00 w=500.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none margin=(block-start=0.00px inline-end=0.00px block-end=0.00px inline-start=0.00px) padding=(top=0.00px right=0.00px bottom=0.00px left=0.00px) border=(top=0.00px right=0.00px bottom=0.00px left=0.00px) used-size=inline(preferred=500.00px reason=auto-stretch-to-containing-block value=500.00px adjustment=none) block(preferred=0.00px reason=auto-content-based value=0.00px adjustment=none) children=1\n",
            "  box[1]: box-id=b1 source=dom(2) node=element(\"section\") kind=block cb=b0 position=static flow=in-flow positioned-cb=b0 block-participation=block-level inline-participation=none border-box=x=0.00 y=0.00 w=220.00 h=0.00 content-box=x=10.00 y=0.00 w=200.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none margin=(block-start=0.00px inline-end=0.00px block-end=0.00px inline-start=0.00px) padding=(top=0.00px right=10.00px bottom=0.00px left=10.00px) border=(top=0.00px right=0.00px bottom=0.00px left=0.00px) used-size=inline(preferred=200.00px reason=definite-length value=200.00px adjustment=none) block(preferred=0.00px reason=auto-content-based value=0.00px adjustment=none) children=1\n",
            "    box[2]: box-id=b2 source=dom(3) node=element(\"div\") kind=block cb=b1 position=static flow=in-flow positioned-cb=b1 block-participation=block-level inline-participation=none border-box=x=30.00 y=0.00 w=110.00 h=0.00 content-box=x=35.00 y=0.00 w=100.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none margin=(block-start=0.00px inline-end=30.00px block-end=0.00px inline-start=20.00px) padding=(top=0.00px right=5.00px bottom=0.00px left=5.00px) border=(top=0.00px right=0.00px bottom=0.00px left=0.00px) used-size=inline(preferred=100.00px reason=percentage-of-definite-containing-block value=100.00px adjustment=none) block(preferred=0.00px reason=auto-content-based value=0.00px adjustment=none) children=0\n",
        )
    );
}

#[test]
fn layout_sizing_debug_snapshot_reports_text_runs_without_stretched_used_size() {
    let dom = doc(vec![element(2, "div", Vec::new(), vec![text(3, "hello")])]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let snapshot = output.to_sizing_debug_snapshot();
    let text_line = snapshot
        .lines()
        .find(|line| line.contains("node=text(\"hello\")"))
        .expect("text run sizing snapshot line");

    assert!(text_line.contains("used-size=none"));
    assert!(!text_line.contains("auto-stretch-to-containing-block"));
}

#[test]
fn layout_root_element_children_flow_from_root_content_box() {
    let dom = doc(vec![element(
        2,
        "html",
        vec![
            ("width", "200px"),
            ("padding-left", "10px"),
            ("padding-right", "20px"),
            ("padding-top", "5px"),
            ("padding-bottom", "7px"),
        ],
        vec![element(
            3,
            "body",
            vec![
                ("height", "20px"),
                ("margin-left", "2px"),
                ("margin-right", "3px"),
                ("margin-top", "3px"),
                ("margin-bottom", "4px"),
            ],
            Vec::new(),
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let html = find_layout_by_direct_node_id(&layout, Id(2)).expect("html layout box");
    let body = find_layout_by_direct_node_id(&layout, Id(3)).expect("body layout box");

    assert_eq!(html.rect.width, 230.0);
    assert_eq!(html.content_x_and_width(), (10.0, 200.0));
    assert_eq!(html.rect.height, 39.0);
    assert_eq!(body.rect.x, 12.0);
    assert_eq!(body.rect.y, 8.0);
    assert_eq!(body.rect.width, 195.0);
    assert_eq!(body.rect.height, 20.0);
}

#[test]
fn layout_clamps_atomic_inline_width_to_available_content_space() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![element(
            3,
            "span",
            vec![("display", "inline-block"), ("width", "200px")],
            vec![text(4, "atomic")],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 100.0, &TestMeasurer, None);
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(3)).expect("inline-block layout box");

    assert_eq!(inline_block.rect.width, 100.0);
    assert_eq!(inline_block.content_x_and_width(), (0.0, 100.0));
}

#[test]
fn layout_resolves_atomic_inline_percentage_width_against_containing_content_box() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![element(
            3,
            "span",
            vec![("display", "inline-block"), ("width", "50%")],
            vec![text(4, "atomic")],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 200.0, &TestMeasurer, None);
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(3)).expect("inline-block layout box");

    assert_eq!(inline_block.rect.width, 100.0);
    assert_eq!(inline_block.content_x_and_width(), (0.0, 100.0));
}

#[test]
fn layout_atomic_inline_min_width_wins_over_available_content_clamp() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![element(
            3,
            "span",
            vec![
                ("display", "inline-block"),
                ("width", "200px"),
                ("min-width", "150px"),
            ],
            vec![text(4, "atomic")],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 100.0, &TestMeasurer, None);
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(3)).expect("inline-block layout box");

    assert_eq!(inline_block.rect.width, 150.0);
    assert_eq!(inline_block.content_x_and_width(), (0.0, 150.0));
}

#[test]
fn layout_uses_intrinsic_width_for_auto_inline_block_content() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![element(
            3,
            "span",
            vec![
                ("display", "inline-block"),
                ("padding-left", "5px"),
                ("padding-right", "7px"),
            ],
            vec![text(4, "wide")],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(3)).expect("inline-block layout box");

    assert_eq!(inline_block.rect.width, 44.0);
    assert_eq!(inline_block.content_x_and_width(), (5.0, 32.0));
}

#[test]
fn intrinsic_auto_inline_block_applies_replaced_control_padding_once() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![element(
            3,
            "span",
            vec![("display", "inline-block")],
            vec![element(
                4,
                "button",
                vec![
                    ("padding-left", "20px"),
                    ("padding-right", "30px"),
                    ("font-size", "16px"),
                ],
                vec![text(5, "go")],
            )],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(3)).expect("inline-block layout box");

    // TestMeasurer: "go" = 16px, button internal chrome = 18px,
    // button intrinsic content width = 34px, CSS padding = 20 + 30,
    // outer inline-block content width = 84px.
    assert_eq!(inline_block.rect.width, 84.0);
    assert_eq!(inline_block.content_x_and_width(), (0.0, 84.0));
}

#[test]
fn layout_shrink_to_fits_auto_inline_block_between_min_and_max_content() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![element(
            3,
            "span",
            vec![("display", "inline-block")],
            vec![text(4, "hello world")],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 60.0, &TestMeasurer, None);
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(3)).expect("inline-block layout box");

    assert_eq!(inline_block.rect.width, 60.0);
    assert_eq!(inline_block.content_x_and_width(), (0.0, 60.0));
}

#[test]
fn layout_shrink_to_fits_auto_inline_block_to_min_content_floor() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![element(
            3,
            "span",
            vec![("display", "inline-block")],
            vec![text(4, "hello world")],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 20.0, &TestMeasurer, None);
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(3)).expect("inline-block layout box");

    // TestMeasurer: longest unbreakable word is 5 chars * 16px * 0.5 = 40px.
    assert_eq!(inline_block.rect.width, 40.0);
    assert_eq!(inline_block.content_x_and_width(), (0.0, 40.0));
}

#[test]
fn layout_applies_max_width_after_intrinsic_auto_inline_block_width() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![element(
            3,
            "span",
            vec![("display", "inline-block"), ("max-width", "50px")],
            vec![text(4, "hello world")],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(3)).expect("inline-block layout box");

    assert_eq!(inline_block.rect.width, 50.0);
    assert_eq!(inline_block.content_x_and_width(), (0.0, 50.0));
}

#[test]
fn layout_applies_min_width_after_intrinsic_auto_inline_block_width() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![element(
            3,
            "span",
            vec![("display", "inline-block"), ("min-width", "80px")],
            vec![text(4, "wide")],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(3)).expect("inline-block layout box");

    assert_eq!(inline_block.rect.width, 80.0);
    assert_eq!(inline_block.content_x_and_width(), (0.0, 80.0));
}

#[test]
fn layout_explicit_inline_block_width_overrides_intrinsic_content_width() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![element(
            3,
            "span",
            vec![("display", "inline-block"), ("width", "100px")],
            vec![text(4, "wide")],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(3)).expect("inline-block layout box");

    assert_eq!(inline_block.rect.width, 100.0);
    assert_eq!(inline_block.content_x_and_width(), (0.0, 100.0));
}

#[test]
fn layout_projection_preserves_containing_block_metadata() {
    let dom = doc(vec![element(
        2,
        "div",
        Vec::new(),
        vec![
            element(3, "span", Vec::new(), vec![text(4, "inline")]),
            element(
                5,
                "span",
                vec![("display", "inline-block")],
                vec![text(6, "atomic")],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);

    let div = find_layout_by_direct_node_id(&layout, Id(2)).expect("div layout box");
    let inline_span =
        find_layout_by_direct_node_id(&layout, Id(3)).expect("inline span layout box");
    let inline_text =
        find_layout_by_direct_node_id(&layout, Id(4)).expect("inline text layout box");
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(5)).expect("inline-block layout box");
    let inline_block_text =
        find_layout_by_direct_node_id(&layout, Id(6)).expect("inline-block text layout box");

    assert!(div.establishes_containing_block());

    assert_eq!(
        inline_span
            .containing_block()
            .map(ContainingBlockId::box_id),
        Some(div.box_id())
    );
    assert!(!inline_span.establishes_containing_block());

    assert_eq!(
        inline_text
            .containing_block()
            .map(ContainingBlockId::box_id),
        Some(div.box_id())
    );
    assert!(!inline_text.establishes_containing_block());

    assert_eq!(
        inline_block
            .containing_block()
            .map(ContainingBlockId::box_id),
        Some(div.box_id())
    );
    assert!(inline_block.establishes_containing_block());

    assert_eq!(
        inline_block_text
            .containing_block()
            .map(ContainingBlockId::box_id),
        Some(inline_block.box_id())
    );
    assert!(!inline_block_text.establishes_containing_block());
}

#[test]
fn layout_projection_preserves_positioned_containing_block_metadata() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![("display", "block"), ("position", "relative")],
        vec![element(
            3,
            "aside",
            vec![("display", "block"), ("position", "absolute")],
            Vec::new(),
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);

    let main = find_layout_by_direct_node_id(&layout, Id(2)).expect("main layout box");
    let aside = find_layout_by_direct_node_id(&layout, Id(3)).expect("aside layout box");

    assert_eq!(main.positioning_scheme(), PositioningScheme::Relative);
    assert_eq!(main.flow_participation(), FlowParticipation::InFlow);
    assert!(main.establishes_positioned_containing_block());

    assert_eq!(aside.positioning_scheme(), PositioningScheme::Absolute);
    assert_eq!(
        aside.flow_participation(),
        FlowParticipation::OutOfFlow(OutOfFlowKind::AbsolutelyPositioned)
    );
    assert_eq!(
        aside
            .positioned_containing_block()
            .map(PositionedContainingBlockId::box_id),
        Some(main.box_id())
    );
}

#[test]
fn layout_phase_output_tracks_out_of_flow_participants_in_tree_order() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![("display", "block"), ("position", "relative")],
        vec![
            element(3, "header", vec![("display", "block")], Vec::new()),
            element(
                4,
                "aside",
                vec![("display", "block"), ("position", "absolute")],
                Vec::new(),
            ),
            element(
                5,
                "nav",
                vec![("display", "block"), ("position", "fixed")],
                Vec::new(),
            ),
            element(
                6,
                "section",
                vec![("display", "block"), ("position", "relative")],
                Vec::new(),
            ),
            element(
                7,
                "footer",
                vec![("display", "block"), ("position", "sticky")],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let main = find_layout_by_direct_node_id(output.root(), Id(2)).expect("main layout box");
    let header = find_layout_by_direct_node_id(output.root(), Id(3)).expect("header layout box");
    let aside = find_layout_by_direct_node_id(output.root(), Id(4)).expect("aside layout box");
    let nav = find_layout_by_direct_node_id(output.root(), Id(5)).expect("nav layout box");
    let section = find_layout_by_direct_node_id(output.root(), Id(6)).expect("section layout box");
    let footer = find_layout_by_direct_node_id(output.root(), Id(7)).expect("footer layout box");

    assert_eq!(main.flow_participation(), FlowParticipation::InFlow);
    assert_eq!(header.flow_participation(), FlowParticipation::InFlow);
    assert_eq!(section.flow_participation(), FlowParticipation::InFlow);
    assert_eq!(footer.flow_participation(), FlowParticipation::InFlow);

    let participants = output.out_of_flow_participants();
    assert_eq!(participants.len(), 2);

    assert_eq!(participants[0].box_id(), aside.box_id());
    assert_eq!(participants[0].kind(), OutOfFlowKind::AbsolutelyPositioned);
    assert_eq!(
        participants[0].positioned_containing_block().box_id(),
        main.box_id()
    );

    assert_eq!(participants[1].box_id(), nav.box_id());
    assert_eq!(participants[1].kind(), OutOfFlowKind::FixedPositioned);
    assert_eq!(
        participants[1].positioned_containing_block().box_id(),
        output.root().box_id()
    );

    let snapshot = output.to_debug_snapshot();
    assert!(snapshot.contains("out-of-flow-participants: 2"));
    assert!(snapshot.contains(&format!(
        "out-of-flow[0]: box-id=b{} kind=absolute positioned-cb=b{}",
        aside.box_id().index(),
        main.box_id().index()
    )));
    assert!(snapshot.contains(&format!(
        "out-of-flow[1]: box-id=b{} kind=fixed positioned-cb=b{}",
        nav.box_id().index(),
        output.root().box_id().index()
    )));
}

#[test]
fn fixed_positioned_block_does_not_contribute_to_parent_auto_height() {
    let dom = doc(vec![element(
        2,
        "section",
        Vec::new(),
        vec![
            element(3, "div", vec![("height", "10px")], Vec::new()),
            element(
                4,
                "div",
                vec![("position", "fixed"), ("height", "100px")],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));
    let section = find_layout_by_direct_node_id(output.root(), Id(2)).expect("section layout box");
    let fixed = find_layout_by_direct_node_id(output.root(), Id(4)).expect("fixed layout box");

    assert_eq!(
        fixed.flow_participation(),
        FlowParticipation::OutOfFlow(OutOfFlowKind::FixedPositioned)
    );
    assert_eq!(section.rect.height, 10.0);
    assert_eq!(output.out_of_flow_participants().len(), 1);
    assert_eq!(
        output.out_of_flow_participants()[0].box_id(),
        fixed.box_id()
    );
}

#[test]
fn inline_out_of_flow_descendants_are_tracked_without_contributing_inline_content() {
    let dom = doc(vec![element(
        2,
        "section",
        vec![("display", "block"), ("width", "60px")],
        vec![
            text(3, "ok"),
            element(
                4,
                "span",
                vec![("position", "absolute")],
                vec![text(5, "this absolute text would wrap if it stayed inline")],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));
    let section = find_layout_by_direct_node_id(output.root(), Id(2)).expect("section layout box");
    let span = find_layout_by_direct_node_id(output.root(), Id(4)).expect("span layout box");

    assert_eq!(
        span.flow_participation(),
        FlowParticipation::OutOfFlow(OutOfFlowKind::AbsolutelyPositioned)
    );
    assert!(
        output
            .out_of_flow_participants()
            .iter()
            .any(|participant| participant.box_id() == span.box_id())
    );
    assert!(
        section.rect.height < 30.0,
        "out-of-flow inline descendants must not add wrapped inline content height"
    );
}

#[test]
fn positioned_out_of_flow_block_is_ignored_by_margin_collapse_with_overflow_siblings() {
    let dom = doc(vec![element(
        2,
        "section",
        vec![("overflow", "hidden")],
        vec![
            element(
                3,
                "div",
                vec![("height", "10px"), ("margin-bottom", "30px")],
                Vec::new(),
            ),
            element(
                4,
                "aside",
                vec![
                    ("position", "absolute"),
                    ("height", "100px"),
                    ("margin-top", "5px"),
                    ("margin-bottom", "80px"),
                    ("overflow", "hidden"),
                ],
                Vec::new(),
            ),
            element(
                5,
                "div",
                vec![
                    ("height", "10px"),
                    ("margin-top", "20px"),
                    ("overflow", "clip"),
                ],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));
    let section = find_layout_by_direct_node_id(output.root(), Id(2)).expect("section layout box");
    let first = find_layout_by_direct_node_id(output.root(), Id(3)).expect("first layout box");
    let absolute =
        find_layout_by_direct_node_id(output.root(), Id(4)).expect("absolute layout box");
    let second = find_layout_by_direct_node_id(output.root(), Id(5)).expect("second layout box");

    assert_eq!(
        section.overflow_policy(),
        OverflowPolicy::uniform(OverflowKeyword::Hidden)
    );
    assert!(section.overflow_clip().is_some());
    assert_eq!(first.rect.y, 0.0);
    assert_eq!(second.rect.y, 40.0);
    assert_eq!(section.rect.height, 50.0);

    assert_eq!(
        absolute.flow_participation(),
        FlowParticipation::OutOfFlow(OutOfFlowKind::AbsolutelyPositioned)
    );
    assert_eq!(
        absolute.overflow_policy(),
        OverflowPolicy::uniform(OverflowKeyword::Hidden)
    );
    assert_eq!(absolute.overflow_clip().unwrap().rect(), absolute.rect);
    assert_eq!(output.out_of_flow_participants().len(), 1);
    assert_eq!(
        output.out_of_flow_participants()[0].box_id(),
        absolute.box_id()
    );
}

#[test]
fn out_of_flow_participants_remain_preorder_deterministic_under_mixed_flow() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![("position", "relative"), ("overflow", "hidden")],
        vec![
            element(
                3,
                "header",
                vec![("height", "10px"), ("margin-bottom", "8px")],
                Vec::new(),
            ),
            element(
                4,
                "aside",
                vec![("position", "absolute"), ("overflow", "hidden")],
                vec![element(
                    5,
                    "span",
                    vec![("position", "absolute")],
                    Vec::new(),
                )],
            ),
            element(
                7,
                "section",
                vec![("position", "relative"), ("overflow", "auto")],
                vec![element(
                    8,
                    "nav",
                    vec![("position", "fixed"), ("height", "20px")],
                    Vec::new(),
                )],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));
    let main = find_layout_by_direct_node_id(output.root(), Id(2)).expect("main layout box");
    let aside = find_layout_by_direct_node_id(output.root(), Id(4)).expect("aside layout box");
    let nested = find_layout_by_direct_node_id(output.root(), Id(5)).expect("nested layout box");
    let section = find_layout_by_direct_node_id(output.root(), Id(7)).expect("section layout box");
    let fixed = find_layout_by_direct_node_id(output.root(), Id(8)).expect("fixed layout box");

    assert_eq!(
        section.overflow_policy(),
        OverflowPolicy::uniform(OverflowKeyword::Auto)
    );
    assert_eq!(section.positioning_scheme(), PositioningScheme::Relative);
    assert!(section.establishes_positioned_containing_block());

    let participants = output.out_of_flow_participants();
    assert_eq!(participants.len(), 3);
    assert_eq!(participants[0].box_id(), aside.box_id());
    assert_eq!(participants[0].kind(), OutOfFlowKind::AbsolutelyPositioned);
    assert_eq!(
        participants[0].positioned_containing_block().box_id(),
        main.box_id()
    );
    assert_eq!(participants[1].box_id(), nested.box_id());
    assert_eq!(participants[1].kind(), OutOfFlowKind::AbsolutelyPositioned);
    assert_eq!(
        participants[1].positioned_containing_block().box_id(),
        aside.box_id()
    );
    assert_eq!(participants[2].box_id(), fixed.box_id());
    assert_eq!(participants[2].kind(), OutOfFlowKind::FixedPositioned);
    assert_eq!(
        participants[2].positioned_containing_block().box_id(),
        output.root().box_id()
    );
}

#[test]
fn combined_flow_debug_snapshot_includes_margin_overflow_position_and_participants() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![
            ("position", "relative"),
            ("overflow", "hidden"),
            ("margin-left", "10px"),
            ("width", "120px"),
            ("height", "40px"),
        ],
        vec![element(
            3,
            "aside",
            vec![
                ("position", "absolute"),
                ("overflow", "clip"),
                ("margin-top", "6px"),
                ("height", "20px"),
            ],
            Vec::new(),
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));
    let main = find_layout_by_direct_node_id(output.root(), Id(2)).expect("main layout box");
    let aside = find_layout_by_direct_node_id(output.root(), Id(3)).expect("aside layout box");
    let snapshot = output.to_sizing_debug_snapshot();

    assert!(snapshot.contains("out-of-flow-participants: 1"));
    assert!(snapshot.contains(&format!(
        "out-of-flow[0]: box-id=b{} kind=absolute positioned-cb=b{}",
        aside.box_id().index(),
        main.box_id().index()
    )));
    assert!(snapshot.contains("position=relative flow=in-flow"));
    assert!(snapshot.contains("position=absolute flow=out-of-flow:absolute"));
    assert!(snapshot.contains("overflow=policy=(inline=hidden block=hidden)"));
    assert!(snapshot.contains("overflow=policy=(inline=clip block=clip)"));
    assert!(snapshot.contains(
        "margin=(block-start=0.00px inline-end=0.00px block-end=0.00px inline-start=10.00px)"
    ));
    assert!(snapshot.contains("clip=x=10.00 y=0.00 w=120.00 h=40.00"));
    assert!(snapshot.contains(&format!("positioned-cb=b{}", main.box_id().index())));
}

#[test]
fn advanced_flow_debug_snapshot_records_semantic_y2_to_y6_decisions() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![
            ("position", "relative"),
            ("overflow", "hidden"),
            ("width", "200px"),
        ],
        vec![
            element(
                3,
                "div",
                vec![
                    ("height", "10px"),
                    ("margin-left", "5px"),
                    ("margin-bottom", "30px"),
                ],
                Vec::new(),
            ),
            element(
                4,
                "aside",
                vec![
                    ("position", "absolute"),
                    ("overflow", "clip"),
                    ("height", "100px"),
                    ("margin-top", "5px"),
                ],
                Vec::new(),
            ),
            element(
                5,
                "section",
                vec![
                    ("height", "10px"),
                    ("margin-top", "-12px"),
                    ("margin-bottom", "4px"),
                    ("overflow", "auto"),
                ],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));
    let header = find_layout_by_direct_node_id(output.root(), Id(3)).expect("header layout box");
    let aside = find_layout_by_direct_node_id(output.root(), Id(4)).expect("aside layout box");
    let section = find_layout_by_direct_node_id(output.root(), Id(5)).expect("section layout box");

    assert!(header.block_flow_placement().is_some());
    assert_eq!(aside.block_flow_placement(), None);
    assert!(
        section
            .block_flow_placement()
            .and_then(|placement| placement.margin_collapse())
            .is_some(),
        "advanced-flow debug must retain the margin-collapse decision from layout"
    );

    assert_eq!(
        output.to_advanced_flow_debug_snapshot(),
        concat!(
            "version: 1\n",
            "layout-advanced-flow\n",
            "viewport-width: 500.00\n",
            "document-rect: x=0.00 y=0.00 w=500.00 h=42.00\n",
            "layout-boxes: 5\n",
            "out-of-flow-participants: 1\n",
            "out-of-flow[0]: box-id=b3 kind=absolute positioned-cb=b1\n",
            "box[0]: box-id=b0 source=dom(1) node=document kind=block cb=none establishes-cb=yes position=static flow=in-flow positioned-cb=none establishes-positioned-cb=yes fc=none establishes-fc=block block-participation=root inline-participation=none block-flow-placement=none overflow=policy=(inline=visible block=visible) clip=none margin=(block-start=0.00px inline-end=0.00px block-end=0.00px inline-start=0.00px) border=(top=0.00px right=0.00px bottom=0.00px left=0.00px) border-box=x=0.00 y=0.00 w=500.00 h=42.00 content-box=x=0.00 y=0.00 w=500.00 h=42.00 padding-box=x=0.00 y=0.00 w=500.00 h=42.00 margin-box=x=0.00 y=0.00 w=500.00 h=42.00 children=1\n",
            "  box[1]: box-id=b1 source=dom(2) node=element(\"main\") kind=block cb=b0 establishes-cb=yes position=relative flow=in-flow positioned-cb=b0 establishes-positioned-cb=yes fc=b0 establishes-fc=block block-participation=block-level inline-participation=none block-flow-placement=(border-block-start=0.00px margin-collapse=none) overflow=policy=(inline=hidden block=hidden) clip=x=0.00 y=0.00 w=200.00 h=42.00 margin=(block-start=0.00px inline-end=0.00px block-end=0.00px inline-start=0.00px) border=(top=0.00px right=0.00px bottom=0.00px left=0.00px) border-box=x=0.00 y=0.00 w=200.00 h=42.00 content-box=x=0.00 y=0.00 w=200.00 h=42.00 padding-box=x=0.00 y=0.00 w=200.00 h=42.00 margin-box=x=0.00 y=0.00 w=200.00 h=42.00 children=3\n",
            "    box[2]: box-id=b2 source=dom(3) node=element(\"div\") kind=block cb=b1 establishes-cb=yes position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=block-level inline-participation=none block-flow-placement=(border-block-start=0.00px margin-collapse=none) overflow=policy=(inline=visible block=visible) clip=none margin=(block-start=0.00px inline-end=0.00px block-end=30.00px inline-start=5.00px) border=(top=0.00px right=0.00px bottom=0.00px left=0.00px) border-box=x=5.00 y=0.00 w=195.00 h=10.00 content-box=x=5.00 y=0.00 w=195.00 h=10.00 padding-box=x=5.00 y=0.00 w=195.00 h=10.00 margin-box=x=0.00 y=0.00 w=200.00 h=40.00 children=0\n",
            "    box[3]: box-id=b3 source=dom(4) node=element(\"aside\") kind=block cb=b1 establishes-cb=yes position=absolute flow=out-of-flow:absolute positioned-cb=b1 establishes-positioned-cb=yes fc=none establishes-fc=block block-participation=block-level inline-participation=none block-flow-placement=none overflow=policy=(inline=clip block=clip) clip=x=0.00 y=45.00 w=0.00 h=100.00 margin=(block-start=5.00px inline-end=0.00px block-end=0.00px inline-start=0.00px) border=(top=0.00px right=0.00px bottom=0.00px left=0.00px) border-box=x=0.00 y=45.00 w=0.00 h=100.00 content-box=x=0.00 y=45.00 w=0.00 h=100.00 padding-box=x=0.00 y=45.00 w=0.00 h=100.00 margin-box=x=0.00 y=40.00 w=0.00 h=105.00 children=0\n",
            "    box[4]: box-id=b4 source=dom(5) node=element(\"section\") kind=block cb=b1 establishes-cb=yes position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=block block-participation=block-level inline-participation=none block-flow-placement=(border-block-start=28.00px margin-collapse=(case=adjacent-block-siblings previous=30.00px next=-12.00px collapsed=(value=18.00px positive=30.00px negative=-12.00px))) overflow=policy=(inline=auto block=auto) clip=x=0.00 y=28.00 w=200.00 h=10.00 margin=(block-start=-12.00px inline-end=0.00px block-end=4.00px inline-start=0.00px) border=(top=0.00px right=0.00px bottom=0.00px left=0.00px) border-box=x=0.00 y=28.00 w=200.00 h=10.00 content-box=x=0.00 y=28.00 w=200.00 h=10.00 padding-box=x=0.00 y=28.00 w=200.00 h=10.00 margin-box=x=0.00 y=40.00 w=200.00 h=2.00 children=0\n",
        )
    );
}

#[test]
fn layout_projection_preserves_block_formatting_context_metadata() {
    let dom = doc(vec![element(
        2,
        "html",
        Vec::new(),
        vec![element(
            3,
            "body",
            Vec::new(),
            vec![element(
                4,
                "div",
                Vec::new(),
                vec![
                    element(5, "span", Vec::new(), vec![text(6, "inline")]),
                    element(
                        7,
                        "span",
                        vec![("display", "inline-block")],
                        vec![text(8, "atomic")],
                    ),
                ],
            )],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);

    let html = find_layout_by_direct_node_id(&layout, Id(2)).expect("html layout box");
    let div = find_layout_by_direct_node_id(&layout, Id(4)).expect("div layout box");
    let inline_span =
        find_layout_by_direct_node_id(&layout, Id(5)).expect("inline span layout box");
    let inline_text =
        find_layout_by_direct_node_id(&layout, Id(6)).expect("inline text layout box");
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(7)).expect("inline-block layout box");
    let inline_block_text =
        find_layout_by_direct_node_id(&layout, Id(8)).expect("inline-block text layout box");

    assert_eq!(
        html.establishes_formatting_context(),
        Some(FormattingContextKind::Block)
    );

    assert_eq!(
        div.formatting_context().map(FormattingContextId::box_id),
        Some(html.box_id())
    );
    assert_eq!(div.establishes_formatting_context(), None);
    assert_eq!(
        div.block_formatting_participation(),
        BlockFormattingParticipation::BlockLevel
    );

    assert_eq!(
        inline_span
            .formatting_context()
            .map(FormattingContextId::box_id),
        Some(html.box_id())
    );
    assert_eq!(inline_span.establishes_formatting_context(), None);
    assert_eq!(
        inline_span.block_formatting_participation(),
        BlockFormattingParticipation::InlineLevel
    );

    assert_eq!(
        inline_text
            .formatting_context()
            .map(FormattingContextId::box_id),
        Some(html.box_id())
    );
    assert_eq!(inline_text.establishes_formatting_context(), None);

    assert_eq!(
        inline_block
            .formatting_context()
            .map(FormattingContextId::box_id),
        Some(html.box_id())
    );
    assert_eq!(
        inline_block.establishes_formatting_context(),
        Some(FormattingContextKind::Block)
    );
    assert_eq!(
        inline_block.block_formatting_participation(),
        BlockFormattingParticipation::AtomicInline
    );

    assert_eq!(
        inline_block_text
            .formatting_context()
            .map(FormattingContextId::box_id),
        Some(inline_block.box_id())
    );
    assert_eq!(inline_block_text.establishes_formatting_context(), None);
}

#[test]
fn layout_projection_preserves_inline_formatting_context_metadata() {
    let dom = doc(vec![element(
        2,
        "html",
        Vec::new(),
        vec![element(
            3,
            "body",
            Vec::new(),
            vec![element(
                4,
                "div",
                Vec::new(),
                vec![
                    element(5, "span", Vec::new(), vec![text(6, "inline")]),
                    element(
                        7,
                        "span",
                        vec![("display", "inline-block")],
                        vec![text(8, "atomic")],
                    ),
                ],
            )],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);

    let div = find_layout_by_direct_node_id(&layout, Id(4)).expect("div layout box");
    let inline_span =
        find_layout_by_direct_node_id(&layout, Id(5)).expect("inline span layout box");
    let inline_text =
        find_layout_by_direct_node_id(&layout, Id(6)).expect("inline text layout box");
    let inline_block =
        find_layout_by_direct_node_id(&layout, Id(7)).expect("inline-block layout box");
    let inline_block_text =
        find_layout_by_direct_node_id(&layout, Id(8)).expect("inline-block text layout box");

    assert!(div.establishes_inline_formatting_context());
    assert_eq!(div.inline_formatting_context(), None);
    assert_eq!(
        div.inline_formatting_participation(),
        InlineFormattingParticipation::None
    );

    assert_eq!(
        inline_span
            .inline_formatting_context()
            .map(InlineFormattingContextId::box_id),
        Some(div.box_id())
    );
    assert_eq!(
        inline_span.inline_formatting_participation(),
        InlineFormattingParticipation::InlineContainer
    );

    assert_eq!(
        inline_text
            .inline_formatting_context()
            .map(InlineFormattingContextId::box_id),
        Some(div.box_id())
    );
    assert_eq!(
        inline_text.inline_formatting_participation(),
        InlineFormattingParticipation::TextRun
    );

    assert_eq!(
        inline_block
            .inline_formatting_context()
            .map(InlineFormattingContextId::box_id),
        Some(div.box_id())
    );
    assert!(inline_block.establishes_inline_formatting_context());
    assert_eq!(
        inline_block.inline_formatting_participation(),
        InlineFormattingParticipation::AtomicInline
    );

    assert_eq!(
        inline_block_text
            .inline_formatting_context()
            .map(InlineFormattingContextId::box_id),
        Some(inline_block.box_id())
    );
    assert_eq!(
        inline_block_text.inline_formatting_participation(),
        InlineFormattingParticipation::TextRun
    );
}

#[test]
fn layout_debug_snapshot_distinguishes_anonymous_box_sources() {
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
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));
    let snapshot = output.to_debug_snapshot();

    assert!(snapshot.contains("source=anonymous-block(anchor=2) node=element(\"div\") kind=block"));
    assert!(snapshot.contains("source=dom(3) node=text(\"before\")"));
    assert!(snapshot.contains("source=dom(4) node=element(\"p\")"));
}

#[test]
fn layout_projection_preserves_flex_container_and_item_metadata() {
    let dom = doc(vec![element(
        2,
        "html",
        Vec::new(),
        vec![element(
            3,
            "body",
            Vec::new(),
            vec![element(
                4,
                "section",
                vec![("display", "flex")],
                vec![
                    element(5, "div", Vec::new(), Vec::new()),
                    element(6, "aside", vec![("position", "absolute")], Vec::new()),
                ],
            )],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let section = find_layout_by_direct_node_id(output.root(), Id(4)).expect("section layout box");
    let div = find_layout_by_direct_node_id(output.root(), Id(5)).expect("div layout box");
    let aside = find_layout_by_direct_node_id(output.root(), Id(6)).expect("aside layout box");

    assert_eq!(
        section.display_behavior(),
        DisplayBoxBehavior::FlexContainer
    );
    assert_eq!(
        section.establishes_formatting_context(),
        Some(FormattingContextKind::Flex)
    );
    assert_eq!(
        section.flex_formatting_participation(),
        FlexFormattingParticipation::None
    );

    assert_eq!(
        div.flex_formatting_participation(),
        FlexFormattingParticipation::FlexItem
    );
    assert_eq!(
        aside.flex_formatting_participation(),
        FlexFormattingParticipation::None
    );

    let snapshot = output.to_debug_snapshot();
    assert!(snapshot.contains("behavior=flex-container"));
    assert!(snapshot.contains("establishes-fc=flex"));
    assert!(snapshot.contains("flex-participation=flex-item"));
}

#[test]
fn flex_row_items_are_laid_out_horizontally_in_generated_order() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![("display", "flex"), ("width", "300px")],
        vec![
            element(
                3,
                "div",
                vec![("width", "80px"), ("height", "10px")],
                Vec::new(),
            ),
            element(
                4,
                "div",
                vec![("width", "60px"), ("height", "20px")],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let section = find_layout_by_direct_node_id(output.root(), Id(2)).expect("section layout box");
    let first = find_layout_by_direct_node_id(output.root(), Id(3)).expect("first flex item");
    let second = find_layout_by_direct_node_id(output.root(), Id(4)).expect("second flex item");

    assert_eq!(section.rect.width, 300.0);
    assert_eq!(section.rect.height, 20.0);
    assert_eq!(first.rect.x, section.content_x_and_width().0);
    assert_eq!(first.rect.y, section.content_y());
    assert_eq!(first.rect.width, 80.0);
    assert_eq!(first.rect.height, 10.0);
    assert_eq!(second.rect.x, section.content_x_and_width().0 + 80.0);
    assert_eq!(second.rect.y, section.content_y());
    assert_eq!(second.rect.width, 60.0);
    assert_eq!(second.rect.height, 20.0);

    assert_eq!(
        section
            .flex_container_main_axis
            .expect("container flex metadata")
            .distribution(),
        crate::FlexFreeSpaceDistribution::PositiveNoGrow
    );
    assert_eq!(
        first
            .flex_item_main_axis
            .expect("first item flex metadata")
            .main_offset()
            .get(),
        0.0
    );
    assert_eq!(
        second
            .flex_item_main_axis
            .expect("second item flex metadata")
            .main_offset()
            .get(),
        80.0
    );
    assert_eq!(
        section
            .flex_container_cross_axis
            .expect("container cross metadata")
            .auto_cross_size()
            .get(),
        20.0
    );
    assert_eq!(
        first
            .flex_item_cross_axis
            .expect("first item cross metadata")
            .target_cross_size()
            .get(),
        10.0
    );
}

#[test]
fn flex_row_excludes_out_of_flow_children_from_main_axis_distribution() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![("display", "flex"), ("width", "300px")],
        vec![
            element(3, "div", vec![("width", "70px")], Vec::new()),
            element(
                4,
                "aside",
                vec![("position", "absolute"), ("width", "90px")],
                Vec::new(),
            ),
            element(5, "div", vec![("width", "50px")], Vec::new()),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let section = find_layout_by_direct_node_id(output.root(), Id(2)).expect("section layout box");
    let first = find_layout_by_direct_node_id(output.root(), Id(3)).expect("first flex item");
    let aside = find_layout_by_direct_node_id(output.root(), Id(4)).expect("out-of-flow child");
    let second = find_layout_by_direct_node_id(output.root(), Id(5)).expect("second flex item");

    assert_eq!(first.rect.x, section.content_x_and_width().0);
    assert_eq!(second.rect.x, section.content_x_and_width().0 + 70.0);
    assert_eq!(aside.flex_item_main_axis, None);
    assert_eq!(aside.flex_item_cross_axis, None);
    assert_eq!(
        aside.flow_participation(),
        FlowParticipation::OutOfFlow(OutOfFlowKind::AbsolutelyPositioned)
    );
}

#[test]
fn flex_row_auto_cross_size_uses_max_item_outer_cross_size() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![("display", "flex"), ("width", "300px")],
        vec![
            element(
                3,
                "div",
                vec![("height", "10px"), ("margin-top", "2px")],
                Vec::new(),
            ),
            element(
                4,
                "div",
                vec![("height", "20px"), ("margin-bottom", "4px")],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let section = find_layout_by_direct_node_id(output.root(), Id(2)).expect("section layout box");
    let first = find_layout_by_direct_node_id(output.root(), Id(3)).expect("first flex item");
    let second = find_layout_by_direct_node_id(output.root(), Id(4)).expect("second flex item");

    assert_eq!(section.rect.height, 24.0);
    assert_eq!(first.rect.y, section.content_y() + 2.0);
    assert_eq!(first.rect.height, 10.0);
    assert_eq!(second.rect.y, section.content_y());
    assert_eq!(second.rect.height, 20.0);
    assert_eq!(
        section
            .flex_container_cross_axis
            .expect("container cross metadata")
            .auto_cross_size()
            .get(),
        24.0
    );
}

#[test]
fn flex_row_explicit_cross_size_stretches_auto_height_items() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![("display", "flex"), ("width", "300px"), ("height", "60px")],
        vec![
            element(3, "div", Vec::new(), Vec::new()),
            element(4, "div", vec![("height", "20px")], Vec::new()),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let section = find_layout_by_direct_node_id(output.root(), Id(2)).expect("section layout box");
    let first = find_layout_by_direct_node_id(output.root(), Id(3)).expect("first flex item");
    let second = find_layout_by_direct_node_id(output.root(), Id(4)).expect("second flex item");

    assert_eq!(section.rect.height, 60.0);
    assert_eq!(first.rect.y, section.content_y());
    assert_eq!(first.rect.height, 60.0);
    assert_eq!(second.rect.y, section.content_y());
    assert_eq!(second.rect.height, 20.0);
    assert_eq!(
        section
            .flex_container_cross_axis
            .expect("container cross metadata")
            .available_cross_size()
            .expect("explicit cross size")
            .get(),
        60.0
    );
    assert!(
        first
            .flex_item_cross_axis
            .expect("first item cross metadata")
            .stretches()
    );
    assert!(
        !second
            .flex_item_cross_axis
            .expect("second item cross metadata")
            .stretches()
    );
}

#[test]
fn flex_row_auto_basis_uses_intrinsic_width_without_block_stretching() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![("display", "flex"), ("width", "300px")],
        vec![
            element(3, "div", Vec::new(), vec![text(4, "hello")]),
            element(5, "div", vec![("width", "30px")], Vec::new()),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let section = find_layout_by_direct_node_id(output.root(), Id(2)).expect("section layout box");
    let first = find_layout_by_direct_node_id(output.root(), Id(3)).expect("first flex item");
    let second = find_layout_by_direct_node_id(output.root(), Id(5)).expect("second flex item");

    assert_eq!(first.rect.width, 40.0);
    assert_eq!(second.rect.x, section.content_x_and_width().0 + 40.0);
    assert_eq!(
        first
            .used_content_size
            .expect("first item used size")
            .inline()
            .preferred_reason(),
        crate::SizeResolutionReason::FlexDistributed
    );
}

#[test]
fn flex_row_distribution_applies_min_width_through_sizing_constraints() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![("display", "flex"), ("width", "80px")],
        vec![element(
            3,
            "div",
            vec![("width", "100px"), ("min-width", "90px")],
            Vec::new(),
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let item = find_layout_by_direct_node_id(output.root(), Id(3)).expect("flex item");
    let inline = item.used_content_size.expect("item used size").inline();

    assert_eq!(item.rect.width, 90.0);
    assert_eq!(
        inline.preferred_reason(),
        crate::SizeResolutionReason::FlexDistributed
    );
    assert_eq!(
        inline.applied_constraint(),
        crate::AppliedSizeConstraint::Min
    );
}

#[test]
fn ao4_column_wrap_aligns_lines_in_authored_order() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![
            ("display", "flex"),
            ("width", "300px"),
            ("height", "60px"),
            ("flex-direction", "column"),
            ("flex-wrap", "wrap"),
            ("flex-flow", "column wrap"),
            ("justify-content", "center"),
            ("align-items", "center"),
            ("align-content", "space-between"),
            ("gap", "20px"),
            ("row-gap", "30px"),
            ("column-gap", "40px"),
        ],
        vec![
            element(
                3,
                "div",
                vec![
                    ("width", "40px"),
                    ("height", "10px"),
                    ("order", "2"),
                    ("align-self", "flex-end"),
                    ("flex", "1 0 100px"),
                    ("flex-grow", "1"),
                    ("flex-shrink", "0"),
                    ("flex-basis", "100px"),
                ],
                Vec::new(),
            ),
            element(
                4,
                "div",
                vec![("width", "30px"), ("height", "20px"), ("order", "1")],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let section = find_layout_by_direct_node_id(output.root(), Id(2)).expect("section layout box");
    let first = find_layout_by_direct_node_id(output.root(), Id(3)).expect("first flex item");
    let second = find_layout_by_direct_node_id(output.root(), Id(4)).expect("second flex item");

    assert_eq!(
        section
            .flex_container_main_axis
            .expect("container main-axis metadata")
            .axis(),
        crate::FlexMainAxis::Column
    );
    assert_eq!(
        section
            .flex_container_cross_axis
            .expect("container cross-axis metadata")
            .axis(),
        crate::FlexCrossAxis::Inline
    );
    assert_eq!(
        section
            .flex_container_main_axis
            .expect("container main-axis metadata")
            .distribution(),
        crate::FlexFreeSpaceDistribution::PerLine
    );

    assert_eq!(first.rect.x, section.content_x_and_width().0 + 260.0);
    assert_eq!(first.rect.y, section.content_y() - 20.0);
    assert_eq!(first.rect.width, 40.0);
    assert_eq!(first.rect.height, 100.0);
    assert_eq!(second.rect.x, section.content_x_and_width().0);
    assert_eq!(second.rect.y, section.content_y() + 20.0);
    assert_eq!(second.rect.width, 30.0);
    assert_eq!(second.rect.height, 20.0);

    let first_main = first
        .flex_item_main_axis
        .expect("first item main-axis metadata");
    assert_eq!(first_main.base_main_size().get(), 100.0);
    assert_eq!(first_main.target_main_size().get(), 100.0);
    assert_eq!(first_main.flex_grow(), 1.0);
    assert_eq!(first_main.flex_shrink(), 0.0);
    assert_eq!(first_main.main_offset().get(), -20.0);

    assert_eq!(
        second
            .flex_item_main_axis
            .expect("second item main-axis metadata")
            .main_offset()
            .get(),
        20.0
    );
    assert_eq!(
        first
            .flex_item_cross_axis
            .expect("first item cross-axis metadata")
            .alignment(),
        crate::FlexCrossAxisAlignment::End
    );
}

#[test]
fn z5_flex_container_participates_in_parent_block_flow_with_auto_height() {
    let dom = doc(vec![element(
        2,
        "main",
        Vec::new(),
        vec![
            element(3, "div", vec![("height", "10px")], Vec::new()),
            element(
                4,
                "section",
                vec![("display", "flex"), ("width", "300px")],
                vec![
                    element(5, "div", vec![("height", "20px")], Vec::new()),
                    element(6, "div", vec![("height", "12px")], Vec::new()),
                ],
            ),
            element(7, "footer", vec![("height", "5px")], Vec::new()),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);

    let main = find_layout_by_direct_node_id(&layout, Id(2)).expect("main layout box");
    let before = find_layout_by_direct_node_id(&layout, Id(3)).expect("before layout box");
    let flex = find_layout_by_direct_node_id(&layout, Id(4)).expect("flex layout box");
    let after = find_layout_by_direct_node_id(&layout, Id(7)).expect("after layout box");

    assert_eq!(before.rect.y, main.content_y());
    assert_eq!(before.rect.height, 10.0);
    assert_eq!(flex.rect.y, main.content_y() + 10.0);
    assert_eq!(flex.rect.height, 20.0);
    assert_eq!(after.rect.y, main.content_y() + 30.0);
    assert_eq!(main.rect.height, 35.0);
    assert_eq!(flex.display_behavior(), DisplayBoxBehavior::FlexContainer);
    assert_eq!(
        flex.block_formatting_participation(),
        BlockFormattingParticipation::BlockLevel
    );
}

#[test]
fn z5_flex_item_percentage_width_uses_containing_size_not_margin_narrowed_available_space() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![
            ("display", "flex"),
            ("width", "200px"),
            ("padding-left", "10px"),
            ("padding-right", "10px"),
        ],
        vec![element(
            3,
            "div",
            vec![
                ("width", "50%"),
                ("height", "10px"),
                ("margin-left", "20px"),
                ("margin-right", "30px"),
            ],
            Vec::new(),
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let section = find_layout_by_direct_node_id(output.root(), Id(2)).expect("section layout box");
    let item = find_layout_by_direct_node_id(output.root(), Id(3)).expect("flex item");

    assert_eq!(section.content_x_and_width(), (10.0, 200.0));
    assert_eq!(item.rect.x, 30.0);
    assert_eq!(item.rect.width, 100.0);
    assert_eq!(
        item.flex_item_main_axis
            .expect("item flex main-axis metadata")
            .margin_start()
            .get(),
        20.0
    );
    assert_eq!(
        item.used_content_size
            .expect("item used size")
            .inline()
            .preferred_reason(),
        crate::SizeResolutionReason::FlexDistributed
    );
}

#[test]
fn z5_flex_distributed_size_preserves_content_box_constraints_and_padding() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![("display", "flex"), ("width", "80px")],
        vec![element(
            3,
            "div",
            vec![
                ("width", "100px"),
                ("min-width", "90px"),
                ("padding-left", "5px"),
                ("padding-right", "5px"),
            ],
            Vec::new(),
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let item = find_layout_by_direct_node_id(output.root(), Id(3)).expect("flex item");
    let inline = item.used_content_size.expect("item used size").inline();

    assert_eq!(item.rect.width, 100.0);
    assert_eq!(item.content_x_and_width(), (5.0, 90.0));
    assert_eq!(
        inline.preferred_reason(),
        crate::SizeResolutionReason::FlexDistributed
    );
    assert_eq!(
        inline.applied_constraint(),
        crate::AppliedSizeConstraint::Min
    );
}

#[test]
fn z5_nested_flex_container_is_flex_item_and_own_formatting_context() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![("display", "flex"), ("width", "300px")],
        vec![
            element(
                3,
                "article",
                vec![("display", "flex"), ("width", "120px")],
                vec![
                    element(4, "div", vec![("width", "30px")], Vec::new()),
                    element(5, "div", vec![("width", "40px")], Vec::new()),
                ],
            ),
            element(6, "aside", vec![("width", "50px")], Vec::new()),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let outer = find_layout_by_direct_node_id(output.root(), Id(2)).expect("outer flex");
    let nested = find_layout_by_direct_node_id(output.root(), Id(3)).expect("nested flex");
    let nested_first = find_layout_by_direct_node_id(output.root(), Id(4)).expect("nested item");
    let nested_second = find_layout_by_direct_node_id(output.root(), Id(5)).expect("nested item");
    let sibling = find_layout_by_direct_node_id(output.root(), Id(6)).expect("sibling item");

    assert_eq!(
        nested.flex_formatting_participation(),
        FlexFormattingParticipation::FlexItem
    );
    assert_eq!(nested.display_behavior(), DisplayBoxBehavior::FlexContainer);
    assert_eq!(
        nested.establishes_formatting_context(),
        Some(FormattingContextKind::Flex)
    );
    assert_eq!(nested.rect.x, outer.content_x_and_width().0);
    assert_eq!(sibling.rect.x, outer.content_x_and_width().0 + 120.0);
    assert_eq!(nested_first.rect.x, nested.content_x_and_width().0);
    assert_eq!(nested_second.rect.x, nested.content_x_and_width().0 + 30.0);
}

#[test]
fn z5_out_of_flow_child_inside_flex_keeps_positioning_metadata_without_flex_participation() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![
            ("display", "flex"),
            ("position", "relative"),
            ("width", "300px"),
        ],
        vec![
            element(3, "div", vec![("width", "60px")], Vec::new()),
            element(
                4,
                "aside",
                vec![("position", "absolute"), ("width", "90px")],
                Vec::new(),
            ),
            element(5, "div", vec![("width", "40px")], Vec::new()),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let section = find_layout_by_direct_node_id(output.root(), Id(2)).expect("section layout box");
    let first = find_layout_by_direct_node_id(output.root(), Id(3)).expect("first flex item");
    let aside = find_layout_by_direct_node_id(output.root(), Id(4)).expect("out-of-flow child");
    let second = find_layout_by_direct_node_id(output.root(), Id(5)).expect("second flex item");

    assert_eq!(first.rect.x, section.content_x_and_width().0);
    assert_eq!(second.rect.x, section.content_x_and_width().0 + 60.0);
    assert_eq!(
        aside.flow_participation(),
        FlowParticipation::OutOfFlow(OutOfFlowKind::AbsolutelyPositioned)
    );
    assert_eq!(
        aside
            .positioned_containing_block()
            .expect("absolute child positioned containing block")
            .box_id(),
        section.box_id()
    );
    assert_eq!(aside.flex_item_main_axis, None);
    assert_eq!(aside.flex_item_cross_axis, None);
    assert_eq!(output.out_of_flow_participants().len(), 1);
    assert_eq!(
        output.out_of_flow_participants()[0].box_id(),
        aside.box_id()
    );
    assert_eq!(
        output.out_of_flow_participants()[0]
            .positioned_containing_block()
            .box_id(),
        section.box_id()
    );
}

#[test]
fn flex_main_axis_debug_snapshot_exposes_container_and_item_decisions() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![("display", "flex"), ("width", "150px")],
        vec![
            element(3, "div", vec![("width", "100px")], Vec::new()),
            element(4, "div", vec![("width", "100px")], Vec::new()),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    let snapshot = output.to_debug_snapshot();

    assert!(snapshot.contains("flex-main-axis=(axis=row"));
    assert!(snapshot.contains("distribution=negative-shrink"));
    assert!(snapshot.contains("flex-cross-axis=(axis=block"));
    assert!(snapshot.contains("flex-item-main-axis=(base=100.00px target=75.00px offset=0.00px"));
    assert!(snapshot.contains("flex-item-main-axis=(base=100.00px target=75.00px offset=75.00px"));
    assert!(snapshot.contains("flex-item-cross-axis=(hypothetical=0.00px"));
}

#[test]
fn flex_layout_debug_snapshot_pins_retained_main_and_cross_axis_metadata() {
    let dom = doc_with_body(vec![element(
        2,
        "section",
        vec![("display", "flex"), ("width", "150px"), ("height", "40px")],
        vec![
            element(
                3,
                "div",
                vec![
                    ("width", "100px"),
                    ("margin-top", "2px"),
                    ("margin-bottom", "3px"),
                ],
                Vec::new(),
            ),
            element(
                4,
                "div",
                vec![
                    ("width", "100px"),
                    ("height", "20px"),
                    ("margin-top", "4px"),
                ],
                Vec::new(),
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));

    assert_eq!(
        output.to_flex_debug_snapshot(),
        concat!(
            "version: 3\n",
            "layout-flex\n",
            "viewport-width: 500.00\n",
            "flex-containers: 1\n",
            "container[0]: box-id=b3 source=dom(2) node=element(\"section\") outer=block direction=row wrap=nowrap item-gap=normal line-gap=normal used-item-gap=0.00px main=(axis=row available=150.00px outer-base=200.00px free-space=-50.00px distribution=negative-shrink) cross=(axis=block available=40.00px line=40.00px auto=24.00px used=40.00px) items=2 justify-content=normal align-content=normal\n",
            "  item[0]: box-id=b4 source=dom(3) node=element(\"div\") source-index=0 order=0 grow=0 shrink=1 basis=auto min-width=auto max-width=none main=(base=100.00px target=75.00px offset=0.00px margin-start=0.00px margin-end=0.00px grow=0.00 shrink=1.00) cross=(hypothetical=0.00px target=35.00px offset=2.00px margin-before=2.00px margin-after=3.00px alignment=stretch can-stretch=yes) effective-align-self=normal rect=x=0.00 y=2.00 w=75.00 h=35.00\n",
            "  item[1]: box-id=b5 source=dom(4) node=element(\"div\") source-index=1 order=0 grow=0 shrink=1 basis=auto min-width=auto max-width=none main=(base=100.00px target=75.00px offset=75.00px margin-start=0.00px margin-end=0.00px grow=0.00 shrink=1.00) cross=(hypothetical=20.00px target=20.00px offset=4.00px margin-before=4.00px margin-after=0.00px alignment=stretch can-stretch=no) effective-align-self=normal rect=x=75.00 y=4.00 w=75.00 h=20.00\n",
            "  line[0]: items=0..2 outer-base=200.00px initial-free=-50.00px remaining=0.00px distribution=negative-shrink cross-size=40.00px cross-offset=0.00px\n",
        )
    );
}

#[test]
fn al2_positioned_inline_children_do_not_separate_block_sibling_margins() {
    for position in [None, Some("absolute"), Some("fixed")] {
        let mut children = vec![element(
            11,
            "div",
            vec![("height", "10px"), ("margin-bottom", "30px")],
            Vec::new(),
        )];
        if let Some(position) = position {
            children.push(element(
                12,
                "span",
                vec![("position", position), ("display", "inline")],
                Vec::new(),
            ));
        }
        children.push(element(
            13,
            "div",
            vec![("height", "1px"), ("margin-top", "20px")],
            Vec::new(),
        ));
        let dom = element(10, "div", Vec::new(), children);
        let styled = css::build_style_tree(&dom, None);
        let output = crate::layout_document(crate::LayoutPhaseInput::new(
            &styled,
            500.0,
            &TestMeasurer,
            None,
        ));
        let root = output.root();
        assert_eq!(root.children.len(), if position.is_some() { 3 } else { 2 });
        assert!(root.children.iter().all(|child| !child.is_anonymous()));
        let following = find_layout_by_direct_node_id(root, Id(13)).unwrap();
        assert_eq!(following.rect.y - root.content_y(), 40.0, "{position:?}");

        let participants = output.out_of_flow_participants();
        if position.is_some() {
            let positioned = find_layout_by_direct_node_id(root, Id(12)).unwrap();
            assert_eq!(participants.len(), 1);
            assert_eq!(participants[0].box_id(), positioned.box_id());
            assert!(positioned.inline_formatting_context().is_none());
        } else {
            assert!(participants.is_empty());
        }
    }
}

#[test]
fn al2_direct_inline_context_ignores_suppressed_and_positioned_block_children() {
    use crate::inline::{InlineFragment, layout_inline_for_paint};

    for display in ["block", "inline-block"] {
        let mut control = None;
        for extra in ["none", "foreign", "positioned"] {
            let mut children = vec![text(11, "survives")];
            match extra {
                "foreign" => children.push(namespaced_element(
                    12,
                    html::ElementNamespace::Svg,
                    "svg",
                    vec![("display", "block")],
                    vec![text(13, "foreign")],
                )),
                "positioned" => children.push(element(
                    12,
                    "div",
                    vec![("display", "block"), ("position", "absolute")],
                    vec![element(
                        14,
                        "span",
                        Vec::new(),
                        vec![text(15, "positioned")],
                    )],
                )),
                _ => {}
            }
            let dom = element(10, "div", vec![("display", display)], children);
            let styled = css::build_style_tree(&dom, None);
            let output = crate::layout_document(crate::LayoutPhaseInput::new(
                &styled,
                500.0,
                &TestMeasurer,
                None,
            ));
            let root = output.root();
            assert!(
                root.establishes_inline_formatting_context(),
                "{display} {extra}"
            );
            assert!(root.children.iter().all(|child| !child.is_anonymous()));
            assert_eq!(
                root.children[0]
                    .inline_formatting_context()
                    .map(InlineFormattingContextId::box_id),
                Some(root.box_id())
            );
            let lines = layout_inline_for_paint(&TestMeasurer, root.rect, root);
            let [line] = lines.as_slice() else {
                panic!("expected one visible line for {display} {extra}");
            };
            let [fragment] = line.fragments.as_slice() else {
                panic!("expected one visible fragment for {display} {extra}");
            };
            assert!(
                matches!(&fragment.kind, InlineFragment::Text { text, .. } if text == "survives")
            );
            let geometry = (root.rect, line.rect, fragment.paint_rect.rect());
            if let Some(expected) = control {
                assert_eq!(geometry, expected, "{display} {extra}");
            } else {
                assert!(root.rect.height > 0.0);
                control = Some(geometry);
            }
            let participants = output.out_of_flow_participants();
            if extra == "positioned" {
                assert_eq!(participants.len(), 1);
                let positioned = &root.children[1];
                assert_eq!(participants[0].box_id(), positioned.box_id());
                assert!(positioned.establishes_inline_formatting_context());
                assert_eq!(
                    positioned.children[0]
                        .inline_formatting_context()
                        .map(InlineFormattingContextId::box_id),
                    Some(positioned.box_id())
                );
            } else {
                assert!(participants.is_empty());
                assert!(find_layout_by_direct_node_id(root, Id(12)).is_none());
                assert!(find_layout_by_direct_node_id(root, Id(13)).is_none());
            }
        }
    }
}

#[test]
fn al2_mixed_run_keeps_positioned_registry_order_and_exact_targets() {
    let dom = doc_with_body(vec![element(
        10,
        "div",
        vec![("position", "relative")],
        vec![
            text(11, "A "),
            element(12, "div", vec![("position", "absolute")], Vec::new()),
            text(13, "B"),
            element(14, "div", vec![("position", "fixed")], Vec::new()),
            element(15, "div", Vec::new(), Vec::new()),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = crate::layout_document(crate::LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));
    let root = output.root();
    let parent = find_layout_by_direct_node_id(root, Id(10)).unwrap();
    let wrapper = &parent.children[0];
    assert!(wrapper.is_anonymous());
    assert_eq!(wrapper.children[1].direct_node_id(), Some(Id(12)));
    assert_eq!(wrapper.children[3].direct_node_id(), Some(Id(14)));

    let participants = output.out_of_flow_participants();
    assert_eq!(participants.len(), 2);
    for (participant, child, kind, target) in [
        (
            &participants[0],
            &wrapper.children[1],
            OutOfFlowKind::AbsolutelyPositioned,
            parent,
        ),
        (
            &participants[1],
            &wrapper.children[3],
            OutOfFlowKind::FixedPositioned,
            root,
        ),
    ] {
        assert_eq!(participant.box_id(), child.box_id());
        assert_eq!(participant.kind(), kind);
        assert_eq!(
            participant.positioned_containing_block().box_id(),
            target.box_id()
        );
        assert!(child.inline_formatting_context().is_none());
    }
}

#[test]
fn al2_text_runs_remain_in_flow_inside_positioned_blocks() {
    use crate::inline::{InlineFragment, layout_inline_for_paint};

    for (position, kind) in [
        ("absolute", OutOfFlowKind::AbsolutelyPositioned),
        ("fixed", OutOfFlowKind::FixedPositioned),
    ] {
        for mixed in [false, true] {
            let mut children = vec![text(13, "inside")];
            if mixed {
                children.push(element(14, "div", Vec::new(), Vec::new()));
            }
            let dom = doc_with_body(vec![element(
                10,
                "main",
                Vec::new(),
                vec![
                    text(11, "outside"),
                    element(12, "section", Vec::new(), children),
                ],
            )]);
            let sheet = css::parse_stylesheet_with_options(
                &format!(
                    "html, body, main, section, div {{ display: block }} \
                     main {{ position: relative }} \
                     section {{ position: {position}; font-size: 20px }}"
                ),
                &css::ParseOptions::stylesheet(),
            );
            let styled = css::build_style_tree_with_stylesheets(
                &dom,
                css::SelectorMatchingEnvironment::new(html::DocumentMode::NoQuirks),
                &[sheet],
            )
            .unwrap();
            let output = crate::layout_document(crate::LayoutPhaseInput::new(
                &styled,
                500.0,
                &TestMeasurer,
                None,
            ));
            let root = output.root();
            let parent = find_layout_by_direct_node_id(root, Id(10)).unwrap();
            assert!(parent.establishes_inline_formatting_context());
            let positioned = &parent.children[1];
            assert_eq!(positioned.direct_node_id(), Some(Id(12)));
            assert_eq!(
                positioned.flow_participation(),
                FlowParticipation::OutOfFlow(kind)
            );
            assert!(positioned.inline_formatting_context().is_none());
            let [participant] = output.out_of_flow_participants() else {
                panic!("{position}, mixed={mixed}: only the element should be positioned");
            };
            assert_eq!(participant.box_id(), positioned.box_id());
            assert_eq!(participant.kind(), kind);
            let target = if position == "absolute" { parent } else { root };
            assert_eq!(
                participant.positioned_containing_block().box_id(),
                target.box_id()
            );

            let inline_owner = if mixed {
                assert!(!positioned.establishes_inline_formatting_context());
                let [wrapper, block] = positioned.children.as_slice() else {
                    panic!("expected an anonymous wrapper and an in-flow block sibling");
                };
                assert!(wrapper.is_anonymous());
                assert_eq!(block.direct_node_id(), Some(Id(14)));
                wrapper
            } else {
                positioned
            };
            assert!(inline_owner.establishes_inline_formatting_context());
            let [run] = inline_owner.children.as_slice() else {
                panic!("expected one direct text run in the inline context");
            };
            assert_eq!(run.direct_node_id(), Some(Id(13)));
            assert_eq!(run.positioning_scheme(), PositioningScheme::Static);
            assert_eq!(run.flow_participation(), FlowParticipation::InFlow);
            assert!(!run.establishes_positioned_containing_block());
            assert_eq!(
                run.inline_formatting_context()
                    .map(InlineFormattingContextId::box_id),
                Some(inline_owner.box_id())
            );
            assert_eq!(
                run.containing_block().map(ContainingBlockId::box_id),
                Some(inline_owner.box_id())
            );
            let source = &styled.children[0].children[0].children[0].children[1].children[0];
            assert!(std::ptr::eq(run.source_node().unwrap(), source));

            // Replay within a local content rectangle. Final positioned geometry
            // is outside this stage of layout.
            let local_rect = crate::Rectangle {
                x: 0.0,
                y: 0.0,
                width: 240.0,
                height: 100.0,
            };
            let lines = layout_inline_for_paint(&TestMeasurer, local_rect, inline_owner);
            let [line] = lines.as_slice() else {
                panic!("expected one local line");
            };
            let [fragment] = line.fragments.as_slice() else {
                panic!("expected one local text fragment");
            };
            let InlineFragment::Text { text, style, .. } = &fragment.kind else {
                panic!("expected direct text in the local line");
            };
            assert_eq!(text, "inside");
            assert_eq!(style.font_size(), css::Length::Px(20.0));
            assert_eq!(fragment.paint_rect.rect().width, 60.0);
        }
    }
}

#[test]
fn al2_suppressed_standalone_root_has_no_authored_geometry_or_hit() {
    for display in ["none", "block"] {
        let dom = element(
            10,
            "div",
            vec![
                ("display", display),
                ("width", "80px"),
                ("height", "50px"),
                ("background-color", "#123456"),
            ],
            vec![text(11, "authored")],
        );
        let styled = css::build_style_tree(&dom, None);
        let output = crate::layout_document(crate::LayoutPhaseInput::new(
            &styled,
            320.0,
            &TestMeasurer,
            None,
        ));
        let root = output.root();
        if display == "none" {
            assert!(matches!(root.source, BoxSource::EmptyRoot));
            assert_eq!(root.direct_node_id(), None);
            assert_eq!(root.node_id(), Id::INVALID);
            assert!(root.children.is_empty());
            assert_eq!(root.rect.width, 320.0);
            assert_eq!(root.rect.height, 0.0);
            assert_eq!(root.content_height(), 0.0);
            assert_eq!(root.style.background_color().3, 0);
            assert!(output.to_debug_snapshot().contains("empty-root"));
            assert!(crate::hit_test(root, (0.0, 0.0), &TestMeasurer).is_none());
            assert!(crate::hit_test(root, (30.0, 40.0), &TestMeasurer).is_none());
        } else {
            assert_eq!(root.direct_node_id(), Some(Id(10)));
            assert_eq!(root.children.len(), 1);
            assert_eq!(root.rect.width, 80.0);
            assert_eq!(root.rect.height, 50.0);
            assert_eq!(
                crate::hit_test(root, (30.0, 40.0), &TestMeasurer)
                    .unwrap()
                    .node_id,
                Id(10)
            );
        }
    }
}

#[test]
fn al3_indentation_preserves_adjacent_block_margins() {
    for (case, middle) in [
        ("unindented", None),
        ("text", Some("AL3")),
        ("indentation", Some("\n  \t")),
    ] {
        let mut children = vec![element(
            11,
            "div",
            vec![("height", "10px"), ("margin-bottom", "30px")],
            vec![],
        )];
        children.extend(middle.map(|value| text(12, value)));
        children.push(element(
            13,
            "div",
            vec![("height", "1px"), ("margin-top", "20px")],
            vec![],
        ));

        let dom = element(10, "div", vec![], children);
        let styled = css::build_style_tree(&dom, None);
        let root = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
        let following = find_layout_by_direct_node_id(&root, Id(13)).unwrap();
        let wrappers: Vec<_> = root
            .children
            .iter()
            .filter(|child| child.is_anonymous())
            .collect();
        let y = following.rect.y - root.content_y();
        let height = root.rect.height;
        eprintln!(
            "{case}: wrappers={}, following_y={y}, host_height={height}",
            wrappers.len()
        );

        if case == "text" {
            let [wrapper] = wrappers.as_slice() else {
                panic!("substantive text must have exactly one wrapper");
            };
            assert_eq!(wrapper.children[0].direct_node_id(), Some(Id(12)));
            assert!(wrapper.rect.height > 0.0);
            assert!((y - (60.0 + wrapper.rect.height)).abs() < 0.001);
            assert!((height - (y + 1.0)).abs() < 0.001);
        } else {
            assert_eq!((wrappers.len(), y, height), (0, 40.0, 41.0), "{case}");
            let sources: Vec<_> = root
                .children
                .iter()
                .map(crate::LayoutBox::direct_node_id)
                .collect();
            assert_eq!(sources, [Some(Id(11)), Some(Id(13))]);
        }
    }
}
