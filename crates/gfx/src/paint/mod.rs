pub mod contracts;

mod context;
mod controls;
pub use controls::{ControlPaintState, ControlPaintStateProvider};
mod debug;
mod image_placement;
mod image_trace;
mod images;
mod inline;
mod primitives;
mod replaced;
mod sequence;
mod stacking;
mod text_control;

pub(crate) use context::PaintCtx;
pub use image_trace::ImageTrace;
pub use images::{ImageFailure, ImageProvider, ImageState, PaintImage};
pub use primitives::{
    PaintArtifact, PaintBackground, PaintBorder, PaintBorderEdges, PaintBorderSide, PaintClip,
    PaintClipScope, PaintColor, PaintColumnRule, PaintInlineBox, PaintInput, PaintListMarker,
    PaintListMarkerKind, PaintNode, PaintOutline, PaintPrimitive, PaintPrimitiveKind,
    PaintReplaced, PaintReplacedKind, PaintSource, PaintText, PaintTextDecoration,
    PaintTextDecorationLine, PaintTree,
};
pub use stacking::{
    StackablePaintItem, StackingContextId, StackingContextNode, StackingContextSource,
    StackingContextTree, StackingLayerKind, StackingOrderKey, StackingOrderSlot,
};

use crate::EguiTextMeasurer;
use crate::input::{ActiveTarget, InputValueStore};
use crate::textarea::TextareaCachedLine;
use egui::{Align2, Color32, Painter, Pos2, Rect, Stroke, Vec2};
use html::internal::Id;
use layout::{LayoutBox, LayoutPhaseOutput, Rectangle, TextMeasurer};
use std::cell::RefCell;
use std::collections::HashMap;

/// Structured layout-to-paint handoff.
#[derive(Clone, Copy)]
pub struct PaintPhaseInput<'layout, 'style_tree, 'dom> {
    layout: &'layout LayoutPhaseOutput<'style_tree, 'dom>,
}

impl<'layout, 'style_tree, 'dom> PaintPhaseInput<'layout, 'style_tree, 'dom> {
    pub fn new(layout: &'layout LayoutPhaseOutput<'style_tree, 'dom>) -> Self {
        Self { layout }
    }

    pub fn layout(&self) -> &'layout LayoutPhaseOutput<'style_tree, 'dom> {
        self.layout
    }

    pub fn layout_root(&self) -> &'layout LayoutBox<'style_tree, 'dom> {
        self.layout.root()
    }

    pub fn to_paint_input(
        &self,
        measurer: &dyn TextMeasurer,
    ) -> PaintInput<'layout, 'style_tree, 'dom> {
        PaintInput::from_phase_input(*self, measurer)
    }

    /// Stable debug snapshot for the semantic layout-to-paint handoff.
    pub fn to_debug_snapshot(&self) -> String {
        let mut out = String::new();
        out.push_str("version: 1\n");
        out.push_str("paint-phase-input\n");
        out.push_str(&format!(
            "layout-root-id: {}\n",
            self.layout_root().node_id().0
        ));
        out.push_str(&format!(
            "viewport-width: {:.2}\n",
            self.layout().viewport_width()
        ));
        out.push_str(&format!(
            "document-rect: x={:.2} y={:.2} w={:.2} h={:.2}\n",
            self.layout().document_rect().x,
            self.layout().document_rect().y,
            self.layout().document_rect().width,
            self.layout().document_rect().height
        ));
        for line in self.layout().to_debug_snapshot().lines().skip(4) {
            out.push_str("  ");
            out.push_str(line);
            out.push('\n');
        }
        out
    }
}

/// Paint-runtime execution arguments. These are backend/runtime inputs, not the
/// semantic layout-to-paint handoff itself.
#[derive(Clone, Copy)]
pub struct PaintArgs<'a> {
    pub painter: &'a Painter,
    pub origin: Pos2,
    pub measurer: &'a EguiTextMeasurer,
    pub resources: &'a dyn ImageProvider,
    pub input_values: &'a InputValueStore,
    pub control_state: Option<&'a dyn ControlPaintStateProvider>,
    pub focused: Option<Id>,
    pub focused_textarea_lines: Option<&'a [TextareaCachedLine]>,
    pub active: Option<ActiveTarget>,
    pub selection_bg_fill: Color32,
    pub selection_stroke: Stroke,
    pub fragment_rects: Option<&'a RefCell<HashMap<Id, Rectangle>>>,
}

fn backend_rect_from_layout_rect(rect: Rectangle, origin: Pos2) -> Rect {
    Rect::from_min_size(
        Pos2 {
            x: origin.x + rect.x,
            y: origin.y + rect.y,
        },
        Vec2 {
            x: rect.width,
            y: rect.height,
        },
    )
}

fn paint_sides(painter: &Painter, sides: [(image_placement::PlacedRect, PaintBorderSide); 4]) {
    for (rect, side) in sides {
        if side.is_visible() {
            painter.rect_filled(rect.bounds(), 0., side.color.egui());
        }
    }
}

fn paint_list_marker(
    marker: &PaintListMarker,
    layout: &LayoutBox<'_, '_>,
    viewport: image_placement::Offset,
    painter: &Painter,
    measurer: &EguiTextMeasurer,
) {
    let Some(font) = measurer
        .select(marker.font_size_px, marker.viewport_font)
        .font_id()
    else {
        return;
    };
    let marker_text = match marker.kind {
        PaintListMarkerKind::Unordered => "•".to_string(),
        PaintListMarkerKind::Ordered(index) => format!("{index}."),
    };
    let [content_x, content_y] = marker.content_start(viewport);
    let marker_width = measurer.measure(&marker_text, layout.style);
    let gap = 4.0;

    let marker_pos = Pos2 {
        x: content_x - marker_width - gap,
        y: content_y,
    };

    painter.text(
        marker_pos,
        Align2::LEFT_TOP,
        marker_text,
        font,
        marker.color.egui(),
    );
}

pub fn paint_page(input: PaintPhaseInput<'_, '_, '_>, args: PaintArgs<'_>) {
    let artifact = PaintArtifact::from_phase_input(input, args.measurer);
    paint_page_with_artifact(input, &artifact, args);
}

pub fn paint_page_with_artifact(
    input: PaintPhaseInput<'_, '_, '_>,
    artifact: &PaintArtifact,
    args: PaintArgs<'_>,
) {
    paint_recorded(input, artifact, args, None);
}

pub(crate) fn paint_recorded(
    input: PaintPhaseInput<'_, '_, '_>,
    artifact: &PaintArtifact,
    args: PaintArgs<'_>,
    image_trace: Option<&RefCell<ImageTrace>>,
) -> bool {
    let mut sheet = None;
    let mut origin = args.origin;
    let mut page_painter = None;
    if let Some(page) = artifact.page() {
        let page_box = backend_rect_from_layout_rect(page.page_box(), args.origin);
        let area = backend_rect_from_layout_rect(page.content_area(), args.origin);
        sheet = Some(page_box);
        origin = area.min;
        page_painter = Some(args.painter.with_clip_rect(page_box.intersect(area)));
    }
    let ctx = PaintCtx {
        painter: page_painter.as_ref().unwrap_or(args.painter),
        origin,
        measurer: args.measurer,
        resources: args.resources,
        input_values: args.input_values,
        control_state: args.control_state,
        focused: args.focused,
        focused_textarea_lines: args.focused_textarea_lines,
        active: args.active,
        selection_bg_fill: args.selection_bg_fill,
        selection_stroke: args.selection_stroke,
        fragment_rects: args.fragment_rects,
        image_trace,
    };

    let origin = [ctx.origin.x, ctx.origin.y];
    let resolved = sequence::walk(input.layout_root(), artifact, origin, false, |_, event| {
        // The sequence emits only after validating the retained tree.
        if let Some(sheet) = sheet.take() {
            args.painter.rect_filled(sheet, 0.0, Color32::WHITE);
        }
        let sequence::Event::Draw {
            primitive,
            layout,
            offset,
            clip,
        } = event
        else {
            return;
        };
        let clipped = clip.map(|rect| ctx.painter.with_clip_rect(rect));
        let painter = clipped.as_ref().unwrap_or(ctx.painter);
        let viewport = offset.with_origin(origin);
        match primitive {
            PaintPrimitive::Background(bg) => {
                let fill = image_placement::PlacedRect::border(layout, bg.rect, viewport);
                painter.rect_filled(fill.bounds(), 0., bg.color.egui());
            }
            PaintPrimitive::Border(border) => paint_sides(painter, border.sides(layout, viewport)),
            PaintPrimitive::ColumnRule(rule) => {
                let fill = image_placement::PlacedRect::border(layout, rule.rect, viewport);
                painter.rect_filled(fill.bounds(), 0., rule.color.egui());
            }
            PaintPrimitive::ListMarker(marker) => {
                paint_list_marker(marker, layout, viewport, painter, ctx.measurer)
            }
            PaintPrimitive::Outline(outline) => {
                paint_sides(painter, outline.sides(layout, viewport))
            }
            _ => inline::paint_fragment(primitive, layout, offset, PaintCtx { painter, ..ctx }),
        }
    });
    if let Some(trace) = image_trace
        && let Ok(mut trace) = trace.try_borrow_mut()
    {
        trace.finish(resolved);
    }
    resolved.is_some()
}

