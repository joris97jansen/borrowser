use super::support::*;
use crate::inline::InlineFragment;
use crate::{
    LayoutPhaseInput, LayoutPhaseOutput, ReplacedElementInfoProvider, ReplacedKind,
    RetainedLayoutArtifact, RetainedLayoutKeySeed, layout_document, layout_inline_for_paint,
    replaced::intrinsic::IntrinsicSize,
};
use html::internal::Id;

fn layout<'s, 'd>(styled: &'s css::StyledNode<'d>) -> LayoutPhaseOutput<'s, 'd> {
    layout_document(LayoutPhaseInput::new(styled, 320.0, &TestMeasurer, None))
}

#[test]
fn nested_inline_items_keep_tree_order_and_first_space_style() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![("font-size", "10px")],
        vec![
            text(3, " \ta "),
            element(
                4,
                "span",
                vec![("font-size", "20px"), ("text-transform", "uppercase")],
                vec![
                    text(5, " \r\nb \t"),
                    element(
                        6,
                        "em",
                        vec![("font-size", "30px")],
                        vec![text(7, " \u{00a0}c \t")],
                    ),
                ],
            ),
            element(8, "i", vec![], vec![]),
            text(9, " d \u{000c}"),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    let snapshot = output.to_inline_items_debug_snapshot();
    assert_eq!(
        snapshot,
        concat!(
            "version: 3\n",
            "layout-inline-items\n",
            "context=b1 source=dom(2) items=13\n",
            "  box=b2 source=dom(3) text bytes=1 source-bytes=2..3 size=10px transform=none shaping=ScalarMapping white-space=normal normalization=text original=\"a\" processed=\"a\"\n",
            "  box=b2 source=dom(3) space source-bytes=3..4 white-space=normal normalization=collapsed wrap=true original=\" \" processed=\" \"\n",
            "  box=b3 source=dom(4) box-start\n",
            "  box=b4 source=dom(5) text bytes=1 source-bytes=3..4 size=20px transform=uppercase shaping=ScalarMapping white-space=normal normalization=text original=\"b\" processed=\"B\"\n",
            "  box=b4 source=dom(5) space source-bytes=4..5 white-space=normal normalization=collapsed wrap=true original=\" \" processed=\" \"\n",
            "  box=b5 source=dom(6) box-start\n",
            "  box=b6 source=dom(7) text bytes=3 source-bytes=1..4 size=30px transform=uppercase shaping=ScalarMapping white-space=normal normalization=text original=\"\\u{a0}c\" processed=\"\\u{a0}C\"\n",
            "  box=b6 source=dom(7) space source-bytes=4..5 white-space=normal normalization=collapsed wrap=true original=\" \" processed=\" \"\n",
            "  box=b5 source=dom(6) box-end\n",
            "  box=b3 source=dom(4) box-end\n",
            "  box=b7 source=dom(8) box-start\n",
            "  box=b7 source=dom(8) box-end\n",
            "  box=b8 source=dom(9) text bytes=1 source-bytes=1..2 size=10px transform=none shaping=ScalarMapping white-space=normal normalization=text original=\"d\" processed=\"d\"\n",
        ),
    );
    let key = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    }
    .for_viewport_width(320.0);
    let retained = RetainedLayoutArtifact::from_layout_output(key, &output)
        .materialize(&styled)
        .unwrap();
    assert_eq!(retained.to_inline_items_debug_snapshot(), snapshot);

    let owner = &output.root().children[0];
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    assert_eq!(lines.len(), 1);
    let fragments: Vec<_> = lines[0]
        .fragments
        .iter()
        .filter_map(|fragment| {
            let InlineFragment::Text {
                text, container, ..
            } = &fragment.kind
            else {
                return None;
            };
            Some((
                text.as_str(),
                container.expect("text owner").index(),
                fragment.advance_rect.rect().width,
            ))
        })
        .collect();
    assert_eq!(
        fragments,
        [
            ("a", 1, 5.0),
            (" ", 1, 5.0),
            ("B", 3, 10.0),
            (" ", 3, 10.0),
            ("\u{00a0}C", 5, 30.0),
            (" ", 5, 15.0),
            ("d", 1, 5.0),
        ],
    );
}

