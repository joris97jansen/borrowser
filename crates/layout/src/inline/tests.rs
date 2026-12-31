use super::engine::layout_tokens;
use super::options::INLINE_PADDING;
use super::tokens::{InlineContext, InlineToken};
use super::types::InlineFragment;
use crate::{Rectangle, ReplacedKind, TextMeasurer};
use css::{ComputedStyle, ComputedValue, Length, PropertyId, TextDecorationLine};
use html::{Node, internal::Id};

struct TestMeasurer;

impl TextMeasurer for TestMeasurer {
    fn measure(&self, text: &str, _style: &ComputedStyle) -> f32 {
        text.chars().count() as f32 * 10.0
    }

    fn line_height(&self, style: &ComputedStyle) -> f32 {
        let Length::Px(px) = style.font_size();
        px * 1.2
    }
}

struct SpaceWidthMeasurer;

impl TextMeasurer for SpaceWidthMeasurer {
    fn measure(&self, text: &str, _style: &ComputedStyle) -> f32 {
        match text {
            " " => 5.0,
            "\u{00A0}" => 10.0,
            _ => text.chars().count() as f32 * 10.0,
        }
    }

    fn line_height(&self, style: &ComputedStyle) -> f32 {
        let Length::Px(px) = style.font_size();
        px * 1.2
    }
}

fn assert_approx_eq(got: f32, want: f32) {
    let eps = 0.01;
    assert!(
        (got - want).abs() <= eps,
        "expected {want:.4}, got {got:.4}"
    );
}

fn style_with(property: PropertyId, value: ComputedValue) -> ComputedStyle {
    ComputedStyle::initial()
        .with_property(property, value)
        .unwrap_or_else(|error| panic!("failed to build test style: {error}"))
}

#[test]
fn text_decoration_metadata_is_carried_by_text_fragments_deterministically() {
    let measurer = TestMeasurer;
    let style = style_with(
        PropertyId::TextDecorationLine,
        ComputedValue::TextDecorationLine(TextDecorationLine::Underline),
    )
    .with_property(
        PropertyId::FontSize,
        ComputedValue::Length(Length::Px(20.0)),
    )
    .expect("font size");

    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 500.0,
        height: 200.0,
    };
    let ctx = InlineContext::default();
    let tokens = vec![InlineToken::Word {
        text: "underlined".to_string(),
        style: &style,
        ctx,
        source_range: None,
    }];

    let lines = layout_tokens(&measurer, rect, &style, tokens);
    assert_eq!(lines.len(), 1);
    let fragment = &lines[0].fragments[0];
    let InlineFragment::Text {
        decoration: Some(decoration),
        ..
    } = &fragment.kind
    else {
        panic!("expected decorated text fragment");
    };

    assert_eq!(decoration.line, TextDecorationLine::Underline);
    assert_eq!(decoration.color, style.color());
    assert_approx_eq(decoration.font_size_px, 20.0);
    assert_approx_eq(decoration.thickness, 1.25);
    assert_approx_eq(decoration.underline_offset, 2.1);
    assert_approx_eq(
        fragment.paint_rect.rect().y + fragment.ascent,
        lines[0].baseline,
    );
}

#[test]
fn inline_context_propagates_active_underline_without_css_inheritance() {
    let measurer = TestMeasurer;
    let container_style = style_with(
        PropertyId::TextDecorationLine,
        ComputedValue::TextDecorationLine(TextDecorationLine::Underline),
    );
    let child_style = ComputedStyle::initial();
    assert_eq!(
        child_style.text_decoration_line(),
        TextDecorationLine::None,
        "text-decoration-line must not be globally inherited"
    );

    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 500.0,
        height: 200.0,
    };
    let ctx = InlineContext::default().with_style_decoration(&container_style);
    let tokens = vec![InlineToken::Word {
        text: "child".to_string(),
        style: &child_style,
        ctx,
        source_range: None,
    }];

    let lines = layout_tokens(&measurer, rect, &container_style, tokens);
    let InlineFragment::Text {
        decoration: Some(decoration),
        ..
    } = &lines[0].fragments[0].kind
    else {
        panic!("expected propagated underline on child text fragment");
    };

    assert_eq!(decoration.line, TextDecorationLine::Underline);
    assert_eq!(decoration.color, child_style.color());
}