impl PaintColor {
    fn egui(self) -> Color32 {
        Color32::from_rgba_unmultiplied(self.r, self.g, self.b, self.a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use css::{ComputedStyle, Length};
    use egui::{LayerId, Order, RawInput, Shape};
    use html::{Node, internal::Id};
    use layout::LayoutPhaseInput;

    fn screen_font_styles(spans: Vec<Node>) -> css::ComputedDocumentStyle {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![styled_element(2, "div", "", spans)],
        };
        crate::text_measurer::compute_screen_styles(&dom)
    }

    #[test]
    fn viewport_measurement_uses_actual_font_and_keeps_css_size_on_recovery() {
        let computed = screen_font_styles(vec![
            styled_element(3, "span", "font-size:25vw", vec![]),
            styled_element(4, "span", "font-size:0vw", vec![]),
            styled_element(5, "span", "font-size:200px", vec![]),
        ]);
        let large = computed.entries()[1].style();
        let zero = computed.entries()[2].style();
        let fixed = computed.entries()[3].style();
        assert_eq!(large.font_size(), Length::Px(200.));
        assert_eq!(zero.font_size(), Length::Px(0.));
        assert_eq!(large.font_size(), fixed.font_size());
        assert!(large.depends_on_viewport(css::PropertyId::FontSize));
        assert!(zero.depends_on_viewport(css::PropertyId::FontSize));
        assert!(!fixed.depends_on_viewport(css::PropertyId::FontSize));
        let ctx = egui::Context::default();
        // Exercise the long-lived adapter as well as a fresh per-pass adapter.
        let shared = EguiTextMeasurer::new(&ctx);
        for (scale, width, constrained) in [
            (3., 2048, true),
            (3., 4096, false),
            (3., 2048, true),
            (1., 2048, false),
            (3., 2048, true),
        ] {
            let mut input = RawInput {
                max_texture_side: Some(width),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            ctx.begin_pass(input);
            let frame = EguiTextMeasurer::for_frame(&ctx);
            let actual = frame.measurement(large).font_id().unwrap();
            assert_eq!(actual.size < 200., constrained);
            assert_eq!(frame.measurement(fixed).font_id().unwrap().size, 200.);
            assert_eq!(frame.measurement(zero).font_id(), None);
            assert_eq!(frame.line_height(large), frame.line_height(fixed));
            for (text, shaped) in [("W", "W"), (" ", "\u{00a0}")] {
                let expected = ctx.fonts(|fonts| {
                    fonts
                        .layout_no_wrap(shaped.to_owned(), actual.clone(), Color32::WHITE)
                        .rect
                        .width()
                });
                assert!(expected > 0.);
                assert_eq!(frame.measure(text, large), expected);
                assert_eq!(shared.measure(text, large), expected);
                assert_eq!(frame.measure(text, zero), 0.);
            }
            let _ = ctx.end_pass();
        }
    }

    fn styled_element(id: u32, name: &str, style: &str, children: Vec<Node>) -> Node {
        html::internal::node_element_from_parts(
            Id(id),
            html::internal::html_name(name),
            vec![html::internal::unqualified_attribute("style", style)],
            Vec::new(),
            children,
        )
    }

    #[test]
    fn inherited_zero_viewport_font_preserves_inline_geometry_and_visible_underline() {
        use layout::inline::{InlineFragment, layout_inline_for_paint};

        let ctx = egui::Context::default();
        ctx.begin_pass(RawInput::default());
        let measurer = EguiTextMeasurer::for_frame(&ctx);
        let fixed = ComputedStyle::initial()
            .with_property(
                css::PropertyId::FontSize,
                css::ComputedValue::Length(Length::Px(16.)),
            )
            .unwrap();
        let a = measurer.measure("A", &fixed);
        let b = measurer.measure("B", &fixed);
        // Two 4px inline insets and less than one fallback pixel of slack.
        let width = a + b + 8.5;
        let text = |id, value: &str| Node::Text {
            id: Id(id),
            text: value.to_owned(),
        };
        let geometry = |with_zero| {
            let mut children = vec![styled_element(
                3,
                "span",
                "text-decoration-line:underline",
                vec![text(4, "A")],
            )];
            if with_zero {
                children.push(styled_element(
                    5,
                    "span",
                    "font-size:0vw;text-decoration-line:underline",
                    vec![styled_element(6, "span", "", vec![text(7, "é é")])],
                ));
            }
            children.push(styled_element(8, "span", "", vec![text(9, "B")]));
            let dom = Node::Document {
                id: Id(1),
                doctype: None,
                children: vec![styled_element(
                    2,
                    "div",
                    &format!("display:block;font-size:16px;width:{width}px;height:120px"),
                    children,
                )],
            };
            let computed = crate::text_measurer::compute_screen_styles(&dom);
            let styled = css::build_style_tree_from_computed_styles(&dom, &computed).unwrap();
            let layout =
                layout::layout_document(LayoutPhaseInput::new(&styled, 500., &measurer, None));
            let block = find_layout_by_direct_node_id(layout.root(), Id(2)).unwrap();
            let (x, content_width) = block.content_x_and_width();
            assert_eq!(content_width, width);
            let rect = Rectangle {
                x,
                y: block.content_y(),
                width,
                height: block.content_height(),
            };
            let lines = layout_inline_for_paint(&measurer, rect, block);
            assert_eq!(lines.len(), 1);
            let line = &lines[0];
            let mut visible = Vec::new();
            let mut suppressed = Vec::new();
            for fragment in &line.fragments {
                if matches!(fragment.kind, InlineFragment::Container { .. }) {
                    continue;
                }
                let InlineFragment::Text {
                    text,
                    style,
                    decorations,
                    ..
                } = &fragment.kind
                else {
                    panic!("expected inline text");
                };
                let advance = fragment.advance_rect.rect();
                let paint = fragment.paint_rect.rect();
                if style.depends_on_viewport(css::PropertyId::FontSize) {
                    assert_eq!(style.font_size(), Length::Px(0.));
                    assert!(decorations.iter().next().is_some());
                    assert_eq!((advance.width, paint.width), (0., 0.));
                    suppressed.push(text.as_str());
                } else {
                    visible.push((text.clone(), advance, paint));
                }
            }
            if with_zero {
                assert_eq!(suppressed, ["é", " ", "é"]);
            } else {
                assert!(suppressed.is_empty());
            }
            assert_eq!(visible.len(), 2);
            assert_eq!((visible[0].0.as_str(), visible[1].0.as_str()), ("A", "B"));
            assert_eq!((visible[0].1.width, visible[1].1.width), (a, b));
            assert_eq!(visible[1].1.x, visible[0].1.x + a);
            assert_eq!(line.rect.height, measurer.line_height(&fixed));

            let artifact =
                PaintArtifact::from_phase_input(PaintPhaseInput::new(&layout), &measurer);
            let node = artifact
                .tree()
                .node_for_source(PaintSource::from_layout(block))
                .unwrap();
            let underlines: Vec<_> = node
                .primitives()
                .iter()
                .filter_map(|p| match p {
                    PaintPrimitive::TextDecoration(d) => Some(d.rect),
                    _ => None,
                })
                .collect();
            assert_eq!(underlines.len(), 1);
            assert_eq!((underlines[0].x, underlines[0].width), (visible[0].2.x, a));
            (line.rect, line.baseline, visible, underlines)
        };
        let control = geometry(false);
        assert_eq!(geometry(true), control);
        let _ = ctx.end_pass();
    }

    #[test]
    fn am2_authored_line_height_reaches_layout_and_paint() {
        let measurer = TestMeasurer;
        let mut normal_underline_offset = None;
        for (line_height, expected) in [
            ("normal", 24.),
            ("1.5", 30.),
            ("150%", 30.),
            ("100px", 100.),
            ("0", 0.),
        ] {
            let dom = Node::Document {
                id: Id(1),
                doctype: None,
                children: vec![styled_element(
                    2,
                    "div",
                    &format!(
                        "display:block;font-size:20px;line-height:{line_height};text-decoration-line:underline"
                    ),
                    vec![Node::Text {
                        id: Id(3),
                        text: "Test".to_owned(),
                    }],
                )],
            };
            let computed = crate::text_measurer::compute_screen_styles(&dom);
            let styled = css::build_style_tree_from_computed_styles(&dom, &computed).unwrap();
            let layout =
                layout::layout_document(LayoutPhaseInput::new(&styled, 100., &measurer, None));
            let block = find_layout_by_direct_node_id(layout.root(), Id(2)).unwrap();
            let lines = layout::inline::layout_inline_paint_fragments(&measurer, block);
            assert_eq!(lines.len(), 1);
            assert_eq!(lines[0].rect.height, expected, "line-height: {line_height}");

            let artifact =
                PaintArtifact::from_phase_input(PaintPhaseInput::new(&layout), &measurer);
            let primitives = artifact
                .tree()
                .node_for_source(PaintSource::from_layout(block))
                .unwrap()
                .primitives();
            let painted_text = primitives
                .iter()
                .find_map(|primitive| match primitive {
                    PaintPrimitive::Text(text) => Some(text),
                    _ => None,
                })
                .expect("text still paints at the authored line height");
            assert_eq!(painted_text.text, "Test");
            assert_eq!(painted_text.font_size_px, 20.);
            assert_eq!(painted_text.rect.height, 24.);
            let underline = primitives
                .iter()
                .find_map(|primitive| match primitive {
                    PaintPrimitive::TextDecoration(underline) => Some(underline),
                    _ => None,
                })
                .expect("underline paints regardless of leading");
            let offset = underline.rect.y - painted_text.rect.y;
            let reference = *normal_underline_offset.get_or_insert(offset);
            assert!(
                (offset - reference).abs() < 0.001,
                "line-height: {line_height}"
            );
        }
    }

    #[test]
    fn am8_aligned_inline_positions_reach_paint_and_hit_testing() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![styled_element(
                2,
                "div",
                "display:block;width:100px;font-size:10px;text-align:right",
                vec![
                    Node::Text {
                        id: Id(3),
                        text: "a".into(),
                    },
                    styled_element(4, "img", "width:8px;height:7px;vertical-align:top", vec![]),
                ],
            )],
        };
        let computed = crate::text_measurer::compute_screen_styles(&dom);
        let styled = css::build_style_tree_from_computed_styles(&dom, &computed).unwrap();
        let layout =
            layout::layout_document(LayoutPhaseInput::new(&styled, 100., &TestMeasurer, None));
        let block = find_layout_by_direct_node_id(layout.root(), Id(2)).unwrap();
        let artifact =
            PaintArtifact::from_phase_input(PaintPhaseInput::new(&layout), &TestMeasurer);
        let primitives = artifact
            .tree()
            .node_for_source(PaintSource::from_layout(block))
            .unwrap()
            .primitives();
        let text_rect = primitives
            .iter()
            .find_map(|primitive| match primitive {
                PaintPrimitive::Text(text) => Some(text.rect),
                _ => None,
            })
            .unwrap();
        let image_rect = primitives
            .iter()
            .find_map(|primitive| match primitive {
                PaintPrimitive::Replaced(image) => Some(image.rect),
                _ => None,
            })
            .unwrap();
        assert_eq!((text_rect.x, text_rect.y), (80.0, 4.0));
        assert_eq!((image_rect.x, image_rect.y), (88.0, 4.0));
        let hit = layout::hit_test(layout.root(), (90.0, 5.0), &TestMeasurer).unwrap();
        assert_eq!(hit.node_id, Id(4));
        assert_eq!(hit.fragment_rect, image_rect);
    }

