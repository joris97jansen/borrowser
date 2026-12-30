use super::support::*;
use crate::inline::{InlineFragment, LineEnd};
use crate::{
    LayoutPhaseInput, LineBox, Rectangle, RetainedLayoutArtifact, RetainedLayoutKeySeed,
    layout_document, layout_inline_for_paint,
};
use html::internal::Id;

fn block(width: &str, children: Vec<html::Node>) -> html::Node {
    element(
        2,
        "div",
        vec![("width", width), ("font-size", "10px")],
        children,
    )
}

fn line_text(line: &LineBox<'_, '_>) -> String {
    line.fragments
        .iter()
        .filter_map(|fragment| match &fragment.kind {
            InlineFragment::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn al7_collapsed_space_is_measured_only_inside_an_exact_fit_line() {
    let dom = doc(vec![block("33px", vec![text(3, " \tab  \r\ncd  ")])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    let [line] = lines.as_slice() else {
        panic!("expected one line");
    };
    assert_eq!(owner.rect.height, 20.0);
    assert_eq!(
        line.rect,
        Rectangle {
            x: 4.0,
            y: 4.0,
            width: 25.0,
            height: 12.0
        }
    );
    assert_eq!((line.baseline, line.ascent, line.descent), (13.0, 9.0, 3.0));
    assert_eq!(line.end, LineEnd::EndOfContent);
    assert_eq!(line_text(line), "ab cd");
}

#[test]
fn al7_wraps_at_spaces_and_preserves_nested_inline_ownership() {
    let dom = doc(vec![block(
        "38px",
        vec![
            element_with_attributes(
                3,
                html::ElementNamespace::Html,
                "a",
                vec![("href", "/next")],
                vec![("text-decoration-line", "underline")],
                vec![
                    element(4, "em", vec![], vec![text(5, " one \t two")]),
                    text(6, " longword"),
                ],
            ),
            text(7, " x "),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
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
    let expected = concat!(
        "version: 1\n",
        "layout-inline-lines\n",
        "context=b1 source=dom(2) width=38.00 lines=4\n",
        "  line=0 x=4.00 y=4.00 w=15.00 h=12.00 baseline=13.00 ascent=9.00 descent=3.00 end=soft-wrap\n",
        "    text container=b3 bytes=3 advance=15.00\n",
        "  line=1 x=4.00 y=16.00 w=15.00 h=12.00 baseline=25.00 ascent=9.00 descent=3.00 end=soft-wrap\n",
        "    text container=b3 bytes=3 advance=15.00\n",
        "  line=2 x=4.00 y=28.00 w=40.00 h=12.00 baseline=37.00 ascent=9.00 descent=3.00 end=soft-wrap\n",
        "    text container=b2 bytes=8 advance=40.00\n",
        "  line=3 x=4.00 y=40.00 w=5.00 h=12.00 baseline=49.00 ascent=9.00 descent=3.00 end=end-of-content\n",
        "    text container=b1 bytes=1 advance=5.00\n",
    );
    for output in [&output, &retained] {
        assert_eq!(
            output.to_inline_lines_debug_snapshot(&TestMeasurer),
            expected
        );
        let owner = &output.root().children[0];
        assert_eq!(owner.rect.height, 56.0);
        let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
        assert_eq!(
            lines.iter().map(line_text).collect::<Vec<_>>(),
            ["one", "two", "longword", "x"]
        );
        for line in &lines[..3] {
            assert!(matches!(
                line.fragments[0].kind,
                InlineFragment::Text {
                    decoration: Some(_),
                    ..
                }
            ));
        }
        let hit = crate::hit_test(owner, (5.0, 17.0), &TestMeasurer).unwrap();
        assert_eq!(hit.node_id, Id(3));
        assert_eq!(hit.href.as_deref(), Some("/next"));
    }
}

#[test]
fn al7_a_word_overflows_as_a_unit_across_style_boundaries() {
    let dom = doc(vec![block(
        "23px",
        vec![
            text(3, "a b"),
            element(4, "span", vec![("font-size", "20px")], vec![text(5, "c")]),
            text(6, "\u{a0}d"),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    let [first, second] = lines.as_slice() else {
        panic!("expected a wrap at the single collapsible space");
    };
    assert_eq!(line_text(first), "a");
    assert_eq!(line_text(second), "bc\u{a0}d");
    assert_eq!(
        (
            second.rect.width,
            second.rect.height,
            second.fragments.len()
        ),
        (25.0, 24.0, 3)
    );
    assert_eq!(
        (second.baseline, second.ascent, second.descent),
        (34.0, 18.0, 6.0)
    );
}

#[test]
fn al7_inline_br_forces_blank_lines_and_trims_adjacent_space() {
    let br = |id| element(id, "br", vec![], vec![]);
    let dom = doc(vec![block(
        "100px",
        vec![
            br(3),
            text(4, "  a "),
            element(5, "span", vec![], vec![br(6), br(7), text(8, " b ")]),
            br(9),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    assert_eq!(owner.rect.height, 56.0);
    assert_eq!(
        lines.iter().map(line_text).collect::<Vec<_>>(),
        ["", "a", "", "b"]
    );
    for (line, y) in lines.iter().zip([4.0, 16.0, 28.0, 40.0]) {
        assert_eq!(line.rect.y, y);
        assert_eq!(line.rect.height, 12.0);
        assert_eq!(line.end, LineEnd::ForcedBreak);
        assert_eq!(line.source_range, None);
    }

    let items = output.to_inline_items_debug_snapshot();
    assert_eq!(items.matches(" forced-break\n").count(), 4);
    assert!(!items.contains(" space\n"));
}

#[test]
fn al7_forced_break_separates_intrinsic_line_widths() {
    let dom = doc(vec![block(
        "100px",
        vec![element(
            3,
            "span",
            vec![("display", "inline-block")],
            vec![
                text(4, "ab cd e  "),
                element(5, "br", vec![], vec![]),
                text(6, " abcdefgh"),
            ],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let atomic = find_layout_by_direct_node_id(output.root(), Id(3)).unwrap();
    assert_eq!(atomic.rect.width, 40.0);
}

#[test]
fn al7_image_wraps_as_an_atomic_item_and_sets_line_ascent() {
    let dom = doc(vec![block(
        "38px",
        vec![
            text(3, "ab "),
            element(
                4,
                "img",
                vec![("width", "25px"), ("height", "30px")],
                vec![],
            ),
            text(5, "c"),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    let [first, second] = lines.as_slice() else {
        panic!("expected the image and following character on the next line");
    };
    assert_eq!(line_text(first), "ab");
    assert_eq!(line_text(second), "c");
    assert_eq!(
        second.rect,
        Rectangle {
            x: 4.0,
            y: 16.0,
            width: 30.0,
            height: 33.0
        }
    );
    assert_eq!(
        (second.baseline, second.ascent, second.descent),
        (46.0, 30.0, 3.0)
    );
    assert!(matches!(
        second.fragments[0].kind,
        InlineFragment::Replaced {
            kind: crate::ReplacedKind::Img,
            ..
        }
    ));
    assert_eq!(second.fragments[1].advance_rect.rect().x, 29.0);
    assert_eq!(owner.rect.height, 53.0);
}

#[test]
fn al7_definite_height_limits_paint_after_constructing_lines() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![("width", "38px"), ("height", "28px"), ("font-size", "10px")],
        vec![
            element(
                3,
                "img",
                vec![("width", "25px"), ("height", "30px")],
                vec![],
            ),
            text(4, " text"),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    assert_eq!(owner.rect.height, 28.0);
    assert!(layout_inline_for_paint(&TestMeasurer, owner.rect, owner).is_empty());
    let snapshot = output.to_inline_lines_debug_snapshot(&TestMeasurer);
    assert!(snapshot.contains("width=38.00 lines=2\n"));
    assert!(
        snapshot
            .contains("w=25.00 h=33.00 baseline=34.00 ascent=30.00 descent=3.00 end=soft-wrap\n")
    );
}

#[test]
fn al7_no_content_needs_no_line_even_with_nested_empty_boundaries() {
    let dom = doc(vec![block(
        "0px",
        vec![
            text(3, " \t"),
            element(
                4,
                "span",
                vec![],
                vec![element(5, "em", vec![], vec![text(6, "\n")])],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    assert_eq!(owner.rect.height, 0.0);
    assert!(layout_inline_for_paint(&TestMeasurer, owner.rect, owner).is_empty());
    assert_eq!(
        output.to_inline_lines_debug_snapshot(&TestMeasurer),
        concat!(
            "version: 1\nlayout-inline-lines\n",
            "context=b1 source=dom(2) width=0.00 lines=0\n",
        )
    );
}
