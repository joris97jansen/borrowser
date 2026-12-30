use css::build_style_tree;
use html::internal::Id;

use crate::{
    CssPx, LayoutPhaseInput, Rectangle, RetainedLayoutArtifact, RetainedLayoutKeySeed,
    layout_document,
};

use super::support::{TestMeasurer, doc, element, find_layout_by_direct_node_id, text};

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
    Rectangle {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn an4_insets_move_visual_boxes_without_changing_normal_flow() {
    let cases = [
        (vec![("top", "7px"), ("left", "12px")], [12.0, 7.0]),
        (vec![("bottom", "6px"), ("right", "5px")], [-5.0, -6.0]),
        (vec![("top", "auto"), ("left", "auto")], [0.0, 0.0]),
        (
            vec![
                ("top", "10%"),
                ("right", "99px"),
                ("bottom", "80px"),
                ("left", "-25%"),
            ],
            [-50.0, 12.0],
        ),
        (vec![("top", "0px"), ("bottom", "3px")], [0.0, 0.0]),
        (vec![("right", "-5px"), ("bottom", "-4px")], [5.0, 4.0]),
    ];
    let children = cases
        .iter()
        .enumerate()
        .map(|(index, (insets, _))| {
            let mut style = vec![("display", "block"), ("width", "20px"), ("height", "10px")];
            style.push(("position", "relative"));
            style.extend(insets);
            element(index as u32 + 2, "div", style, vec![])
        })
        .chain(std::iter::once(element(
            20,
            "div",
            vec![
                ("display", "block"),
                ("position", "sticky"),
                ("top", "50px"),
            ],
            vec![],
        )))
        .collect();
    let dom = element(
        1,
        "main",
        vec![
            ("display", "block"),
            ("width", "200px"),
            ("height", "120px"),
            ("padding-left", "3px"),
            ("padding-top", "4px"),
        ],
        children,
    );
    let styled = build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));

    for (index, (_, [dx, dy])) in cases.iter().enumerate() {
        let child = &output.root().children[index];
        let y = 4.0 + index as f32 * 10.0;
        assert_eq!(child.flow_border_box(), Some(rect(3.0, y, 20.0, 10.0)));
        assert_eq!(child.block_box_geometry().unwrap().border, child.rect);
        assert_eq!(child.border_box(), Some(rect(3.0 + dx, y + dy, 20.0, 10.0)));
    }
    let sticky = output.root().children.last().unwrap();
    assert_eq!(sticky.rect.y, 64.0);
    assert_eq!(sticky.border_box(), sticky.flow_border_box());
    assert_eq!(output.content_height(), 124.0);
}

#[test]
fn an4_nested_offsets_and_initial_percentage_bases_survive_retention() {
    let dom = doc(vec![element(
        2,
        "html",
        vec![
            ("display", "block"),
            ("position", "relative"),
            ("top", "10%"),
            ("bottom", "5px"),
            ("left", "10%"),
        ],
        vec![element(
            3,
            "div",
            vec![
                ("display", "block"),
                ("position", "relative"),
                ("top", "50%"),
                ("bottom", "3px"),
                ("right", "4px"),
            ],
            vec![
                element(
                    4,
                    "p",
                    vec![("display", "block"), ("height", "10px")],
                    vec![],
                ),
                element(5, "aside", vec![("position", "absolute")], vec![]),
            ],
        )],
    )]);
    let styled = build_style_tree(&dom, None);
    let input = || LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None);
    let layout = || layout_document(input().with_viewport_height(CssPx::new(200.0)));
    let output = layout();
    let html = &output.root().children[0];
    let child = &html.children[0];

    assert_eq!(html.flow_border_box(), Some(rect(0.0, 0.0, 320.0, 10.0)));
    assert_eq!(html.border_box(), Some(rect(32.0, 20.0, 320.0, 10.0)));
    // The parent's auto height contributes to flow but leaves the percentage
    // inset unresolved. The opposite bottom inset supplies the local offset.
    assert_eq!(child.border_box(), Some(rect(28.0, 17.0, 320.0, 10.0)));
    assert_eq!(child.children[0].border_box(), child.border_box());
    assert_eq!(
        child.children[1].border_box(),
        Some(rect(28.0, 27.0, 0.0, 0.0))
    );
    assert_eq!(output.document_rect(), rect(0.0, 0.0, 320.0, 10.0));

    let without_height = layout_document(input());
    assert_eq!(
        without_height.root().children[0].border_box(),
        Some(rect(32.0, -5.0, 320.0, 10.0))
    );
    let zero_height = layout_document(input().with_viewport_height(Some(CssPx::ZERO)));
    assert_eq!(
        zero_height.root().children[0].border_box(),
        Some(rect(32.0, 0.0, 320.0, 10.0))
    );

    let snapshot = output.to_relative_positioning_debug_snapshot();
    assert_eq!(
        snapshot,
        concat!(
            "version: 1\nlayout-relative-positioning\n",
            "b1 flow=x=0.00 y=0.00 w=320.00 h=10.00 offset=(32.00,20.00) ",
            "visual=x=32.00 y=20.00 w=320.00 h=10.00\n",
            "b2 flow=x=0.00 y=0.00 w=320.00 h=10.00 offset=(-4.00,-3.00) ",
            "visual=x=28.00 y=17.00 w=320.00 h=10.00\n",
        ),
    );
    assert_eq!(layout().to_relative_positioning_debug_snapshot(), snapshot);

    let key = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    };
    let artifact = RetainedLayoutArtifact::from_layout_output(
        key.for_viewport(320.0, CssPx::new(200.0)),
        &output,
    );
    let restyled = build_style_tree(&dom, None);
    assert_eq!(
        artifact
            .materialize(&restyled)
            .unwrap()
            .to_relative_positioning_debug_snapshot(),
        snapshot,
    );
}

