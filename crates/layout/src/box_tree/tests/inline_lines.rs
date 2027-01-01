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

fn fixture_font_catalog() -> ::text::fonts::FontCatalog {
    use ::text::fonts::{FontCatalog, FontFace, FontFaceData, FontFaceId};
    use css::values::{FontStyle, FontWeight, GenericFontFamily};

    let data = FontFaceData::parse(
        include_bytes!("../../../../text/tests/fixtures/measurement.ttf").to_vec(),
        0,
    )
    .unwrap();
    FontCatalog::with_face_data(
        [(
            FontFace {
                id: FontFaceId(1),
                family: "Test Metrics".into(),
                style: FontStyle::Normal,
                weight: FontWeight::from_number(400.0).unwrap(),
            },
            Some(data),
        )],
        [(GenericFontFamily::SansSerif, "Test Metrics".into())],
    )
    .unwrap()
}

#[test]
fn am4_selected_face_advances_and_metrics_drive_inline_lines() {
    let fonts = fixture_font_catalog();
    let measurer = crate::FontTextMeasurer::new(&fonts);
    for (width, content, expected, advance) in [
        ("34px", "AA AA", &["AA AA"][..], 26.0),
        ("33px", "AA AA", &["AA", "AA"][..], 12.0),
        ("22px", "AA Z", &["AA Z"][..], 14.0),
        ("30px", "AلاB", &["AلاB"][..], 22.0),
    ] {
        let dom = doc(vec![block(width, vec![text(3, content)])]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &measurer, None));
        let owner = &output.root().children[0];
        let lines = layout_inline_for_paint(&measurer, owner.rect, owner);
        assert_eq!(lines.iter().map(line_text).collect::<Vec<_>>(), expected);
        for line in &lines {
            assert_eq!(line.rect.width, advance);
            assert_eq!(line.rect.height, 13.0);
            assert_eq!(line.ascent, 9.25);
            assert_eq!(line.descent, 3.75);
            assert_eq!(line.baseline - line.rect.y, 9.25);
        }
        assert_eq!(owner.rect.height, 8.0 + expected.len() as f32 * 13.0);
    }

    let dom = doc(vec![block(
        "40px",
        vec![element(3, "span", vec![], vec![text(4, "A")])],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &measurer, None));
    let owner = &output.root().children[0];
    let lines = layout_inline_for_paint(&measurer, owner.rect, owner);
    let slice = &lines[0].fragments[0];
    assert!(matches!(slice.kind, InlineFragment::Container { .. }));
    let paint = slice.paint_rect.rect();
    assert_eq!(paint.y, lines[0].baseline - 7.5);
    assert_eq!(paint.height, 9.5);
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
        "version: 3\n",
        "layout-inline-lines\n",
        "context=b1 source=dom(2) width=38.00 lines=4\n",
        "  strut text-align=start line-height=normal used=12.00 font-ascent=8.00 font-descent=2.00 leading=2.00\n",
        "  line=0 x=4.00 y=4.00 w=15.00 h=12.00 baseline=13.00 ascent=9.00 descent=3.00 end=soft-wrap align-offset=0.00\n",
        "    inline box=b2 first=true last=false advance=(x=4.00 y=4.00 w=15.00 h=12.00) paint=(x=4.00 y=5.00 w=15.00 h=10.00) baseline=13.00 vertical-align=baseline ascent=9.00 descent=3.00 line-height=normal used=12.00 font-ascent=8.00 font-descent=2.00 leading=2.00\n",
        "    inline box=b3 first=true last=false advance=(x=4.00 y=4.00 w=15.00 h=12.00) paint=(x=4.00 y=5.00 w=15.00 h=10.00) baseline=13.00 vertical-align=baseline ascent=9.00 descent=3.00 line-height=normal used=12.00 font-ascent=8.00 font-descent=2.00 leading=2.00\n",
        "    text box=b4 container=b3 bytes=3 decoration=underline origin=b2 style=solid rgba=0,0,238,255 offset=1.00 thickness=1.00 advance=(x=4.00 y=4.00 w=15.00 h=12.00) paint=(x=4.00 y=4.00 w=15.00 h=12.00) baseline=13.00 vertical-align=baseline ascent=9.00 descent=3.00 line-height=normal used=12.00 font-ascent=8.00 font-descent=2.00 leading=2.00\n",
        "  line=1 x=4.00 y=16.00 w=15.00 h=12.00 baseline=25.00 ascent=9.00 descent=3.00 end=soft-wrap align-offset=0.00\n",
        "    inline box=b2 first=false last=false advance=(x=4.00 y=16.00 w=15.00 h=12.00) paint=(x=4.00 y=17.00 w=15.00 h=10.00) baseline=25.00 vertical-align=baseline ascent=9.00 descent=3.00 line-height=normal used=12.00 font-ascent=8.00 font-descent=2.00 leading=2.00\n",
        "    inline box=b3 first=false last=true advance=(x=4.00 y=16.00 w=15.00 h=12.00) paint=(x=4.00 y=17.00 w=15.00 h=10.00) baseline=25.00 vertical-align=baseline ascent=9.00 descent=3.00 line-height=normal used=12.00 font-ascent=8.00 font-descent=2.00 leading=2.00\n",
        "    text box=b4 container=b3 bytes=3 decoration=underline origin=b2 style=solid rgba=0,0,238,255 offset=1.00 thickness=1.00 advance=(x=4.00 y=16.00 w=15.00 h=12.00) paint=(x=4.00 y=16.00 w=15.00 h=12.00) baseline=25.00 vertical-align=baseline ascent=9.00 descent=3.00 line-height=normal used=12.00 font-ascent=8.00 font-descent=2.00 leading=2.00\n",
        "  line=2 x=4.00 y=28.00 w=40.00 h=12.00 baseline=37.00 ascent=9.00 descent=3.00 end=soft-wrap align-offset=0.00\n",
        "    inline box=b2 first=false last=true advance=(x=4.00 y=28.00 w=40.00 h=12.00) paint=(x=4.00 y=29.00 w=40.00 h=10.00) baseline=37.00 vertical-align=baseline ascent=9.00 descent=3.00 line-height=normal used=12.00 font-ascent=8.00 font-descent=2.00 leading=2.00\n",
        "    text box=b5 container=b2 bytes=8 decoration=underline origin=b2 style=solid rgba=0,0,238,255 offset=1.00 thickness=1.00 advance=(x=4.00 y=28.00 w=40.00 h=12.00) paint=(x=4.00 y=28.00 w=40.00 h=12.00) baseline=37.00 vertical-align=baseline ascent=9.00 descent=3.00 line-height=normal used=12.00 font-ascent=8.00 font-descent=2.00 leading=2.00\n",
        "  line=3 x=4.00 y=40.00 w=5.00 h=12.00 baseline=49.00 ascent=9.00 descent=3.00 end=end-of-content align-offset=0.00\n",
        "    text box=b6 container=b1 bytes=1 advance=(x=4.00 y=40.00 w=5.00 h=12.00) paint=(x=4.00 y=40.00 w=5.00 h=12.00) baseline=49.00 vertical-align=baseline ascent=9.00 descent=3.00 line-height=normal used=12.00 font-ascent=8.00 font-descent=2.00 leading=2.00\n",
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
                &line.fragments.last().unwrap().kind,
                InlineFragment::Text { decorations, .. } if decorations.iter().count() == 1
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
        (25.0, 24.0, 4)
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
fn al7_definite_height_limits_atomic_placement_after_constructing_lines() {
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
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    let [line] = lines.as_slice() else {
        panic!("text after the unplaced atomic remains in flow");
    };
    let [fragment] = line.fragments.as_slice() else {
        panic!("only the text line projects");
    };
    assert!(matches!(&fragment.kind, InlineFragment::Text { text, .. } if text == "text"));
    assert!(line.rect.y > owner.rect.y + owner.rect.height);
    let snapshot = output.to_inline_lines_debug_snapshot(&TestMeasurer);
    assert!(snapshot.contains("width=38.00 lines=2\n"));
    assert!(snapshot.contains(
        "w=25.00 h=33.00 baseline=34.00 ascent=30.00 descent=3.00 end=soft-wrap align-offset=0.00\n"
    ));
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
            "version: 3\nlayout-inline-lines\n",
            "context=b1 source=dom(2) width=0.00 lines=0\n",
        )
    );
}