    #[test]
    fn am2_authored_lines_overflow_a_definite_block_height() {
        let measurer = TestMeasurer;
        for (overflow, clipped) in [("visible", false), ("hidden", true)] {
            let dom = Node::Document {
                id: Id(1),
                doctype: None,
                children: vec![styled_element(
                    2,
                    "div",
                    &format!(
                        "display:block;width:100px;height:24px;overflow:{overflow};font-size:10px;line-height:24px"
                    ),
                    vec![
                        Node::Text {
                            id: Id(3),
                            text: "First".to_owned(),
                        },
                        styled_element(4, "br", "", vec![]),
                        Node::Text {
                            id: Id(5),
                            text: "Second".to_owned(),
                        },
                    ],
                )],
            };
            let computed = crate::text_measurer::compute_screen_styles(&dom);
            let styled = css::build_style_tree_from_computed_styles(&dom, &computed).unwrap();
            let layout =
                layout::layout_document(LayoutPhaseInput::new(&styled, 100., &measurer, None));
            let block = find_layout_by_direct_node_id(layout.root(), Id(2)).unwrap();
            let content = block.visual_content_rect();
            assert_eq!(content.height, 24.);

            let artifact =
                PaintArtifact::from_phase_input(PaintPhaseInput::new(&layout), &measurer);
            let primitives = artifact
                .tree()
                .node_for_source(PaintSource::from_layout(block))
                .unwrap()
                .primitives();
            let runs: Vec<_> = primitives
                .iter()
                .filter_map(|primitive| match primitive {
                    PaintPrimitive::Text(text) => Some(text),
                    _ => None,
                })
                .collect();
            let [first, second] = runs.as_slice() else {
                panic!("both lines reach Paint");
            };
            assert_eq!(
                (first.text.as_str(), second.text.as_str()),
                ("First", "Second")
            );
            assert_eq!(second.rect.y - first.rect.y, 24.);
            assert!(second.rect.y >= content.y + content.height);
            assert_eq!(
                primitives
                    .iter()
                    .any(|primitive| matches!(primitive, PaintPrimitive::Clip(_))),
                clipped,
            );
        }
    }

