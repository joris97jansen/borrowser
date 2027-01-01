use css::{BreakBetween, BreakInside, values::ColumnRuleStyle};
use html::internal::Id;

use super::support::*;
use crate::{
    BreakOpportunity, ColumnBreak, ColumnContents, FormattingContextKind, LayoutBox,
    LayoutPhaseInput, Rectangle, RetainedLayoutArtifact, RetainedLayoutKeySeed, layout_document,
};

fn by_id<'a, 's, 'd>(root: &'a LayoutBox<'s, 'd>, id: u32) -> &'a LayoutBox<'s, 'd> {
    find_layout_by_direct_node_id(root, Id(id)).expect("fixture box")
}

fn block(id: u32, height: &'static str) -> html::Node {
    element(id, "div", vec![("height", height)], vec![])
}

#[test]
fn multicol_resolves_count_gap_and_rule_from_the_used_content_box() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("width", "100px"),
            ("padding-left", "10px"),
            ("column-count", "2"),
            ("column-gap", "10%"),
            ("color", "#123456"),
            ("column-rule-width", "4px"),
            ("column-rule-style", "solid"),
            ("column-rule-color", "currentcolor"),
        ],
        vec![
            block(3, "20px"),
            block(4, "20px"),
            block(5, "20px"),
            block(6, "20px"),
        ],
    )]);
    let style = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&style, 400.0, &TestMeasurer, None));
    let host = by_id(output.root(), 2);
    assert_eq!(
        host.establishes_formatting_context(),
        Some(FormattingContextKind::MultiColumn)
    );
    assert_eq!(host.rect.height, 40.0);
    let fragments = output.fragments(&TestMeasurer);
    let columns = &fragments.multi_columns[0];
    assert_eq!(columns.owner, host.box_id());
    assert_eq!(columns.used_count, 2);
    assert_eq!(columns.width.get(), 45.0);
    assert_eq!(columns.gap.get(), 10.0);
    assert_eq!(columns.rule.width.get(), 4.0);
    assert_eq!(columns.rule.style, ColumnRuleStyle::Solid);
    assert_eq!(columns.rule.color, (18, 52, 86, 255));
    let [first, second] = columns.columns.as_slice() else {
        panic!("expected two columns")
    };
    assert_eq!(
        first.rect,
        Rectangle {
            x: 10.0,
            y: 0.0,
            width: 45.0,
            height: 40.0
        }
    );
    assert_eq!(
        second.rect,
        Rectangle {
            x: 65.0,
            ..first.rect
        }
    );
    assert_eq!(second.start, ColumnBreak::Capacity);
    assert_eq!(
        second.rule_before,
        Some(Rectangle {
            x: 58.0,
            width: 4.0,
            ..first.rect
        })
    );
    let third = by_id(output.root(), 5);
    let fourth = by_id(output.root(), 6);
    assert_eq!(
        third.rect,
        Rectangle {
            height: 20.0,
            ..second.rect
        }
    );
    assert_eq!(
        fourth.rect,
        Rectangle {
            y: 20.0,
            ..third.rect
        }
    );
    assert_eq!(
        second.contents,
        ColumnContents::Blocks(vec![third.box_id(), fourth.box_id()])
    );
    assert!(
        fragments
            .break_opportunities
            .contains(&BreakOpportunity::BetweenBlocks {
                previous: by_id(output.root(), 4).box_id(),
                next: third.box_id(),
            })
    );

    let snapshot = output.to_fragmentation_debug_snapshot(&TestMeasurer);
    assert!(
        snapshot.contains(
            "count=2 width=45.00 gap=10.00 fill=Balance rule=4.00/Solid/rgba(18,52,86,255)"
        ),
        "{snapshot}"
    );
    assert!(
        snapshot.contains("start=Capacity overflow=false blocks="),
        "{snapshot}"
    );
}

