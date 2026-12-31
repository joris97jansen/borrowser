use css::build_style_tree;
use html::internal::Id;

use crate::replaced::intrinsic::IntrinsicSize;
use crate::{
    AvailableSize, ContainingBlockReference, CssPx, LayoutPhaseInput, Rectangle,
    ReplacedElementInfoProvider, RetainedLayoutArtifact, RetainedLayoutKeySeed, layout_document,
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
fn an5_absolute_insets_stretch_and_nest_against_positioned_padding_edges() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![
            ("position", "relative"),
            ("left", "20px"),
            ("top", "-6px"),
            ("margin-left", "10px"),
            ("width", "180px"),
            ("height", "100px"),
            ("padding-top", "10px"),
            ("padding-right", "10px"),
            ("padding-bottom", "10px"),
            ("padding-left", "10px"),
            ("border-top-width", "2px"),
            ("border-top-style", "solid"),
            ("border-right-width", "2px"),
            ("border-right-style", "solid"),
            ("border-bottom-width", "2px"),
            ("border-bottom-style", "solid"),
            ("border-left-width", "2px"),
            ("border-left-style", "solid"),
        ],
        vec![element(
            3,
            "div",
            vec![("height", "12px"), ("margin-left", "35px")],
            vec![
                element(
                    4,
                    "span",
                    vec![
                        ("position", "absolute"),
                        ("right", "10%"),
                        ("bottom", "25%"),
                        ("width", "40px"),
                        ("height", "20px"),
                        ("margin-right", "4px"),
                    ],
                    vec![element(
                        5,
                        "div",
                        vec![
                            ("position", "absolute"),
                            ("left", "25%"),
                            ("top", "50%"),
                            ("width", "10px"),
                            ("height", "4px"),
                        ],
                        vec![],
                    )],
                ),
                element(
                    6,
                    "div",
                    vec![
                        ("position", "absolute"),
                        ("left", "-8px"),
                        ("right", "10px"),
                        ("top", "10px"),
                        ("bottom", "20px"),
                        ("padding-top", "2px"),
                        ("padding-right", "2px"),
                        ("padding-bottom", "2px"),
                        ("padding-left", "2px"),
                        ("margin-top", "3px"),
                        ("margin-right", "3px"),
                        ("margin-bottom", "3px"),
                        ("margin-left", "3px"),
                    ],
                    vec![element(
                        7,
                        "div",
                        vec![("width", "50%"), ("height", "50%")],
                        vec![],
                    )],
                ),
                element(
                    8,
                    "div",
                    vec![
                        ("position", "absolute"),
                        ("top", "5px"),
                        ("right", "5px"),
                        ("bottom", "5px"),
                        ("left", "5px"),
                        ("width", "30px"),
                        ("height", "12px"),
                    ],
                    vec![],
                ),
            ],
        )],
    )]);
    let styled = build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let by_id = |id| find_layout_by_direct_node_id(output.root(), Id(id)).unwrap();
    let border = |id| by_id(id).border_box().unwrap();
    assert_eq!(border(2), rect(30.0, -6.0, 204.0, 124.0));
    assert_eq!(border(3), rect(77.0, 6.0, 145.0, 12.0));
    assert_eq!(border(4), rect(168.0, 66.0, 40.0, 20.0));
    assert_eq!(border(5), rect(178.0, 76.0, 10.0, 4.0));
    assert_eq!(border(6), rect(27.0, 9.0, 192.0, 84.0));
    assert_eq!(border(7), rect(29.0, 11.0, 94.0, 40.0));
    assert_eq!(border(8), rect(37.0, 1.0, 30.0, 12.0));
    assert_eq!(output.content_height(), 124.0);
    assert_eq!(output.out_of_flow_participants().len(), 4);
    for id in [4, 5, 6, 8] {
        assert!(by_id(id).has_absolute_placement());
        assert!(by_id(id).block_flow_placement().is_none());
    }
    let cb = output.containing_block_for(by_id(4).box_id()).unwrap();
    assert_eq!(
        cb.id,
        ContainingBlockReference::PaddingBox(by_id(2).box_id())
    );
    assert_eq!(cb.origin, Some([12.0, 2.0]));
    let key = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    };
    let artifact = RetainedLayoutArtifact::from_layout_output(
        key.for_initial_containing_block(output.initial_containing_block()),
        &output,
    );
    assert!(!artifact.contains_frame_local_box_id_debug_text());
    assert_eq!(
        artifact
            .materialize(&styled)
            .unwrap()
            .to_absolute_positioning_debug_snapshot(),
        output.to_absolute_positioning_debug_snapshot(),
    );
}

#[test]
fn an5_absolute_uses_initial_reference_and_static_block_cursor_with_indefinite_height() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![("margin-left", "11px"), ("padding-top", "2px")],
        vec![
            element(
                3,
                "div",
                vec![("height", "20px"), ("margin-bottom", "5px")],
                vec![],
            ),
            element(
                4,
                "div",
                vec![
                    ("position", "absolute"),
                    ("bottom", "10px"),
                    ("width", "115%"),
                    ("height", "30px"),
                    ("margin-top", "3px"),
                    ("margin-left", "2px"),
                ],
                vec![],
            ),
            element(
                5,
                "div",
                vec![
                    ("position", "absolute"),
                    ("left", "10%"),
                    ("top", "25%"),
                    ("width", "10px"),
                    ("height", "80px"),
                ],
                vec![],
            ),
            element(
                6,
                "div",
                vec![("height", "9px"), ("margin-top", "7px")],
                vec![],
            ),
        ],
    )]);
    let styled = build_style_tree(&dom, None);
    for (height, y4, y5) in [(None, 30.0, 27.0), (CssPx::new(120.0), 80.0, 30.0)] {
        let output = layout_document(
            LayoutPhaseInput::new(&styled, 200.0, &TestMeasurer, None).with_viewport_height(height),
        );
        let by_id = |id| find_layout_by_direct_node_id(output.root(), Id(id)).unwrap();
        assert_eq!(by_id(4).border_box(), Some(rect(13.0, y4, 230.0, 30.0)));
        assert_eq!(by_id(5).border_box(), Some(rect(20.0, y5, 10.0, 80.0)));
        assert_eq!(by_id(6).rect.y, 29.0);
        assert_eq!(output.content_height(), 38.0);
        let cb = output.containing_block_for(by_id(4).box_id()).unwrap();
        assert_eq!(cb.id, ContainingBlockReference::Initial);
        assert_eq!(
            cb.block_size,
            height.map_or(AvailableSize::Indefinite, AvailableSize::Definite)
        );
    }
}

