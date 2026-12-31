use super::support::*;
use crate::{
    BlockBoxGeometry, ContainingBlockId, FormattingContextId, FormattingContextKind,
    LayoutPhaseInput, OverflowKeyword, OverflowPolicy, PositioningScheme, Rectangle,
    SizeResolutionReason, layout_document,
};
use html::internal::Id;

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
    Rectangle {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn al4_single_auto_width_block_exposes_each_used_box_edge() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![
            ("width", "200px"),
            ("padding-left", "10px"),
            ("padding-top", "6px"),
            ("border-left-width", "2px"),
            ("border-left-style", "solid"),
            ("border-top-width", "1px"),
            ("border-top-style", "solid"),
        ],
        vec![element(
            3,
            "div",
            vec![
                ("height", "20px"),
                ("margin-left", "5px"),
                ("margin-right", "7px"),
                ("margin-top", "3px"),
                ("margin-bottom", "4px"),
                ("padding-left", "4px"),
                ("padding-right", "6px"),
                ("padding-top", "2px"),
                ("padding-bottom", "1px"),
                ("border-left-width", "1px"),
                ("border-left-style", "solid"),
                ("border-right-width", "2px"),
                ("border-right-style", "solid"),
                ("border-top-width", "3px"),
                ("border-top-style", "solid"),
                ("border-bottom-width", "4px"),
                ("border-bottom-style", "solid"),
            ],
            vec![],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 400.0, &TestMeasurer, None));
    let parent = &output.root().children[0];
    let child = &parent.children[0];

    assert_eq!(parent.rect, rect(0.0, 0.0, 212.0, 44.0));
    assert_eq!(
        child.containing_block().map(ContainingBlockId::box_id),
        Some(parent.box_id())
    );
    assert_eq!(
        child.formatting_context().map(FormattingContextId::box_id),
        Some(parent.box_id())
    );
    assert_eq!(child.establishes_formatting_context(), None);
    assert_eq!(
        child.block_box_geometry(),
        Some(BlockBoxGeometry {
            content: rect(22.0, 15.0, 175.0, 20.0),
            padding: rect(18.0, 13.0, 185.0, 23.0),
            border: rect(17.0, 10.0, 188.0, 30.0),
            margin: rect(12.0, 7.0, 200.0, 37.0),
        })
    );

    let snapshot = output.to_advanced_flow_debug_snapshot();
    assert!(snapshot.contains(
        "content-box=x=22.00 y=15.00 w=175.00 h=20.00 padding-box=x=18.00 y=13.00 w=185.00 h=23.00 margin-box=x=12.00 y=7.00 w=200.00 h=37.00"
    ));
}