#[test]
fn baseline_aligns_replaced_bottom_to_line_baseline() {
    let measurer = TestMeasurer;
    let style = style_with(
        PropertyId::FontSize,
        ComputedValue::Length(Length::Px(10.0)),
    );

    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 500.0,
        height: 200.0,
    };

    let ctx = InlineContext::default();
    let tokens = vec![
        InlineToken::Word {
            text: "hi".to_string(),
            style: &style,
            ctx: ctx.clone(),
            source_range: None,
        },
        InlineToken::Replaced {
            width: 20.0,
            height: 20.0,
            style: &style,
            ctx: ctx.clone(),
            kind: ReplacedKind::Img,
            layout: None,
        },
    ];

    let lines = layout_tokens(&measurer, rect, &style, tokens);
    assert_eq!(lines.len(), 1);

    let line = &lines[0];
    let line_top = rect.y + INLINE_PADDING;

    // font_px=10, line_height=12 -> ascent=9, descent=3
    let expected_text_ascent = 9.0;

    // The image's baseline is its bottom edge; since it is the tallest ascent (20px),
    // it determines the line's baseline.
    let expected_baseline = line_top + 20.0;
    assert_approx_eq(line.baseline, expected_baseline);

    // Line height must expand for the tall replaced element.
    assert!(line.rect.height > measurer.line_height(&style));

    let mut saw_text = false;
    let mut saw_img = false;

    for frag in &line.fragments {
        // All fragment baselines must match the line baseline.
        assert_approx_eq(frag.advance_rect.rect().y + frag.ascent, line.baseline);

        match &frag.kind {
            InlineFragment::Text { .. } => {
                saw_text = true;
                assert_approx_eq(
                    frag.advance_rect.rect().y,
                    expected_baseline - expected_text_ascent,
                );
            }
            InlineFragment::Replaced {
                kind: ReplacedKind::Img,
                ..
            } => {
                saw_img = true;
                // Bottom aligned to baseline.
                assert_approx_eq(
                    frag.advance_rect.rect().y + frag.advance_rect.rect().height,
                    line.baseline,
                );
                // The tallest replaced element sits on the top of the line box.
                assert_approx_eq(frag.advance_rect.rect().y, line_top);
            }
            _ => {}
        }
    }

    assert!(saw_text);
    assert!(saw_img);
}

#[test]
fn line_descent_includes_text_descent_with_tall_replaced() {
    let measurer = TestMeasurer;
    let style = style_with(
        PropertyId::FontSize,
        ComputedValue::Length(Length::Px(10.0)),
    );

    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 500.0,
        height: 200.0,
    };

    let ctx = InlineContext::default();
    let tokens = vec![
        InlineToken::Word {
            text: "hi".to_string(),
            style: &style,
            ctx: ctx.clone(),
            source_range: None,
        },
        InlineToken::Replaced {
            width: 20.0,
            height: 20.0,
            style: &style,
            ctx: ctx.clone(),
            kind: ReplacedKind::Img,
            layout: None,
        },
    ];

    let lines = layout_tokens(&measurer, rect, &style, tokens);
    assert_eq!(lines.len(), 1);
    let line = &lines[0];

    // font_px=10, line_height=12 -> ascent=9, descent=3
    assert_approx_eq(line.baseline - line.rect.y, 20.0);
    assert_approx_eq(line.rect.y + line.rect.height - line.baseline, 3.0);
    assert_approx_eq(line.rect.height, 20.0 + 3.0);
}

#[test]
fn textarea_breaks_long_unbroken_runs_with_source_ranges() {
    let measurer = TestMeasurer;
    let style = style_with(
        PropertyId::FontSize,
        ComputedValue::Length(Length::Px(10.0)),
    );

    // Each char is 10px wide; width=25px -> 2 chars per line.
    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 25.0,
        height: 200.0,
    };

    let value = "aaaaa";
    let lines = crate::inline::layout_textarea_value_for_paint(&measurer, rect, &style, value);
    assert_eq!(lines.len(), 3);

    let texts: Vec<String> = lines
        .iter()
        .map(|l| {
            assert_eq!(l.fragments.len(), 1);
            match &l.fragments[0].kind {
                InlineFragment::Text { text, .. } => text.clone(),
                _ => panic!("expected text fragment"),
            }
        })
        .collect();
    assert_eq!(texts, vec!["aa", "aa", "a"]);
    assert!(lines.iter().all(|l| matches!(
        l.fragments[0].kind,
        InlineFragment::Text {
            container: None,
            ..
        }
    )));

    assert_eq!(lines[0].source_range, Some((0, 2)));
    assert_eq!(lines[1].source_range, Some((2, 4)));
    assert_eq!(lines[2].source_range, Some((4, 5)));

    assert_eq!(lines[0].fragments[0].source_range, Some((0, 2)));
    assert_eq!(lines[1].fragments[0].source_range, Some((2, 4)));
    assert_eq!(lines[2].fragments[0].source_range, Some((4, 5)));
}

