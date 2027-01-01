use std::fmt::Write;

use layout::Rectangle;

use super::contracts::PaintOrderPhase;
use super::image_placement::{Offset, PlacedClip, PlacedRect};
use super::{
    PaintBorder, PaintBorderSide, PaintClipScope, PaintColor, PaintInlineBox, PaintInput,
    PaintListMarker, PaintListMarkerKind, PaintOutline, PaintPrimitive, PaintReplaced,
    PaintReplacedKind, PaintSource, PaintText, PaintTextDecoration,
};

/// Stable paint-owned operation snapshot for visual regression tests.
///
/// This serializes Borrowser paint primitives and paint-owned ordering rules.
/// It is not an egui command stream, retained display list, scene graph,
/// compositor model, or pixel snapshot.
pub fn paint_operation_debug_snapshot(input: &PaintInput<'_, '_, '_>) -> String {
    let mut writer = PaintOperationDebugWriter::new(input);
    writer.write_snapshot();
    writer.finish()
}

struct PaintOperationDebugWriter<'a, 'layout, 'style_tree, 'dom> {
    input: &'a PaintInput<'layout, 'style_tree, 'dom>,
    out: String,
    next_index: usize,
}

impl<'a, 'layout, 'style_tree, 'dom> PaintOperationDebugWriter<'a, 'layout, 'style_tree, 'dom> {
    fn new(input: &'a PaintInput<'layout, 'style_tree, 'dom>) -> Self {
        Self {
            input,
            out: String::new(),
            next_index: 0,
        }
    }

    fn write_snapshot(&mut self) {
        writeln!(&mut self.out, "version: 1").expect("write paint operation snapshot");
        writeln!(&mut self.out, "paint-operation-snapshot")
            .expect("write paint operation snapshot");
        writeln!(
            &mut self.out,
            "layout-root-id: {}",
            self.input.layout().root().node_id().0
        )
        .expect("write paint operation snapshot");
        writeln!(
            &mut self.out,
            "viewport-width: {:.2}",
            self.input.layout().viewport_width()
        )
        .expect("write paint operation snapshot");
        writeln!(
            &mut self.out,
            "document-rect: {}",
            rectangle_debug_label(self.input.layout().document_rect())
        )
        .expect("write paint operation snapshot");
        use super::sequence::{Event, walk};
        let input = self.input;
        if input.tree().text_decorations_truncated {
            self.out.push_str("text-decoration-strokes: truncated\n");
        }
        if walk(
            input.layout().root(),
            input.artifact(),
            [0., 0.],
            true,
            |_, event| match event {
                Event::Begin(clip, _) => self.write_clip_operation("begin-clip", &clip),
                Event::End(clip) => self.write_clip_operation("end-clip", &clip),
                Event::Draw {
                    primitive,
                    offset,
                    layout,
                    ..
                } => self.write_primitive(primitive, layout, offset),
                _ => {}
            },
        )
        .is_none()
        {
            self.out.push_str("paint-operations unavailable\n");
        }
    }

    fn finish(self) -> String {
        self.out
    }

    fn write_primitive(
        &mut self,
        primitive: &PaintPrimitive,
        layout: &layout::LayoutBox<'_, '_>,
        offset: Offset,
    ) {
        match primitive {
            PaintPrimitive::Background(background) => self.write_fill_rect(
                PaintOrderPhase::BoxBackground,
                "background",
                background.source,
                PlacedRect::border(layout, background.rect, offset),
                background.color,
            ),
            PaintPrimitive::Border(border) => self.write_border(border, layout, offset),
            PaintPrimitive::Outline(outline) => self.write_outline(outline, layout, offset),
            PaintPrimitive::ListMarker(marker) => self.write_list_marker(marker, offset),
            PaintPrimitive::Clip(_) => {
                unreachable!(
                    "clip primitives are serialized at paint-node scope as begin/end operation pairs"
                )
            }
            PaintPrimitive::ColumnRule(rule) => self.write_fill_rect(
                PaintOrderPhase::ColumnRule,
                "column-rule",
                rule.source,
                PlacedRect::border(layout, rule.rect, offset),
                rule.color,
            ),
            PaintPrimitive::Text(text) => self.write_text(text, offset),
            PaintPrimitive::TextDecoration(decoration) => {
                self.write_text_decoration(decoration, offset)
            }
            PaintPrimitive::InlineBox(inline_box) => self.write_inline_box(inline_box, offset),
            PaintPrimitive::Replaced(replaced) => self.write_replaced(replaced, layout, offset),
        }
    }