#[test]
fn multicol_width_and_count_resolve_without_allocating_empty_columns() {
    for (property, value, available, count, width) in [
        ("column-width", "50px", "170px", 3, 50.0),
        ("column-width", "200px", "40px", 1, 40.0),
        ("column-count", "20000", "10px", 1024, 0.0),
    ] {
        let dom = doc(vec![element(
            2,
            "div",
            vec![
                ("width", available),
                (property, value),
                ("font-size", "10px"),
            ],
            vec![block(3, "20px")],
        )]);
        let style = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&style, 400.0, &TestMeasurer, None));
        let fragments = output.fragments(&TestMeasurer);
        let columns = &fragments.multi_columns[0];
        assert_eq!(columns.used_count, count, "{property}: {value}");
        assert_eq!(columns.width.get(), width, "{property}: {value}");
        assert_eq!(columns.gap.get(), 10.0);
        assert_eq!(columns.columns.len(), 1);
        assert_eq!(columns.columns[0].rule_before, None);
    }

    let dom = doc(vec![
        element(
            2,
            "div",
            vec![("column-count", "auto"), ("column-gap", "4px")],
            vec![block(3, "20px")],
        ),
        element(
            4,
            "div",
            vec![("display", "grid"), ("column-count", "2")],
            vec![block(5, "20px")],
        ),
    ]);
    let style = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&style, 400.0, &TestMeasurer, None));
    assert!(output.fragments(&TestMeasurer).multi_columns.is_empty());
    assert_eq!(
        by_id(output.root(), 4).establishes_formatting_context(),
        Some(FormattingContextKind::Grid)
    );
}

#[test]
fn multicol_keeps_whole_replaced_boxes_and_projects_forced_breaks_and_overflow() {
    let first = element(
        3,
        "div",
        vec![("height", "20px"), ("break-after", "column")],
        vec![],
    );
    let second = element(
        4,
        "div",
        vec![
            ("height", "10px"),
            ("margin-top", "5px"),
            ("break-before", "avoid-column"),
        ],
        vec![],
    );
    let image = element(
        5,
        "img",
        vec![("display", "block"), ("break-inside", "avoid-column")],
        vec![],
    );
    let anchored = element(
        6,
        "div",
        vec![
            ("position", "absolute"),
            ("left", "4px"),
            ("top", "2px"),
            ("width", "1px"),
            ("height", "1px"),
        ],
        vec![],
    );
    let last = element(
        7,
        "div",
        vec![("height", "10px"), ("break-before", "column")],
        vec![],
    );
    let dom = doc(vec![
        element(
            2,
            "div",
            vec![
                ("column-count", "2"),
                ("column-gap", "0"),
                ("column-fill", "auto"),
                ("width", "100px"),
                ("height", "30px"),
                ("position", "relative"),
                ("overflow", "hidden"),
            ],
            vec![first, second, anchored, image, last],
        ),
        block(8, "10px"),
    ]);
    let style = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(
        &style,
        400.0,
        &TestMeasurer,
        Some(&NaturalImage(Id(5), [25, 40])),
    ));
    let fragments = output.fragments(&TestMeasurer);
    let columns = &fragments.multi_columns[0].columns;
    assert_eq!(
        columns
            .iter()
            .map(|column| (column.start, column.is_overflow))
            .collect::<Vec<_>>(),
        [
            (ColumnBreak::Start, false),
            (ColumnBreak::Forced, false),
            (ColumnBreak::Capacity, true),
            (ColumnBreak::Forced, true),
        ]
    );
    assert_eq!(
        by_id(output.root(), 4).rect.y,
        5.0,
        "forced breaks preserve the following margin"
    );
    assert_eq!(by_id(output.root(), 7).rect.x, 150.0);
    assert_eq!(by_id(output.root(), 8).rect.y, 30.0);
    let positioned = by_id(output.root(), 6);
    assert_eq!((positioned.rect.x, positioned.rect.y), (4.0, 2.0));
    let host = by_id(output.root(), 2);
    assert_eq!(host.overflow_clip().unwrap().rect(), host.rect);
    let replaced = by_id(output.root(), 5);
    assert!(replaced.is_image());
    let image = fragments
        .box_fragments
        .iter()
        .filter(|fragment| fragment.source == replaced.box_id())
        .collect::<Vec<_>>();
    assert_eq!(image.len(), 1);
    assert_eq!(
        image[0].geometry.border_rect,
        Rectangle {
            x: 100.0,
            y: 0.0,
            width: 25.0,
            height: 40.0
        }
    );
    assert_eq!(
        image[0].break_controls.unwrap().inside,
        BreakInside::AvoidColumn
    );
    let before = fragments
        .box_fragments
        .iter()
        .find(|fragment| fragment.source == by_id(output.root(), 4).box_id())
        .unwrap();
    assert_eq!(
        before.break_controls.unwrap().before,
        BreakBetween::AvoidColumn
    );
}