#[test]
fn textarea_prefixes_and_placement_share_string_measurement() {
    struct RunMeasurer;

    impl TextMeasurer for RunMeasurer {
        fn measure(&self, text: &str, _: &ComputedStyle) -> f32 {
            text.chars().count() as f32 * 4.0
        }

        fn measure_run(&self, run: ::text::runs::ShapingRun<'_, '_>) -> f32 {
            run.input().text.chars().count() as f32
        }

        fn line_height(&self, _: &ComputedStyle) -> f32 {
            12.0
        }
    }

    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 8.0,
        height: 100.0,
    };
    let style = ComputedStyle::initial();
    let lines = crate::inline::layout_textarea_value_for_paint(&RunMeasurer, rect, &style, "aéaa");
    assert_eq!(lines.len(), 2);
    for (line, range) in lines.iter().zip([(0, 3), (3, 5)]) {
        assert_eq!(line.source_range, Some(range));
        let [fragment] = line.fragments.as_slice() else {
            panic!("expected one fragment")
        };
        assert_eq!(fragment.source_range, Some(range));
        assert_eq!(fragment.advance_rect.rect().width, 8.0);
    }
}

#[test]
fn baseline_for_text_only_line_matches_strut() {
    let measurer = TestMeasurer;
    let style = style_with(
        PropertyId::FontSize,
        ComputedValue::Length(Length::Px(10.0)),
    );

    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 500.0,
        height: 200.0,
    };

    let ctx = InlineContext::default();
    let tokens = vec![InlineToken::Word {
        text: "hello".to_string(),
        style: &style,
        ctx,
        source_range: None,
    }];

    let lines = layout_tokens(&measurer, rect, &style, tokens);
    assert_eq!(lines.len(), 1);

    let line = &lines[0];
    let line_top = rect.y + INLINE_PADDING;

    // font_px=10, line_height=12 -> ascent=9, descent=3
    assert_approx_eq(line.baseline, line_top + 9.0);
    assert_approx_eq(line.rect.height, 12.0);

    let frag = &line.fragments[0];
    assert_approx_eq(frag.advance_rect.rect().y, line_top);
    assert_approx_eq(frag.ascent, 9.0);
    assert_approx_eq(frag.descent, 3.0);
    assert_approx_eq(frag.baseline, lines[0].baseline);
    assert_approx_eq(frag.advance_rect.rect().y + frag.ascent, line.baseline);
    assert_approx_eq(frag.advance_rect.rect().height, 12.0);
}

#[test]
fn space_measurement_matches_rendered_space() {
    let measurer = SpaceWidthMeasurer;
    let style = style_with(
        PropertyId::FontSize,
        ComputedValue::Length(Length::Px(10.0)),
    );

    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 500.0,
        height: 200.0,
    };

    let ctx = InlineContext::default();
    let tokens = vec![
        InlineToken::Word {
            text: "a".to_string(),
            style: &style,
            ctx: ctx.clone(),
            source_range: None,
        },
        InlineToken::Space {
            wraps: true,
            style: &style,
            ctx: ctx.clone(),
            source_range: None,
        },
        InlineToken::Word {
            text: "b".to_string(),
            style: &style,
            ctx,
            source_range: None,
        },
    ];

    let lines = layout_tokens(&measurer, rect, &style, tokens);
    assert_eq!(lines.len(), 1);
    let line = &lines[0];
    assert_eq!(line.fragments.len(), 3);

    match &line.fragments[1].kind {
        InlineFragment::Text { text, .. } => assert_eq!(text, " "),
        _ => panic!("expected space fragment"),
    }
    assert_approx_eq(line.fragments[1].advance_rect.rect().width, 5.0);
}