    #[test]
    fn viewport_zero_advance_preserves_strut_and_utf8_progress_without_masking_invalid_widths() {
        use layout::inline::layout_textarea_value_for_paint;

        struct Width(f32);
        impl TextMeasurer for Width {
            fn measure(&self, _: &str, _: &ComputedStyle) -> f32 {
                self.0
            }
            fn line_height(&self, style: &ComputedStyle) -> f32 {
                TestMeasurer.line_height(style)
            }
        }
        let computed = screen_font_styles(vec![
            styled_element(3, "span", "font-size:2vw", vec![]),
            styled_element(4, "span", "font-size:16px", vec![]),
        ]);
        let viewport = computed.entries()[1].style();
        let fixed = computed.entries()[2].style();
        assert_eq!(viewport.font_size(), Length::Px(16.));
        assert_eq!(viewport.font_size(), fixed.font_size());
        let rect = Rectangle {
            x: 0.,
            y: 0.,
            width: 100.,
            height: 500.,
        };
        assert!(viewport.depends_on_viewport(css::PropertyId::FontSize));
        assert!(!fixed.depends_on_viewport(css::PropertyId::FontSize));
        for (style, zero) in [(viewport, 0.0_f32), (fixed, 1.0_f32)] {
            for (raw, expected) in [
                (0., zero),
                (-0., zero),
                (0.25, 0.25),
                (-1., 1.),
                (f32::NAN, 1.),
                (f32::INFINITY, 1.),
                (f32::NEG_INFINITY, 1.),
            ] {
                let lines = layout_textarea_value_for_paint(&Width(raw), rect, style, "é é");
                assert_eq!(lines.len(), 1);
                assert_eq!(lines[0].rect.height, TestMeasurer.line_height(fixed));
                assert_eq!(lines[0].fragments.len(), 3);
                for fragment in &lines[0].fragments {
                    assert_eq!(
                        fragment.advance_rect.rect().width.to_bits(),
                        expected.to_bits()
                    );
                    assert_eq!(
                        fragment.paint_rect.rect().width.to_bits(),
                        expected.to_bits()
                    );
                }
            }
        }
        let narrow = Rectangle { width: 0., ..rect };
        for (raw, ranges) in [(0., vec![(0, 7)]), (1., vec![(0, 2), (2, 4), (4, 7)])] {
            let lines = layout_textarea_value_for_paint(&Width(raw), narrow, viewport, "éé界");
            assert_eq!(lines.len(), ranges.len());
            for (line, range) in lines.iter().zip(ranges) {
                assert_eq!(line.fragments.len(), 1);
                assert_eq!(line.fragments[0].source_range, Some(range));
                assert_eq!(line.rect.height, TestMeasurer.line_height(fixed));
            }
        }
    }

    struct TestMeasurer;

    impl layout::TextMeasurer for TestMeasurer {
        fn measure(&self, text: &str, _style: &ComputedStyle) -> f32 {
            text.chars().count() as f32 * 8.0
        }

        fn line_height(&self, style: &ComputedStyle) -> f32 {
            let Length::Px(px) = style.font_size();
            px * 1.2
        }
    }

    struct NoopImageProvider;

    impl ImageProvider for NoopImageProvider {
        fn image(&self, _: Id, _: &layout::ImagePresentation) -> PaintImage {
            PaintImage::missing()
        }
    }