#[test]
fn an4_flex_item_offsets_leave_the_next_item_at_its_flow_position() {
    let dom = element(
        1,
        "div",
        vec![("display", "flex"), ("width", "100px"), ("height", "50px")],
        vec![
            element(
                2,
                "div",
                vec![
                    ("display", "block"),
                    ("position", "relative"),
                    ("top", "5px"),
                    ("left", "10%"),
                    ("width", "20px"),
                    ("height", "20px"),
                ],
                vec![],
            ),
            element(
                3,
                "div",
                vec![("display", "block"), ("width", "20px"), ("height", "20px")],
                vec![],
            ),
        ],
    );
    let styled = build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let [first, second] = output.root().children.as_slice() else {
        panic!("expected two flex items");
    };
    assert_eq!(first.flow_border_box(), Some(rect(0.0, 0.0, 20.0, 20.0)));
    assert_eq!(first.border_box(), Some(rect(10.0, 5.0, 20.0, 20.0)));
    assert_eq!(second.border_box(), Some(rect(20.0, 0.0, 20.0, 20.0)));
}

#[test]
fn an4_inline_insets_are_deferred_and_fragments_follow_the_block_host() {
    let dom = |inset| {
        element(
            1,
            "div",
            vec![
                ("display", "block"),
                ("position", "relative"),
                ("top", "4px"),
                ("left", "3px"),
            ],
            vec![
                element(
                    2,
                    "span",
                    vec![
                        ("display", "inline"),
                        ("position", "relative"),
                        ("left", inset),
                        ("top", inset),
                    ],
                    vec![text(3, "left")],
                ),
                element(
                    4,
                    "span",
                    vec![
                        ("display", "inline-block"),
                        ("position", "relative"),
                        ("left", inset),
                        ("top", inset),
                        ("width", "10px"),
                    ],
                    vec![],
                ),
                text(5, "right"),
            ],
        )
    };
    let observe = |inset| {
        let dom = dom(inset);
        let styled = build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
        let root = output.root();
        for id in [2, 4] {
            let child = find_layout_by_direct_node_id(root, Id(id)).unwrap();
            assert!(child.relative_placement.offset.is_none());
        }
        let fragments = |rect| {
            crate::layout_inline_for_paint(&TestMeasurer, rect, root)
                .into_iter()
                .flat_map(|line| line.fragments)
                .map(|fragment| fragment.paint_rect.rect())
                .collect::<Vec<_>>()
        };
        let flow = fragments(root.rect);
        let visual = fragments(root.visual_content_rect());
        assert_eq!(flow.len(), 4);
        for (flow, visual) in flow.into_iter().zip(&visual) {
            assert_eq!(
                *visual,
                rect(flow.x + 3.0, flow.y + 4.0, flow.width, flow.height)
            );
        }
        visual
    };
    assert_eq!(observe("40px"), observe("auto"));
}

#[test]
fn an4_hit_testing_uses_the_shifted_content_position() {
    let dom = element(
        1,
        "div",
        vec![("display", "block")],
        vec![element(
            2,
            "div",
            vec![
                ("display", "block"),
                ("position", "relative"),
                ("left", "40px"),
                ("width", "100px"),
            ],
            vec![text(3, "hello")],
        )],
    );
    let styled = build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let root = output.root();
    let moved = &root.children[0];
    let lines = crate::layout_inline_for_paint(&TestMeasurer, moved.visual_content_rect(), moved);
    let text = lines[0].fragments[0].paint_rect.rect();
    let flow_lines = crate::layout_inline_for_paint(&TestMeasurer, moved.rect, moved);
    assert_eq!(
        text.x - flow_lines[0].fragments[0].paint_rect.rect().x,
        40.0
    );
    let point = (text.x + 2.0, text.y + 1.0);
    let hit = crate::hit_test::hit_test(root, point, &TestMeasurer).unwrap();
    assert_eq!(hit.kind, crate::HitKind::Text, "{hit:?}");
    assert_eq!(hit.fragment_rect, text);
    let original = crate::hit_test::hit_test(root, (2.0, point.1), &TestMeasurer).unwrap();
    assert_eq!(original.node_id, Id(1));
}
