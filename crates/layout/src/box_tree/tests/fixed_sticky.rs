use css::build_style_tree;
use html::internal::Id;

use crate::{
    ContainingBlockReference, CssPx, LayoutPhaseInput, Rectangle, RetainedLayoutArtifact,
    RetainedLayoutKeySeed, layout_document,
};

use super::support::{TestMeasurer, doc, element, find_layout_by_direct_node_id};

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
    Rectangle {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn an6_fixed_start_insets_use_viewport_and_allow_positioned_descendants() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![
            ("position", "relative"),
            ("left", "23px"),
            ("top", "7px"),
            ("margin-left", "41px"),
            ("width", "90px"),
        ],
        vec![
            element(
                3,
                "span",
                vec![
                    ("display", "inline"),
                    ("position", "fixed"),
                    ("top", "8px"),
                    ("left", "10%"),
                    ("width", "40px"),
                    ("height", "30px"),
                ],
                vec![element(
                    4,
                    "div",
                    vec![
                        ("position", "absolute"),
                        ("top", "50%"),
                        ("left", "25%"),
                        ("width", "5px"),
                        ("height", "6px"),
                    ],
                    vec![],
                )],
            ),
            element(5, "div", vec![("height", "12px")], vec![]),
        ],
    )]);
    let styled = build_style_tree(&dom, None);
    let output = layout_document(
        LayoutPhaseInput::new(&styled, 300.0, &TestMeasurer, None)
            .with_viewport_height(CssPx::new(200.0)),
    );
    let by_id = |id| find_layout_by_direct_node_id(output.root(), Id(id)).unwrap();
    assert_eq!(by_id(3).kind, crate::BoxKind::Block);
    assert!(by_id(3).establishes_formatting_context().is_some());
    assert_eq!(by_id(3).border_box(), Some(rect(30.0, 8.0, 40.0, 30.0)));
    assert_eq!(by_id(4).border_box(), Some(rect(40.0, 23.0, 5.0, 6.0)));
    assert_eq!(by_id(5).border_box(), Some(rect(64.0, 7.0, 90.0, 12.0)));
    assert_eq!(output.content_height(), 12.0);
    assert_eq!(
        output.containing_block_for(by_id(3).box_id()).unwrap().id,
        ContainingBlockReference::FixedViewport
    );
    assert_eq!(
        output.containing_block_for(by_id(4).box_id()).unwrap().id,
        ContainingBlockReference::PaddingBox(by_id(3).box_id())
    );
}

#[test]
fn an6_fixed_end_insets_use_viewport_size_and_fall_back_to_the_static_anchor() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![
            ("position", "relative"),
            ("top", "5px"),
            ("height", "500px"),
        ],
        vec![
            element(3, "div", vec![("height", "17px")], vec![]),
            element(
                4,
                "div",
                vec![
                    ("position", "fixed"),
                    ("right", "10%"),
                    ("bottom", "25%"),
                    ("width", "40px"),
                    ("height", "10px"),
                ],
                vec![],
            ),
        ],
    )]);
    let styled = build_style_tree(&dom, None);
    for (height, y) in [(Some(200.0), 140.0), (Some(0.0), -10.0), (None, 22.0)] {
        let output = layout_document(
            LayoutPhaseInput::new(&styled, 300.0, &TestMeasurer, None)
                .with_viewport_height(height.and_then(CssPx::new)),
        );
        let fixed = find_layout_by_direct_node_id(output.root(), Id(4)).unwrap();
        assert_eq!(fixed.border_box(), Some(rect(230.0, y, 40.0, 10.0)));
        assert_eq!(output.content_height(), 500.0);
    }
}

#[test]
fn an6_sticky_insets_remain_unresolved_and_debug_evidence_survives_retention() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![("height", "80px"), ("overflow", "auto")],
        vec![
            element(3, "div", vec![("height", "5px")], vec![]),
            element(
                4,
                "div",
                vec![
                    ("position", "sticky"),
                    ("top", "50%"),
                    ("bottom", "-3px"),
                    ("left", "20px"),
                    ("height", "10px"),
                ],
                vec![element(
                    5,
                    "div",
                    vec![
                        ("position", "absolute"),
                        ("top", "2px"),
                        ("left", "3px"),
                        ("width", "4px"),
                        ("height", "2px"),
                    ],
                    vec![],
                )],
            ),
            element(
                6,
                "div",
                vec![("position", "fixed"), ("top", "3px"), ("left", "4px")],
                vec![],
            ),
            element(7, "div", vec![("height", "90px")], vec![]),
        ],
    )]);
    let styled = build_style_tree(&dom, None);
    let run = || layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let output = run();
    let by_id = |id| find_layout_by_direct_node_id(output.root(), Id(id)).unwrap();
    let sticky = by_id(4);
    assert_eq!(sticky.flow_border_box(), Some(rect(0.0, 5.0, 100.0, 10.0)));
    assert_eq!(sticky.border_box(), sticky.flow_border_box());
    assert_eq!(by_id(5).border_box(), Some(rect(3.0, 7.0, 4.0, 2.0)));
    assert_eq!(by_id(7).border_box(), Some(rect(0.0, 15.0, 100.0, 90.0)));
    assert_eq!(
        output.containing_block_for(sticky.box_id()).unwrap().id,
        ContainingBlockReference::ContentBox(by_id(2).box_id())
    );
    let snapshot = output.to_fixed_sticky_positioning_debug_snapshot();
    let rows: Vec<_> = snapshot.lines().skip(2).collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].starts_with("sticky b3 containing-block=content:b1 scroll-adjustment=deferred insets=(top=50% right=auto bottom=-3px left=20px)"), "{snapshot}");
    assert!(rows[1].starts_with("fixed b5 containing-block=fixed-viewport origin=(0.00,0.00)"));
    assert!(rows[1].contains("insets=(top=3.00px right=auto bottom=auto left=4.00px)"));
    assert_eq!(snapshot, run().to_fixed_sticky_positioning_debug_snapshot());

    let key = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    }
    .for_viewport_width(100.0);
    let artifact = RetainedLayoutArtifact::from_layout_output(key, &output);
    let replayed = artifact.materialize(&styled).unwrap();
    assert_eq!(
        snapshot,
        replayed.to_fixed_sticky_positioning_debug_snapshot()
    );
}