#[test]
fn al4_percentage_block_heights_use_only_a_definite_content_box() {
    for (height, expected_child, expected_grandchild, reason) in [
        (
            "80px",
            40.0,
            20.0,
            SizeResolutionReason::PercentageOfDefiniteContainingBlock,
        ),
        (
            "0px",
            0.0,
            0.0,
            SizeResolutionReason::PercentageOfDefiniteContainingBlock,
        ),
        (
            "auto",
            12.0,
            12.0,
            SizeResolutionReason::DeferredIndefinitePercentage,
        ),
        (
            "100%",
            12.0,
            12.0,
            SizeResolutionReason::DeferredIndefinitePercentage,
        ),
    ] {
        let dom = doc(vec![element(
            2,
            "main",
            vec![
                ("width", "240px"),
                ("height", height),
                ("padding-top", "5px"),
            ],
            vec![
                element(
                    3,
                    "section",
                    vec![
                        ("width", "50%"),
                        ("height", "50%"),
                        ("margin-left", "10px"),
                        ("padding-top", "2px"),
                        ("overflow", "hidden"),
                    ],
                    vec![element(
                        4,
                        "div",
                        vec![("width", "50%"), ("height", "50%")],
                        vec![element(5, "div", vec![("height", "12px")], vec![])],
                    )],
                ),
                element(6, "div", vec![("height", "8px")], vec![]),
            ],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 400.0, &TestMeasurer, None));
        let parent = &output.root().children[0];
        let [child, sibling] = parent.children.as_slice() else {
            panic!("expected two block children");
        };
        let grandchild = &child.children[0];

        assert_eq!(
            child.rect,
            rect(10.0, 5.0, 120.0, expected_child + 2.0),
            "{height}"
        );
        assert_eq!(
            grandchild.rect,
            rect(10.0, 7.0, 60.0, expected_grandchild),
            "{height}"
        );
        assert_eq!(
            sibling.rect,
            rect(0.0, 7.0 + expected_child, 240.0, 8.0),
            "{height}"
        );
        let expected_parent = match height {
            "80px" => 85.0,
            "0px" => 5.0,
            _ => 27.0,
        };
        assert_eq!(parent.rect.height, expected_parent);
        for node in [child, grandchild] {
            assert_eq!(
                node.used_content_size.unwrap().block().preferred_reason(),
                reason
            );
        }

        assert_eq!(
            child.establishes_formatting_context(),
            Some(FormattingContextKind::Block)
        );
        assert_eq!(
            grandchild
                .formatting_context()
                .map(FormattingContextId::box_id),
            Some(child.box_id())
        );
        assert_eq!(child.overflow_clip().unwrap().rect(), child.rect);
    }
}

#[test]
fn al4_anonymous_runs_stack_in_order_as_neutral_block_children() {
    let dom = element(
        2,
        "main",
        vec![
            ("width", "200px"),
            ("padding-left", "8px"),
            ("padding-top", "4px"),
            ("padding-bottom", "6px"),
            ("overflow", "clip"),
        ],
        vec![
            text(3, "before"),
            element(4, "div", vec![("height", "20px")], vec![]),
            text(5, "after"),
        ],
    );
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 400.0, &TestMeasurer, None));
    let parent = output.root();
    let [before, block, after] = parent.children.as_slice() else {
        panic!("expected the block between two anonymous wrappers");
    };
    assert_eq!(
        parent.establishes_formatting_context(),
        Some(FormattingContextKind::Block)
    );
    for (wrapper, text_id) in [(before, Id(3)), (after, Id(5))] {
        assert!(wrapper.is_anonymous());
        assert_eq!(wrapper.children[0].direct_node_id(), Some(text_id));
        assert_eq!(
            wrapper
                .formatting_context()
                .map(FormattingContextId::box_id),
            Some(parent.box_id())
        );
        assert_eq!(wrapper.establishes_formatting_context(), None);
        assert!(wrapper.establishes_inline_formatting_context());
        assert_eq!(
            wrapper.overflow_policy(),
            OverflowPolicy::uniform(OverflowKeyword::Visible)
        );
        assert!(wrapper.rect.height > 0.0);
        assert_eq!(
            wrapper.block_box_geometry(),
            Some(BlockBoxGeometry {
                content: wrapper.rect,
                padding: wrapper.rect,
                border: wrapper.rect,
                margin: wrapper.rect,
            })
        );
        assert_eq!((wrapper.rect.x, wrapper.rect.width), (8.0, 200.0));
    }
    assert_eq!(before.rect.y, 4.0);
    assert_eq!(block.rect, rect(8.0, 4.0 + before.rect.height, 200.0, 20.0));
    assert!((after.rect.y - (block.rect.y + 20.0)).abs() < 0.001);
    assert!((parent.rect.height - (after.rect.y + after.rect.height + 6.0)).abs() < 0.001);
}