    #[test]
    fn paint_phase_input_exposes_layout_owned_overflow_clip() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("section"),
                Vec::new(),
                vec![
                    ("width".to_string(), "100px".to_string()),
                    ("height".to_string(), "20px".to_string()),
                    ("overflow".to_string(), "clip".to_string()),
                ],
                Vec::new(),
            )],
        };
        let styled = css::build_style_tree(&dom, None);
        let layout =
            layout::layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
        let snapshot = PaintPhaseInput::new(&layout).to_debug_snapshot();

        assert!(snapshot.contains(
            "overflow=policy=(inline=clip block=clip) clip=x=0.00 y=0.00 w=100.00 h=20.00"
        ));
    }

    #[test]
    fn immediate_paint_scopes_own_overflow_clip_to_contents_and_descendants() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("section"),
                Vec::new(),
                vec![
                    ("display".to_string(), "block".to_string()),
                    ("width".to_string(), "100px".to_string()),
                    ("height".to_string(), "50px".to_string()),
                    ("overflow".to_string(), "clip".to_string()),
                    ("background-color".to_string(), "#0a141e".to_string()),
                    ("border-top-width".to_string(), "2px".to_string()),
                    ("border-top-style".to_string(), "solid".to_string()),
                    ("border-top-color".to_string(), "#28323c".to_string()),
                    ("outline-width".to_string(), "3px".to_string()),
                    ("outline-style".to_string(), "solid".to_string()),
                    ("outline-color".to_string(), "#46505a".to_string()),
                ],
                vec![html::internal::node_element_from_parts(
                    Id(3),
                    html::internal::html_name("div"),
                    Vec::new(),
                    vec![
                        ("display".to_string(), "block".to_string()),
                        ("width".to_string(), "140px".to_string()),
                        ("height".to_string(), "70px".to_string()),
                        ("background-color".to_string(), "#5a646e".to_string()),
                        ("outline-width".to_string(), "4px".to_string()),
                        ("outline-style".to_string(), "solid".to_string()),
                        ("outline-color".to_string(), "#78828c".to_string()),
                    ],
                    Vec::new(),
                )],
            )],
        };
        let styled = css::build_style_tree(&dom, None);
        let layout =
            layout::layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
        let input_values = InputValueStore::new();
        let resources = NoopImageProvider;
        let ctx = egui::Context::default();
        let initial_clip = Rect::from_min_size(
            Pos2 {
                x: -100.0,
                y: -100.0,
            },
            Vec2 { x: 400.0, y: 400.0 },
        );
        let output = ctx.run(
            RawInput {
                screen_rect: Some(initial_clip),
                ..Default::default()
            },
            |ctx| {
                let painter = Painter::new(
                    ctx.clone(),
                    LayerId::new(Order::Foreground, egui::Id::new("page-paint")),
                    initial_clip,
                );
                let measurer = EguiTextMeasurer::new(ctx);
                paint_page(
                    PaintPhaseInput::new(&layout),
                    PaintArgs {
                        painter: &painter,
                        origin: Pos2 { x: 0.0, y: 0.0 },
                        measurer: &measurer,
                        resources: &resources,
                        input_values: &input_values,
                        control_state: None,
                        focused: None,
                        focused_textarea_lines: None,
                        active: None,
                        selection_bg_fill: Color32::TRANSPARENT,
                        selection_stroke: Stroke::NONE,
                        fragment_rects: None,
                    },
                );
            },
        );
        let section_clip = find_layout_by_direct_node_id(layout.root(), Id(2))
            .and_then(LayoutBox::overflow_clip)
            .map(|clip| backend_rect_from_layout_rect(clip.rect(), Pos2 { x: 0.0, y: 0.0 }))
            .expect("layout-owned section overflow clip");

        assert_eq!(
            clip_rects_for_fill(&output.shapes, Color32::from_rgb(0x0a, 0x14, 0x1e)),
            vec![initial_clip],
            "own background must not be clipped by the box's own overflow clip"
        );
        assert_eq!(
            clip_rects_for_fill(&output.shapes, Color32::from_rgb(0x28, 0x32, 0x3c)),
            vec![initial_clip],
            "own border must not be clipped by the box's own overflow clip"
        );
        assert_eq!(
            clip_rects_for_fill(&output.shapes, Color32::from_rgb(0x5a, 0x64, 0x6e)),
            vec![section_clip],
            "descendant background must be clipped by the ancestor overflow clip"
        );
        assert_eq!(
            clip_rects_for_fill(&output.shapes, Color32::from_rgb(0x46, 0x50, 0x5a)),
            vec![initial_clip; 4],
            "own outline must not be clipped by the box's own overflow clip"
        );
        assert_eq!(
            clip_rects_for_fill(&output.shapes, Color32::from_rgb(0x78, 0x82, 0x8c)),
            vec![section_clip; 4],
            "ancestor clips must apply to descendant outlines"
        );
    }

    #[test]
    fn immediate_paint_orders_parent_box_visuals_child_subtree_and_parent_outline() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("section"),
                Vec::new(),
                vec![
                    ("display".to_string(), "block".to_string()),
                    ("width".to_string(), "120px".to_string()),
                    ("height".to_string(), "60px".to_string()),
                    ("background-color".to_string(), "#102030".to_string()),
                    ("border-top-width".to_string(), "2px".to_string()),
                    ("border-top-style".to_string(), "solid".to_string()),
                    ("border-top-color".to_string(), "#405060".to_string()),
                    ("outline-width".to_string(), "3px".to_string()),
                    ("outline-style".to_string(), "solid".to_string()),
                    ("outline-color".to_string(), "#a0b0c0".to_string()),
                ],
                vec![html::internal::node_element_from_parts(
                    Id(3),
                    html::internal::html_name("div"),
                    Vec::new(),
                    vec![
                        ("display".to_string(), "block".to_string()),
                        ("width".to_string(), "40px".to_string()),
                        ("height".to_string(), "20px".to_string()),
                        ("background-color".to_string(), "#708090".to_string()),
                    ],
                    Vec::new(),
                )],
            )],
        };
        let shapes = paint_shapes_for_dom(&dom);
        let fills = rect_fill_sequence(&shapes);

        let parent_background = position_of_fill(&fills, Color32::from_rgb(0x10, 0x20, 0x30))
            .expect("parent background fill");
        let parent_border = position_of_fill(&fills, Color32::from_rgb(0x40, 0x50, 0x60))
            .expect("parent border fill");
        let child_background = position_of_fill(&fills, Color32::from_rgb(0x70, 0x80, 0x90))
            .expect("child background fill");
        let parent_outline = position_of_fill(&fills, Color32::from_rgb(0xa0, 0xb0, 0xc0))
            .expect("parent outline fill");

        assert!(parent_background < parent_border);
        assert!(parent_border < child_background);
        assert!(child_background < parent_outline);
    }

    #[test]
    fn an6_fixed_geometry_paints_above_sticky_with_an_integer_z_index() {
        let block = |id, style: &[(&str, &str)], children| {
            html::internal::node_element_from_parts(
                Id(id),
                html::internal::html_name("div"),
                Vec::new(),
                style
                    .iter()
                    .map(|(name, value)| (name.to_string(), value.to_string()))
                    .collect(),
                children,
            )
        };
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![block(
                2,
                &[],
                vec![
                    block(
                        3,
                        &[
                            ("position", "fixed"),
                            ("z-index", "2"),
                            ("top", "0px"),
                            ("left", "5px"),
                            ("width", "20px"),
                            ("height", "20px"),
                            ("background-color", "#ff0000"),
                        ],
                        vec![block(
                            4,
                            &[("height", "10px"), ("background-color", "#00ff00")],
                            vec![],
                        )],
                    ),
                    block(
                        5,
                        &[
                            ("position", "sticky"),
                            ("z-index", "1"),
                            ("top", "50px"),
                            ("width", "20px"),
                            ("height", "10px"),
                            ("background-color", "#0000ff"),
                        ],
                        vec![],
                    ),
                ],
            )],
        };
        let shapes = paint_shapes_for_dom(&dom);
        let fills: Vec<_> = shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect) if rect.fill != Color32::TRANSPARENT => {
                    Some((rect.fill, rect.rect, shape.clip_rect))
                }
                _ => None,
            })
            .collect();
        let page_clip = Rect::from_min_size(Pos2::new(-100.0, -100.0), Vec2::splat(400.0));
        let rect = |x, height| Rect::from_min_size(Pos2::new(x, 0.0), Vec2::new(20.0, height));
        assert_eq!(
            fills,
            [
                (Color32::BLUE, rect(0.0, 10.0), page_clip),
                (Color32::RED, rect(5.0, 20.0), page_clip),
                (Color32::GREEN, rect(5.0, 10.0), page_clip),
            ]
        );
    }

    #[test]
    fn an5_absolute_geometry_reaches_immediate_paint_in_stacking_order() {
        let block = |id, name, declarations: &[(&str, &str)], children| {
            html::internal::node_element_from_parts(
                Id(id),
                html::internal::html_name(name),
                Vec::new(),
                declarations
                    .iter()
                    .map(|(property, value)| (property.to_string(), value.to_string()))
                    .collect(),
                children,
            )
        };
        let dom = block(
            1,
            "main",
            &[
                ("display", "block"),
                ("position", "relative"),
                ("width", "100px"),
            ],
            vec![
                block(
                    2,
                    "span",
                    &[
                        ("display", "inline"),
                        ("position", "absolute"),
                        ("z-index", "2"),
                        ("right", "23px"),
                        ("bottom", "5px"),
                        ("width", "42px"),
                        ("height", "36px"),
                        ("background-color", "#ff0000"),
                    ],
                    vec![block(
                        5,
                        "span",
                        &[("display", "inline"), ("background-color", "#00ff00")],
                        vec![Node::Text {
                            id: Id(6),
                            text: "abs".into(),
                        }],
                    )],
                ),
                block(
                    3,
                    "div",
                    &[
                        ("width", "40px"),
                        ("height", "46px"),
                        ("background-color", "#0000ff"),
                    ],
                    vec![],
                ),
                block(
                    4,
                    "img",
                    &[
                        ("position", "absolute"),
                        ("left", "9px"),
                        ("top", "2px"),
                        ("width", "3px"),
                        ("height", "4px"),
                    ],
                    vec![],
                ),
            ],
        );
        let shapes = paint_shapes_for_dom(&dom);
        let fills: Vec<_> = shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect)
                    if rect.rect.is_positive()
                        && [Color32::RED, Color32::BLUE, Color32::GREEN].contains(&rect.fill) =>
                {
                    Some((rect.fill, rect.rect))
                }
                _ => None,
            })
            .collect();
        let [sibling, positioned, inline] = fills.as_slice() else {
            panic!("expected sibling, positioned box and inline slice fills: {fills:?}");
        };
        assert_eq!(
            *sibling,
            (
                Color32::BLUE,
                Rect::from_min_size(Pos2::ZERO, Vec2::new(40.0, 46.0))
            ),
        );
        assert_eq!(
            *positioned,
            (
                Color32::RED,
                Rect::from_min_size(Pos2::new(35.0, 5.0), Vec2::new(42.0, 36.0))
            ),
        );
        assert_eq!(inline.0, Color32::GREEN);
        assert!(positioned.1.contains_rect(inline.1));

        assert!(shapes.iter().any(|shape| {
            matches!(&shape.shape, Shape::Text(text) if text.galley.text() == "abs")
        }));

        let styled = css::build_style_tree(&dom, None);
        let output =
            layout::layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
        let hit = layout::hit_test(output.root(), (41.0, 10.0), &TestMeasurer).unwrap();
        assert_eq!((hit.node_id, hit.kind), (Id(2), layout::HitKind::Text));
        let image = find_layout_by_direct_node_id(output.root(), Id(4)).unwrap();
        let image_source = PaintSource::from_layout(image);
        let artifact =
            PaintArtifact::from_phase_input(PaintPhaseInput::new(&output), &TestMeasurer);
        let node = artifact.tree().node_for_source(image_source).unwrap();
        assert!(node.primitives().iter().any(|primitive| {
            matches!(primitive, PaintPrimitive::Replaced(replaced)
                if replaced.kind == PaintReplacedKind::Img
                    && replaced.source == Some(image_source)
                    && Some(replaced.rect) == image.border_box())
        }));
    }

    #[test]
    fn an7_float_image_has_one_box_owned_paint_primitive_and_text_avoids_it() {
        let element = |id, name, declarations: &[(&str, &str)], children| {
            html::internal::node_element_from_parts(
                Id(id),
                html::internal::html_name(name),
                Vec::new(),
                declarations
                    .iter()
                    .map(|(property, value)| (property.to_string(), value.to_string()))
                    .collect(),
                children,
            )
        };
        let dom = element(
            1,
            "div",
            &[
                ("display", "block"),
                ("width", "100px"),
                ("font-size", "10px"),
            ],
            vec![
                element(
                    2,
                    "img",
                    &[("float", "left"), ("width", "40px"), ("height", "25px")],
                    vec![],
                ),
                Node::Text {
                    id: Id(3),
                    text: "one two".into(),
                },
            ],
        );
        let styled = css::build_style_tree(&dom, None);
        let output =
            layout::layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        let image = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
        let image_source = PaintSource::from_layout(image);
        let artifact =
            PaintArtifact::from_phase_input(PaintPhaseInput::new(&output), &TestMeasurer);
        let node = artifact.tree().node_for_source(image_source).unwrap();
        let replaced: Vec<_> = node
            .primitives()
            .iter()
            .filter_map(|primitive| match primitive {
                PaintPrimitive::Replaced(replaced) => Some(replaced),
                _ => None,
            })
            .collect();
        assert_eq!(replaced.len(), 1);
        assert_eq!(replaced[0].kind, PaintReplacedKind::Img);
        assert_eq!(Some(replaced[0].rect), image.border_box());

        let shapes = paint_shapes_for_dom(&dom);
        let first = shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.text() == "one" => Some(text.pos),
            _ => None,
        });
        assert_eq!(first.expect("text after the image float").x, 44.0);
        let hit = layout::hit_test(output.root(), (10.0, 5.0), &TestMeasurer).unwrap();
        assert_eq!((hit.node_id, hit.kind), (Id(2), layout::HitKind::Image));
    }

    #[test]
    fn immediate_paint_preserves_layout_sibling_order() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("section"),
                Vec::new(),
                vec![
                    ("display".to_string(), "block".to_string()),
                    ("width".to_string(), "120px".to_string()),
                ],
                vec![
                    html::internal::node_element_from_parts(
                        Id(3),
                        html::internal::html_name("div"),
                        Vec::new(),
                        vec![
                            ("display".to_string(), "block".to_string()),
                            ("width".to_string(), "40px".to_string()),
                            ("height".to_string(), "20px".to_string()),
                            ("background-color".to_string(), "#112233".to_string()),
                        ],
                        Vec::new(),
                    ),
                    html::internal::node_element_from_parts(
                        Id(4),
                        html::internal::html_name("div"),
                        Vec::new(),
                        vec![
                            ("display".to_string(), "block".to_string()),
                            ("width".to_string(), "40px".to_string()),
                            ("height".to_string(), "20px".to_string()),
                            ("background-color".to_string(), "#445566".to_string()),
                        ],
                        Vec::new(),
                    ),
                ],
            )],
        };
        let shapes = paint_shapes_for_dom(&dom);
        let fills = rect_fill_sequence(&shapes);

        let first = position_of_fill(&fills, Color32::from_rgb(0x11, 0x22, 0x33))
            .expect("first child fill");
        let second = position_of_fill(&fills, Color32::from_rgb(0x44, 0x55, 0x66))
            .expect("second child fill");

        assert!(first < second);
    }

    #[test]
    fn immediate_paint_does_not_suppress_a_layout_visible_title() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("title"),
                Vec::new(),
                vec![
                    ("display".to_string(), "block".to_string()),
                    ("width".to_string(), "80px".to_string()),
                    ("height".to_string(), "20px".to_string()),
                    ("background-color".to_string(), "#123456".to_string()),
                ],
                Vec::new(),
            )],
        };

        let fills = rect_fill_sequence(&paint_shapes_for_dom(&dom));

        assert!(
            position_of_fill(&fills, Color32::from_rgb(0x12, 0x34, 0x56)).is_some(),
            "immediate painting must trust Layout's decision to generate the title box"
        );
    }

    #[test]
    fn immediate_paint_uses_ab3_z_index_layer_order() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("section"),
                Vec::new(),
                vec![
                    ("display".to_string(), "block".to_string()),
                    ("width".to_string(), "120px".to_string()),
                    ("height".to_string(), "20px".to_string()),
                    ("background-color".to_string(), "#00aa00".to_string()),
                ],
                vec![
                    positioned_block(Id(3), "0", "#0000aa", Vec::new()),
                    positioned_block(Id(4), "-1", "#aa0000", Vec::new()),
                    positioned_block(Id(5), "2", "#aaaa00", Vec::new()),
                ],
            )],
        };

        let fills = rect_fill_sequence(&paint_shapes_for_dom(&dom));
        let negative = position_of_fill(&fills, Color32::from_rgb(0xaa, 0x00, 0x00))
            .expect("negative z-index fill");
        let normal = position_of_fill(&fills, Color32::from_rgb(0x00, 0xaa, 0x00))
            .expect("normal flow fill");
        let zero =
            position_of_fill(&fills, Color32::from_rgb(0x00, 0x00, 0xaa)).expect("zero fill");
        let positive = position_of_fill(&fills, Color32::from_rgb(0xaa, 0xaa, 0x00))
            .expect("positive z-index fill");

        assert!(negative < normal);
        assert!(normal < zero);
        assert!(zero < positive);
    }

    #[test]
    fn an4_paint_uses_relative_geometry_for_stacking_and_atomic_inline_descendants() {
        let color = |r, g, b| Color32::from_rgb(r, g, b);
        let red = color(0xaa, 0, 0);
        let green = color(0, 0xaa, 0);
        let blue = color(0, 0, 0xaa);
        let yellow = color(0xaa, 0xaa, 0);
        let element = |id, name, declarations: &[(&str, &str)], children| {
            html::internal::node_element_from_parts(
                Id(id),
                html::internal::html_name(name),
                Vec::new(),
                declarations
                    .iter()
                    .map(|(property, value)| (property.to_string(), value.to_string()))
                    .collect(),
                children,
            )
        };
        let dom = element(
            1,
            "main",
            &[("display", "block"), ("width", "120px")],
            vec![
                element(
                    2,
                    "div",
                    &[
                        ("display", "block"),
                        ("position", "relative"),
                        ("z-index", "2"),
                        ("top", "15px"),
                        ("left", "8px"),
                        ("width", "40px"),
                        ("height", "34px"),
                        ("overflow", "clip"),
                        ("background-color", "#aa0000"),
                    ],
                    vec![element(
                        3,
                        "span",
                        &[
                            ("display", "inline-block"),
                            ("width", "25px"),
                            ("height", "20px"),
                            ("background-color", "#00aa00"),
                        ],
                        vec![element(
                            4,
                            "div",
                            &[
                                ("display", "block"),
                                ("position", "relative"),
                                ("top", "3px"),
                                ("left", "2px"),
                                ("width", "10px"),
                                ("height", "4px"),
                                ("background-color", "#0000aa"),
                            ],
                            vec![],
                        )],
                    )],
                ),
                element(
                    5,
                    "div",
                    &[
                        ("display", "block"),
                        ("width", "40px"),
                        ("height", "20px"),
                        ("background-color", "#aaaa00"),
                    ],
                    vec![],
                ),
            ],
        );
        let shapes = paint_shapes_for_dom(&dom);
        let fills: Vec<_> = shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect) if [yellow, red, green, blue].contains(&rect.fill) => {
                    Some((rect.fill, rect.rect))
                }
                _ => None,
            })
            .collect();
        let shape_rect =
            |x, y, width, height| Rect::from_min_size(egui::pos2(x, y), egui::vec2(width, height));
        let host_rect = shape_rect(8.0, 15.0, 40.0, 34.0);
        assert_eq!(fills.len(), 4, "{fills:?}");
        assert_eq!(fills[0], (yellow, shape_rect(0.0, 34.0, 40.0, 20.0)));
        assert_eq!(fills[1], (red, host_rect));
        let (atomic_fill, atomic_rect) = fills[2];
        assert_eq!(atomic_fill, green);
        assert_eq!(atomic_rect.min.x, 12.0);
        assert_eq!(
            fills[3],
            (blue, shape_rect(14.0, atomic_rect.min.y + 3.0, 10.0, 4.0)),
        );
        assert_eq!(clip_rects_for_fill(&shapes, blue), vec![host_rect]);
    }

    #[test]
    fn paint_order_operation_snapshot_and_immediate_paint_agree_on_stacking_order() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("section"),
                Vec::new(),
                vec![
                    ("display".to_string(), "block".to_string()),
                    ("width".to_string(), "120px".to_string()),
                    ("height".to_string(), "20px".to_string()),
                    ("background-color".to_string(), "#00aa00".to_string()),
                ],
                vec![
                    positioned_block(Id(3), "0", "#0000aa", Vec::new()),
                    positioned_block(Id(4), "-1", "#aa0000", Vec::new()),
                    positioned_block(Id(5), "2", "#aaaa00", Vec::new()),
                ],
            )],
        };

        let order_snapshot = paint_order_snapshot_for_dom(&dom);
        let operation_snapshot = paint_operation_snapshot_for_dom(&dom);
        assert_color_order(
            &order_snapshot,
            [
                "color=rgba(170,0,0,255)",
                "color=rgba(0,170,0,255)",
                "color=rgba(0,0,170,255)",
                "color=rgba(170,170,0,255)",
            ],
        );
        assert_color_order(
            &operation_snapshot,
            [
                "color=rgba(170,0,0,255)",
                "color=rgba(0,170,0,255)",
                "color=rgba(0,0,170,255)",
                "color=rgba(170,170,0,255)",
            ],
        );

        let fills = rect_fill_sequence(&paint_shapes_for_dom(&dom));
        let negative = position_of_fill(&fills, Color32::from_rgb(0xaa, 0x00, 0x00))
            .expect("negative z-index fill");
        let normal = position_of_fill(&fills, Color32::from_rgb(0x00, 0xaa, 0x00))
            .expect("normal flow fill");
        let zero =
            position_of_fill(&fills, Color32::from_rgb(0x00, 0x00, 0xaa)).expect("zero fill");
        let positive = position_of_fill(&fills, Color32::from_rgb(0xaa, 0xaa, 0x00))
            .expect("positive z-index fill");

        assert!(negative < normal);
        assert!(normal < zero);
        assert!(zero < positive);
    }

    #[test]
    fn immediate_paint_keeps_static_integer_and_positioned_auto_z_index_in_source_order() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("section"),
                Vec::new(),
                vec![("display".to_string(), "block".to_string())],
                vec![
                    html::internal::node_element_from_parts(
                        Id(3),
                        html::internal::html_name("div"),
                        Vec::new(),
                        vec![
                            ("display".to_string(), "block".to_string()),
                            ("z-index".to_string(), "9".to_string()),
                            ("width".to_string(), "20px".to_string()),
                            ("height".to_string(), "20px".to_string()),
                            ("background-color".to_string(), "#aa0000".to_string()),
                        ],
                        Vec::new(),
                    ),
                    html::internal::node_element_from_parts(
                        Id(4),
                        html::internal::html_name("div"),
                        Vec::new(),
                        vec![
                            ("display".to_string(), "block".to_string()),
                            ("position".to_string(), "relative".to_string()),
                            ("z-index".to_string(), "auto".to_string()),
                            ("width".to_string(), "20px".to_string()),
                            ("height".to_string(), "20px".to_string()),
                            ("background-color".to_string(), "#00aa00".to_string()),
                        ],
                        Vec::new(),
                    ),
                    positioned_block(Id(5), "1", "#0000aa", Vec::new()),
                ],
            )],
        };

        let fills = rect_fill_sequence(&paint_shapes_for_dom(&dom));
        let static_integer = position_of_fill(&fills, Color32::from_rgb(0xaa, 0x00, 0x00))
            .expect("static integer z-index fill");
        let positioned_auto = position_of_fill(&fills, Color32::from_rgb(0x00, 0xaa, 0x00))
            .expect("positioned auto z-index fill");
        let positive_context = position_of_fill(&fills, Color32::from_rgb(0x00, 0x00, 0xaa))
            .expect("positive child-context fill");

        assert!(static_integer < positioned_auto);
        assert!(positioned_auto < positive_context);
    }

    #[test]
    fn immediate_paint_keeps_child_context_atomic_relative_to_siblings() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("section"),
                Vec::new(),
                vec![("display".to_string(), "block".to_string())],
                vec![
                    positioned_block(
                        Id(3),
                        "1",
                        "#aa0000",
                        vec![positioned_block(Id(4), "-1", "#00aa00", Vec::new())],
                    ),
                    positioned_block(Id(5), "2", "#0000aa", Vec::new()),
                ],
            )],
        };

        let fills = rect_fill_sequence(&paint_shapes_for_dom(&dom));
        let nested_negative = position_of_fill(&fills, Color32::from_rgb(0x00, 0xaa, 0x00))
            .expect("nested negative fill");
        let parent =
            position_of_fill(&fills, Color32::from_rgb(0xaa, 0x00, 0x00)).expect("parent fill");
        let sibling =
            position_of_fill(&fills, Color32::from_rgb(0x00, 0x00, 0xaa)).expect("sibling fill");

        assert!(parent < nested_negative);
        assert!(nested_negative < sibling);
    }

    #[test]
    fn immediate_paint_keeps_positioned_child_context_under_ancestor_overflow_clip() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("section"),
                Vec::new(),
                vec![
                    ("display".to_string(), "block".to_string()),
                    ("width".to_string(), "40px".to_string()),
                    ("height".to_string(), "20px".to_string()),
                    ("overflow".to_string(), "clip".to_string()),
                ],
                vec![positioned_block(Id(3), "1", "#aa0000", Vec::new())],
            )],
        };

        let styled = css::build_style_tree(&dom, None);
        let layout =
            layout::layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
        let section_clip = find_layout_by_direct_node_id(layout.root(), Id(2))
            .and_then(LayoutBox::overflow_clip)
            .map(|clip| backend_rect_from_layout_rect(clip.rect(), Pos2 { x: 0.0, y: 0.0 }))
            .expect("layout-owned section overflow clip");
        let input_values = InputValueStore::new();
        let resources = NoopImageProvider;
        let ctx = egui::Context::default();
        let initial_clip = Rect::from_min_size(
            Pos2 {
                x: -100.0,
                y: -100.0,
            },
            Vec2 { x: 400.0, y: 400.0 },
        );
        let output = ctx.run(
            RawInput {
                screen_rect: Some(initial_clip),
                ..Default::default()
            },
            |ctx| {
                let painter = Painter::new(
                    ctx.clone(),
                    LayerId::new(Order::Foreground, egui::Id::new("page-paint")),
                    initial_clip,
                );
                let measurer = EguiTextMeasurer::new(ctx);
                paint_page(
                    PaintPhaseInput::new(&layout),
                    PaintArgs {
                        painter: &painter,
                        origin: Pos2 { x: 0.0, y: 0.0 },
                        measurer: &measurer,
                        resources: &resources,
                        input_values: &input_values,
                        control_state: None,
                        focused: None,
                        focused_textarea_lines: None,
                        active: None,
                        selection_bg_fill: Color32::TRANSPARENT,
                        selection_stroke: Stroke::NONE,
                        fragment_rects: None,
                    },
                );
            },
        );

        assert_eq!(
            clip_rects_for_fill(&output.shapes, Color32::from_rgb(0xaa, 0x00, 0x00)),
            vec![section_clip],
            "positioned child contexts remain descendants for overflow clipping"
        );
    }

    #[test]
    fn immediate_paint_repeated_execution_has_stable_rect_fill_order() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("section"),
                Vec::new(),
                vec![
                    ("display".to_string(), "block".to_string()),
                    ("width".to_string(), "120px".to_string()),
                    ("height".to_string(), "60px".to_string()),
                    ("background-color".to_string(), "#102030".to_string()),
                    ("overflow".to_string(), "clip".to_string()),
                ],
                vec![html::internal::node_element_from_parts(
                    Id(3),
                    html::internal::html_name("div"),
                    Vec::new(),
                    vec![
                        ("display".to_string(), "block".to_string()),
                        ("width".to_string(), "40px".to_string()),
                        ("height".to_string(), "20px".to_string()),
                        ("background-color".to_string(), "#708090".to_string()),
                    ],
                    Vec::new(),
                )],
            )],
        };

        let first = rect_fill_signature(&paint_shapes_for_dom(&dom));
        let second = rect_fill_signature(&paint_shapes_for_dom(&dom));

        assert_eq!(first, second);
    }

    fn clip_rects_for_fill(shapes: &[egui::epaint::ClippedShape], fill: Color32) -> Vec<Rect> {
        shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect) if rect.fill == fill => Some(shape.clip_rect),
                _ => None,
            })
            .collect()
    }

    fn find_layout_by_direct_node_id<'layout, 'style_tree, 'dom>(
        layout: &'layout LayoutBox<'style_tree, 'dom>,
        id: Id,
    ) -> Option<&'layout LayoutBox<'style_tree, 'dom>> {
        if layout.direct_node_id() == Some(id) {
            return Some(layout);
        }

        layout
            .children
            .iter()
            .find_map(|child| find_layout_by_direct_node_id(child, id))
    }

    #[test]
    fn aq9_single_sheet_background_and_content_clip_reach_the_backend() {
        let block = |id, size: [f32; 2], color: &str, children| {
            html::internal::node_element_from_parts(
                Id(id),
                html::internal::html_name("div"),
                Vec::new(),
                vec![
                    ("display".into(), "block".into()),
                    ("width".into(), format!("{}px", size[0])),
                    ("height".into(), format!("{}px", size[1])),
                    ("background-color".into(), color.into()),
                    ("overflow".into(), "hidden".into()),
                ],
                children,
            )
        };
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![block(
                2,
                [40.0, 65.0],
                "red",
                vec![block(3, [80.0, 80.0], "blue", vec![])],
            )],
        };
        let page = layout::FragmentationContext::for_print(
            Some([100.0, 60.0].map(|px| layout::CssPx::new(px).unwrap())),
            [10.0, 20.0, 15.0, 5.0].map(|px| layout::SignedCssPx::new(px).unwrap()),
        );
        let shapes = paint_shapes_for_fragmentation(&dom, page);
        let fills: Vec<_> = shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect) if rect.fill != Color32::TRANSPARENT => {
                    Some((rect.fill, rect.rect, shape.clip_rect))
                }
                _ => None,
            })
            .collect();

        let rect = |x, y, w, h| Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
        assert_eq!(
            fills,
            [
                (
                    Color32::WHITE,
                    rect(0.0, 0.0, 100.0, 60.0),
                    rect(-100.0, -100.0, 400.0, 400.0)
                ),
                (
                    Color32::RED,
                    rect(5.0, 10.0, 40.0, 65.0),
                    rect(5.0, 10.0, 75.0, 35.0)
                ),
                (
                    Color32::BLUE,
                    rect(5.0, 10.0, 80.0, 80.0),
                    rect(5.0, 10.0, 40.0, 35.0)
                ),
            ],
        );
    }

    fn paint_shapes_for_dom(dom: &Node) -> Vec<egui::epaint::ClippedShape> {
        paint_shapes_for_fragmentation(dom, layout::FragmentationContext::Continuous)
    }

    fn paint_shapes_for_fragmentation(
        dom: &Node,
        fragmentation: layout::FragmentationContext,
    ) -> Vec<egui::epaint::ClippedShape> {
        let styled = css::build_style_tree(dom, None);
        let layout = layout::layout_document(
            LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None)
                .with_fragmentation(fragmentation),
        );
        let input_values = InputValueStore::new();
        let resources = NoopImageProvider;
        let ctx = egui::Context::default();
        let initial_clip = Rect::from_min_size(
            Pos2 {
                x: -100.0,
                y: -100.0,
            },
            Vec2 { x: 400.0, y: 400.0 },
        );
        ctx.run(
            RawInput {
                screen_rect: Some(initial_clip),
                ..Default::default()
            },
            |ctx| {
                let painter = Painter::new(
                    ctx.clone(),
                    LayerId::new(Order::Foreground, egui::Id::new("page-paint")),
                    initial_clip,
                );
                let measurer = EguiTextMeasurer::new(ctx);
                paint_page(
                    PaintPhaseInput::new(&layout),
                    PaintArgs {
                        painter: &painter,
                        origin: Pos2 { x: 0.0, y: 0.0 },
                        measurer: &measurer,
                        resources: &resources,
                        input_values: &input_values,
                        control_state: None,
                        focused: None,
                        focused_textarea_lines: None,
                        active: None,
                        selection_bg_fill: Color32::TRANSPARENT,
                        selection_stroke: Stroke::NONE,
                        fragment_rects: None,
                    },
                );
            },
        )
        .shapes
    }

    #[test]
    fn al2_suppressed_standalone_root_emits_no_paint_shapes() {
        let fixture = |display: &str| {
            html::internal::node_element_from_parts(
                Id(10),
                html::internal::html_name("div"),
                Vec::new(),
                [
                    ("display", display),
                    ("width", "80px"),
                    ("height", "50px"),
                    ("background-color", "#123456"),
                    ("outline-style", "solid"),
                    ("outline-width", "2px"),
                    ("outline-color", "red"),
                ]
                .into_iter()
                .map(|(property, value)| (property.to_owned(), value.to_owned()))
                .collect(),
                vec![Node::Text {
                    id: Id(11),
                    text: "visible".to_owned(),
                }],
            )
        };
        let hidden = fixture("none");
        let styled = css::build_style_tree(&hidden, None);
        let layout =
            layout::layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
        let paint = PaintArtifact::from_phase_input(PaintPhaseInput::new(&layout), &TestMeasurer);
        assert!(paint.tree().root().primitives().is_empty());
        assert!(paint.tree().root().children().is_empty());
        assert!(paint_shapes_for_dom(&hidden).is_empty());

        let visible = paint_shapes_for_dom(&fixture("block"));
        assert!(visible.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Rect(rect) if rect.fill == Color32::from_rgb(18, 52, 86)
        )));
        assert!(visible.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "visible"
        )));
    }

    fn paint_order_snapshot_for_dom(dom: &Node) -> String {
        let styled = css::build_style_tree(dom, None);
        let layout =
            layout::layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
        PaintPhaseInput::new(&layout)
            .to_paint_input(&TestMeasurer)
            .to_order_debug_snapshot()
    }

    fn paint_operation_snapshot_for_dom(dom: &Node) -> String {
        let styled = css::build_style_tree(dom, None);
        let layout =
            layout::layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
        PaintPhaseInput::new(&layout)
            .to_paint_input(&TestMeasurer)
            .to_operation_debug_snapshot()
    }

    fn assert_color_order<const N: usize>(snapshot: &str, colors: [&str; N]) {
        let mut previous = None;
        for color in colors {
            let index = snapshot
                .lines()
                .position(|line| line.contains(color))
                .unwrap_or_else(|| panic!("snapshot should contain {color:?}\n{snapshot}"));
            if let Some(previous) = previous {
                assert!(previous < index, "{color} should appear after prior color");
            }
            previous = Some(index);
        }
    }

    fn positioned_block(id: Id, z_index: &str, color: &str, children: Vec<Node>) -> Node {
        html::internal::node_element_from_parts(
            id,
            html::internal::html_name("div"),
            Vec::new(),
            vec![
                ("display".to_string(), "block".to_string()),
                ("position".to_string(), "relative".to_string()),
                ("z-index".to_string(), z_index.to_string()),
                ("width".to_string(), "20px".to_string()),
                ("height".to_string(), "20px".to_string()),
                ("background-color".to_string(), color.to_string()),
            ],
            children,
        )
    }

    fn rect_fill_sequence(shapes: &[egui::epaint::ClippedShape]) -> Vec<Color32> {
        shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect) if rect.fill != Color32::TRANSPARENT => Some(rect.fill),
                _ => None,
            })
            .collect()
    }

    fn rect_fill_signature(shapes: &[egui::epaint::ClippedShape]) -> Vec<(Color32, Rect)> {
        shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect) if rect.fill != Color32::TRANSPARENT => {
                    Some((rect.fill, shape.clip_rect))
                }
                _ => None,
            })
            .collect()
    }

    fn position_of_fill(fills: &[Color32], fill: Color32) -> Option<usize> {
        fills.iter().position(|candidate| *candidate == fill)
    }
}