    fn write_fill_rect(
        &mut self,
        phase: PaintOrderPhase,
        detail: &'static str,
        source: PaintSource,
        rect: PlacedRect,
        color: PaintColor,
    ) {
        self.write_operation_prefix(phase, "fill-rect");
        writeln!(
            &mut self.out,
            " detail={} source={} rect={} color={}",
            detail,
            source_debug_label(source),
            placed_rect_debug_label(rect),
            color_debug_label(color)
        )
        .expect("write paint operation snapshot");
    }

    fn write_border(
        &mut self,
        border: &PaintBorder,
        layout: &layout::LayoutBox<'_, '_>,
        offset: Offset,
    ) {
        let names = ["border-top", "border-right", "border-bottom", "border-left"];
        for (detail, (rect, side)) in names.into_iter().zip(border.sides(layout, offset)) {
            self.write_border_side(
                PaintOrderPhase::BoxBorder,
                detail,
                border.source,
                rect,
                side,
            );
        }
    }

    fn write_outline(
        &mut self,
        outline: &PaintOutline,
        layout: &layout::LayoutBox<'_, '_>,
        offset: Offset,
    ) {
        let names = [
            "outline-top",
            "outline-right",
            "outline-bottom",
            "outline-left",
        ];
        for (detail, (rect, side)) in names.into_iter().zip(outline.sides(layout, offset)) {
            self.write_border_side(
                PaintOrderPhase::BoxOutline,
                detail,
                outline.source,
                rect,
                side,
            );
        }
    }

    fn write_border_side(
        &mut self,
        phase: PaintOrderPhase,
        detail: &'static str,
        source: PaintSource,
        rect: PlacedRect,
        side: PaintBorderSide,
    ) {
        if !side.is_visible() {
            return;
        }

        self.write_fill_rect(phase, detail, source, rect, side.color);
    }

    fn write_list_marker(&mut self, marker: &PaintListMarker, offset: Offset) {
        self.write_operation_prefix(PaintOrderPhase::ListMarker, "draw-list-marker");
        writeln!(
            &mut self.out,
            " source={} rect={} marker-kind={} color={} font-size={:.2}",
            source_debug_label(marker.source),
            rectangle_debug_label(marker.placed_rect(offset)),
            list_marker_kind_debug_label(marker.kind),
            color_debug_label(marker.color),
            marker.font_size_px
        )
        .expect("write paint operation snapshot");
    }

    fn write_clip_operation(&mut self, kind: &'static str, placed: &PlacedClip) {
        self.write_operation_prefix(PaintOrderPhase::OverflowClipForContentsAndDescendants, kind);
        writeln!(
            &mut self.out,
            " source={} rect={} scope={}",
            source_debug_label(placed.clip.source),
            placed_rect_debug_label(placed.rect),
            clip_scope_debug_label(placed.clip.scope)
        )
        .expect("write paint operation snapshot");
    }

    fn write_text(&mut self, text: &PaintText, offset: Offset) {
        self.write_operation_prefix(PaintOrderPhase::InlineFormattingContent, "draw-text");
        writeln!(
            &mut self.out,
            " source={} rect={} color={} font-size={:.2} text={:?}",
            source_debug_label(text.source),
            rectangle_debug_label(offset.place(text.rect)),
            color_debug_label(text.color),
            text.font_size_px,
            text.text
        )
        .expect("write paint operation snapshot");
    }

    fn write_text_decoration(&mut self, decoration: &PaintTextDecoration, offset: Offset) {
        self.write_operation_prefix(PaintOrderPhase::InlineFormattingContent, "fill-rect");
        writeln!(
            &mut self.out,
            " detail=text-decoration source={} rect={} line={} origin=box#{} style={} color={} thickness={:.2}",
            source_debug_label(decoration.source),
            rectangle_debug_label(decoration.placed_rect(offset)),
            decoration.line.as_css_keyword(),
            decoration.origin.index(),
            decoration.style.as_css_keyword(),
            color_debug_label(decoration.color),
            decoration.thickness
        )
        .expect("write paint operation snapshot");
    }