#[test]
fn an5_absolute_intrinsic_width_and_content_height_survive_retention() {
    let dom = doc(vec![element(
        2,
        "span",
        vec![
            ("display", "inline"),
            ("position", "absolute"),
            ("right", "15px"),
            ("bottom", "10px"),
            ("font-size", "10px"),
        ],
        vec![text(3, "hello world")],
    )]);
    let styled = build_style_tree(&dom, None);
    let run = || {
        layout_document(
            LayoutPhaseInput::new(&styled, 55.0, &TestMeasurer, None)
                .with_viewport_height(CssPx::new(80.0)),
        )
    };
    let output = run();
    let placed = &output.root().children[0];
    assert_eq!(placed.border_box(), Some(rect(0.0, 38.0, 40.0, 32.0)));
    assert_eq!(output.content_height(), 0.0);
    let snapshot = output.to_absolute_positioning_debug_snapshot();
    assert!(snapshot.contains("b1 containing-block=initial origin=(0.00,0.00)"));
    assert!(
        snapshot.contains(
            "static=(0.00,0.00) insets=(top=auto right=15.00px bottom=10.00px left=auto)"
        )
    );
    assert!(snapshot.contains("rect=x=0.00 y=38.00 w=40.00 h=32.00"));
    assert_eq!(snapshot, run().to_absolute_positioning_debug_snapshot());

    let key = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    };
    let artifact = RetainedLayoutArtifact::from_layout_output(
        key.for_initial_containing_block(output.initial_containing_block()),
        &output,
    );
    let replay = artifact.materialize(&styled).unwrap();
    assert_eq!(
        replay.out_of_flow_participants(),
        output.out_of_flow_participants()
    );
    assert_eq!(replay.to_absolute_positioning_debug_snapshot(), snapshot);
}

struct NaturalImage;

impl ReplacedElementInfoProvider for NaturalImage {
    fn resolve_image_source(&self, _: Id, _: &str) -> Option<String> {
        None
    }

    fn intrinsic_for_img(&self, owner: Id) -> Option<IntrinsicSize> {
        (owner == Id(3)).then(|| IntrinsicSize::raster([80, 40]))
    }
}

#[test]
fn an5_absolute_image_preserves_intrinsic_ratio_and_ignores_opposing_insets_for_auto_size() {
    let dom = doc(vec![element(
        2,
        "main",
        vec![("height", "8px")],
        vec![element(
            3,
            "img",
            vec![
                ("position", "absolute"),
                ("left", "7px"),
                ("right", "13px"),
                ("bottom", "5px"),
                ("height", "20%"),
                ("padding-top", "2px"),
                ("padding-right", "2px"),
                ("padding-bottom", "2px"),
                ("padding-left", "2px"),
            ],
            vec![],
        )],
    )]);
    let styled = build_style_tree(&dom, None);
    let output = layout_document(
        LayoutPhaseInput::new(&styled, 200.0, &TestMeasurer, Some(&NaturalImage))
            .with_viewport_height(CssPx::new(100.0)),
    );
    let image = find_layout_by_direct_node_id(output.root(), Id(3)).unwrap();
    let border = image.border_box().unwrap();
    assert_eq!(border, rect(7.0, 71.0, 44.0, 24.0));
    assert_eq!(
        image.image_content_rect_at(border),
        Some(rect(9.0, 73.0, 40.0, 20.0))
    );
    assert_eq!(output.content_height(), 8.0);
}

#[test]
fn an5_absolute_atomic_scope_requires_a_local_positioned_reference() {
    let atomic = |id, position, child| {
        element(
            id,
            "span",
            vec![
                ("display", "inline-block"),
                ("position", position),
                ("width", "35px"),
                ("height", "20px"),
            ],
            vec![element(
                child,
                "span",
                vec![
                    ("position", "absolute"),
                    ("left", "3px"),
                    ("top", "4px"),
                    ("width", "5px"),
                    ("height", "6px"),
                ],
                vec![],
            )],
        )
    };
    let dom = doc(vec![element(
        2,
        "main",
        vec![("display", "block")],
        vec![atomic(3, "relative", 4), atomic(5, "static", 6)],
    )]);
    let styled = build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let by_id = |id| find_layout_by_direct_node_id(output.root(), Id(id)).unwrap();
    assert_eq!(by_id(4).border_box(), Some(rect(3.0, 4.0, 5.0, 6.0)));
    assert_eq!(by_id(6).border_box(), None);
    assert_eq!(output.out_of_flow_participants().len(), 2);
    assert!(
        output
            .to_absolute_positioning_debug_snapshot()
            .contains("b5 deferred")
    );
}