#[test]
fn drop_leading_space_before_first_content() {
    let doc = Node::Document {
        id: Id(1),
        doctype: None,
        children: vec![html::internal::node_element_from_parts(
            Id(2),
            html::internal::html_name("div"),
            Vec::new(),
            Vec::new(),
            vec![
                html::internal::node_element_from_parts(
                    Id(3),
                    html::internal::html_name("span"),
                    Vec::new(),
                    Vec::new(),
                    vec![Node::Text {
                        id: Id(4),
                        text: " ".to_string(),
                    }],
                ),
                Node::Text {
                    id: Id(5),
                    text: "word".to_string(),
                },
            ],
        )],
    };

    let styled = css::build_style_tree(&doc, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let div = &layout.children[0];

    let tokens = super::tokens::collect_inline_tokens_for_block_layout(div);
    assert!(matches!(
        tokens.as_slice(),
        [InlineToken::Start(_), InlineToken::End(_), InlineToken::DocumentText { text, .. }] if text == "word"
    ));
}

#[test]
fn collapse_space_after_empty_inline_run() {
    let doc = Node::Document {
        id: Id(1),
        doctype: None,
        children: vec![html::internal::node_element_from_parts(
            Id(2),
            html::internal::html_name("div"),
            Vec::new(),
            Vec::new(),
            vec![
                Node::Text {
                    id: Id(3),
                    text: "a".to_string(),
                },
                html::internal::node_element_from_parts(
                    Id(4),
                    html::internal::html_name("span"),
                    Vec::new(),
                    Vec::new(),
                    vec![Node::Text {
                        id: Id(5),
                        text: " ".to_string(),
                    }],
                ),
                Node::Text {
                    id: Id(6),
                    text: "word".to_string(),
                },
            ],
        )],
    };

    let styled = css::build_style_tree(&doc, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let div = &layout.children[0];

    let tokens = super::tokens::collect_inline_tokens_for_block_layout(div);
    assert!(matches!(
        tokens.as_slice(),
        [InlineToken::DocumentText { text: first, .. }, InlineToken::Start(_), InlineToken::Space { .. },
            InlineToken::End(_), InlineToken::DocumentText { text: last, .. }]
            if first == "a" && last == "word"
    ));
    let lines = crate::layout_inline_for_paint(
        &TestMeasurer,
        Rectangle {
            height: 100.,
            ..div.rect
        },
        div,
    );
    let owners: Vec<_> = lines
        .iter()
        .flat_map(|line| &line.fragments)
        .filter_map(|f| match &f.kind {
            InlineFragment::Text { container, .. } => *container,
            _ => None,
        })
        .collect();
    assert_eq!(
        owners,
        [div.box_id(), div.children[1].box_id(), div.box_id()]
    );
}

#[test]
fn pending_space_does_not_cross_block_boundary() {
    let doc = Node::Document {
        id: Id(1),
        doctype: None,
        children: vec![html::internal::node_element_from_parts(
            Id(2),
            html::internal::html_name("div"),
            Vec::new(),
            Vec::new(),
            vec![
                Node::Text {
                    id: Id(3),
                    text: "word ".to_string(),
                },
                html::internal::node_element_from_parts(
                    Id(4),
                    html::internal::html_name("p"),
                    Vec::new(),
                    Vec::new(),
                    vec![Node::Text {
                        id: Id(5),
                        text: "block".to_string(),
                    }],
                ),
                Node::Text {
                    id: Id(6),
                    text: "after".to_string(),
                },
            ],
        )],
    };

    let styled = css::build_style_tree(&doc, None);
    let layout = crate::layout_block_tree(&styled, 500.0, &TestMeasurer, None);
    let div = &layout.children[0];

    assert_eq!(div.children.len(), 3);
    assert!(div.children[0].is_anonymous());
    assert!(div.children[2].is_anonymous());

    let before_tokens = super::tokens::collect_inline_tokens_for_block_layout(&div.children[0]);
    assert_eq!(before_tokens.len(), 1);
    match &before_tokens[0] {
        InlineToken::DocumentText { text, .. } => assert_eq!(text, "word"),
        _ => panic!("expected word token"),
    }

    let after_tokens = super::tokens::collect_inline_tokens_for_block_layout(&div.children[2]);
    assert_eq!(after_tokens.len(), 1);
    match &after_tokens[0] {
        InlineToken::DocumentText { text, .. } => assert_eq!(text, "after"),
        _ => panic!("expected word token"),
    }
}

#[test]
fn inline_block_margins_affect_wrapping() {
    let doc = Node::Document {
        id: Id(1),
        doctype: None,
        children: vec![html::internal::node_element_from_parts(
            Id(2),
            html::internal::html_name("div"),
            Vec::new(),
            Vec::new(),
            vec![
                Node::Text {
                    id: Id(3),
                    text: "a".to_string(),
                },
                html::internal::node_element_from_parts(
                    Id(4),
                    html::internal::html_name("span"),
                    Vec::new(),
                    vec![
                        ("display".to_string(), "inline-block".to_string()),
                        ("width".to_string(), "20px".to_string()),
                        ("margin-left".to_string(), "10px".to_string()),
                        ("margin-right".to_string(), "10px".to_string()),
                    ],
                    Vec::new(),
                ),
            ],
        )],
    };

    let styled = css::build_style_tree(&doc, None);
    let layout = crate::layout_block_tree(&styled, 50.0, &TestMeasurer, None);
    let div = &layout.children[0];

    let tokens = super::tokens::collect_inline_tokens_for_block_layout(div);
    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 50.0,
        height: 200.0,
    };
    let lines = layout_tokens(&TestMeasurer, rect, div.style, tokens);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].fragments.len(), 1);
    assert_eq!(lines[1].fragments.len(), 1);
    match &lines[0].fragments[0].kind {
        InlineFragment::Text { text, .. } => assert_eq!(text, "a"),
        _ => panic!("expected text fragment"),
    }
    match &lines[1].fragments[0].kind {
        InlineFragment::Box { .. } => {}
        _ => panic!("expected box fragment"),
    }
}