#[test]
fn multicol_reuses_line_fragments_and_replays_placement_after_retention() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("column-count", "2"),
            ("width", "100px"),
            ("column-gap", "20px"),
            ("font-size", "10px"),
            ("line-height", "12px"),
            ("padding-top", "4px"),
        ],
        vec![element(
            3,
            "span",
            vec![("background-color", "red")],
            vec![text(4, "aaaa bbbb cccc dddd")],
        )],
    )]);
    let style = css::build_style_tree(&dom, None);
    let input = LayoutPhaseInput::new(&style, 400.0, &TestMeasurer, None);
    let key = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    }
    .for_layout_input(&input);
    let output = layout_document(input);
    let fragments = output.fragments(&TestMeasurer);
    let host = by_id(output.root(), 2);
    let columns = &fragments.multi_columns[0].columns;
    assert_eq!(columns[0].contents, ColumnContents::Lines(0..2));
    assert_eq!(columns[1].contents, ColumnContents::Lines(2..4));
    let positions = |lines: &[crate::LineBox<'_, '_>]| {
        lines
            .iter()
            .map(|line| (line.rect.x, line.rect.y))
            .collect::<Vec<_>>()
    };
    let expected = vec![(0.0, 4.0), (0.0, 16.0), (60.0, 4.0), (60.0, 16.0)];
    let inline = &fragments.inline_fragments[0];
    assert_eq!(inline.owner, host.box_id());
    assert_eq!(positions(&inline.lines), expected);
    assert_eq!(
        positions(&crate::inline::layout_inline_paint_fragments(
            &TestMeasurer,
            host
        )),
        expected
    );
    let span = by_id(output.root(), 3);
    assert_eq!(
        fragments
            .box_fragments
            .iter()
            .filter(|fragment| fragment.source == span.box_id())
            .count(),
        4
    );

    let retained = RetainedLayoutArtifact::from_layout_output(key, &output);
    let fresh_style = css::build_style_tree(&dom, None);
    let materialized = retained.materialize(&fresh_style).unwrap();
    let snapshot = output.to_fragmentation_debug_snapshot(&TestMeasurer);
    assert!(snapshot.contains("lines=2..4"), "{snapshot}");
    assert_eq!(
        materialized.to_fragmentation_debug_snapshot(&TestMeasurer),
        snapshot
    );
    let layout = output.to_debug_snapshot();
    assert!(layout.contains("column-flow=lines"), "{layout}");
    assert_eq!(materialized.to_debug_snapshot(), layout);
}

#[test]
fn multicol_shared_floats_use_continuous_flow_but_independent_floats_stay_with_their_block() {
    let floated = |id| {
        element(
            id,
            "div",
            vec![("float", "left"), ("width", "10px"), ("height", "8px")],
            vec![],
        )
    };
    let group = |id, children| {
        element(
            id,
            "div",
            vec![
                ("column-count", "2"),
                ("width", "100px"),
                ("column-gap", "0"),
            ],
            children,
        )
    };
    let dom = doc(vec![
        group(
            2,
            vec![
                element(3, "div", vec![], vec![floated(4)]),
                block(5, "20px"),
            ],
        ),
        group(
            6,
            vec![
                block(7, "20px"),
                element(
                    8,
                    "div",
                    vec![("overflow", "hidden"), ("height", "20px")],
                    vec![floated(9)],
                ),
            ],
        ),
    ]);
    let style = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&style, 400.0, &TestMeasurer, None));
    let fragments = output.fragments(&TestMeasurer);
    assert_eq!(fragments.multi_columns.len(), 1);
    assert_eq!(
        fragments.multi_columns[0].owner,
        by_id(output.root(), 6).box_id()
    );
    assert_eq!(by_id(output.root(), 5).rect.width, 100.0);
    assert_eq!(by_id(output.root(), 8).rect.x, 50.0);
    assert_eq!(by_id(output.root(), 9).rect.x, 50.0);
    let snapshot = output.to_debug_snapshot();
    for (id, flow) in [(2, "continuous"), (6, "blocks")] {
        assert!(
            snapshot
                .lines()
                .any(|line| line.contains(&format!(" anchor-id={id} "))
                    && line.contains(&format!(" column-flow={flow} "))),
            "{snapshot}"
        );
    }
}