#[test]
fn al4_positioned_fallback_and_ignored_float_leave_block_flow_intact() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![],
        vec![
            element(
                3,
                "div",
                vec![
                    ("position", "absolute"),
                    ("height", "30px"),
                    ("overflow", "hidden"),
                ],
                vec![],
            ),
            element(
                4,
                "div",
                vec![
                    ("position", "relative"),
                    ("height", "10px"),
                    ("float", "right"),
                    ("top", "50px"),
                ],
                vec![],
            ),
            element(
                5,
                "div",
                vec![
                    ("position", "sticky"),
                    ("height", "10px"),
                    ("clear", "both"),
                    ("left", "50px"),
                ],
                vec![],
            ),
            element(
                6,
                "div",
                vec![
                    ("display", "inline-block"),
                    ("position", "fixed"),
                    ("height", "20px"),
                ],
                vec![],
            ),
            element(
                7,
                "img",
                vec![
                    ("position", "absolute"),
                    ("width", "20px"),
                    ("height", "15px"),
                ],
                vec![],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let parent = &output.root().children[0];
    let [absolute, relative, sticky, fixed, image] = parent.children.as_slice() else {
        panic!("expected all generated boxes");
    };
    assert_eq!(relative.positioning_scheme(), PositioningScheme::Relative);
    assert_eq!(sticky.positioning_scheme(), PositioningScheme::Sticky);
    assert_eq!(relative.rect, rect(0.0, 0.0, 100.0, 10.0));
    assert_eq!(relative.border_box(), Some(rect(0.0, 50.0, 100.0, 10.0)));
    assert_eq!(sticky.rect, rect(0.0, 10.0, 100.0, 10.0));
    assert_eq!(parent.rect.height, 20.0);

    assert_eq!(fixed.kind, crate::BoxKind::InlineBlock);
    assert_eq!(image.kind, crate::BoxKind::Block);
    assert_eq!(image.border_box(), Some(rect(0.0, 20.0, 20.0, 15.0)));
    assert_eq!(absolute.border_box(), Some(rect(0.0, 0.0, 0.0, 30.0)));
    assert!(absolute.overflow_clip().is_some());
    assert!(fixed.used_content_size.is_none());
    assert!(fixed.block_box_geometry().is_none());
    assert!(fixed.overflow_clip().is_none());
    for node in [absolute, fixed, image] {
        assert!(node.formatting_context().is_none());
        assert!(node.block_flow_placement().is_none());
    }
    let participants = output.out_of_flow_participants();
    assert_eq!(participants.len(), 3);
    assert_eq!(participants[0].box_id(), absolute.box_id());
    assert_eq!(participants[1].box_id(), fixed.box_id());
    assert_eq!(participants[2].box_id(), image.box_id());
    let hit = crate::hit_test(output.root(), (2.0, 0.0), &TestMeasurer).unwrap();
    assert_eq!(hit.node_id, Id(2));
}

#[test]
fn al4_nested_auto_height_retains_local_advances_at_large_offsets() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![],
        vec![
            element(3, "div", vec![("height", "33554432px")], vec![]),
            element(
                4,
                "div",
                vec![],
                vec![element(5, "div", vec![("height", "1px")], vec![])],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let nested = &output.root().children[0].children[1];

    assert_eq!(nested.rect.y, 33_554_432.0);
    assert_eq!(nested.rect.height, 1.0);
    assert_eq!(nested.children[0].rect.height, 1.0);
}

#[test]
fn al4_extreme_percentage_sizes_and_progression_remain_finite() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![("height", "2e38px")],
        vec![
            element(3, "div", vec![("height", "100%")], vec![]),
            element(
                4,
                "div",
                vec![("height", "200%"), ("margin-bottom", "1e38px")],
                vec![],
            ),
            element(
                5,
                "div",
                vec![("height", "10px"), ("padding-top", "1e38px")],
                vec![],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let children = &output.root().children[0].children;
    assert_eq!(children[0].rect.height, 2e38);
    assert_eq!(children[1].rect.height, f32::MAX);
    assert_eq!(
        children[1].block_box_geometry().unwrap().margin.height,
        f32::MAX
    );
    assert_eq!(children[2].rect.y, f32::MAX);
    assert_eq!(children[2].content_y(), f32::MAX);
    let _ = output.to_advanced_flow_debug_snapshot();
}

#[test]
fn al4_detached_positioned_root_has_no_used_geometry_or_hit() {
    let dom = element(
        2,
        "div",
        vec![("position", "fixed"), ("height", "10px")],
        vec![],
    );
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let root = output.root();

    assert_eq!(root.positioning_scheme(), PositioningScheme::Fixed);
    assert_eq!(root.rect.height, 0.0);
    assert!(root.block_box_geometry().is_none());
    assert!(output.out_of_flow_participants().is_empty());
    assert!(crate::hit_test(root, (0.0, 0.0), &TestMeasurer).is_none());
}

#[test]
fn al4_deferred_fixed_subtree_has_no_live_or_retained_geometry() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![],
        vec![
            element(
                3,
                "aside",
                vec![
                    ("position", "fixed"),
                    ("outline-width", "4px"),
                    ("outline-style", "solid"),
                ],
                vec![element(
                    4,
                    "section",
                    vec![("overflow", "hidden"), ("height", "30px")],
                    vec![],
                )],
            ),
            element(5, "footer", vec![("height", "10px")], vec![]),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let parent = &output.root().children[0];
    let positioned = &parent.children[0];
    let nested = &positioned.children[0];
    let sibling = &parent.children[1];

    assert_eq!(
        output.out_of_flow_participants()[0].box_id(),
        positioned.box_id()
    );
    assert!(nested.flow_participation().contributes_to_parent_flow());
    assert_eq!(
        nested.overflow_policy(),
        OverflowPolicy::uniform(OverflowKeyword::Hidden)
    );
    assert_eq!(sibling.border_box(), Some(rect(0.0, 0.0, 100.0, 10.0)));
    for deferred in [positioned, nested] {
        assert_eq!(deferred.rect, rect(0.0, 0.0, 0.0, 0.0));
        assert!(deferred.border_box().is_none());
        assert!(deferred.overflow_clip().is_none());
    }

    let advanced = output.to_advanced_flow_debug_snapshot();
    let nested_row = advanced
        .lines()
        .find(|line| line.contains("source=dom(4)"))
        .unwrap();
    assert!(nested_row.contains("clip=none"));
    assert!(
        nested_row.contains("border-box=none content-box=none padding-box=none margin-box=none")
    );
    let key = crate::RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    }
    .for_viewport_width(100.0);
    let artifact = crate::RetainedLayoutArtifact::from_layout_output(key, &output);
    let parent = artifact.root().children().next().unwrap();
    let mut children = parent.children();
    let positioned = children.next().unwrap();
    let nested = positioned.children().next().unwrap();
    assert!(positioned.border_box().is_none());
    assert!(nested.border_box().is_none());
    assert_eq!(children.next().unwrap().border_box(), sibling.border_box());
    assert_eq!(
        artifact
            .materialize(&styled)
            .unwrap()
            .to_advanced_flow_debug_snapshot(),
        advanced
    );
}