#[test]
fn inline_block_negative_margins_do_not_expand_paint_rect_from_clamped_advance() {
    let measurer = TestMeasurer;
    let style = ComputedStyle::initial()
        .with_property(
            PropertyId::FontSize,
            ComputedValue::Length(Length::Px(10.0)),
        )
        .unwrap_or_else(|error| panic!("failed to build test style: {error}"))
        .with_property(
            PropertyId::MarginLeft,
            ComputedValue::Length(Length::Px(-30.0)),
        )
        .unwrap_or_else(|error| panic!("failed to build test style: {error}"))
        .with_property(
            PropertyId::MarginRight,
            ComputedValue::Length(Length::Px(-30.0)),
        )
        .unwrap_or_else(|error| panic!("failed to build test style: {error}"));

    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 100.0,
        height: 100.0,
    };
    let tokens = vec![InlineToken::Box {
        width: 20.0,
        height: 20.0,
        style: &style,
        ctx: InlineContext::default(),
        layout: None,
    }];

    let lines = layout_tokens(&measurer, rect, &style, tokens);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].fragments.len(), 1);

    let fragment = &lines[0].fragments[0];
    match &fragment.kind {
        InlineFragment::Box { .. } => {}
        _ => panic!("expected box fragment"),
    }

    let cursor_x = rect.x + INLINE_PADDING;
    assert_approx_eq(fragment.advance_rect.rect().x, cursor_x);
    assert_approx_eq(fragment.advance_rect.rect().width, 0.0);
    assert_approx_eq(fragment.paint_rect.rect().x, cursor_x - 30.0);
    assert_approx_eq(fragment.paint_rect.rect().width, 20.0);
    assert_approx_eq(fragment.paint_rect.rect().height, 20.0);
}

#[test]
fn ak8_run_owner_survives_split_prefixes_and_continuations() {
    let owner = crate::BoxId::from_index(7);
    let style = ComputedStyle::initial();
    let lines = super::engine::layout_tokens_with_options(
        &TestMeasurer,
        Rectangle {
            x: 0.,
            y: 0.,
            width: 25.,
            height: 200.,
        },
        &style,
        vec![InlineToken::Word {
            text: "abcde".to_owned(),
            style: &style,
            ctx: InlineContext {
                container: Some(owner),
                ..Default::default()
            },
            source_range: None,
        }],
        super::options::InlineLayoutOptions {
            padding: 0.,
            break_long_words: true,
            ..super::options::InlineLayoutOptions::html_defaults()
        },
    );
    assert_eq!(lines.len(), 3);
    for (line, expected) in lines.iter().zip(["ab", "cd", "e"]) {
        assert_eq!(line.fragments.len(), 1);
        let InlineFragment::Text {
            container, text, ..
        } = &line.fragments[0].kind
        else {
            panic!("expected split text")
        };
        assert_eq!(*container, Some(owner));
        assert_eq!(text, expected);
    }
}