    fn write_inline_box(&mut self, inline_box: &PaintInlineBox, offset: Offset) {
        self.write_operation_prefix(PaintOrderPhase::InlineFormattingContent, "inline-box");
        writeln!(
            &mut self.out,
            " source={} rect={} fallback-background={}",
            optional_source_debug_label(inline_box.source),
            rectangle_debug_label(offset.place(inline_box.rect)),
            optional_color_debug_label(inline_box.fallback_background)
        )
        .expect("write paint operation snapshot");
    }

    fn write_replaced(
        &mut self,
        replaced: &PaintReplaced,
        layout: &layout::LayoutBox<'_, '_>,
        offset: Offset,
    ) {
        self.write_operation_prefix(PaintOrderPhase::InlineFormattingContent, "replaced");
        writeln!(
            &mut self.out,
            " source={} rect={} replaced-kind={}",
            optional_source_debug_label(replaced.source),
            placed_rect_debug_label(PlacedRect::border(layout, replaced.rect, offset)),
            replaced_kind_debug_label(replaced.kind)
        )
        .expect("write paint operation snapshot");
    }

    fn write_operation_prefix(&mut self, phase: PaintOrderPhase, kind: &'static str) {
        write!(
            &mut self.out,
            "op[{}]: phase={} kind={}",
            self.next_index,
            phase.debug_label(),
            kind
        )
        .expect("write paint operation snapshot");
        self.next_index += 1;
    }
}

fn placed_rect_debug_label(placed: PlacedRect) -> String {
    let rect = placed.rect;
    let mut label = rectangle_debug_label(rect);
    if [rect.x + rect.width, rect.y + rect.height] != placed.end {
        let [right, bottom] = placed.end;
        write!(label, " right={right:.2} bottom={bottom:.2}").expect("write placed endpoints");
    }
    label
}

fn rectangle_debug_label(rect: Rectangle) -> String {
    format!(
        "x={:.2} y={:.2} w={:.2} h={:.2}",
        rect.x, rect.y, rect.width, rect.height
    )
}

fn source_debug_label(source: PaintSource) -> String {
    format!(
        "(box={} node={} anonymous={})",
        source.box_id, source.node_id.0, source.anonymous
    )
}

fn optional_source_debug_label(source: Option<PaintSource>) -> String {
    source
        .map(source_debug_label)
        .unwrap_or_else(|| "none".to_string())
}

fn color_debug_label(color: PaintColor) -> String {
    format!("rgba({},{},{},{})", color.r, color.g, color.b, color.a)
}

fn optional_color_debug_label(color: Option<PaintColor>) -> String {
    color
        .map(color_debug_label)
        .unwrap_or_else(|| "none".to_string())
}

fn list_marker_kind_debug_label(kind: PaintListMarkerKind) -> String {
    match kind {
        PaintListMarkerKind::Unordered => "unordered".to_string(),
        PaintListMarkerKind::Ordered(index) => format!("ordered({index})"),
    }
}

fn clip_scope_debug_label(scope: PaintClipScope) -> &'static str {
    match scope {
        PaintClipScope::ContentsAndDescendants => "contents-and-descendants",
    }
}

fn replaced_kind_debug_label(kind: PaintReplacedKind) -> &'static str {
    match kind {
        PaintReplacedKind::Img => "img",
        PaintReplacedKind::InputText => "input-text",
        PaintReplacedKind::TextArea => "textarea",
        PaintReplacedKind::Select => "select",
        PaintReplacedKind::InputCheckbox => "input-checkbox",
        PaintReplacedKind::InputRadio => "input-radio",
        PaintReplacedKind::Button => "button",
    }
}

#[cfg(test)]
mod tests {
    use css::{ComputedStyle, Length};
    use html::{Node, internal::Id};
    use layout::LayoutPhaseInput;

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