#[test]
fn multicol_resolves_relative_offsets_in_the_assigned_column() {
    let second = element(
        4,
        "div",
        vec![
            ("height", "20px"),
            ("width", "50%"),
            ("position", "relative"),
            ("left", "50%"),
        ],
        vec![],
    );
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("column-count", "2"),
            ("column-gap", "0"),
            ("width", "100px"),
        ],
        vec![block(3, "20px"), second],
    )]);
    let style = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&style, 400.0, &TestMeasurer, None));
    let host = by_id(output.root(), 2);
    let child = by_id(output.root(), 4);
    assert_eq!(child.rect.x, 50.0);
    assert_eq!(child.rect.width, 25.0);
    assert_eq!(child.border_box().unwrap().x, 75.0);
    let reference = output.containing_block_for(child.box_id()).unwrap();
    assert_eq!(
        reference.id,
        crate::ContainingBlockReference::Column {
            container: host.box_id(),
            index: 1
        }
    );
    assert_eq!(reference.origin, Some([50.0, 0.0]));
}

#[test]
fn multicol_sequential_auto_height_and_constrained_fill_use_different_breaks() {
    let dom = doc(vec![
        element(
            2,
            "div",
            vec![
                ("column-count", "2"),
                ("column-fill", "auto"),
                ("width", "100px"),
            ],
            vec![block(3, "20px"), block(4, "20px")],
        ),
        element(
            5,
            "div",
            vec![
                ("column-count", "2"),
                ("height", "25px"),
                ("width", "100px"),
            ],
            vec![
                block(6, "20px"),
                element(
                    7,
                    "div",
                    vec![("height", "20px"), ("margin-top", "8px")],
                    vec![],
                ),
                block(8, "20px"),
            ],
        ),
    ]);
    let style = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&style, 400.0, &TestMeasurer, None));
    let fragments = output.fragments(&TestMeasurer);
    let [auto, constrained] = fragments.multi_columns.as_slice() else {
        panic!("expected both containers")
    };
    assert_eq!(auto.columns.len(), 1);
    assert_eq!(auto.columns[0].rect.height, 40.0);
    assert_eq!(constrained.columns.len(), 3);
    assert!(constrained.columns[2].is_overflow);
    assert_eq!(constrained.columns[1].rect.height, 25.0);
    assert_eq!(
        by_id(output.root(), 7).rect.y,
        40.0,
        "capacity breaks discard the incoming margin"
    );
}

#[test]
fn multicol_balancing_accounts_for_the_trailing_margin_during_placement() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("column-count", "4"),
            ("column-gap", "0"),
            ("width", "100px"),
        ],
        vec![
            block(3, "10px"),
            block(4, "10px"),
            block(5, "10px"),
            element(
                6,
                "div",
                vec![("height", "10px"), ("margin-bottom", "5px")],
                vec![],
            ),
        ],
    )]);
    let style = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&style, 400.0, &TestMeasurer, None));
    let fragments = output.fragments(&TestMeasurer);
    let columns = &fragments.multi_columns[0].columns;
    assert_eq!(columns.len(), 4);
    assert!(
        columns
            .iter()
            .all(|column| column.rect.height == 15.0 && !column.is_overflow)
    );
    assert_eq!(by_id(output.root(), 6).rect.x, 75.0);
    assert_eq!(by_id(output.root(), 2).rect.height, 15.0);
}