#[test]
fn al2_positioned_children_preserve_separator_for_intrinsic_and_line_layout() {
    let measure = |separator, position| {
        let mut children = vec![Node::Text {
            id: Id(2),
            text: if separator { "A " } else { "A" }.to_owned(),
        }];
        if let Some(position) = position {
            children.push(html::internal::node_element_from_parts(
                Id(3),
                html::internal::html_name("div"),
                Vec::new(),
                vec![
                    ("display".into(), "block".into()),
                    ("position".into(), String::from(position)),
                ],
                Vec::new(),
            ));
        }
        children.push(Node::Text {
            id: Id(4),
            text: "B ".to_owned(),
        });
        children.push(html::internal::node_element_from_parts(
            Id(5),
            html::internal::html_name("div"),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        ));
        let dom = html::internal::node_element_from_parts(
            Id(1),
            html::internal::html_name("div"),
            Vec::new(),
            Vec::new(),
            children,
        );
        let styled = css::build_style_tree(&dom, None);
        let layout = crate::layout_block_tree(&styled, 500.0, &SpaceWidthMeasurer, None);
        assert_eq!(layout.children.len(), 2);
        let wrapper = &layout.children[0];
        assert!(wrapper.is_anonymous());
        let (sizes, _) =
            super::intrinsic::intrinsic_sizes_for_layout_box(&SpaceWidthMeasurer, wrapper);
        let tokens = super::tokens::collect_inline_tokens_for_block_layout(wrapper);
        let spaces: Vec<_> = tokens
            .iter()
            .filter_map(|token| match token {
                InlineToken::Space { style, .. } => Some(*style),
                _ => None,
            })
            .collect();
        assert_eq!(spaces.len(), usize::from(separator));
        if let [space_style] = spaces.as_slice() {
            assert!(std::ptr::eq(*space_style, wrapper.children[0].style));
        }
        let lines = super::layout_inline_for_paint(&SpaceWidthMeasurer, wrapper.rect, wrapper);
        let [line] = lines.as_slice() else {
            panic!("expected one line in the anonymous run");
        };
        let fragments: Vec<_> = line
            .fragments
            .iter()
            .map(|fragment| {
                let InlineFragment::Text { text, .. } = &fragment.kind else {
                    panic!("expected only visible text");
                };
                (text.clone(), fragment.paint_rect.rect())
            })
            .collect();
        (sizes, line.rect, fragments)
    };

    let control = measure(true, None);
    assert_eq!(control.0.min_content_inline_size().get(), 10.0);
    assert_eq!(control.0.max_content_inline_size().get(), 25.0);
    let [a, separator, b] = control.2.as_slice() else {
        panic!("one separator must survive and trailing space must trim");
    };
    assert_eq!(
        (a.0.as_str(), separator.0.as_str(), b.0.as_str()),
        ("A", " ", "B")
    );
    assert_approx_eq(separator.1.width, 5.0);
    assert_approx_eq(b.1.x - a.1.x, 15.0);
    for position in ["absolute", "fixed"] {
        assert_eq!(measure(true, Some(position)), control, "{position}");
    }

    let unspaced = measure(false, None);
    assert_eq!(unspaced.0.max_content_inline_size().get(), 20.0);
    assert_eq!(unspaced.2.len(), 2);
    assert_approx_eq(unspaced.2[1].1.x - unspaced.2[0].1.x, 10.0);
}