#[test]
fn anonymous_and_atomic_boxes_keep_separate_inline_contexts() {
    struct Images;

    impl ReplacedElementInfoProvider for Images {
        fn resolve_image_source(&self, _: Id, _: &str) -> Option<String> {
            None
        }

        fn intrinsic_for_img(&self, owner: Id) -> Option<IntrinsicSize> {
            match owner {
                Id(4) => Some(IntrinsicSize::raster([24, 12])),
                Id(6) => Some(IntrinsicSize::raster([16, 8])),
                _ => None,
            }
        }
    }

    let dom = doc(vec![element(
        2,
        "div",
        vec![],
        vec![
            text(3, "before "),
            element(4, "img", vec![], vec![]),
            element(5, "p", vec![], vec![element(6, "img", vec![], vec![])]),
            element(
                7,
                "span",
                vec![("display", "inline-block")],
                vec![text(8, "inside")],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(
        &styled,
        320.0,
        &TestMeasurer,
        Some(&Images),
    ));
    assert_eq!(
        output.to_inline_items_debug_snapshot(),
        concat!(
            "version: 3\n",
            "layout-inline-items\n",
            "context=b2 source=anonymous-block(anchor=2) items=3\n",
            "  box=b3 source=dom(3) text bytes=6 source-bytes=0..6 size=16px transform=none shaping=ScalarMapping white-space=normal normalization=text original=\"before\" processed=\"before\"\n",
            "  box=b3 source=dom(3) space source-bytes=6..7 white-space=normal normalization=collapsed wrap=true original=\" \" processed=\" \"\n",
            "  box=b4 source=dom(4) replaced kind=img\n",
            "context=b5 source=dom(5) items=1\n",
            "  box=b6 source=dom(6) replaced kind=img\n",
            "context=b7 source=anonymous-block(anchor=2) items=1\n",
            "  box=b8 source=dom(7) atomic-inline\n",
            "context=b8 source=dom(7) items=1\n",
            "  box=b9 source=dom(8) text bytes=6 source-bytes=0..6 size=16px transform=none shaping=ScalarMapping white-space=normal normalization=text original=\"inside\" processed=\"inside\"\n",
        ),
    );

    let host = &output.root().children[0];
    for (owner, node, count, size) in [
        (&host.children[0], Id(4), 3, (24.0, 12.0)),
        (&host.children[1], Id(6), 1, (16.0, 8.0)),
    ] {
        let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].fragments.len(), count);
        let fragment = &lines[0].fragments[count - 1];
        let InlineFragment::Replaced {
            kind: ReplacedKind::Img,
            layout: Some(image),
            ..
        } = fragment.kind
        else {
            panic!("expected the original image as one atomic fragment");
        };
        assert_eq!(image.direct_node_id(), Some(node));
        let rect = fragment.paint_rect.rect();
        assert_eq!((rect.width, rect.height), size);
    }
}

#[test]
fn unsupported_block_inside_inline_is_a_boundary_without_outer_items_from_its_children() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![],
        vec![element(
            3,
            "span",
            vec![],
            vec![
                text(4, "left "),
                element(5, "section", vec![], vec![text(6, "block")]),
                text(7, "right "),
                element(
                    8,
                    "span",
                    vec![("display", "none")],
                    vec![text(9, "hidden")],
                ),
                element(10, "span", vec![("position", "absolute")], vec![]),
                text(11, " last"),
            ],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    assert_eq!(
        output.to_inline_items_debug_snapshot(),
        concat!(
            "version: 3\n",
            "layout-inline-items\n",
            "context=b1 source=dom(2) items=7\n",
            "  box=b2 source=dom(3) box-start\n",
            "  box=b3 source=dom(4) text bytes=4 source-bytes=0..4 size=16px transform=none shaping=ScalarMapping white-space=normal normalization=text original=\"left\" processed=\"left\"\n",
            "  box=b4 source=dom(5) unsupported\n",
            "  box=b6 source=dom(7) text bytes=5 source-bytes=0..5 size=16px transform=none shaping=ScalarMapping white-space=normal normalization=text original=\"right\" processed=\"right\"\n",
            "  box=b6 source=dom(7) space source-bytes=5..6 white-space=normal normalization=collapsed wrap=true original=\" \" processed=\" \"\n",
            "  box=b8 source=dom(11) text bytes=4 source-bytes=1..5 size=16px transform=none shaping=ScalarMapping white-space=normal normalization=text original=\"last\" processed=\"last\"\n",
            "  box=b2 source=dom(3) box-end\n",
            "context=b4 source=dom(5) items=1\n",
            "  box=b5 source=dom(6) text bytes=5 source-bytes=0..5 size=16px transform=none shaping=ScalarMapping white-space=normal normalization=text original=\"block\" processed=\"block\"\n",
        ),
    );
}

#[test]
fn mixed_unicode_shaping_is_deferred_without_reordering_or_splitting_the_span() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![],
        vec![text(3, "A لاB e\u{0301} 👩‍💻 Z")],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    assert_eq!(
        output.to_inline_items_debug_snapshot(),
        concat!(
            "version: 3\n",
            "layout-inline-items\n",
            "context=b1 source=dom(2) items=9\n",
            "  box=b2 source=dom(3) text bytes=1 source-bytes=0..1 size=16px transform=none shaping=ScalarMapping white-space=normal normalization=text original=\"A\" processed=\"A\"\n",
            "  box=b2 source=dom(3) space source-bytes=1..2 white-space=normal normalization=collapsed wrap=true original=\" \" processed=\" \"\n",
            "  box=b2 source=dom(3) text bytes=5 source-bytes=2..7 size=16px transform=none shaping=DeferredUnicode white-space=normal normalization=text original=\"لاB\" processed=\"لاB\"\n",
            "  box=b2 source=dom(3) space source-bytes=7..8 white-space=normal normalization=collapsed wrap=true original=\" \" processed=\" \"\n",
            "  box=b2 source=dom(3) text bytes=3 source-bytes=8..11 size=16px transform=none shaping=DeferredUnicode white-space=normal normalization=text original=\"e\\u{301}\" processed=\"e\\u{301}\"\n",
            "  box=b2 source=dom(3) space source-bytes=11..12 white-space=normal normalization=collapsed wrap=true original=\" \" processed=\" \"\n",
            "  box=b2 source=dom(3) text bytes=11 source-bytes=12..23 size=16px transform=none shaping=DeferredUnicode white-space=normal normalization=text original=\"👩\\u{200d}💻\" processed=\"👩\\u{200d}💻\"\n",
            "  box=b2 source=dom(3) space source-bytes=23..24 white-space=normal normalization=collapsed wrap=true original=\" \" processed=\" \"\n",
            "  box=b2 source=dom(3) text bytes=1 source-bytes=24..25 size=16px transform=none shaping=ScalarMapping white-space=normal normalization=text original=\"Z\" processed=\"Z\"\n",
        )
    );

    let owner = &output.root().children[0];
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    let [line] = lines.as_slice() else {
        panic!("expected one line")
    };
    let text: String = line
        .fragments
        .iter()
        .map(|fragment| match &fragment.kind {
            InlineFragment::Text { text, .. } => text.as_str(),
            _ => panic!("expected text fragment"),
        })
        .collect();
    assert_eq!(text, "A لاB e\u{0301} 👩‍💻 Z");
}