    fn build_paint_operation_snapshot(dom: &Node) -> String {
        let styled = css::build_style_tree(dom, None);
        let layout =
            layout::layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
        let input = super::super::PaintPhaseInput::new(&layout).to_paint_input(&TestMeasurer);
        input.to_operation_debug_snapshot()
    }

    fn line_index(snapshot: &str, pattern: &str) -> usize {
        snapshot
            .lines()
            .position(|line| line.contains(pattern))
            .unwrap_or_else(|| panic!("snapshot should contain {pattern:?}\n{snapshot}"))
    }

    fn line_index_after(snapshot: &str, pattern: &str, after: usize) -> usize {
        snapshot
            .lines()
            .enumerate()
            .skip(after + 1)
            .find_map(|(index, line)| line.contains(pattern).then_some(index))
            .unwrap_or_else(|| {
                panic!("snapshot should contain {pattern:?} after line {after}\n{snapshot}")
            })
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

    #[test]
    fn paint_operation_snapshot_exact_representative_fixture() {
        let fixture = |inline_background: &str| Node::Document {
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
                    ("position".to_string(), "relative".to_string()),
                    ("left".to_string(), "7px".to_string()),
                    ("top".to_string(), "11px".to_string()),
                    ("overflow".to_string(), "clip".to_string()),
                    ("background-color".to_string(), "#102030".to_string()),
                    ("border-top-width".to_string(), "2px".to_string()),
                    ("border-top-style".to_string(), "solid".to_string()),
                    ("border-top-color".to_string(), "#405060".to_string()),
                    ("outline-width".to_string(), "3px".to_string()),
                    ("outline-style".to_string(), "solid".to_string()),
                    ("outline-color".to_string(), "#a0b0c0".to_string()),
                    ("font-size".to_string(), "20px".to_string()),
                    ("color".to_string(), "#aabbcc".to_string()),
                    ("text-decoration-line".to_string(), "underline".to_string()),
                ],
                vec![
                    html::internal::node_element_from_parts(
                        Id(3),
                        html::internal::html_name("span"),
                        Vec::new(),
                        vec![
                            ("background-color".into(), inline_background.into()),
                            ("border-left-width".into(), "1px".into()),
                            ("border-left-style".into(), "solid".into()),
                            ("border-left-color".into(), "#000000".into()),
                            ("border-right-width".into(), "2px".into()),
                            ("border-right-style".into(), "solid".into()),
                            ("border-right-color".into(), "#000000".into()),
                        ],
                        vec![Node::Text {
                            id: Id(5),
                            text: "AAAAAAAA BBBBBBBB".into(),
                        }],
                    ),
                    html::internal::node_element_from_parts(
                        Id(4),
                        html::internal::html_name("div"),
                        Vec::new(),
                        vec![
                            ("display".to_string(), "block".to_string()),
                            ("width".to_string(), "40px".to_string()),
                            ("height".to_string(), "20px".to_string()),
                            ("background-color".to_string(), "#708090".to_string()),
                        ],
                        Vec::new(),
                    ),
                ],
            )],
        };

        let dom = fixture("#203040");
        let styled = css::build_style_tree(&dom, None);
        let layout =
            layout::layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
        let lines = layout.to_inline_lines_debug_snapshot(&TestMeasurer);
        assert_eq!(
            lines,
            concat!(
                "version: 3\n",
                "layout-inline-lines\n",
                "context=b2 source=anonymous-block(anchor=2) width=120.00 lines=2\n",
                "  strut text-align=start line-height=normal used=24.00 font-ascent=16.00 font-descent=4.00 leading=4.00\n",
                "  line=0 x=4.00 y=6.00 w=65.00 h=24.00 baseline=24.00 ascent=18.00 descent=6.00 end=soft-wrap align-offset=0.00\n",
                "    inline box=b3 first=true last=false advance=(x=4.00 y=6.00 w=65.00 h=24.00) paint=(x=4.00 y=8.00 w=65.00 h=20.00) baseline=24.00 vertical-align=baseline ascent=18.00 descent=6.00 line-height=normal used=24.00 font-ascent=16.00 font-descent=4.00 leading=4.00\n",
                "    text box=b4 container=b3 bytes=8 decoration=underline origin=b2 style=solid rgba=170,187,204,255 offset=2.00 thickness=1.00 advance=(x=5.00 y=6.00 w=64.00 h=24.00) paint=(x=5.00 y=6.00 w=64.00 h=24.00) baseline=24.00 vertical-align=baseline ascent=18.00 descent=6.00 line-height=normal used=24.00 font-ascent=16.00 font-descent=4.00 leading=4.00\n",
                "  line=1 x=4.00 y=30.00 w=66.00 h=24.00 baseline=48.00 ascent=18.00 descent=6.00 end=end-of-content align-offset=0.00\n",
                "    inline box=b3 first=false last=true advance=(x=4.00 y=30.00 w=66.00 h=24.00) paint=(x=4.00 y=32.00 w=66.00 h=20.00) baseline=48.00 vertical-align=baseline ascent=18.00 descent=6.00 line-height=normal used=24.00 font-ascent=16.00 font-descent=4.00 leading=4.00\n",
                "    text box=b4 container=b3 bytes=8 decoration=underline origin=b2 style=solid rgba=170,187,204,255 offset=2.00 thickness=1.00 advance=(x=4.00 y=30.00 w=64.00 h=24.00) paint=(x=4.00 y=30.00 w=64.00 h=24.00) baseline=48.00 vertical-align=baseline ascent=18.00 descent=6.00 line-height=normal used=24.00 font-ascent=16.00 font-descent=4.00 leading=4.00\n",
            )
        );
        let snapshot = super::super::PaintPhaseInput::new(&layout)
            .to_paint_input(&TestMeasurer)
            .to_operation_debug_snapshot();
        let expected = concat!(
            "version: 1\n",
            "paint-operation-snapshot\n",
            "layout-root-id: 1\n",
            "viewport-width: 500.00\n",
            "document-rect: x=0.00 y=0.00 w=500.00 h=62.00\n",
            "op[0]: phase=box-background kind=fill-rect detail=background source=(box=1 node=2 anonymous=false) rect=x=7.00 y=11.00 w=120.00 h=62.00 color=rgba(16,32,48,255)\n",
            "op[1]: phase=box-border kind=fill-rect detail=border-top source=(box=1 node=2 anonymous=false) rect=x=7.00 y=11.00 w=120.00 h=2.00 color=rgba(64,80,96,255)\n",
            "op[2]: phase=overflow-clip-for-contents-and-descendants kind=begin-clip source=(box=1 node=2 anonymous=false) rect=x=7.00 y=11.00 w=120.00 h=62.00 scope=contents-and-descendants\n",
            "op[3]: phase=box-background kind=fill-rect detail=background source=(box=3 node=3 anonymous=false) rect=x=11.00 y=19.00 w=65.00 h=20.00 color=rgba(32,48,64,255)\n",
            "op[4]: phase=box-border kind=fill-rect detail=border-left source=(box=3 node=3 anonymous=false) rect=x=11.00 y=19.00 w=1.00 h=20.00 color=rgba(0,0,0,255)\n",
            "op[5]: phase=inline-formatting-content kind=fill-rect detail=text-decoration source=(box=2 node=2 anonymous=true) rect=x=12.00 y=37.00 w=64.00 h=1.00 line=underline origin=box#2 style=solid color=rgba(170,187,204,255) thickness=1.00\n",
            "op[6]: phase=inline-formatting-content kind=draw-text source=(box=2 node=2 anonymous=true) rect=x=12.00 y=17.00 w=64.00 h=24.00 color=rgba(170,187,204,255) font-size=20.00 text=\"AAAAAAAA\"\n",
            "op[7]: phase=box-background kind=fill-rect detail=background source=(box=3 node=3 anonymous=false) rect=x=11.00 y=43.00 w=66.00 h=20.00 color=rgba(32,48,64,255)\n",
            "op[8]: phase=box-border kind=fill-rect detail=border-right source=(box=3 node=3 anonymous=false) rect=x=75.00 y=43.00 w=2.00 h=20.00 color=rgba(0,0,0,255)\n",
            "op[9]: phase=inline-formatting-content kind=fill-rect detail=text-decoration source=(box=2 node=2 anonymous=true) rect=x=11.00 y=61.00 w=64.00 h=1.00 line=underline origin=box#2 style=solid color=rgba(170,187,204,255) thickness=1.00\n",
            "op[10]: phase=inline-formatting-content kind=draw-text source=(box=2 node=2 anonymous=true) rect=x=11.00 y=41.00 w=64.00 h=24.00 color=rgba(170,187,204,255) font-size=20.00 text=\"BBBBBBBB\"\n",
            "op[11]: phase=box-background kind=fill-rect detail=background source=(box=5 node=4 anonymous=false) rect=x=7.00 y=69.00 w=40.00 h=20.00 color=rgba(112,128,144,255)\n",
            "op[12]: phase=overflow-clip-for-contents-and-descendants kind=end-clip source=(box=1 node=2 anonymous=false) rect=x=7.00 y=11.00 w=120.00 h=62.00 scope=contents-and-descendants\n",
            "op[13]: phase=box-outline kind=fill-rect detail=outline-top source=(box=1 node=2 anonymous=false) rect=x=4.00 y=8.00 w=126.00 h=3.00 color=rgba(160,176,192,255)\n",
            "op[14]: phase=box-outline kind=fill-rect detail=outline-right source=(box=1 node=2 anonymous=false) rect=x=127.00 y=11.00 w=3.00 h=62.00 color=rgba(160,176,192,255)\n",
            "op[15]: phase=box-outline kind=fill-rect detail=outline-bottom source=(box=1 node=2 anonymous=false) rect=x=4.00 y=73.00 w=126.00 h=3.00 color=rgba(160,176,192,255)\n",
            "op[16]: phase=box-outline kind=fill-rect detail=outline-left source=(box=1 node=2 anonymous=false) rect=x=4.00 y=11.00 w=3.00 h=62.00 color=rgba(160,176,192,255)\n",
        );

        assert_eq!(snapshot, expected);

        let key = layout::RetainedLayoutKeySeed {
            identity_domain: 1,
            layout_input_generation: 1,
            layout_style_generation: 1,
            text_measurement_generation: 0,
            replaced_metadata_generation: 0,
        }
        .for_viewport_width(500.0);
        let retained = layout::RetainedLayoutArtifact::from_layout_output(key, &layout);
        let recolored = fixture("#506070");
        let current_styles = css::build_style_tree(&recolored, None);
        let replayed = retained.materialize(&current_styles).unwrap();
        assert_eq!(
            replayed.to_inline_lines_debug_snapshot(&TestMeasurer),
            lines
        );
        let repaint = super::super::PaintPhaseInput::new(&replayed)
            .to_paint_input(&TestMeasurer)
            .to_operation_debug_snapshot();
        assert_eq!(
            repaint,
            expected.replace("rgba(32,48,64,255)", "rgba(80,96,112,255)")
        );
    }

    #[test]
    fn paint_operation_snapshot_uses_ab3_z_index_layer_order() {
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

        let snapshot = build_paint_operation_snapshot(&dom);
        let negative = line_index(&snapshot, "color=rgba(170,0,0,255)");
        let normal = line_index(&snapshot, "color=rgba(0,170,0,255)");
        let zero = line_index(&snapshot, "color=rgba(0,0,170,255)");
        let positive = line_index(&snapshot, "color=rgba(170,170,0,255)");

        assert!(negative < normal);
        assert!(normal < zero);
        assert!(zero < positive);
    }

    #[test]
    fn paint_operation_snapshot_keeps_child_context_atomic_relative_to_siblings() {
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

        let snapshot = build_paint_operation_snapshot(&dom);
        let nested_negative = line_index(&snapshot, "color=rgba(0,170,0,255)");
        let parent = line_index(&snapshot, "color=rgba(170,0,0,255)");
        let sibling = line_index(&snapshot, "color=rgba(0,0,170,255)");

        assert!(parent < nested_negative);
        assert!(nested_negative < sibling);
    }

    #[test]
    fn paint_operation_snapshot_keeps_positioned_child_context_under_ancestor_overflow_clip() {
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

        let snapshot = build_paint_operation_snapshot(&dom);
        let clip_pattern =
            "source=(box=1 node=2 anonymous=false) rect=x=0.00 y=0.00 w=40.00 h=20.00";
        let begin_clip = line_index_after(&snapshot, "kind=begin-clip", 5);
        let child_background = line_index(&snapshot, "color=rgba(170,0,0,255)");
        let end_clip = line_index_after(&snapshot, "kind=end-clip", child_background);

        assert!(
            snapshot
                .lines()
                .nth(begin_clip)
                .unwrap()
                .contains(clip_pattern)
        );
        assert!(
            snapshot
                .lines()
                .nth(end_clip)
                .unwrap()
                .contains(clip_pattern)
        );

        assert!(begin_clip < child_background);
        assert!(child_background < end_clip);
    }

    #[test]
    fn paint_operation_snapshot_is_deterministic_and_backend_independent() {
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
                    ("height".to_string(), "40px".to_string()),
                    ("background-color".to_string(), "#abcdef".to_string()),
                ],
                Vec::new(),
            )],
        };

        let first = build_paint_operation_snapshot(&dom);
        let second = build_paint_operation_snapshot(&dom);

        assert_eq!(first, second);
        assert!(first.starts_with("version: 1\npaint-operation-snapshot\n"));
        assert!(first.contains("layout-root-id: 1"));
        assert!(first.contains("op[0]: phase=box-background kind=fill-rect"));
        for backend_term in [
            "egui",
            "Shape",
            "Painter",
            "TextureId",
            "gpu",
            "compositor",
            "display-list",
        ] {
            assert!(
                !first.contains(backend_term),
                "operation snapshot must not expose backend internals: {backend_term}"
            );
        }
    }

    #[test]
    fn paint_operation_snapshot_covers_box_decorations_and_text() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("section"),
                Vec::new(),
                vec![
                    ("display".to_string(), "block".to_string()),
                    ("width".to_string(), "160px".to_string()),
                    ("height".to_string(), "50px".to_string()),
                    ("background-color".to_string(), "#112233".to_string()),
                    ("border-top-width".to_string(), "2px".to_string()),
                    ("border-top-style".to_string(), "solid".to_string()),
                    ("border-top-color".to_string(), "#445566".to_string()),
                    ("outline-width".to_string(), "3px".to_string()),
                    ("outline-style".to_string(), "solid".to_string()),
                    ("outline-color".to_string(), "#778899".to_string()),
                    ("font-size".to_string(), "20px".to_string()),
                    ("color".to_string(), "#aabbcc".to_string()),
                    ("text-decoration-line".to_string(), "underline".to_string()),
                ],
                vec![Node::Text {
                    id: Id(3),
                    text: "Hello".to_string(),
                }],
            )],
        };

        let snapshot = build_paint_operation_snapshot(&dom);

        assert!(snapshot.contains(
            "phase=box-background kind=fill-rect detail=background source=(box=1 node=2 anonymous=false)"
        ));
        assert!(snapshot.contains(
            "phase=box-border kind=fill-rect detail=border-top source=(box=1 node=2 anonymous=false)"
        ));
        assert!(snapshot.contains(
            "phase=inline-formatting-content kind=draw-text source=(box=1 node=2 anonymous=false)"
        ));
        assert!(snapshot.contains("text=\"Hello\""));
        assert!(snapshot.contains("detail=text-decoration"));
        assert!(snapshot.contains("line=underline"));
        assert!(snapshot.contains(
            "phase=box-outline kind=fill-rect detail=outline-top source=(box=1 node=2 anonymous=false)"
        ));
    }

    #[test]
    fn paint_operation_snapshot_scopes_overflow_clip_to_contents_and_descendants() {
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
                    ("overflow".to_string(), "clip".to_string()),
                    ("background-color".to_string(), "#102030".to_string()),
                    ("border-top-width".to_string(), "2px".to_string()),
                    ("border-top-style".to_string(), "solid".to_string()),
                    ("border-top-color".to_string(), "#405060".to_string()),
                    ("outline-width".to_string(), "3px".to_string()),
                    ("outline-style".to_string(), "solid".to_string()),
                    ("outline-color".to_string(), "#a0b0c0".to_string()),
                ],
                vec![
                    Node::Text {
                        id: Id(3),
                        text: "Clipped".to_string(),
                    },
                    html::internal::node_element_from_parts(
                        Id(4),
                        html::internal::html_name("div"),
                        Vec::new(),
                        vec![
                            ("display".to_string(), "block".to_string()),
                            ("width".to_string(), "150px".to_string()),
                            ("height".to_string(), "20px".to_string()),
                            ("background-color".to_string(), "#708090".to_string()),
                        ],
                        Vec::new(),
                    ),
                ],
            )],
        };

        let snapshot = build_paint_operation_snapshot(&dom);
        let parent_background = line_index(&snapshot, "detail=background source=(box=1 node=2");
        let parent_border = line_index(&snapshot, "detail=border-top source=(box=1 node=2");
        let begin_clip = line_index(&snapshot, "kind=begin-clip source=(box=1 node=2");
        let text = line_index(&snapshot, "kind=draw-text");
        let child_background = line_index(&snapshot, "node=4 anonymous=false");
        let end_clip = line_index(&snapshot, "kind=end-clip source=(box=1 node=2");
        let parent_outline = line_index(&snapshot, "detail=outline-top source=(box=1 node=2");

        assert!(parent_background < begin_clip);
        assert!(parent_border < begin_clip);
        assert!(begin_clip < text);
        assert!(text < child_background);
        assert!(child_background < end_clip);
        assert!(end_clip < parent_outline);
        assert!(snapshot.contains("scope=contents-and-descendants"));
    }

    #[test]
    fn paint_operation_snapshot_records_list_marker_and_inline_content() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("ul"),
                Vec::new(),
                Vec::new(),
                vec![html::internal::node_element_from_parts(
                    Id(3),
                    html::internal::html_name("li"),
                    Vec::new(),
                    vec![("padding-left".to_string(), "20px".to_string())],
                    vec![
                        Node::Text {
                            id: Id(4),
                            text: "Item ".to_string(),
                        },
                        html::internal::node_element_from_parts(
                            Id(5),
                            html::internal::html_name("span"),
                            Vec::new(),
                            vec![("display".to_string(), "inline-block".to_string())],
                            vec![Node::Text {
                                id: Id(6),
                                text: "Box".to_string(),
                            }],
                        ),
                    ],
                )],
            )],
        };

        let snapshot = build_paint_operation_snapshot(&dom);

        assert!(snapshot.contains(
            "phase=list-marker kind=draw-list-marker source=(box=2 node=3 anonymous=false)"
        ));
        assert!(snapshot.contains("marker-kind=unordered"));
        assert!(snapshot.contains("phase=inline-formatting-content kind=draw-text"));
        assert!(snapshot.contains("phase=inline-formatting-content kind=inline-box"));
        assert!(snapshot.contains("node=5 anonymous=false"));
    }

    #[test]
    fn paint_operation_snapshot_records_replaced_image_structurally_without_resource_state() {
        let dom = Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                Id(2),
                html::internal::html_name("section"),
                Vec::new(),
                vec![("display".to_string(), "block".to_string())],
                vec![html::internal::node_element_from_parts(
                    Id(3),
                    html::internal::html_name("img"),
                    vec![html::internal::unqualified_attribute("src", "image.png")],
                    vec![
                        ("width".to_string(), "40px".to_string()),
                        ("height".to_string(), "20px".to_string()),
                    ],
                    Vec::new(),
                )],
            )],
        };

        let snapshot = build_paint_operation_snapshot(&dom);

        assert!(snapshot.contains("phase=inline-formatting-content kind=replaced"));
        assert!(snapshot.contains("source=(box=2 node=3 anonymous=false)"));
        assert!(snapshot.contains("replaced-kind=img"));
        assert!(!snapshot.contains("image.png"));
        assert!(!snapshot.contains("TextureId"));
    }

    #[test]
    fn paint_operation_snapshot_preserves_aa_ordering_phases() {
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

        let snapshot = build_paint_operation_snapshot(&dom);
        let parent_background = line_index(&snapshot, "phase=box-background");
        let parent_border = line_index(&snapshot, "phase=box-border");
        let child_background = line_index(&snapshot, "source=(box=2 node=3");
        let parent_outline = line_index(&snapshot, "phase=box-outline");

        assert!(parent_background < parent_border);
        assert!(parent_border < child_background);
        assert!(child_background < parent_outline);
    }
}