#[test]
fn al3_standalone_separator_preserves_inline_and_intrinsic_measurement() {
    let element = |id, name, display: &str, children| {
        html::internal::node_element_from_parts(
            Id(id),
            html::internal::html_name(name),
            Vec::new(),
            vec![("display".into(), display.into())],
            children,
        )
    };
    let text = |id, value: &str| Node::Text {
        id: Id(id),
        text: value.into(),
    };

    for mixed in [false, true] {
        for separator in [false, true] {
            let mut children = vec![element(2, "span", "inline", vec![text(3, "A")])];
            if separator {
                children.push(text(4, " \t\n"));
            }
            children.push(element(5, "span", "inline", vec![text(6, "B")]));
            if mixed {
                children.push(element(7, "div", "block", vec![]));
            }
            let dom = element(1, "div", "block", children);
            let styled = css::build_style_tree(&dom, None);
            let root = crate::layout_block_tree(&styled, 500.0, &SpaceWidthMeasurer, None);
            let inline_root = if mixed {
                assert!(root.children[0].is_anonymous());
                &root.children[0]
            } else {
                &root
            };
            assert!(inline_root.establishes_inline_formatting_context());
            if separator {
                assert_eq!(inline_root.children[1].direct_node_id(), Some(Id(4)));
            }
            let (sizes, _) =
                super::intrinsic::intrinsic_sizes_for_layout_box(&SpaceWidthMeasurer, inline_root);
            let lines =
                super::layout_inline_for_paint(&SpaceWidthMeasurer, inline_root.rect, inline_root);
            let [line] = lines.as_slice() else {
                panic!("expected one line");
            };
            let fragments: Vec<_> = line
                .fragments
                .iter()
                .filter_map(|fragment| match &fragment.kind {
                    InlineFragment::Text { text, .. } => {
                        Some((text.as_str(), fragment.paint_rect.rect()))
                    }
                    _ => None,
                })
                .collect();
            let text: Vec<_> = fragments.iter().map(|(text, _)| *text).collect();
            if separator {
                assert_eq!(text, ["A", " ", "B"]);
                assert_approx_eq(fragments[1].1.width, 5.0);
                assert_approx_eq(fragments[2].1.x - fragments[0].1.x, 15.0);
                assert_eq!(sizes.min_content_inline_size().get(), 10.0);
                assert_eq!(sizes.max_content_inline_size().get(), 25.0);
            } else {
                assert_eq!(text, ["A", "B"]);
                assert_approx_eq(fragments[1].1.x - fragments[0].1.x, 10.0);
                assert_eq!(sizes.min_content_inline_size().get(), 20.0);
                assert_eq!(sizes.max_content_inline_size().get(), 20.0);
            }
        }
    }
}

#[test]
fn al3_native_button_label_keeps_descendant_separators() {
    let element = |id, name, display: &str, children| {
        html::internal::node_element_from_parts(
            Id(id),
            html::internal::html_name(name),
            Vec::new(),
            vec![("display".into(), display.into())],
            children,
        )
    };
    let text = |id, value: &str| Node::Text {
        id: Id(id),
        text: value.into(),
    };
    let dom = element(
        1,
        "div",
        "block",
        vec![element(
            2,
            "button",
            "inline-block",
            vec![
                text(3, "A"),
                element(4, "span", "block", vec![text(5, " ")]),
                text(6, "B"),
            ],
        )],
    );
    let styled = css::build_style_tree(&dom, None);
    let root = crate::layout_block_tree(&styled, 500.0, &SpaceWidthMeasurer, None);
    let button = &root.children[0];
    assert_eq!(button.replaced, Some(ReplacedKind::Button));
    assert_eq!(super::button_label_from_layout(button), "A B");

    let (sizes, _) = super::intrinsic::intrinsic_sizes_for_layout_box(&SpaceWidthMeasurer, button);
    // The test measurer returns 30 px for "A B", plus 18 px of button chrome.
    assert_eq!(sizes.max_content_inline_size().get(), 48.0);
}

#[test]
fn textarea_forced_breaks_keep_utf8_ranges_and_blank_lines() {
    let style = ComputedStyle::initial();
    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 200.0,
        height: 200.0,
    };
    let lines =
        crate::inline::layout_textarea_value_for_paint(&TestMeasurer, rect, &style, "é\r\n\nb\rc");
    let ranges: Vec<_> = lines.iter().map(|line| line.source_range).collect();
    assert_eq!(
        ranges,
        [Some((0, 2)), Some((4, 4)), Some((5, 6)), Some((7, 8))]
    );
    assert!(lines[1].fragments.is_empty());
    assert_eq!(lines[3].fragments[0].source_range, Some((7, 8)));
}

#[test]
fn al8_intrinsic_sizing_assigns_inline_edges_to_the_run_on_their_side_of_the_break() {
    for (mut style, min, max) in [
        (vec![("padding-left".into(), "7px".into())], 20.0, 35.0),
        (
            vec![
                ("margin-left".into(), "-1e30px".into()),
                ("border-left-width".into(), "3px".into()),
                ("border-left-style".into(), "solid".into()),
                ("padding-left".into(), "1e30px".into()),
            ],
            16.0,
            31.0,
        ),
    ] {
        style.push(("margin-right".into(), "3px".into()));
        let span = html::internal::node_element_from_parts(
            Id(2),
            html::internal::html_name("span"),
            Vec::new(),
            style,
            vec![Node::Text {
                id: Id(3),
                text: "a ".into(),
            }],
        );
        let dom = html::internal::node_element_from_parts(
            Id(1),
            html::internal::html_name("div"),
            Vec::new(),
            Vec::new(),
            vec![
                span,
                Node::Text {
                    id: Id(4),
                    text: "b".into(),
                },
            ],
        );
        let styled = css::build_style_tree(&dom, None);
        let block = crate::layout_block_tree(&styled, min + 8.0, &SpaceWidthMeasurer, None);
        let (sizes, _) =
            super::intrinsic::intrinsic_sizes_for_layout_box(&SpaceWidthMeasurer, &block);
        assert_eq!(sizes.min_content_inline_size().get(), min);
        assert_eq!(sizes.max_content_inline_size().get(), max);
        let lines = super::layout_inline_for_paint(&SpaceWidthMeasurer, block.rect, &block);
        let [first, second] = lines.as_slice() else {
            panic!("expected the trailing space to wrap");
        };
        assert_eq!(first.rect.width, min);
        assert_eq!(second.rect.width, 10.0);
    }
}