#[test]
fn al8_nested_inline_slices_and_replaced_boxes_share_the_line_baseline() {
    let dom = doc(vec![block(
        "100px",
        vec![
            text(3, "a"),
            element(
                4,
                "span",
                vec![
                    ("width", "999px"),
                    ("height", "999px"),
                    ("margin-top", "100px"),
                    ("margin-bottom", "100px"),
                    ("margin-left", "-2px"),
                    ("margin-right", "4px"),
                    ("padding-left", "3px"),
                    ("padding-right", "2px"),
                    ("padding-top", "3px"),
                    ("padding-bottom", "4px"),
                    ("border-left-width", "1px"),
                    ("border-left-style", "solid"),
                    ("border-right-width", "1px"),
                    ("border-right-style", "solid"),
                    ("border-top-width", "2px"),
                    ("border-top-style", "solid"),
                    ("border-bottom-width", "1px"),
                    ("border-bottom-style", "solid"),
                ],
                vec![
                    element(
                        5,
                        "em",
                        vec![
                            ("font-size", "20px"),
                            ("padding-left", "2px"),
                            ("border-right-width", "1px"),
                            ("border-right-style", "solid"),
                        ],
                        vec![text(6, "b")],
                    ),
                    element(
                        7,
                        "img",
                        vec![
                            ("width", "12px"),
                            ("height", "24px"),
                            ("margin-left", "3px"),
                            ("margin-right", "4px"),
                            ("margin-top", "2px"),
                            ("margin-bottom", "3px"),
                            ("padding-left", "1px"),
                            ("border-right-width", "1px"),
                            ("border-right-style", "solid"),
                        ],
                        vec![],
                    ),
                ],
            ),
            text(8, "c"),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    let span = &owner.children[1];
    let emphasis = &span.children[0];
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    let [line] = lines.as_slice() else {
        panic!("expected one line");
    };

    let rect = |x, y, width, height| Rectangle {
        x,
        y,
        width,
        height,
    };
    assert_eq!(owner.rect.height, 43.0);
    assert_eq!(line.rect, rect(4.0, 4.0, 53.0, 35.0));
    assert_eq!(
        (line.baseline, line.ascent, line.descent),
        (33.0, 29.0, 6.0)
    );

    let [before, outer, inner, nested_text, image, after] = line.fragments.as_slice() else {
        panic!("expected the parent slices before their descendants");
    };
    assert!(matches!(
        outer.kind,
        InlineFragment::Container { layout, first: true, last: true } if layout.box_id() == span.box_id()
    ));
    assert!(matches!(
        inner.kind,
        InlineFragment::Container { layout, first: true, last: true } if layout.box_id() == emphasis.box_id()
    ));
    assert!(matches!(
        nested_text.kind,
        InlineFragment::Text { container: Some(container), source: Some(source), .. }
            if container == emphasis.box_id()
                && source.box_id == emphasis.children[0].box_id()
                && source.node_id == emphasis.children[0].node_id()
    ));
    assert!(matches!(
        image.kind,
        InlineFragment::Replaced { layout: Some(layout), kind: crate::ReplacedKind::Img, .. }
            if layout.node_id() == Id(7)
    ));

    assert_eq!(before.paint_rect.rect(), rect(4.0, 24.0, 5.0, 12.0));
    assert_eq!(outer.advance_rect.rect(), rect(9.0, 24.0, 43.0, 12.0));
    assert_eq!(outer.paint_rect.rect(), rect(7.0, 20.0, 41.0, 20.0));
    assert_eq!(inner.paint_rect.rect(), rect(11.0, 17.0, 13.0, 20.0));
    assert_eq!(nested_text.paint_rect.rect(), rect(13.0, 15.0, 10.0, 24.0));
    assert_eq!(image.advance_rect.rect(), rect(24.0, 4.0, 21.0, 29.0));
    assert_eq!(image.paint_rect.rect(), rect(27.0, 6.0, 14.0, 24.0));
    assert_eq!(after.paint_rect.rect(), rect(52.0, 24.0, 5.0, 12.0));
    for fragment in &line.fragments {
        assert_eq!(fragment.baseline, line.baseline);
        assert_eq!(
            fragment.advance_rect.rect().y + fragment.ascent,
            line.baseline
        );
    }
}

#[test]
fn al8_wraps_discard_spaces_and_keep_the_edges_of_each_inline_slice() {
    let dom = doc(vec![block(
        "26px",
        vec![element(
            3,
            "span",
            vec![("padding-left", "4px"), ("padding-right", "3px")],
            vec![
                element(
                    4,
                    "em",
                    vec![
                        ("border-right-width", "2px"),
                        ("border-right-style", "solid"),
                    ],
                    vec![text(5, "ab ")],
                ),
                text(6, "cd ef"),
            ],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    let outer = owner.children[0].box_id();
    let inner = owner.children[0].children[0].box_id();
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);

    assert_eq!(owner.rect.height, 44.0);
    assert_eq!(
        lines.iter().map(line_text).collect::<Vec<_>>(),
        ["ab", "cd", "ef"]
    );
    for (line, (width, first, last, text_x, baseline)) in lines.iter().zip([
        (16.0, true, false, 8.0, 13.0),
        (10.0, false, false, 4.0, 25.0),
        (13.0, false, true, 4.0, 37.0),
    ]) {
        assert_eq!(line.rect.width, width);
        assert_eq!(line.baseline, baseline);
        let slice = &line.fragments[0];
        assert!(matches!(
            slice.kind,
            InlineFragment::Container { layout, first: a, last: b } if layout.box_id() == outer && a == first && b == last
        ));
        assert_eq!(slice.paint_rect.rect().width, width);
        assert_eq!(line.fragments.last().unwrap().paint_rect.rect().x, text_x);
    }
    assert!(matches!(
        lines[0].fragments[1].kind,
        InlineFragment::Container { layout, first: true, last: true } if layout.box_id() == inner
    ));
    assert_eq!(lines[0].fragments[1].paint_rect.rect().width, 12.0);
}

#[test]
fn al8_moves_opening_edges_after_a_wrap_and_closes_before_a_trailing_break() {
    let dom = doc(vec![block(
        "25px",
        vec![
            text(3, "a"),
            element(
                4,
                "span",
                vec![("padding-left", "4px"), ("padding-right", "3px")],
                vec![text(5, " bb"), element(6, "br", vec![], vec![])],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    let [first, second] = lines.as_slice() else {
        panic!("expected two lines, with the forced break terminating the last line");
    };
    assert_eq!(line_text(first), "a");
    assert_eq!(first.rect.width, 5.0);
    assert_eq!(first.fragments.len(), 1);
    assert_eq!(line_text(second), "bb");
    assert_eq!(second.end, LineEnd::ForcedBreak);
    assert_eq!(second.rect.width, 17.0);
    assert!(matches!(
        second.fragments[0].kind,
        InlineFragment::Container {
            first: true,
            last: true,
            ..
        }
    ));
    assert_eq!(second.fragments[0].paint_rect.rect().width, 17.0);
    assert_eq!(second.fragments[1].paint_rect.rect().x, 8.0);
}

#[test]
fn al8_uses_measured_line_height_and_falls_back_to_baseline_for_authored_alignment() {
    struct TallLines;

    impl crate::TextMeasurer for TallLines {
        fn measure(&self, text: &str, style: &css::ComputedStyle) -> f32 {
            crate::TextMeasurer::measure(&TestMeasurer, text, style)
        }

        fn line_height(&self, style: &css::ComputedStyle) -> f32 {
            let css::Length::Px(font_size) = style.font_size();
            font_size * 2.0
        }
    }

    let layout_with = |authored| {
        let mut style = vec![("font-size", "20px")];
        if let Some(alignment) = authored {
            style.push(("vertical-align", alignment));
        }
        let dom = doc(vec![block(
            "80px",
            vec![text(3, "a"), element(4, "span", style, vec![text(5, "b")])],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TallLines, None));
        let owner = &output.root().children[0];
        let lines = layout_inline_for_paint(&TallLines, owner.rect, owner);
        let [line] = lines.as_slice() else {
            panic!("expected one line")
        };
        assert_eq!((line.rect.height, line.baseline), (40.0, 30.0));
        assert_eq!(owner.rect.height, 48.0);
        let [small, slice, large] = line.fragments.as_slice() else {
            panic!("expected span and text")
        };
        assert_eq!(
            (small.paint_rect.rect().y, small.paint_rect.rect().height),
            (17.0, 20.0)
        );
        assert_eq!(
            (slice.paint_rect.rect().y, slice.paint_rect.rect().height),
            (14.0, 20.0)
        );
        assert_eq!(
            (large.paint_rect.rect().y, large.paint_rect.rect().height),
            (4.0, 40.0)
        );
        output.to_inline_lines_debug_snapshot(&TallLines)
    };

    let baseline = layout_with(None);
    for unsupported in ["top", "bottom", "middle", "sub", "super", "12px", "50%"] {
        assert_eq!(layout_with(Some(unsupported)), baseline, "{unsupported}");
    }
}

#[test]
fn al8_content_replay_preserves_metrics_without_allocating_nested_slices() {
    let source = "a ".repeat(32);
    let mut child = text(43, &source);
    for id in (3..43).rev() {
        let style = if id == 12 {
            vec![
                ("font-size", "20px"),
                ("padding-left", "2px"),
                ("background-color", "red"),
            ]
        } else if id == 42 {
            vec![("font-size", "10px")]
        } else {
            vec![]
        };
        child = element(id, "span", style, vec![child]);
    }
    let dom = doc(vec![block("20px", vec![child])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    let full = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    let content = crate::inline::layout_inline_content_for_paint(&TestMeasurer, owner.rect, owner);
    let paint = crate::inline::layout_inline_paint_fragments(&TestMeasurer, owner);
    assert_eq!(owner.rect.height, 32.0 * 24.0 + 8.0);
    assert_eq!((full.len(), content.len(), paint.len()), (32, 32, 32));

    for ((full_line, content_line), paint_line) in full.iter().zip(&content).zip(&paint) {
        assert_eq!(full_line.fragments.len(), 41);
        assert_eq!(full_line.rect, content_line.rect);
        assert_eq!(full_line.baseline, content_line.baseline);
        assert_eq!(full_line.rect, paint_line.rect);
        assert_eq!(full_line.baseline, paint_line.baseline);
        let [slice, paint_text] = paint_line.fragments.as_slice() else {
            panic!("paint replay should emit only the decorated wrapper and text");
        };
        assert!(
            matches!(slice.kind, InlineFragment::Container { layout, .. } if layout.node_id() == Id(12))
        );
        assert_eq!(slice.paint_rect, full_line.fragments[9].paint_rect);
        let [text] = content_line.fragments.as_slice() else {
            panic!("content replay should produce exactly one fragment per line");
        };
        let full_text = full_line.fragments.last().expect("text in full replay");
        assert!(matches!(&text.kind, InlineFragment::Text { text, .. } if text == "a"));
        assert_eq!(text.paint_rect.rect().height, 12.0);
        assert_eq!(text.advance_rect, full_text.advance_rect);
        assert_eq!(text.paint_rect, full_text.paint_rect);
        assert_eq!(text.baseline, full_text.baseline);
        assert_eq!(paint_text.paint_rect, text.paint_rect);
    }
}

#[test]
fn am6_white_space_modes_control_preservation_and_wrapping() {
    for (mode, expected) in [
        ("normal", &["ab", "cd e"][..]),
        ("nowrap", &["ab cd e"]),
        ("pre", &["  ab  cd ", " e  "]),
        ("pre-wrap", &["  ab  ", "cd ", " e  "]),
        ("pre-line", &["ab", "cd", "e"]),
        ("break-spaces", &["  ", "ab  ", "cd ", " e  "]),
    ] {
        let dom = doc(vec![element(
            2,
            "div",
            vec![
                ("width", "28px"),
                ("font-size", "10px"),
                ("white-space", mode),
            ],
            vec![text(3, "  ab  cd \n e  ")],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
        let owner = &output.root().children[0];
        let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
        assert_eq!(
            lines.iter().map(line_text).collect::<Vec<_>>(),
            expected,
            "{mode}"
        );
        let forced_breaks = lines
            .iter()
            .filter(|line| line.end == LineEnd::ForcedBreak)
            .count();
        assert_eq!(
            forced_breaks,
            usize::from(!matches!(mode, "normal" | "nowrap")),
            "{mode}"
        );
    }
}

#[test]
fn am6_preserves_tabs_and_breaks_across_inline_and_block_boundaries() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![("white-space", "pre"), ("font-size", "10px")],
        vec![
            text(3, " \t\n"),
            element(4, "p", vec![], vec![text(5, "middle")]),
            text(6, "\n"),
            element(
                7,
                "span",
                vec![],
                vec![
                    text(8, " x "),
                    element(9, "br", vec![], vec![]),
                    text(10, " y\r"),
                ],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let host = &output.root().children[0];
    let [before, _, after] = host.children.as_slice() else {
        panic!("preserved whitespace needs an anonymous formatting context before the block");
    };
    assert!(before.is_anonymous() && after.is_anonymous());
    let lines = layout_inline_for_paint(&TestMeasurer, before.rect, before);
    assert_eq!(
        lines.iter().map(line_text).collect::<Vec<_>>(),
        ["         "]
    );
    assert_eq!(lines[0].rect.width, 45.0);
    assert_eq!(lines[0].end, LineEnd::ForcedBreak);
    let lines = layout_inline_for_paint(&TestMeasurer, after.rect, after);
    assert_eq!(
        lines.iter().map(line_text).collect::<Vec<_>>(),
        ["", " x ", " y "]
    );
    assert_eq!(lines[0].end, LineEnd::ForcedBreak);
    assert_eq!(lines[1].end, LineEnd::ForcedBreak);

    let snapshot = output.to_inline_items_debug_snapshot();
    assert!(snapshot.contains("normalization=carriage-return original=\"\\r\" processed=\" \""));
    assert!(
        snapshot.contains("normalization=expanded-tab original=\"\\t\" processed=\"        \"")
    );
    assert!(snapshot.contains("source-bytes=2..3 white-space=pre normalization=segment-break original=\"\\n\" processed=\"\\n\""));
}

#[test]
fn am6_wrap_uses_whitespace_style_and_the_common_inline_ancestor_of_atomics() {
    let wrapper = |mode| {
        element(
            3,
            "span",
            vec![("white-space", mode)],
            vec![
                text(4, "abc "),
                element(
                    5,
                    "span",
                    vec![("white-space", "normal")],
                    vec![text(6, " \t")],
                ),
                text(7, "def"),
                element(
                    8,
                    "img",
                    vec![("width", "20px"), ("height", "10px")],
                    vec![],
                ),
                text(9, "g"),
            ],
        )
    };
    let dom = doc(vec![block("28px", vec![wrapper("nowrap")])]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    assert_eq!(
        lines.iter().map(line_text).collect::<Vec<_>>(),
        ["abc", "defg"]
    );
    assert_eq!(lines[1].rect.width, 40.0);
}

#[test]
fn am6_case_mapping_precedes_measurement_and_keeps_source_byte_ranges() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("width", "33px"),
            ("font-size", "10px"),
            ("text-transform", "uppercase"),
        ],
        vec![
            text(3, "a ßﬃ "),
            element(
                4,
                "span",
                vec![("text-transform", "lowercase")],
                vec![text(5, "İΣ")],
            ),
            element(
                6,
                "span",
                vec![("text-transform", "capitalize")],
                vec![text(7, " hello")],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    assert_eq!(
        lines.iter().map(line_text).collect::<Vec<_>>(),
        ["A", "SSFFI", "i\u{307}σ", "hello"]
    );
    assert_eq!(lines[1].rect.width, 25.0);
    let snapshot = output.to_inline_items_debug_snapshot();
    assert!(snapshot.contains("text bytes=5 source-bytes=2..7 size=10px transform=uppercase"));
    assert!(snapshot.contains("original=\"ßﬃ\" processed=\"SSFFI\""));
    assert!(snapshot.contains("transform=capitalize(deferred)"));
}

#[test]
fn am6_pre_wrap_hangs_before_an_inline_margin_and_counts_border_and_padding() {
    for (edge_style, expected) in [
        (vec![("margin-right", "5px")], &["A B  ", "C"][..]),
        (vec![("padding-right", "5px")], &["A ", "B  ", "C"][..]),
        (
            vec![
                ("border-right-width", "5px"),
                ("border-right-style", "solid"),
            ],
            &["A ", "B  ", "C"][..],
        ),
    ] {
        let dom = doc(vec![element(
            2,
            "div",
            vec![
                ("width", "28px"),
                ("font-size", "10px"),
                ("white-space", "pre-wrap"),
            ],
            vec![
                text(3, "A "),
                element(4, "span", edge_style, vec![text(5, "B  ")]),
                text(6, "C"),
            ],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
        let owner = &output.root().children[0];
        let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
        assert_eq!(lines.iter().map(line_text).collect::<Vec<_>>(), expected);
    }
}

fn am7_lines(
    width: &str,
    properties: &[(&str, &str)],
    children: Vec<html::Node>,
    expected: &[&str],
) -> String {
    let mut style = vec![("width", width), ("font-size", "10px")];
    style.extend_from_slice(properties);
    let dom = doc(vec![element(2, "div", style, children)]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    assert_eq!(lines.iter().map(line_text).collect::<Vec<_>>(), expected);
    assert_eq!(owner.rect.height, expected.len() as f32 * 12.0 + 8.0);
    output.to_inline_breaks_debug_snapshot(&TestMeasurer)
}

#[test]
fn am7_unicode_wraps_at_spaces_and_supported_punctuation_across_styles() {
    let snapshot = am7_lines(
        "28px",
        &[],
        vec![
            text(3, "one two-"),
            element(4, "span", vec![], vec![text(5, "ok")]),
        ],
        &["one", "two-", "ok"],
    );
    assert_eq!(
        snapshot,
        concat!(
            "version: 1\nlayout-inline-breaks\ncontext=b1\n",
            "  possible token=2 byte=0 kind=collapsed-space\n",
            "  possible token=4 byte=0 kind=unicode\n",
            "  selected line=0 token=2 byte=0 kind=collapsed-space\n",
            "  selected line=1 token=4 byte=0 kind=unicode\n",
        )
    );
    for value in [
        "( ab)",
        "a\u{00a0}b",
        "a\u{2060}b",
        "ab\u{00ad}cd",
        "ภาษาไทย",
    ] {
        let expected = value.replace(['\u{2060}', '\u{00ad}'], "");
        am7_lines("18px", &[], vec![text(3, value)], &[&expected]);
    }
    am7_lines("18px", &[], vec![text(3, "ab\u{200b}cd")], &["ab", "cd"]);
}

#[test]
fn am7_wrapping_controls_and_grapheme_boundaries() {
    for (properties, expected) in [
        (&[][..], &["abcde"][..]),
        (
            &[("overflow-wrap", "break-word")][..],
            &["ab", "cd", "e"][..],
        ),
        (&[("overflow-wrap", "anywhere")][..], &["ab", "cd", "e"][..]),
        (&[("word-break", "break-all")][..], &["ab", "cd", "e"][..]),
        (&[("word-break", "break-word")][..], &["ab", "cd", "e"][..]),
        (
            &[("white-space", "nowrap"), ("overflow-wrap", "anywhere")][..],
            &["abcde"][..],
        ),
    ] {
        am7_lines("18px", properties, vec![text(3, "abcde")], expected);
    }
    am7_lines("18px", &[], vec![text(3, "日本語")], &["日本", "語"]);
    am7_lines(
        "18px",
        &[("word-break", "keep-all")],
        vec![text(3, "日本語")],
        &["日本語"],
    );
    am7_lines(
        "28px",
        &[("overflow-wrap", "anywhere")],
        vec![text(3, "a bbbbb")],
        &["a", "bbbb", "b"],
    );
    am7_lines(
        "28px",
        &[("word-break", "break-all")],
        vec![text(3, "a bbbbb")],
        &["a bb", "bbb"],
    );
    let snapshot = am7_lines(
        "0px",
        &[("overflow-wrap", "anywhere")],
        vec![
            text(3, "a"),
            element(4, "span", vec![], vec![text(5, "\u{0301}bc")]),
        ],
        &["a\u{0301}", "b", "c"],
    );
    assert_eq!(snapshot.matches("kind=anywhere\n").count(), 4);
}

#[test]
fn am7_forced_breaks_ignore_no_wrap_and_keep_empty_lines() {
    let snapshot = am7_lines(
        "18px",
        &[("white-space", "pre"), ("overflow-wrap", "anywhere")],
        vec![
            text(3, "ab  \n"),
            element(4, "br", vec![], vec![]),
            text(5, "cd\u{2028}ef"),
        ],
        &["ab  ", "", "cd", "ef"],
    );
    assert_eq!(snapshot.matches("kind=forced\n").count(), 6);
    assert!(!snapshot.contains("kind=anywhere"));
}

#[test]
fn am7_preserved_spaces_do_not_split_graphemes() {
    for mode in ["pre-wrap", "break-spaces"] {
        am7_lines(
            "18px",
            &[("white-space", mode)],
            vec![
                text(3, "a "),
                element(4, "span", vec![], vec![text(5, "\u{0301}b")]),
            ],
            &["a \u{0301}b"],
        );
    }
}

#[test]
fn am7_invisible_controls_do_not_create_empty_lines_or_phantom_advance() {
    am7_lines("18px", &[], vec![text(3, "\u{200b}abc")], &["abc"]);
    am7_lines(
        "8px",
        &[("overflow-wrap", "anywhere")],
        vec![text(3, "\u{00ad}b")],
        &["b"],
    );
}

#[test]
fn am7_unselected_opportunities_keep_joined_text_geometry() {
    struct KerningMeasurer;

    impl crate::TextMeasurer for KerningMeasurer {
        fn measure(&self, text: &str, _: &css::ComputedStyle) -> f32 {
            let width = text.chars().count() as f32 * 5.0;
            width - text.matches("T/T").count() as f32 * 2.0
                + text.matches("AV").count() as f32 * 2.0
        }

        fn line_height(&self, _: &css::ComputedStyle) -> f32 {
            12.0
        }
    }

    for (width, property, value, content, expected) in [
        ("21px", "word-break", "normal", "T/T", &[("T/T", 13.0)][..]),
        (
            "21px",
            "word-break",
            "normal",
            "T/T/T",
            &[("T/", 10.0), ("T/T", 13.0)][..],
        ),
        (
            "18px",
            "word-break",
            "break-all",
            "AV",
            &[("A", 5.0), ("V", 5.0)][..],
        ),
        (
            "20px",
            "word-break",
            "break-all",
            "AVV",
            &[("AV", 12.0), ("V", 5.0)][..],
        ),
        (
            "18px",
            "overflow-wrap",
            "anywhere",
            "AVV",
            &[("A", 5.0), ("VV", 10.0)][..],
        ),
        (
            "21px",
            "overflow-wrap",
            "anywhere",
            "AVT/T",
            &[("AV", 12.0), ("T/T", 13.0)][..],
        ),
    ] {
        let dom = doc(vec![element(
            2,
            "div",
            vec![("width", width), ("font-size", "10px"), (property, value)],
            vec![text(3, content)],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(
            &styled,
            320.0,
            &KerningMeasurer,
            None,
        ));
        let owner = &output.root().children[0];
        let lines = layout_inline_for_paint(&KerningMeasurer, owner.rect, owner);
        assert_eq!(lines.len(), expected.len(), "{content} at {width}");
        for (line, &(text, width)) in lines.iter().zip(expected) {
            assert_eq!(line_text(line), text);
            assert_eq!(line.rect.width, width);
            assert_eq!(line.fragments.len(), 1);
            assert_eq!(line.fragments[0].paint_rect.rect().width, width);
        }
    }
}

#[test]
fn am7_negative_inline_end_margin_can_keep_the_whole_run_on_a_line() {
    for (mode, content) in [("normal", "a/b/c"), ("break-all", "abcde")] {
        am7_lines(
            "18px",
            &[("word-break", mode)],
            vec![element(
                3,
                "span",
                vec![("margin-right", "-18px")],
                vec![text(4, content)],
            )],
            &[content],
        );
    }
}

#[test]
fn am8_line_height_keeps_signed_leading_and_a_strut_on_forced_blank_lines() {
    for (line_height, height, ascent) in [
        ("normal", 12.0, 9.0),
        ("2", 20.0, 13.0),
        ("18px", 18.0, 12.0),
        ("150%", 15.0, 10.5),
        ("4px", 4.0, 5.0),
        ("0", 0.0, 3.0),
    ] {
        let dom = doc(vec![element(
            2,
            "div",
            vec![
                ("width", "80px"),
                ("font-size", "10px"),
                ("line-height", line_height),
                ("white-space", "pre"),
            ],
            vec![text(3, "a\n\nb\n")],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
        let owner = &output.root().children[0];
        let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
        assert_eq!(
            lines.iter().map(line_text).collect::<Vec<_>>(),
            ["a", "", "b"]
        );
        assert_eq!(owner.rect.height, 8.0 + 3.0 * height, "{line_height}");
        for (index, line) in lines.iter().enumerate() {
            assert_eq!(line.rect.y, 4.0 + index as f32 * height, "{line_height}");
            assert_eq!(line.rect.height, height, "{line_height}");
            assert_eq!(line.baseline - line.rect.y, ascent, "{line_height}");
            assert_eq!(line.descent, height - ascent, "{line_height}");
            if let Some(fragment) = line.fragments.first() {
                let paint = fragment.paint_rect.rect();
                assert_eq!((paint.y, paint.height), (line.baseline - 9.0, 12.0));
            }
        }
        assert!(lines[1].fragments.is_empty());
    }
}

#[test]
fn am8_mixed_font_sizes_share_baseline_with_used_lengths_and_inherited_multipliers() {
    for (line_height, box_height, ascent, large_height) in
        [("1.5", 30.0, 21.0, 30.0), ("150%", 18.0, 13.5, 15.0)]
    {
        let dom = doc(vec![element(
            2,
            "div",
            vec![
                ("width", "80px"),
                ("font-size", "10px"),
                ("line-height", line_height),
            ],
            vec![
                text(3, "a"),
                element(4, "span", vec![("font-size", "20px")], vec![text(5, "b")]),
            ],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
        let owner = &output.root().children[0];
        let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
        let [line] = lines.as_slice() else {
            panic!("expected one line")
        };
        assert_eq!(line.rect.height, box_height);
        assert_eq!(line.baseline, 4.0 + ascent);
        assert_eq!(owner.rect.height, box_height + 8.0);
        let [small, slice, large] = line.fragments.as_slice() else {
            panic!("expected two text fragments and one inline slice");
        };
        assert_eq!(small.advance_rect.rect().height, 15.0);
        assert_eq!(large.advance_rect.rect().height, large_height);
        assert_eq!(slice.advance_rect.rect().y, large.advance_rect.rect().y);
        assert_eq!(slice.paint_rect.rect().y, line.baseline - 16.0);
        assert!(
            line.fragments
                .iter()
                .all(|fragment| fragment.baseline == line.baseline)
        );
    }
}

#[test]
fn am8_aligns_each_line_after_fitting_with_start_fallback_for_justify_and_overflow() {
    for (alignment, x) in [
        ("start", [4.0, 4.0]),
        ("left", [4.0, 4.0]),
        ("justify", [4.0, 4.0]),
        ("center", [6.5, 9.0]),
        ("end", [9.0, 14.0]),
        ("right", [9.0, 14.0]),
    ] {
        let dom = doc(vec![element(
            2,
            "div",
            vec![
                ("width", "38px"),
                ("font-size", "10px"),
                ("text-align", alignment),
            ],
            vec![text(3, "ab cd efgh\u{200b}oversized")],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
        let owner = &output.root().children[0];
        let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
        assert_eq!(
            lines.iter().map(line_text).collect::<Vec<_>>(),
            ["ab cd", "efgh", "oversized"]
        );
        for (line, (expected_x, width)) in
            lines.iter().zip([(x[0], 25.0), (x[1], 20.0), (4.0, 45.0)])
        {
            assert_eq!(
                (line.rect.x, line.rect.width),
                (expected_x, width),
                "{alignment}"
            );
            assert_eq!(line.fragments[0].advance_rect.rect().x, expected_x);
            assert_eq!(line.fragments[0].paint_rect.rect().x, expected_x);
        }
        if alignment == "center" {
            let snapshot = output.to_inline_lines_debug_snapshot(&TestMeasurer);
            assert!(snapshot.contains("strut text-align=center line-height=normal used=12.00"));
            assert!(snapshot.contains("end=soft-wrap align-offset=2.50"));
        }
    }
}

#[test]
fn am8_prewrap_alignment_distinguishes_soft_wraps_from_forced_and_final_lines() {
    for (white_space, content, first_line, end, expected_x, width) in [
        (
            "pre-wrap",
            "ab   cde",
            "ab   ",
            LineEnd::SoftWrap,
            24.0,
            25.0,
        ),
        (
            "pre-wrap",
            "ab   \ncd",
            "ab   ",
            LineEnd::ForcedBreak,
            9.0,
            25.0,
        ),
        (
            "pre-wrap",
            "ab     \ncd",
            "ab     ",
            LineEnd::ForcedBreak,
            4.0,
            35.0,
        ),
        (
            "pre-wrap",
            "ab   ",
            "ab   ",
            LineEnd::EndOfContent,
            9.0,
            25.0,
        ),
        (
            "pre-wrap",
            "a   b",
            "a   b",
            LineEnd::EndOfContent,
            9.0,
            25.0,
        ),
        (
            "break-spaces",
            "ab   ",
            "ab   ",
            LineEnd::EndOfContent,
            9.0,
            25.0,
        ),
    ] {
        let dom = doc(vec![element(
            2,
            "div",
            vec![
                ("width", "38px"),
                ("font-size", "10px"),
                ("white-space", white_space),
                ("text-align", "right"),
            ],
            vec![text(3, content)],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
        let owner = &output.root().children[0];
        let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
        let line = &lines[0];
        assert_eq!(line_text(line), first_line, "{content:?}");
        assert_eq!(line.end, end, "{content:?}");
        assert_eq!(
            (line.rect.x, line.rect.width),
            (expected_x, width),
            "{content:?}"
        );
    }
}

#[test]
fn am8_alignment_projects_line_and_fragments_once_at_large_origins() {
    for (alignment, x, width, expected) in [
        ("center", 67_108_864.0, 26.0, 67_108_872.0),
        ("right", -536_870_912.0, 536_870_912.0, -14.0),
        ("center", -268_435_456.0, 536_870_912.0, -5.0),
    ] {
        let dom = doc(vec![element(
            2,
            "div",
            vec![
                ("width", "26px"),
                ("font-size", "10px"),
                ("text-align", alignment),
            ],
            vec![element(3, "span", vec![], vec![text(4, "ab")])],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
        let owner = &output.root().children[0];
        let rect = Rectangle {
            x,
            width,
            ..owner.rect
        };
        let lines = layout_inline_for_paint(&TestMeasurer, rect, owner);
        let [line] = lines.as_slice() else {
            panic!("expected one line")
        };
        assert_eq!(line.rect.x, expected, "{alignment}");
        assert_eq!(line.fragments.len(), 2);
        for fragment in &line.fragments {
            assert_eq!(fragment.advance_rect.rect().x, expected, "{alignment}");
            assert_eq!(fragment.paint_rect.rect().x, expected, "{alignment}");
        }
    }
}

#[test]
fn am8_tight_positive_line_height_accumulates_at_large_font_sizes() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("width", "80px"),
            ("font-size", "10000000px"),
            ("line-height", "0.1px"),
            ("white-space", "pre"),
        ],
        vec![text(3, "a\na\na")],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    assert_eq!(owner.rect.height, 8.3);
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    assert_eq!(lines.len(), 3);
    for (line, top) in lines.iter().zip([4.0, 4.1, 4.2]) {
        assert_eq!(line.rect.y, top);
        assert_eq!(line.rect.height, 0.1);
        assert_eq!(line.fragments[0].advance_rect.rect().height, 0.1);
    }
}

#[test]
fn am8_atomic_vertical_align_uses_margin_edges_and_minimizes_line_height() {
    let image = |id, height, top_margin, alignment| {
        element(
            id,
            "img",
            vec![
                ("width", "8px"),
                ("height", height),
                ("margin-top", top_margin),
                ("margin-bottom", "2px"),
                ("vertical-align", alignment),
            ],
            vec![],
        )
    };
    let dom = doc(vec![block(
        "100px",
        vec![
            text(3, "a"),
            image(4, "8px", "1px", "baseline"),
            image(5, "21px", "3px", "top"),
            image(6, "16px", "1px", "bottom"),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, &TestMeasurer, None));
    let owner = &output.root().children[0];
    let lines = layout_inline_for_paint(&TestMeasurer, owner.rect, owner);
    let [line] = lines.as_slice() else {
        panic!("expected one line")
    };
    assert_eq!(
        (line.rect.y, line.rect.height, line.baseline),
        (4.0, 26.0, 20.0)
    );
    assert_eq!(owner.rect.height, 34.0);
    for (fragment, (top, height, paint_top, baseline)) in line.fragments[1..].iter().zip([
        (9.0, 11.0, 10.0, 20.0),
        (4.0, 26.0, 7.0, 30.0),
        (11.0, 19.0, 12.0, 30.0),
    ]) {
        assert!(matches!(fragment.kind, InlineFragment::Replaced { .. }));
        let advance = fragment.advance_rect.rect();
        assert_eq!((advance.y, advance.height), (top, height));
        assert_eq!(fragment.paint_rect.rect().y, paint_top);
        assert_eq!(fragment.baseline, baseline);
    }
    let snapshot = output.to_inline_lines_debug_snapshot(&TestMeasurer);
    assert!(snapshot.contains("baseline=30.00 vertical-align=top"));
    assert!(snapshot.contains("baseline=30.00 vertical-align=bottom"));
}

#[test]
fn am9_decoration_geometry_uses_the_origin_font() {
    use css::TextDecorationLine::{LineThrough, Overline, Underline};

    let fonts = fixture_font_catalog();
    let font_measurer = crate::FontTextMeasurer::new(&fonts);
    for (position, offset, measurer, expected_underline, expected_thickness, expected_overline) in [
        (
            "from-font",
            "auto",
            &font_measurer as &dyn crate::TextMeasurer,
            2.2,
            1.2,
            -15.0,
        ),
        ("from-font", "-5%", &font_measurer, 1.2, 1.2, -15.0),
        ("auto", "-2px", &font_measurer, -2.0, 1.2, -15.0),
        ("under", "1px", &font_measurer, 5.0, 1.2, -15.0),
        ("from-font", "auto", &TestMeasurer, 2.0, 1.0, -16.0),
        ("from-font", "0px", &TestMeasurer, 0.0, 1.0, -16.0),
        ("from-font", "-2px", &TestMeasurer, -2.0, 1.0, -16.0),
    ] {
        let dom = doc(vec![element(
            2,
            "div",
            vec![
                ("font-size", "20px"),
                ("color", "red"),
                ("text-decoration-line", "underline overline line-through"),
                ("text-decoration-thickness", "from-font"),
                ("text-underline-position", position),
                ("text-underline-offset", offset),
            ],
            vec![element(
                3,
                "span",
                vec![
                    ("font-size", "30px"),
                    ("color", "blue"),
                    ("text-decoration-line", "none"),
                    ("text-decoration-thickness", "7px"),
                    ("text-underline-offset", "9px"),
                ],
                vec![text(4, "A")],
            )],
        )]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 320.0, measurer, None));
        let owner = &output.root().children[0];
        let lines = layout_inline_for_paint(measurer, owner.rect, owner);
        let fragment = lines[0].fragments.last().unwrap();
        let InlineFragment::Text { decorations, .. } = &fragment.kind else {
            panic!("expected inline text");
        };
        let sources: Vec<_> = decorations.iter().collect();
        let [decoration] = sources.as_slice() else {
            panic!("expected one decorating origin");
        };
        assert_eq!(decoration.origin, owner.box_id());
        assert_eq!(decoration.color, (255, 0, 0, 255));
        assert_eq!(decoration.thickness, expected_thickness);
        assert_eq!(
            decoration.stroke_offsets(Underline).collect::<Vec<_>>(),
            [expected_underline]
        );
        assert_eq!(
            decoration.stroke_offsets(Overline).collect::<Vec<_>>(),
            [expected_overline]
        );
        assert!(decoration.stroke_offsets(LineThrough).next().unwrap() < 0.0);
    }
}