#[test]
fn am6_intrinsic_sizes_use_normalized_text_and_the_same_wrap_boundaries() {
    for (mode, min, max) in [
        ("normal", 50.0, 100.0),
        ("nowrap", 100.0, 100.0),
        ("pre", 100.0, 100.0),
        ("pre-wrap", 50.0, 100.0),
        ("pre-line", 50.0, 80.0),
        ("break-spaces", 60.0, 100.0),
    ] {
        let dom = html::internal::node_element_from_parts(
            Id(1),
            html::internal::html_name("div"),
            Vec::new(),
            vec![
                ("white-space".into(), mode.into()),
                ("text-transform".into(), "uppercase".into()),
            ],
            vec![Node::Text {
                id: Id(2),
                text: "ßﬃ  ab \n c".into(),
            }],
        );
        let styled = css::build_style_tree(&dom, None);
        let owner = crate::layout_block_tree(&styled, 320.0, &TestMeasurer, None);
        for source in [&owner, &owner.children[0]] {
            let (sizes, _) =
                super::intrinsic::intrinsic_sizes_for_layout_box(&TestMeasurer, source);
            assert_eq!(sizes.min_content_inline_size().get(), min, "{mode}");
            assert_eq!(sizes.max_content_inline_size().get(), max, "{mode}");
        }
    }
}

#[test]
fn am7_intrinsic_width_distinguishes_ordinary_and_emergency_breaks() {
    for (property, value, min) in [
        ("overflow-wrap", "normal", 50.0),
        ("overflow-wrap", "break-word", 50.0),
        ("overflow-wrap", "anywhere", 10.0),
        ("word-break", "break-word", 10.0),
        ("word-break", "break-all", 20.0),
    ] {
        let dom = html::internal::node_element_from_parts(
            Id(1),
            html::internal::html_name("div"),
            Vec::new(),
            vec![(property.into(), value.into())],
            vec![Node::Text {
                id: Id(2),
                text: "ab-cdefg".into(),
            }],
        );
        let styled = css::build_style_tree(&dom, None);
        let owner = crate::layout_block_tree(&styled, 320.0, &TestMeasurer, None);
        let (sizes, _) = super::intrinsic::intrinsic_sizes_for_layout_box(&TestMeasurer, &owner);
        assert_eq!(
            sizes.min_content_inline_size().get(),
            min,
            "{property}: {value}"
        );
        assert_eq!(
            sizes.max_content_inline_size().get(),
            80.0,
            "{property}: {value}"
        );
    }
}

#[test]
fn am7_max_content_keeps_unbroken_measurement() {
    struct KerningMeasurer;

    impl crate::TextMeasurer for KerningMeasurer {
        fn measure(&self, text: &str, _: &css::ComputedStyle) -> f32 {
            (text.chars().count() * 5 - text.matches("T/T").count() * 2) as f32
        }

        fn line_height(&self, _: &css::ComputedStyle) -> f32 {
            12.0
        }
    }

    let dom = html::internal::node_element_from_parts(
        Id(1),
        html::internal::html_name("div"),
        Vec::new(),
        Vec::new(),
        vec![Node::Text {
            id: Id(2),
            text: "T/T".into(),
        }],
    );
    let styled = css::build_style_tree(&dom, None);
    let owner = crate::layout_block_tree(&styled, 320.0, &KerningMeasurer, None);
    let (sizes, _) = super::intrinsic::intrinsic_sizes_for_layout_box(&KerningMeasurer, &owner);
    assert_eq!(sizes.min_content_inline_size().get(), 10.0);
    assert_eq!(sizes.max_content_inline_size().get(), 13.0);
}
