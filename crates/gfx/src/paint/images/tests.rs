use super::*;
use crate::paint::{ImageTrace, PaintArgs, PaintPhaseInput, paint_recorded};
use crate::{EguiTextMeasurer, input::InputValueStore};
use egui::{Shape, TextureId, epaint::ClippedShape};
use html::{Node, internal::Id};
use layout::{LayoutPhaseInput, Rectangle};
use std::{cell::RefCell, collections::HashMap};

const TEXTURE: TextureId = TextureId::User(42);
const READY: ImageState = ImageState::Ready {
    texture_id: TEXTURE,
    size_px: [2, 1],
};

struct Provider(ImageState);
impl ImageProvider for Provider {
    fn image(&self, _: Id, _: &layout::ImagePresentation) -> PaintImage {
        PaintImage {
            ordinal: Some(0),
            state: self.0,
        }
    }
}

fn element(id: u32, name: &str, style: &[(&str, &str)], children: Vec<Node>) -> Node {
    let attributes = match name {
        "input" => vec![html::internal::unqualified_attribute("type", "checkbox")],
        "img" => vec![html::internal::unqualified_attribute("src", "PRIVATE")],
        _ => vec![],
    };
    html::internal::node_element_from_parts(
        Id(id),
        html::internal::html_name(name),
        attributes,
        style
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        children,
    )
}

fn text(id: u32, word: &str) -> Node {
    Node::Text {
        id: Id(id),
        text: word.to_owned(),
    }
}

struct Frame {
    shapes: Vec<ClippedShape>,
    operations: String,
    order: String,
    trace: String,
    borders: HashMap<Id, Rectangle>,
    content_height: f32,
}

fn draw(children: Vec<Node>, state: ImageState, clip: Rect) -> Frame {
    draw_with_input(
        children,
        state,
        clip,
        egui::RawInput::default(),
        Pos2::new(10., 20.),
    )
}

fn draw_with_input(
    children: Vec<Node>,
    state: ImageState,
    clip: Rect,
    raw: egui::RawInput,
    origin: Pos2,
) -> Frame {
    let dom = Node::Document {
        id: Id(1),
        doctype: None,
        children: vec![element(
            2,
            "section",
            &[("display", "block"), ("width", "440px")],
            children,
        )],
    };
    let styled = css::build_style_tree(&dom, None);
    draw_styled(&egui::Context::default(), &styled, state, clip, raw, origin)
}

fn draw_styled(
    ctx: &egui::Context,
    styled: &css::StyledNode<'_>,
    state: ImageState,
    clip: Rect,
    raw: egui::RawInput,
    origin: Pos2,
) -> Frame {
    ctx.begin_pass(raw.clone());
    if let Some(side) = raw.max_texture_side {
        let scale = raw.viewports[&egui::ViewportId::ROOT]
            .native_pixels_per_point
            .unwrap();
        ctx.fonts(|fonts| {
            assert_eq!(fonts.pixels_per_point(), scale);
            assert_eq!(fonts.font_image_size()[0], side);
        });
    }
    let measurer = EguiTextMeasurer::new(ctx);
    let layout = layout::layout_document(LayoutPhaseInput::new(styled, 500., &measurer, None));
    let input = PaintPhaseInput::new(&layout);
    let semantic = input.to_paint_input(&measurer);
    let operations = semantic.to_operation_debug_snapshot();
    let order = semantic.to_order_debug_snapshot();
    let render = |source: PaintPhaseInput<'_, '_, '_>| {
        let trace = RefCell::new(ImageTrace::default());
        let borders = RefCell::new(HashMap::new());
        let painter = Painter::new(ctx.clone(), egui::LayerId::background(), clip);
        assert!(paint_recorded(
            source,
            semantic.artifact(),
            PaintArgs {
                painter: &painter,
                origin,
                measurer: &measurer,
                resources: &Provider(state),
                input_values: &InputValueStore::new(),
                control_state: None,
                focused: None,
                focused_textarea_lines: None,
                active: None,
                selection_bg_fill: Color32::TRANSPARENT,
                selection_stroke: Stroke::NONE,
                fragment_rects: Some(&borders),
            },
            Some(&trace),
        ));
        let output = ctx.end_pass();
        assert!(!output.platform_output.requested_discard());
        assert!(!operations.contains("PRIVATE"));
        Frame {
            shapes: output.shapes,
            operations: operations.clone(),
            order: order.clone(),
            trace: trace.into_inner().snapshot().unwrap(),
            borders: borders.into_inner(),
            content_height: source.layout().content_height(),
        }
    };
    let first = render(input);
    let key = layout::RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 1,
    }
    .for_viewport_width(500.);
    let retained = layout::RetainedLayoutArtifact::from_layout_output(key, &layout);
    let replay = retained.materialize(styled).unwrap();
    ctx.begin_pass(raw);
    let current = PaintPhaseInput::new(&replay);
    // Rebind the original artifact, and independently compare against
    // semantic construction from the materialized layout.
    let rebuilt = current.to_paint_input(&measurer);
    assert_eq!(rebuilt.to_operation_debug_snapshot(), operations);
    assert_eq!(rebuilt.to_order_debug_snapshot(), order);
    let second = render(current);
    assert_eq!(first.shapes, second.shapes);
    assert_eq!(first.trace, second.trace);
    assert_eq!(first.borders, second.borders);
    assert_eq!(first.content_height, second.content_height);
    first
}

fn mesh(frame: &Frame) -> (&egui::epaint::Mesh, Rect) {
    let mut images = frame.shapes.iter().filter_map(|s| match &s.shape {
        Shape::Mesh(m) if m.texture_id == TEXTURE => Some((m.as_ref(), s.clip_rect)),
        _ => None,
    });
    let image = images.next().expect("ready image");
    assert!(images.next().is_none());
    assert_eq!(frame.trace.matches("Drawn").count(), 1);
    assert_eq!(frame.operations.matches("replaced-kind=img").count(), 1);
    assert_eq!(frame.order.matches("kind=img").count(), 1);
    image
}

#[test]
fn ak8_content_fill_keeps_full_uvs_under_clipping_and_preserves_input_border() {
    for display in ["inline", "block"] {
        let image = || {
            element(
                3,
                "img",
                &[
                    ("display", display),
                    ("width", "60px"),
                    ("height", "17.5px"),
                    ("padding-left", "3px"),
                    ("padding-right", "4px"),
                    ("margin-left", "6px"),
                    ("border-left-width", "5px"),
                    ("border-left-style", "solid"),
                    ("border-left-color", "#112233"),
                    ("outline-width", "2px"),
                    ("outline-style", "solid"),
                    ("outline-color", "#445566"),
                ],
                vec![],
            )
        };
        let full = draw(vec![image()], READY, Rect::EVERYTHING);
        let (raster, clip) = mesh(&full);
        let destination = raster.calc_bounds();
        assert_eq!(clip, destination);
        assert_eq!(destination.size(), Vec2::new(60., 17.5));
        let border = full.borders[&Id(3)];
        assert_eq!(border.width, 72.);
        assert_eq!(
            destination.min,
            Pos2::new(10. + border.x + 8., 20. + border.y)
        );
        assert!(
            full.operations.find("detail=border-left").unwrap()
                < full.operations.find("replaced-kind=img").unwrap()
        );
        assert!(
            full.operations.find("replaced-kind=img").unwrap()
                < full.operations.find("detail=outline-top").unwrap()
        );
        let image_index = full
            .shapes
            .iter()
            .position(|s| {
                matches!(&s.shape,
            Shape::Mesh(m) if m.texture_id == TEXTURE)
            })
            .unwrap();
        let painted = |color| {
            full.shapes
                .iter()
                .enumerate()
                .filter_map(|(i, s)| {
                    matches!(&s.shape, Shape::Rect(r) if r.fill == color).then_some(i)
                })
                .collect::<Vec<_>>()
        };
        let left = painted(Color32::from_rgb(0x11, 0x22, 0x33));
        let outline = painted(Color32::from_rgb(0x44, 0x55, 0x66));
        assert_eq!(left.len(), 1);
        assert!(left[0] < image_index);
        assert_eq!(outline.len(), 4);
        assert!(outline[0] > image_index);
        let viewport = destination.shrink(3.);
        let partial = draw(vec![image()], READY, viewport);
        let (raster, clip) = mesh(&partial);
        assert_eq!(clip, viewport);
        assert_eq!(raster.calc_bounds(), destination);
        assert_eq!(raster.vertices.len(), 4);
        for vertex in &raster.vertices {
            assert_eq!(vertex.color, Color32::WHITE);
            assert_eq!(
                vertex.uv,
                Pos2::new(
                    (vertex.pos.x - destination.left()) / destination.width(),
                    (vertex.pos.y - destination.top()) / destination.height()
                )
            );
        }
        let hidden = draw(
            vec![image()],
            READY,
            Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.)),
        );
        assert!(hidden.trace.contains("Clipped"));
        assert_eq!(hidden.borders, full.borders);
        assert!(
            !hidden
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, Shape::Mesh(_)))
        );
    }
}

#[test]
fn ak8_empty_content_and_fallback_cannot_escape_into_padding() {
    let image = |width| {
        element(
            3,
            "img",
            &[
                ("display", "block"),
                ("width", width),
                ("height", "30px"),
                ("padding-left", "12px"),
            ],
            vec![],
        )
    };
    let empty = draw(vec![image("0px")], READY, Rect::EVERYTHING);
    assert!(empty.trace.contains("Empty"));
    assert!(
        !empty
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, Shape::Mesh(_)))
    );
    for (state, label) in [
        (ImageState::Loading, "Loading"),
        (ImageState::Decoding, "Decoding"),
        (ImageState::Missing, "Missing"),
        (
            ImageState::Error(ImageFailure::Malformed),
            "Failed(Malformed)",
        ),
    ] {
        let frame = draw(vec![image("25px")], state, Rect::EVERYTHING);
        assert!(frame.trace.contains(label));
        let expected = Rect::from_min_size(Pos2::new(22., 20.), Vec2::new(25., 30.));
        assert!(!frame.shapes.is_empty());
        for shape in &frame.shapes {
            assert_eq!(shape.clip_rect, expected);
            assert!(!matches!(shape.shape, Shape::Mesh(_)));
        }
        let clipped = draw(vec![image("25px")], state, Rect::NOTHING);
        assert!(clipped.shapes.is_empty());
    }
}

fn ordered(haystack: &str, needles: &[&str]) {
    let mut rest = haystack;
    for needle in needles {
        rest = rest
            .split_once(needle)
            .unwrap_or_else(|| panic!("missing {needle} in {haystack}"))
            .1;
    }
}

#[test]
fn ak8_positioned_mixed_runs_share_one_slot_and_keep_fragment_order() {
    for (position, z, expected) in [
        ("relative", "-2", "xIxBCLRT"),
        ("relative", "0", "LRxIxBCT"),
        ("relative", "2", "LRxIxBCT"),
        ("relative", "auto", "LxIxBCRT"),
        ("static", "2", "LxIxBCRT"),
    ] {
        for state in [READY, ImageState::Missing] {
            let frame = draw(
                vec![
                    text(3, "L"),
                    element(
                        4,
                        "span",
                        &[
                            ("display", "inline"),
                            ("position", position),
                            ("z-index", z),
                            ("text-decoration-line", "underline"),
                            ("color", "#102030"),
                        ],
                        vec![
                            text(5, "x"),
                            element(
                                6,
                                "img",
                                &[
                                    ("width", "25px"),
                                    ("height", "18px"),
                                    ("margin-left", "-4px"),
                                ],
                                vec![],
                            ),
                            text(7, "x"),
                            element(8, "input", &[("background-color", "#aabbcc")], vec![]),
                        ],
                    ),
                    text(9, "R"),
                    element(
                        10,
                        "span",
                        &[
                            ("display", "inline"),
                            ("position", "relative"),
                            ("z-index", "2"),
                        ],
                        vec![text(11, "T")],
                    ),
                    // A block sibling forces an anonymous formatting host.
                    element(12, "div", &[("display", "block")], vec![]),
                ],
                state,
                Rect::EVERYTHING,
            );
            let mut observed = String::new();
            let mut positions = Vec::new();
            let mut underlines = 0;
            for (index, shape) in frame.shapes.iter().enumerate() {
                match &shape.shape {
                    Shape::Text(t) if ["x", "L", "R", "T"].contains(&t.galley.text()) => {
                        observed.push_str(t.galley.text());
                        if t.galley.text() == "x" {
                            positions.push(t.pos.x);
                            assert!(
                                matches!(&frame.shapes[index-1].shape, Shape::Rect(r) if r.fill == Color32::from_rgb(16,32,48))
                            );
                        }
                    }
                    Shape::Mesh(m) if m.texture_id == TEXTURE => observed.push('I'),
                    Shape::Rect(r) if r.fill == Color32::from_gray(220) => observed.push('I'),
                    Shape::Rect(r) if r.fill == Color32::from_rgb(170, 187, 204) => {
                        // The CSS background and rounded checkbox face share a color.
                        observed.push(if r.corner_radius == egui::CornerRadius::ZERO {
                            'B'
                        } else {
                            'C'
                        });
                    }
                    Shape::Rect(r) if r.fill == Color32::from_rgb(16, 32, 48) => underlines += 1,
                    _ => {}
                }
            }
            assert_eq!(observed, expected, "{position} {z} {}", frame.operations);
            assert_eq!(underlines, 2);
            assert_eq!(
                frame
                    .operations
                    .lines()
                    .filter(|op| op.contains("text=\"x\"") && op.contains("node=2 anonymous=true"))
                    .count(),
                2
            );
            let image = frame.borders[&Id(6)];
            let left = 10. + image.x;
            assert!(positions[0] < positions[1]);
            assert!((positions[1] - (left + image.width)).abs() < 0.001);
            let first_run = frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == "x" => Some(t),
                    _ => None,
                })
                .unwrap();
            assert!(left < first_run.pos.x + first_run.galley.size().x);
            assert_eq!(frame.operations.matches("replaced-kind=img").count(), 1);
            assert_eq!(
                frame
                    .operations
                    .matches("replaced-kind=input-checkbox")
                    .count(),
                1
            );
            assert_eq!(
                frame.operations.matches("detail=text-decoration").count(),
                2
            );
            ordered(
                &frame.operations,
                &[
                    "detail=text-decoration",
                    "text=\"x\"",
                    "replaced-kind=img",
                    "detail=text-decoration",
                    "text=\"x\"",
                    "replaced-kind=input-checkbox",
                ],
            );
            ordered(
                &frame.order,
                &[
                    "primitive text-decoration",
                    "text=\"x\"",
                    "kind=img",
                    "primitive text-decoration",
                    "text=\"x\"",
                    "kind=input-checkbox",
                ],
            );
            for snapshot in [&frame.operations, &frame.order] {
                let labels = expected
                    .chars()
                    .filter_map(|ch| match ch {
                        'L' => Some("text=\"L\""),
                        'R' => Some("text=\"R\""),
                        'I' => Some("kind=img"),
                        'T' => Some("text=\"T\""),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                ordered(snapshot, &labels);
            }
            assert!(frame.borders.contains_key(&Id(8)));
            if matches!(state, ImageState::Ready { .. }) {
                mesh(&frame);
            } else {
                assert!(frame.trace.contains("Missing"));
            }
        }
    }
}

#[test]
fn ak8_control_box_phases_surround_one_clipped_checkbox_beside_an_image() {
    for z in ["auto", "1"] {
        for state in [READY, ImageState::Missing] {
            let control = element(
                4,
                "input",
                &[
                    ("display", "inline"),
                    ("position", "relative"),
                    ("z-index", z),
                    ("width", "28px"),
                    ("height", "24px"),
                    ("margin-left", "-2px"),
                    ("background-color", "#aabbcc"),
                    ("border-left-width", "2px"),
                    ("border-left-style", "solid"),
                    ("border-left-color", "#112233"),
                    ("overflow", "clip"),
                    ("outline-width", "3px"),
                    ("outline-style", "solid"),
                    ("outline-color", "#ff0000"),
                ],
                vec![],
            );
            let image = element(5, "img", &[("width", "24px"), ("height", "24px")], vec![]);
            let host = element(
                3,
                "div",
                &[
                    ("display", "block"),
                    ("width", "120px"),
                    ("height", "64px"),
                    ("overflow", "clip"),
                ],
                vec![control, image],
            );
            let frame = draw(vec![host], state, Rect::EVERYTHING);
            let separate = z == "1";
            let ops: Vec<_> = frame
                .operations
                .lines()
                .filter(|s| s.starts_with("op["))
                .collect();
            let begin = "kind=begin-clip source=(box=2 node=3";
            let end = "kind=end-clip source=(box=2 node=3";
            let mut expected = vec![begin];
            if separate {
                expected.extend(["replaced-kind=img", end, begin]);
            }
            expected.extend([
                "detail=background",
                "detail=border-left",
                "kind=begin-clip source=(box=3 node=4",
                "replaced-kind=input-checkbox",
                "kind=end-clip source=(box=3 node=4",
                "detail=outline-top",
                "detail=outline-right",
                "detail=outline-bottom",
                "detail=outline-left",
            ]);
            if !separate {
                expected.push("replaced-kind=img");
            }
            expected.push(end);
            assert_eq!(ops.len(), expected.len(), "{}", frame.operations);
            for (index, (op, label)) in ops.iter().zip(expected).enumerate() {
                assert!(op.starts_with(&format!("op[{index}]:")));
                assert!(op.contains(label), "{op}");
            }
            ordered(
                &frame.order,
                &[
                    "primitive background",
                    "primitive border",
                    "primitive clip",
                    "kind=input-checkbox",
                    "primitive outline",
                ],
            );
            let image_slot = frame.order.find("kind=img").unwrap();
            let background = frame.order.find("primitive background").unwrap();
            assert_eq!(image_slot < background, separate);
            assert_eq!(frame.order.matches("kind=input-checkbox").count(), 1);
            assert_eq!(frame.order.matches("kind=img").count(), 1);
            assert!(frame.trace.contains("seen=1 written=1 omitted=0"));

            // The 4px line inset and negative margin leave the left outline
            // partially outside the host. Input keeps the document rectangle.
            let border = frame.borders[&Id(4)];
            assert_eq!([border.x, border.y], [2., 4.]);
            assert_eq!([border.width, border.height], [28., 24.]);
            let rect = |x, y, w, h| Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
            let outer = rect(10., 20., 120., 64.);
            let own = rect(12., 24., 28., 24.);
            let face = rect(14., 24., 24., 24.);
            let image = rect(40., 24., 24., 24.);
            let fill = Color32::from_rgb(170, 187, 204);
            let edge = Color32::from_rgb(17, 34, 51);
            let mut boxes = Vec::new();
            let mut images = Vec::new();
            for (i, s) in frame.shapes.iter().enumerate() {
                match &s.shape {
                    Shape::Mesh(m) if m.texture_id == TEXTURE => {
                        assert!(matches!(state, ImageState::Ready { .. }));
                        images.push((i, m.calc_bounds(), s.clip_rect));
                    }
                    Shape::Rect(r) if r.fill == Color32::from_gray(220) => {
                        assert!(matches!(state, ImageState::Missing));
                        images.push((i, r.rect, s.clip_rect));
                    }
                    Shape::Rect(r) if r.rect != image => {
                        boxes.push((r.fill, r.rect, s.clip_rect));
                    }
                    _ => {}
                }
            }
            assert_eq!(
                boxes,
                [
                    (fill, own, outer),
                    (edge, rect(12., 24., 2., 24.), outer),
                    (fill, face, own),
                    (Color32::TRANSPARENT, face, own),
                    (Color32::RED, rect(9., 21., 34., 3.), outer),
                    (Color32::RED, rect(40., 24., 3., 24.), outer),
                    (Color32::RED, rect(9., 48., 34., 3.), outer),
                    (Color32::RED, rect(9., 24., 3., 24.), outer),
                ]
            );
            let image_index = if separate { 0 } else { boxes.len() };
            assert_eq!(images, [(image_index, image, image)]);
        }
    }
}

#[test]
fn al9_span_paints_its_slice_borders_before_the_inline_image() {
    let image = element(4, "img", &[("width", "24px"), ("height", "24px")], vec![]);
    let span = element(
        3,
        "span",
        &[
            ("display", "inline"),
            ("border-top-style", "solid"),
            ("border-top-width", "2px"),
            ("border-top-color", "#112233"),
            ("border-right-style", "solid"),
            ("border-right-width", "512px"),
            ("border-right-color", "#445566"),
        ],
        vec![image],
    );
    let frame = draw(vec![span], READY, Rect::EVERYTHING);
    ordered(&frame.order, &["primitive border", "kind=img"]);
    ordered(
        &frame.operations,
        &[
            "detail=border-top source=(box=2 node=3 anonymous=false)",
            "rect=x=4.00 y=13.20 w=536.00 h=2.00",
            "detail=border-right source=(box=2 node=3 anonymous=false)",
            "rect=x=28.00 y=13.20 w=512.00 h=18.00",
            "replaced-kind=img",
        ],
    );
    let (raster, clip) = mesh(&frame);
    assert_eq!(raster.calc_bounds(), clip);
    assert_eq!(clip.size(), Vec2::splat(24.));
    let [top, right, image] = frame.shapes.as_slice() else {
        panic!("expected two span strips followed by one image");
    };
    assert!(matches!(&image.shape, Shape::Mesh(m) if m.texture_id == TEXTURE));
    for (strip, x, end, height, color) in [
        (top, 14., 550., 2., Color32::from_rgb(17, 34, 51)),
        (right, 38., 550., 18., Color32::from_rgb(68, 85, 102)),
    ] {
        let Shape::Rect(r) = &strip.shape else {
            panic!("expected a border strip");
        };
        assert_eq!(r.fill, color);
        assert_eq!(
            r.rect,
            Rect::from_min_max(Pos2::new(x, 33.2), Pos2::new(end, 33.2 + height))
        );
        assert_eq!(strip.clip_rect, Rect::EVERYTHING);
    }
}

#[test]
fn al9_text_in_anonymous_block_does_not_duplicate_the_host_border() {
    let sibling = element(
        5,
        "div",
        &[("display", "block"), ("width", "40px"), ("height", "20px")],
        vec![],
    );
    let host = element(
        3,
        "div",
        &[
            ("display", "block"),
            ("width", "120px"),
            ("height", "60px"),
            ("overflow", "clip"),
            ("border-bottom-width", "2px"),
            ("border-bottom-style", "solid"),
            ("border-bottom-color", "#405060"),
        ],
        vec![text(4, "AA8"), sibling],
    );
    let frame = draw(vec![host], READY, Rect::EVERYTHING);
    ordered(
        &frame.operations,
        &[
            "detail=border-bottom source=(box=2 node=3 anonymous=false)",
            "rect=x=0.00 y=60.00 w=120.00 h=2.00 color=rgba(64,80,96,255)",
            "kind=begin-clip",
            "kind=draw-text source=(box=3 node=3 anonymous=true)",
            "kind=end-clip",
        ],
    );
    let [border, text] = frame.shapes.as_slice() else {
        panic!("expected the host border followed by one text run");
    };
    assert!(matches!(&text.shape, Shape::Text(t) if t.galley.text() == "AA8"));
    let rect = |x, y, w, h| Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
    let Shape::Rect(border) = &border.shape else {
        panic!("expected a bottom border");
    };
    assert_eq!(border.fill, Color32::from_rgb(64, 80, 96));
    assert_eq!(border.rect, rect(10., 80., 120., 2.));
    assert_eq!(text.clip_rect, rect(10., 20., 120., 62.));
}

#[test]
fn ak8_oversized_control_borders_stay_inside_the_box_beside_an_image() {
    let rect = |x, y, w, h| Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
    let host_clip = rect(10., 20., 120., 64.);
    let control_box = rect(12., 24., 28., 24.);
    for side in ["left", "top", "right", "bottom"] {
        // For horizontal strips, align the two bottom margin edges and
        // place the image immediately below the checkbox on the same line.
        let below = matches!(side, "top" | "bottom");
        let gap = if below { "24px" } else { "0px" };
        let (x, y) = if below { (6., 28.) } else { (30., 4.) };
        let destination = rect(x + 10., y + 20., 24., 24.);
        for (control_z, image_z) in [("1", "auto"), ("auto", "-1")] {
            for state in [READY, ImageState::Missing] {
                let control = element(
                    4,
                    "input",
                    &[
                        ("display", "inline"),
                        ("position", "relative"),
                        ("z-index", control_z),
                        ("width", "28px"),
                        ("height", "24px"),
                        ("margin-left", "-2px"),
                        ("margin-bottom", gap),
                        (&format!("border-{side}-width"), "52px"),
                        (&format!("border-{side}-style"), "solid"),
                        (&format!("border-{side}-color"), "#112233"),
                        ("overflow", "clip"),
                    ],
                    vec![],
                );
                let image = element(
                    5,
                    "img",
                    &[
                        ("position", "relative"),
                        ("z-index", image_z),
                        ("width", "24px"),
                        ("height", "24px"),
                        ("margin-left", if below { "-24px" } else { "0px" }),
                        ("margin-top", gap),
                    ],
                    vec![],
                );
                let host = element(
                    3,
                    "div",
                    &[
                        ("display", "block"),
                        ("width", "120px"),
                        ("height", "64px"),
                        ("overflow", "clip"),
                    ],
                    vec![control, image],
                );
                let frame = draw(vec![host], state, Rect::EVERYTHING);
                let input = |id| {
                    let r = frame.borders[&Id(id)];
                    [r.x, r.y, r.width, r.height]
                };
                assert_eq!(input(4), [2., 4., 28., 24.]);
                assert_eq!(input(5), [x, y, 24., 24.]);
                ordered(
                    &frame.order,
                    &["kind=img", "primitive border", "kind=input-checkbox"],
                );
                let detail = format!("detail=border-{side} ");
                ordered(
                    &frame.operations,
                    &["kind=img", &detail, "kind=input-checkbox"],
                );
                let mut strips = frame.operations.lines().filter(|s| s.contains(&detail));
                let strip = strips.next().unwrap();
                let geometry = "rect=x=2.00 y=4.00 w=28.00 h=24.00 color=";
                assert!(strip.contains(geometry), "{strip}");
                assert!(strips.next().is_none());

                // The border precedes the control's content clip. Its own
                // geometry must protect the earlier image even with room
                // to overflow the box inside the ancestor clip.
                let mut draws = Vec::new();
                for shape in &frame.shapes {
                    let bounds = match &shape.shape {
                        Shape::Mesh(m) if m.texture_id == TEXTURE => {
                            assert!(matches!(state, ImageState::Ready { .. }));
                            m.calc_bounds()
                        }
                        Shape::Rect(r) if r.fill == Color32::from_gray(220) => {
                            assert!(matches!(state, ImageState::Missing));
                            r.rect
                        }
                        Shape::Rect(r) if r.fill == Color32::from_rgb(17, 34, 51) => r.rect,
                        _ => continue,
                    };
                    draws.push((bounds, shape.clip_rect));
                }
                let expected = [(destination, destination), (control_box, host_clip)];
                assert_eq!(draws, expected);
            }
        }
    }
}

#[test]
fn ak8_translated_button_face_ends_at_the_adjacent_image() {
    let origin = Pos2::new(40., 20.);
    let cases = [
        (READY, "inline Drawn"),
        (ImageState::Missing, "inline Missing"),
    ];
    for (state, outcome) in cases {
        let button = element(
            4,
            "button",
            &[
                ("display", "inline-block"),
                ("width", "1073741952px"),
                ("height", "24px"),
                ("margin-left", "-1073741824px"),
                ("position", "relative"),
                ("z-index", "1"),
                ("overflow", "visible"),
                ("background-color", "#123456"),
            ],
            vec![],
        );
        let image = element(5, "img", &[("width", "24px"), ("height", "24px")], vec![]);
        let host = element(
            3,
            "div",
            &[
                ("display", "block"),
                ("width", "420px"),
                ("margin-left", "-4px"),
            ],
            vec![button, image],
        );
        let frame = draw_with_input(
            vec![host],
            state,
            Rect::EVERYTHING,
            egui::RawInput::default(),
            origin,
        );

        // The host margin cancels the line inset. Input keeps the 128px
        // advance in document space even though the button paints last.
        let button = frame.borders[&Id(4)];
        let image = frame.borders[&Id(5)];
        assert_eq!([button.x, button.y], [-1073741824., 4.]);
        assert_eq!([button.width, button.height], [1073741952., 24.]);
        assert_eq!(button.x + button.width, 128.);
        assert_eq!([image.x, image.y], [128., 4.]);
        assert_eq!([image.width, image.height], [24., 24.]);
        assert!(frame.trace.contains(outcome));
        for (snapshot, background) in [
            (&frame.order, "primitive background"),
            (&frame.operations, "detail=background"),
        ] {
            ordered(snapshot, &["kind=img", background, "kind=button"]);
            assert_eq!(snapshot.matches("kind=img").count(), 1);
            assert_eq!(snapshot.matches("kind=button").count(), 1);
        }

        // Adding the width to the rounded viewport start would give 192.
        // Compare both fills, excluding the intentional outside stroke.
        let start = Pos2::new(button.x + origin.x, 24.);
        let face = Rect::from_min_max(start, Pos2::new(168., 48.));
        let dest = Rect::from_min_max(Pos2::new(168., 24.), Pos2::new(192., 48.));
        let mut draws = Vec::new();
        for shape in &frame.shapes {
            match &shape.shape {
                Shape::Mesh(m) if m.texture_id == TEXTURE => {
                    assert!(matches!(state, ImageState::Ready { .. }));
                    assert_eq!(shape.clip_rect, dest);
                    draws.push(("image", m.calc_bounds()));
                }
                Shape::Rect(r) if r.fill == Color32::from_gray(220) => {
                    assert!(matches!(state, ImageState::Missing));
                    assert_eq!(shape.clip_rect, dest);
                    draws.push(("image", r.rect));
                }
                Shape::Rect(r) if r.fill == Color32::from_rgb(0x12, 0x34, 0x56) => {
                    let part = if r.corner_radius == egui::CornerRadius::ZERO {
                        "background"
                    } else {
                        "face"
                    };
                    draws.push((part, r.rect));
                }
                _ => {}
            }
        }
        let expected = [("image", dest), ("background", face), ("face", face)];
        assert_eq!(draws, expected);
    }
}

#[test]
fn ak8_translated_checkbox_and_radio_fills_stop_at_the_adjacent_image() {
    let view = Rect::from_min_max(Pos2::ZERO, Pos2::new(440., 220.));
    let origin = Pos2::new(40., 20.);
    let dest = Rect::from_min_max(Pos2::new(168., 24.), Pos2::new(192., 152.));
    let fill = Color32::from_rgb(0x12, 0x34, 0x56);
    for kind in ["checkbox", "radio"] {
        for state in [READY, ImageState::Missing] {
            let control = html::internal::node_element_from_parts(
                Id(4),
                html::internal::html_name("input"),
                vec![html::internal::unqualified_attribute("type", kind)],
                [
                    ("display", "inline"),
                    ("width", "1073741952px"),
                    ("height", "1073741952px"),
                    ("margin-left", "-1073741824px"),
                    ("margin-top", "-536870912px"),
                    ("margin-bottom", "-536870912px"),
                    ("position", "relative"),
                    ("z-index", "1"),
                    ("overflow", "visible"),
                    ("background-color", "#123456"),
                ]
                .into_iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect(),
                vec![],
            );
            let image = element(5, "img", &[("width", "24px"), ("height", "128px")], vec![]);
            let host = element(
                3,
                "div",
                &[
                    ("display", "block"),
                    ("width", "420px"),
                    ("margin-left", "-4px"),
                ],
                vec![control, image],
            );
            let raw = egui::RawInput::default();
            let frame = draw_with_input(vec![host], state, view, raw, origin);
            let control = frame.borders[&Id(4)];
            let image = frame.borders[&Id(5)];
            assert_eq!([control.x, control.y], [-1073741824., -536870912.]);
            assert_eq!([control.width, control.height], [1073741952.; 2]);
            assert_eq!(control.x + control.width, 128.);
            assert_eq!(control.y + control.height - 536870912., 128.);
            assert_eq!([image.x, image.y], [128., 4.]);
            assert_eq!([image.width, image.height], [24., 128.]);
            let marker = format!("kind=input-{kind}");
            for (snapshot, background) in [
                (&frame.order, "primitive background"),
                (&frame.operations, "detail=background"),
            ] {
                ordered(snapshot, &["kind=img", background, &marker]);
                assert_eq!(snapshot.matches("kind=img").count(), 1);
                assert_eq!(snapshot.matches(marker.as_str()).count(), 1);
            }

            // Both projected spans round to the same side. Rebuilding the
            // right edge from the center and radius would cover all 24px.
            let face = Rect::from_min_max(
                Pos2::new(control.x + origin.x, control.y + origin.y),
                Pos2::new(168., 536871040.),
            );
            let visible = face.intersect(view);
            let mut draws = Vec::new();
            for shape in &frame.shapes {
                let clip = shape.clip_rect;
                match &shape.shape {
                    Shape::Mesh(m) if m.texture_id == TEXTURE => {
                        assert!(matches!(state, ImageState::Ready { .. }));
                        assert!(frame.trace.contains("inline Drawn"));
                        assert_eq!((m.calc_bounds(), clip), (dest, dest));
                        draws.push("image");
                    }
                    Shape::Rect(r) if r.fill == Color32::from_gray(220) => {
                        assert!(matches!(state, ImageState::Missing));
                        assert!(frame.trace.contains("inline Missing"));
                        assert_eq!((r.rect, clip), (dest, dest));
                        draws.push("image");
                    }
                    Shape::Rect(r) if r.fill == fill => {
                        assert_eq!(r.rect, face);
                        assert_eq!(r.rect.intersect(clip), visible);
                        if r.corner_radius == egui::CornerRadius::ZERO {
                            draws.push("background");
                        } else {
                            assert_eq!(kind, "checkbox");
                            draws.push("face");
                        }
                    }
                    Shape::Rect(r) if r.stroke_kind == StrokeKind::Outside => {
                        assert_eq!(kind, "checkbox");
                        assert_eq!(r.stroke.width, 1.);
                        assert_eq!((r.rect, clip), (face, view));
                        draws.push("stroke");
                    }
                    Shape::Circle(c) => {
                        assert_eq!(kind, "radio");
                        assert!((dest.top()..dest.bottom()).contains(&c.center.y));
                        let effective = c.visual_bounding_rect().intersect(clip);
                        if c.fill == fill {
                            assert_eq!(effective, visible);
                            let right = (c.center.x + c.radius).min(clip.right());
                            assert_eq!(right, dest.left());
                            draws.push("face");
                        } else {
                            assert_eq!(c.fill, Color32::TRANSPARENT);
                            assert_eq!(c.stroke.width, 1.);
                            assert_eq!(effective.right(), dest.left() + c.stroke.width);
                            draws.push("stroke");
                        }
                    }
                    _ => {}
                }
            }
            assert_eq!(draws, ["image", "background", "face", "stroke"]);
        }
    }
}

#[test]
fn ak8_tall_radio_keeps_its_center_and_inherited_clip_beside_an_image() {
    let radio = html::internal::node_element_from_parts(
        Id(3),
        html::internal::html_name("input"),
        vec![html::internal::unqualified_attribute("type", "radio")],
        vec![
            ("width".into(), "20px".into()),
            ("height".into(), "32px".into()),
        ],
        vec![],
    );
    let image = element(4, "img", &[("width", "24px"), ("height", "32px")], vec![]);
    let view = Rect::from_min_max(Pos2::new(20., 20.), Pos2::new(120., 80.));
    let frame = draw(vec![radio, image], READY, view);
    let mut circles = Vec::new();
    for shape in &frame.shapes {
        if let Shape::Circle(c) = &shape.shape {
            assert_eq!(shape.clip_rect, view);
            assert_eq!(c.center, Pos2::new(24., 40.));
            assert_eq!(c.radius, 10.);
            circles.push((c.fill, c.stroke.width));
        }
    }
    assert_eq!(
        circles,
        [(Color32::from_gray(230), 0.), (Color32::TRANSPARENT, 1.)]
    );
    let (raster, clip) = mesh(&frame);
    assert_eq!(raster.calc_bounds(), clip);
    assert_eq!(clip.left(), 34.);
}

#[test]
fn ak8_button_paints_its_label_once_without_traversing_internal_boxes() {
    for z in ["auto", "-1"] {
        let label = element(
            4,
            "span",
            &[
                ("display", "inline"),
                ("position", "relative"),
                ("z-index", z),
                ("background-color", "#112233"),
            ],
            vec![text(5, "OK")],
        );
        let button = element(
            3,
            "button",
            &[
                ("display", "inline-block"),
                ("outline-width", "2px"),
                ("outline-style", "solid"),
                ("outline-color", "#ff0000"),
            ],
            vec![label],
        );
        let image = element(6, "img", &[("width", "24px"), ("height", "24px")], vec![]);
        let frame = draw(vec![button, image], READY, Rect::EVERYTHING);
        mesh(&frame);
        assert_eq!(frame.operations.matches("replaced-kind=button").count(), 1);
        assert_eq!(frame.operations.matches("detail=outline-").count(), 4);
        for snapshot in [&frame.order, &frame.operations] {
            assert!(!snapshot.contains("node=4 "));
            assert!(!snapshot.contains("node=5 "));
        }
        let labels: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["OK"]);
    }
}

#[test]
fn ak8_nested_negative_image_uses_wrapped_inline_block_anchor_and_clip() {
    let frame = draw(
        vec![
            text(3, "lead"),
            element(
                4,
                "span",
                &[
                    ("display", "inline-block"),
                    ("width", "420px"),
                    ("overflow", "clip"),
                ],
                vec![element(
                    5,
                    "span",
                    &[
                        ("display", "inline"),
                        ("position", "relative"),
                        ("z-index", "1"),
                    ],
                    vec![
                        text(6, "before"),
                        element(
                            7,
                            "img",
                            &[
                                ("position", "relative"),
                                ("z-index", "-1"),
                                ("width", "440px"),
                                ("height", "24px"),
                            ],
                            vec![],
                        ),
                        text(8, "after"),
                    ],
                )],
            ),
        ],
        READY,
        Rect::EVERYTHING,
    );
    let (image, clip) = mesh(&frame);
    let border = frame.borders[&Id(7)];
    assert_eq!(
        image.calc_bounds().min,
        Pos2::new(10. + border.x, 20. + border.y)
    );
    assert!(border.y > 20.);
    assert!(clip.width() < 440.);
    assert_eq!(clip.height(), 24.);
    ordered(
        &frame.operations,
        &[
            "text=\"lead\"",
            "kind=inline-box",
            "kind=begin-clip",
            "replaced-kind=img",
            "kind=end-clip",
            "text=\"before\"",
            "text=\"after\"",
        ],
    );
    assert_eq!(
        frame.operations.matches("begin-clip").count(),
        frame.operations.matches("end-clip").count()
    );
    let labels: Vec<_> = frame
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Text(t) => Some(t.galley.text()),
            Shape::Mesh(_) => Some("image"),
            _ => None,
        })
        .collect();
    assert_eq!(labels, ["lead", "image", "before", "after"]);
}

#[test]
fn am2_zero_line_height_preserves_image_fallback_text() {
    fn fallback_labels(line_height: &str, state: ImageState) -> Vec<String> {
        let image = html::internal::node_element_from_parts(
            Id(3),
            html::internal::html_name("img"),
            vec![html::internal::unqualified_attribute("alt", "Preview")],
            vec![
                ("display".into(), "block".into()),
                ("width".into(), "100px".into()),
                ("height".into(), "100px".into()),
                ("line-height".into(), line_height.into()),
            ],
            vec![],
        );
        draw(vec![image], state, Rect::EVERYTHING)
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    for state in [ImageState::Missing, ImageState::Loading] {
        let normal = fallback_labels("normal", state);
        assert!(!normal.is_empty());
        assert_eq!(fallback_labels("0", state), normal);
    }
}

#[test]
fn ak8_fallback_bounds_preview_before_whitespace_and_multibyte_wrapping() {
    for (prefix, width, visible) in [
        (" ".repeat(8192), "60px", false),
        ("e".repeat(8192), "60px", true),
        ("x".repeat(1023) + "é", "60px", true),
        ("word ".repeat(2000), "50px", true),
        ("word ".repeat(2000), "1px", false),
    ] {
        let image = html::internal::node_element_from_parts(
            Id(3),
            html::internal::html_name("img"),
            vec![html::internal::unqualified_attribute(
                "alt",
                prefix + "SENTINEL",
            )],
            vec![
                ("display".into(), "block".into()),
                ("width".into(), width.into()),
                ("height".into(), "2000px".into()),
            ],
            vec![],
        );
        let frame = draw(vec![image], ImageState::Missing, Rect::EVERYTHING);
        let lines: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect();
        assert_eq!(!lines.is_empty(), visible);
        assert!(lines.len() <= 32);
        assert!(!lines.join("").contains("SENTINEL"));
        assert!(!frame.trace.contains("SENTINEL"));
        if visible {
            assert!(lines.last().unwrap().ends_with('…'));
        }
    }
}

#[test]
fn ak8_box_owned_flex_image_has_one_final_placement() {
    let frame = draw(
        vec![element(
            3,
            "div",
            &[("display", "flex"), ("width", "120px")],
            vec![
                element(
                    4,
                    "div",
                    &[("display", "block"), ("width", "30px"), ("height", "18px")],
                    vec![],
                ),
                element(5, "img", &[("width", "40px"), ("height", "12px")], vec![]),
            ],
        )],
        READY,
        Rect::EVERYTHING,
    );
    let (image, clip) = mesh(&frame);
    let dest = image.calc_bounds();
    assert_eq!(clip, dest);
    assert_eq!(dest.size(), Vec2::new(40., 12.));
    assert_eq!(dest.left(), 40.);
    assert_eq!(frame.borders[&Id(5)].x, 30.);
    assert!(frame.trace.contains("box Drawn"));
}

#[test]
fn ak8_omitted_inline_atomic_and_child_context_stay_omitted() {
    let frame = draw(
        vec![element(
            3,
            "div",
            &[("display", "block"), ("height", "1px")],
            vec![element(
                4,
                "img",
                &[
                    ("position", "relative"),
                    ("z-index", "-1"),
                    ("width", "20px"),
                    ("height", "40px"),
                ],
                vec![],
            )],
        )],
        READY,
        Rect::EVERYTHING,
    );
    assert!(frame.trace.contains("unplaced=1"), "{}", frame.trace);
    assert!(!frame.trace.contains("Drawn"));
    assert!(!frame.operations.contains("replaced-kind=img"));
    assert!(!frame.borders.contains_key(&Id(4)));
    assert!(
        !frame
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, Shape::Mesh(_)))
    );
}

#[test]
fn ak8_mixed_inline_block_omits_provisional_atomics_and_nested_slots() {
    for state in [READY, ImageState::Missing] {
        let image = |id| {
            element(
                id,
                "img",
                &[
                    ("width", "30px"),
                    ("height", "20px"),
                    ("position", "relative"),
                    ("z-index", "-1"),
                ],
                vec![],
            )
        };
        let mixed = element(
            3,
            "span",
            &[
                ("display", "inline-block"),
                ("width", "180px"),
                ("height", "40px"),
            ],
            vec![
                image(4),
                element(5, "img", &[("width", "20px"), ("height", "10px")], vec![]),
                element(
                    6,
                    "span",
                    &[("display", "inline-block"), ("width", "45px")],
                    vec![image(7)],
                ),
                element(
                    8,
                    "div",
                    &[("display", "block"), ("height", "10px")],
                    vec![],
                ),
            ],
        );
        let frame = draw(
            vec![mixed, text(9, "neighbor"), image(10)],
            state,
            Rect::EVERYTHING,
        );
        assert!(
            frame
                .trace
                .contains("seen=1 written=1 omitted=0 unplaced=3 unavailable=false"),
            "{}",
            frame.trace
        );
        assert_eq!(frame.operations.matches("replaced-kind=img").count(), 1);
        assert_eq!(frame.order.matches("kind=img").count(), 1);
        assert_eq!(frame.borders.len(), 1);
        assert!(frame.borders.contains_key(&Id(10)));
        assert_eq!(
            frame
                .shapes
                .iter()
                .filter(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text()=="neighbor"))
                .count(),
            1
        );
        if matches!(state, ImageState::Ready { .. }) {
            mesh(&frame);
        } else {
            assert!(frame.trace.contains("Missing"));
            let placeholders = frame
                .shapes
                .iter()
                .filter(|s| matches!(&s.shape, Shape::Rect(r) if r.fill==Color32::from_gray(220)));
            assert_eq!(placeholders.count(), 1);
            assert!(
                !frame
                    .shapes
                    .iter()
                    .any(|s| matches!(&s.shape, Shape::Mesh(_)))
            );
        }
    }
}

impl layout::ReplacedElementInfoProvider for Provider {
    fn resolve_image_source(&self, _: Id, source: &str) -> Option<String> {
        Some(source.to_owned())
    }
    fn intrinsic_for_img(&self, _: Id) -> Option<layout::replaced::intrinsic::IntrinsicSize> {
        None
    }
}

impl crate::input::FormControlHandler<input_core::InputValueStore> for Provider {
    fn accepts_text_focus(&self, _: Id) -> bool {
        unreachable!()
    }

    fn on_text_edit(
        &self,
        _: &mut input_core::InputValueStore,
        _: Id,
        _: input_core::TextEditCommand<'_>,
    ) -> bool {
        unreachable!()
    }

    fn accepts_control_press(&self, _: Id) -> bool {
        unreachable!()
    }

    fn on_checkable_activated(
        &self,
        _: &mut input_core::InputValueStore,
        _: Id,
        _: layout::HitKind,
    ) -> Option<bool> {
        unreachable!()
    }
}

#[test]
fn ak8_viewport_rejects_failed_walk_but_recorder_loss_is_passive() {
    use crate::paint::sequence::FAIL_NEXT_INDEX;
    use crate::viewport::*;
    let dom = Node::Document {
        id: Id(1),
        doctype: None,
        children: vec![element(
            2,
            "div",
            &[("display", "block")],
            vec![element(
                3,
                "img",
                &[("width", "40px"), ("height", "20px")],
                vec![],
            )],
        )],
    };
    let style = css::StylePhaseOutput::new(css::build_style_tree(&dom, None));
    let ctx = egui::Context::default();
    let provider = Provider(READY);
    let pass = |prior: Option<&ViewportFrameOutput>, trace: Option<&RefCell<ImageTrace>>| {
        ctx.begin_pass(egui::RawInput::default());
        let result = egui::CentralPanel::default()
            .show(&ctx, |ui| {
                let layout = ViewportRetainedLayout {
                    retained: prior.map(|f| &f.retained_layout_result.as_ref().unwrap().artifact),
                    reuse_allowed: prior.is_some(),
                    conservative_dirty_fallback: false,
                    key_seed: layout::RetainedLayoutKeySeed {
                        identity_domain: 1,
                        layout_input_generation: 1,
                        layout_style_generation: 1,
                        text_measurement_generation: 0,
                        replaced_metadata_generation: 1,
                    },
                };
                let paint = ViewportRetainedPaint {
                    retained: prior.map(|f| &f.retained_paint_result.as_ref().unwrap().artifact),
                    reuse_allowed: prior.is_some(),
                };
                execute_viewport_frame(
                    ViewportCtx::new(
                        ui,
                        &style,
                        None,
                        ViewportResourceInputs::new(&provider, &provider).with_image_trace(trace),
                        &mut InputValueStore::new(),
                        &provider,
                        &mut crate::input::InteractionState::default(),
                    )
                    .with_retained_layout(layout)
                    .with_retained_paint(paint),
                )
            })
            .inner;
        let output = ctx.end_pass();
        let meshes = output
            .shapes
            .iter()
            .filter(|s| matches!(&s.shape,Shape::Mesh(m) if m.texture_id==TEXTURE))
            .count();
        (result, meshes)
    };
    let (fresh, count) = pass(None, None);
    assert_eq!(count, 1);
    for prior in [None, Some(&fresh)] {
        let trace = RefCell::new(ImageTrace::default());
        for recorder in [None, Some(&trace)] {
            FAIL_NEXT_INDEX.set(true);
            let (failed, count) = pass(prior, recorder);
            assert!(!FAIL_NEXT_INDEX.get());
            assert_eq!(count, 0);
            assert!(failed.retained_layout_result.is_none());
            assert!(failed.retained_paint_result.is_none());
            assert!(failed.action.is_none());
        }
        // A recorder marked unavailable by the failed walk cannot collect
        // new rows. It must not prevent a subsequent complete traversal.
        assert!(
            trace
                .borrow()
                .snapshot()
                .unwrap()
                .contains("unavailable=true")
        );
        let (success, count) = pass(prior, Some(&trace));
        assert_eq!(count, 1);
        assert!(
            trace
                .borrow()
                .snapshot()
                .unwrap()
                .contains("written=0 omitted=1")
        );
        assert_eq!(
            success.retained_paint_result.unwrap().action,
            if prior.is_some() {
                ViewportPaintArtifactAction::Reused
            } else {
                ViewportPaintArtifactAction::Recomputed
            }
        );
    }
}

#[test]
fn ak8_trailing_used_borders_start_beyond_the_exact_raster() {
    for (width, used) in [
        ("1073741824px", 1073741824.),
        ("36893488147419103232px", 18446744073709551616.),
    ] {
        let image = element(
            3,
            "img",
            &[
                ("display", "block"),
                ("width", "40px"),
                ("height", "30px"),
                ("padding-right", "3px"),
                ("padding-bottom", "5px"),
                ("border-right-style", "solid"),
                ("border-right-width", width),
                ("border-right-color", "#112233"),
                ("border-bottom-style", "solid"),
                ("border-bottom-width", width),
                ("border-bottom-color", "#445566"),
            ],
            vec![],
        );
        let viewport = Rect::from_min_max(Pos2::new(12., 24.), Pos2::new(120., 140.));
        let frame = draw(vec![image], READY, viewport);
        let (raster, clip) = mesh(&frame);
        let dest = raster.calc_bounds();
        assert_eq!(
            dest,
            Rect::from_min_max(Pos2::new(10., 20.), Pos2::new(50., 50.))
        );
        assert_eq!(clip, dest.intersect(viewport));
        let side = |color| {
            frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Rect(r) if r.fill == color => Some(r.rect),
                    _ => None,
                })
                .unwrap()
        };
        let right = side(Color32::from_rgb(0x11, 0x22, 0x33));
        let bottom = side(Color32::from_rgb(0x44, 0x55, 0x66));
        assert_eq!(right.left(), dest.right() + 3.);
        assert_eq!(bottom.top(), dest.bottom() + 5.);
        assert_eq!(right.right(), right.left() + used);
        assert_eq!(bottom.bottom(), bottom.top() + used);
        for (detail, geometry) in [
            ("border-right", "rect=x=43.00 y=0.00"),
            ("border-bottom", "rect=x=0.00 y=35.00"),
        ] {
            let line = frame
                .operations
                .lines()
                .find(|line| line.contains(detail))
                .unwrap();
            assert!(line.contains(geometry), "{line}");
            let dimension = if detail == "border-right" { "w" } else { "h" };
            assert!(line.contains(&format!("{dimension}={used:.2} ")), "{line}");
        }
    }
}

fn cancellation_image(vertical: bool) -> Node {
    element(
        3,
        "img",
        &[
            ("display", "block"),
            ("width", "40px"),
            ("height", "30px"),
            ("background-color", "#314159"),
            ("outline-style", "solid"),
            ("outline-color", "#556677"),
            ("outline-width", "4px"),
            ("overflow", "clip"),
            (
                if vertical {
                    "margin-top"
                } else {
                    "margin-left"
                },
                "-1073741824px",
            ),
            (
                if vertical {
                    "padding-top"
                } else {
                    "padding-left"
                },
                "1073741824px",
            ),
            ("border-top-style", "solid"),
            ("border-top-width", "3px"),
            ("border-top-color", "#123456"),
            ("border-bottom-style", "solid"),
            ("border-bottom-width", "4px"),
            ("border-bottom-color", "#234567"),
            ("border-left-color", "#345678"),
            ("border-left-style", "solid"),
            ("border-left-width", "3px"),
            ("border-right-style", "solid"),
            ("border-right-width", "4px"),
            ("border-right-color", "#112233"),
        ],
        vec![],
    )
}

#[test]
fn ak8_negative_anchor_preserves_small_content_inset_and_border_start() {
    let image = cancellation_image(false);
    let frame = draw(vec![image], READY, Rect::EVERYTHING);
    let (raster, clip) = mesh(&frame);
    let dest = raster.calc_bounds();
    assert_eq!(clip, dest);
    assert_eq!(frame.borders[&Id(3)].x, -1073741824.);
    assert_eq!((dest.left(), dest.right()), (13., 53.));
    assert!(
        frame
            .operations
            .lines()
            .any(|line| line.contains("detail=border-right") && line.contains("rect=x=43.00 "))
    );
    let rectangles = |color| {
        frame.shapes.iter().filter_map(move |s| match &s.shape {
            Shape::Rect(r) if r.fill == color => Some(r.rect),
            _ => None,
        })
    };
    let edge = rectangles(Color32::from_rgb(0x11, 0x22, 0x33))
        .next()
        .unwrap();
    assert_eq!(edge.left(), dest.right());
    assert_eq!(
        rectangles(Color32::from_rgb(0x31, 0x41, 0x59))
            .next()
            .unwrap()
            .right(),
        edge.right()
    );
    assert!(rectangles(Color32::from_rgb(0x55, 0x66, 0x77)).any(|r| r.left() == edge.right()));
    assert!(
        frame
            .operations
            .lines()
            .any(|line| line.contains("detail=outline-right") && line.contains("rect=x=47.00 "))
    );
}

#[test]
fn ak8_large_alt_font_is_guarded_before_shaping_at_high_display_scale() {
    for (font, visible) in [("16px", true), ("1024px", false)] {
        let image = html::internal::node_element_from_parts(
            Id(3),
            html::internal::html_name("img"),
            vec![html::internal::unqualified_attribute("alt", "W")],
            vec![
                ("display".into(), "block".into()),
                ("width".into(), "120px".into()),
                ("height".into(), "2000px".into()),
                ("font-size".into(), font.into()),
            ],
            vec![],
        );
        let mut raw = egui::RawInput {
            max_texture_side: Some(2048),
            ..Default::default()
        };
        raw.viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(3.);
        let clip = Rect::from_min_max(Pos2::new(12., 22.), Pos2::new(120., 200.));
        let frame = draw_with_input(
            vec![image],
            ImageState::Missing,
            clip,
            raw,
            Pos2::new(10., 20.),
        );
        assert!(frame.trace.contains("box Missing alt=Present"));
        assert!(
            frame
                .shapes
                .iter()
                .any(|s| matches!(s.shape, Shape::Rect(_)))
        );
        assert!(frame.shapes.iter().all(|s| s.clip_rect == clip));
        let labels: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect();
        if visible {
            assert_eq!(labels, ["W"]);
        } else {
            assert!(labels.is_empty());
        }
    }
}

fn assert_cancellation_strips(frame: &Frame, vertical: bool, decoration_clip: Rect) {
    let ops = &frame.operations;
    let operation = |name: &str, end: &str| {
        assert!(
            ops.lines()
                .any(|line| line.contains(name) && line.contains(end)),
            "{name} {end}: {ops}"
        );
    };
    for name in [
        "begin-clip",
        "end-clip",
        "replaced-kind=img",
        "detail=background",
    ] {
        operation(name, "right=47.00 bottom=37.00");
    }
    let strips = |color| {
        frame.shapes.iter().filter_map(move |s| match &s.shape {
            Shape::Rect(r) if r.fill == color => {
                assert_eq!(s.clip_rect, decoration_clip);
                Some(r.rect)
            }
            _ => None,
        })
    };
    let outline = Color32::from_rgb(0x55, 0x66, 0x77);
    if vertical {
        for color in [
            Color32::from_rgb(0x34, 0x56, 0x78),
            Color32::from_rgb(0x11, 0x22, 0x33),
        ] {
            assert_eq!(strips(color).next().unwrap().bottom(), 57.);
        }
        assert_eq!(strips(outline).filter(|r| r.bottom() == 57.).count(), 2);
        assert!(strips(outline).any(|r| r.top() == 57. && r.bottom() == 61.));
        operation("detail=border-left", "bottom=37.00");
        operation("detail=outline-right", "bottom=37.00");
    } else {
        for color in [
            Color32::from_rgb(0x12, 0x34, 0x56),
            Color32::from_rgb(0x23, 0x45, 0x67),
        ] {
            assert_eq!(strips(color).next().unwrap().right(), 57.);
        }
        assert_eq!(
            strips(outline)
                .filter(|r| r.width() > 4. && r.right() == 61.)
                .count(),
            2
        );
        operation("detail=border-top", "right=47.00");
        operation("detail=outline-bottom", "right=51.00");
    }
}

#[test]
fn ak8_image_clip_and_perpendicular_strips_keep_independent_ends() {
    let dest = Rect::from_min_max(Pos2::new(13., 23.), Pos2::new(53., 53.));
    let viewport = Rect::from_min_max(Pos2::new(15., 26.), Pos2::new(49., 49.));
    for vertical in [false, true] {
        for state in [READY, ImageState::Missing] {
            for constrained in [false, true] {
                let image = cancellation_image(vertical);
                let (node, view, expected) = if constrained {
                    let parent = element(
                        4,
                        "div",
                        &[
                            ("display", "block"),
                            ("width", "34px"),
                            ("height", "24px"),
                            // Keep the image's signed margin inside the clip ancestor.
                            ("overflow", "hidden"),
                        ],
                        vec![image],
                    );
                    (
                        parent,
                        viewport,
                        Rect::from_min_max(viewport.min, Pos2::new(44., 44.)),
                    )
                } else {
                    (image, Rect::EVERYTHING, dest)
                };
                let frame = draw(vec![node], state, view);
                let border = frame.borders[&Id(3)];
                assert_eq!(if vertical { border.y } else { border.x }, -1073741824.);
                let decoration_clip = if constrained {
                    expected
                } else {
                    Rect::EVERYTHING
                };
                assert_cancellation_strips(&frame, vertical, decoration_clip);
                assert!(
                    frame
                        .trace
                        .contains("destination=[13.000,23.000,53.000,53.000]")
                );
                assert!(frame.trace.contains(if constrained {
                    "clip=[15.000,26.000,44.000,44.000]"
                } else {
                    "clip=[13.000,23.000,53.000,53.000]"
                }));
                if matches!(state, ImageState::Ready { .. }) {
                    let (raster, clip) = mesh(&frame);
                    assert_eq!(clip, expected);
                    assert_eq!(raster.calc_bounds(), dest);
                    assert_eq!(raster.vertices.len(), 4);
                    for vertex in &raster.vertices {
                        assert_eq!(
                            vertex.uv,
                            Pos2::new((vertex.pos.x - 13.) / 40., (vertex.pos.y - 23.) / 30.)
                        );
                    }
                } else {
                    assert!(frame.trace.contains("box Missing"));
                    assert!(
                        frame.shapes.iter().all(
                            |s| !matches!(&s.shape, Shape::Mesh(m) if m.texture_id == TEXTURE)
                        )
                    );
                    assert!(frame.shapes.iter().any(|s| {
                        matches!(&s.shape, Shape::Rect(r) if r.rect == dest && r.fill == Color32::from_rgb(0x31, 0x41, 0x59))
                            && s.clip_rect == expected
                    }));
                }
            }
        }
    }
}

fn scrolled_image(margin: &str, padding: &str) -> Vec<Node> {
    vec![
        element(
            3,
            "img",
            &[
                ("display", "block"),
                ("margin-top", margin),
                ("padding-top", padding),
                ("padding-bottom", "5px"),
                ("width", "40px"),
                ("height", "30px"),
                ("overflow", "clip"),
                ("background-color", "#314159"),
                ("border-top-style", "solid"),
                ("border-top-width", "1px"),
                ("border-top-color", "#123456"),
                ("border-bottom-style", "solid"),
                ("border-bottom-width", "2px"),
                ("border-bottom-color", "#234567"),
                ("outline-style", "solid"),
                ("outline-color", "#556677"),
                ("outline-width", "4px"),
            ],
            vec![],
        ),
        // Leave enough document below the image for this scroll position.
        element(
            4,
            "div",
            &[("display", "block"), ("height", "2048px")],
            vec![],
        ),
    ]
}

fn assert_scrolled_content(frame: &Frame, ready: bool, dest: Rect, clip: Rect) {
    assert!(
        frame.trace.contains(&format!(
            "destination=[10.000,{:.3},50.000,{:.3}] clip=[{:.3},{:.3},{:.3},{:.3}]",
            dest.top(),
            dest.bottom(),
            clip.left(),
            clip.top(),
            clip.right(),
            clip.bottom()
        )),
        "{}",
        frame.trace
    );
    if ready {
        let (raster, actual_clip) = mesh(frame);
        assert_eq!(raster.calc_bounds(), dest);
        assert_eq!(actual_clip, clip);
        assert_eq!(raster.vertices.len(), 4);
        for vertex in &raster.vertices {
            assert_eq!(
                vertex.uv,
                Pos2::new(
                    (vertex.pos.x - 10.) / 40.,
                    (vertex.pos.y - dest.top()) / 30.
                )
            );
        }
    } else {
        assert!(frame.trace.contains("box Missing"));
        assert!(
            frame
                .shapes
                .iter()
                .all(|s| !matches!(&s.shape, Shape::Mesh(m) if m.texture_id == TEXTURE))
        );
        assert!(frame.shapes.iter().any(|s| {
            matches!(&s.shape, Shape::Rect(r) if r.rect == dest && r.fill == Color32::from_rgb(0x31, 0x41, 0x59))
                && s.clip_rect == clip
        }));
    }
}

#[test]
fn ak8_scrolled_image_keeps_insets_extents_and_outline_through_translation() {
    let origin = Pos2::new(10., -1073741568.);
    let viewport = Rect::from_min_max(Pos2::ZERO, Pos2::new(640., 480.));
    let partial = Rect::from_min_max(Pos2::new(12., 264.), Pos2::new(46., 279.));
    let rect = |left, top, right, bottom| {
        Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, bottom))
    };
    // 2^30 is 256 points below the viewport's top. The first two cases
    // reach it via padding, the last via the border anchor itself.
    for (margin, padding, anchor, top, bottom) in [
        ("-1px", "1073741824px", -1., 256., 286.),
        ("0px", "1073741824px", 0., 257., 287.),
        ("1073741824px", "3px", 1073741824., 260., 290.),
    ] {
        let dest = rect(10., top, 50., bottom);
        let unscrolled = draw(scrolled_image(margin, padding), READY, viewport);
        for state in [READY, ImageState::Missing] {
            for (view, clip) in [(viewport, dest), (partial, partial)] {
                let frame = draw_with_input(
                    scrolled_image(margin, padding),
                    state,
                    view,
                    egui::RawInput::default(),
                    origin,
                );
                assert!(frame.content_height + origin.y >= viewport.bottom());
                assert_eq!(frame.borders[&Id(3)].y, anchor);
                assert_eq!(frame.borders, unscrolled.borders);
                assert_eq!(frame.operations, unscrolled.operations);
                assert_eq!(frame.order, unscrolled.order);
                assert_scrolled_content(
                    &frame,
                    matches!(state, ImageState::Ready { .. }),
                    dest,
                    clip,
                );
                let painted = |color, bounds| {
                    frame.shapes.iter().any(|s| {
                        matches!(&s.shape, Shape::Rect(r) if r.fill == color && r.rect == bounds)
                            && s.clip_rect == view
                    })
                };
                let outline = Color32::from_rgb(0x55, 0x66, 0x77);
                assert!(painted(
                    Color32::from_rgb(0x31, 0x41, 0x59),
                    rect(10., origin.y + anchor, 50., bottom + 7.)
                ));
                assert!(painted(
                    Color32::from_rgb(0x23, 0x45, 0x67),
                    rect(10., bottom + 5., 50., bottom + 7.)
                ));
                assert!(painted(outline, rect(6., bottom + 7., 54., bottom + 11.)));
                if anchor > 0. {
                    assert!(painted(
                        Color32::from_rgb(0x12, 0x34, 0x56),
                        rect(10., 256., 50., 257.)
                    ));
                    assert!(painted(outline, rect(6., 252., 54., 256.)));
                    assert!(painted(outline, rect(6., 256., 10., 297.)));
                    assert!(painted(outline, rect(50., 256., 54., 297.)));
                }
            }
        }
    }
}

fn wrapped_image(clipped: bool) -> Vec<Node> {
    let image = element(
        6,
        "img",
        &[
            ("display", "block"),
            ("width", "40px"),
            ("height", "30px"),
            ("background-color", "#314159"),
            ("overflow", "clip"),
            ("border-bottom-style", "solid"),
            ("border-bottom-width", "2px"),
            ("border-bottom-color", "#234567"),
            ("outline-style", "solid"),
            ("outline-width", "4px"),
            ("outline-color", "#556677"),
        ],
        vec![],
    );
    let child = if clipped {
        element(
            7,
            "div",
            &[
                ("display", "block"),
                ("width", "34px"),
                ("height", "24px"),
                ("overflow", "clip"),
            ],
            vec![image],
        )
    } else {
        image
    };
    vec![
        element(
            3,
            "div",
            &[("display", "block"), ("width", "440px")],
            vec![
                element(
                    4,
                    "span",
                    &[
                        ("display", "inline-block"),
                        ("width", "420px"),
                        ("height", "1073741824px"),
                    ],
                    vec![],
                ),
                element(
                    5,
                    "span",
                    &[
                        ("display", "inline-block"),
                        ("width", "100px"),
                        ("height", "90px"),
                        ("padding-top", "40px"),
                        ("background-color", "#102030"),
                        ("overflow", "clip"),
                    ],
                    vec![
                        child,
                        element(
                            8,
                            "div",
                            &[
                                ("display", "block"),
                                ("width", "12px"),
                                ("height", "6px"),
                                ("background-color", "#abcdef"),
                            ],
                            vec![],
                        ),
                    ],
                ),
            ],
        ),
        element(
            9,
            "div",
            &[("display", "block"), ("height", "2048px")],
            vec![],
        ),
    ]
}

#[test]
fn ak8_scrolled_wrapped_inline_block_preserves_local_image_and_clip_offsets() {
    // The line starts 4px inside the host. Its second fragment wraps to
    // 2^30, where adding the child's 40px local inset in f32 would lose it.
    let origin = Pos2::new(6., -1073741568.);
    let rect = |x, y, w, h| Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
    let viewport = rect(0., 0., 640., 480.);
    let parent = rect(10., 256., 100., 130.);
    let dest = rect(10., 296., 40., 30.);
    for clipped in [false, true] {
        let ancestor = if clipped {
            rect(10., 296., 34., 24.)
        } else {
            parent
        };
        let unscrolled = draw(wrapped_image(clipped), READY, viewport);
        for state in [READY, ImageState::Missing] {
            for view in [viewport, dest, rect(13., 299., 35., 25.)] {
                let frame = draw_with_input(
                    wrapped_image(clipped),
                    state,
                    view,
                    egui::RawInput::default(),
                    origin,
                );
                assert!(frame.content_height + origin.y >= viewport.bottom());
                assert_eq!(frame.operations, unscrolled.operations);
                assert_eq!(frame.order, unscrolled.order);
                assert_eq!(frame.borders, unscrolled.borders);
                let border = frame.borders[&Id(6)];
                assert_eq!((border.x, border.y), (4., 1073741824.));
                assert_eq!((border.width, border.height), (40., 32.));
                let clip = view.intersect(ancestor);
                assert_scrolled_content(
                    &frame,
                    matches!(state, ImageState::Ready { .. }),
                    dest,
                    clip.intersect(dest),
                );
                let painted = |color, bounds, scope| {
                    frame.shapes.iter().any(|s| {
                        matches!(&s.shape, Shape::Rect(r) if r.fill == color && r.rect == bounds)
                            && s.clip_rect == scope
                    })
                };
                assert!(painted(Color32::from_rgb(0x10, 0x20, 0x30), parent, view));
                assert!(painted(
                    Color32::from_rgb(0x31, 0x41, 0x59),
                    rect(10., 296., 40., 32.),
                    clip
                ));
                assert!(painted(
                    Color32::from_rgb(0x23, 0x45, 0x67),
                    rect(10., 326., 40., 2.),
                    clip
                ));
                assert!(painted(
                    Color32::from_rgb(0x55, 0x66, 0x77),
                    rect(6., 328., 48., 4.),
                    clip
                ));
                let next_y = if clipped { 320. } else { 328. };
                assert!(painted(
                    Color32::from_rgb(0xab, 0xcd, 0xef),
                    rect(10., next_y, 12., 6.),
                    view.intersect(parent)
                ));
            }
        }
    }
}

#[test]
fn ak8_nested_fragment_offsets_survive_opposing_anchors_and_scroll() {
    let point = |x, y| Rectangle {
        x,
        y,
        width: 1.,
        height: 1.,
    };
    // At the AK7 length limit even one f64 sum loses the inner displacement.
    let large = 2_f32.powi(64);
    let outer = Offset::default()
        .anchor(point(large, -large), point(0., 0.))
        .unwrap();
    let inner = outer.anchor(point(5., 7.), point(2., 11.)).unwrap();
    let local = point(40., 20.);
    let scrolled = inner.with_origin([-large, large]).place(local);
    assert_eq!(scrolled, point(43., 16.));
    let nested = inner.anchor(point(0., 0.), point(large, -large)).unwrap();
    assert_eq!(nested.place(local), scrolled);
}

#[test]
fn ak8_ordinary_box_strips_share_the_translated_clip_edges() {
    let view = Rect::from_min_max(Pos2::ZERO, Pos2::new(440., 300.));
    let rect = |x, y, right, bottom| Rect::from_min_max(Pos2::new(x, y), Pos2::new(right, bottom));
    // Both Layout extents round to 2^30 + 128, even with trailing borders.
    // The child's margins cancel the parent's negative position on both axes.
    // The clipping parent establishes a BFC so their vertical margins stay separate.
    for bordered in [false, true] {
        for state in [READY, ImageState::Missing] {
            let size = if bordered { "144px" } else { "128px" };
            let image = element(
                4,
                "img",
                &[
                    ("display", "block"),
                    ("margin-left", "1073741824px"),
                    ("margin-top", "1073741824px"),
                    ("width", size),
                    ("height", size),
                ],
                vec![],
            );
            let style = if bordered { "solid" } else { "none" };
            let parent = element(
                3,
                "div",
                &[
                    ("display", "block"),
                    ("margin-left", "-1073741824px"),
                    ("margin-top", "-1073741824px"),
                    ("width", "1073741952px"),
                    ("height", "1073741952px"),
                    ("overflow", "hidden"),
                    ("background-color", "#102030"),
                    ("border-right-style", style),
                    ("border-right-width", "3px"),
                    ("border-right-color", "#123456"),
                    ("border-bottom-style", style),
                    ("border-bottom-width", "5px"),
                    ("border-bottom-color", "#234567"),
                    ("outline-style", "solid"),
                    ("outline-width", "4px"),
                    ("outline-color", "#556677"),
                ],
                vec![image],
            );
            let frame = draw(vec![parent], state, view);
            let painted = |color, bounds, clip| {
                frame.shapes.iter().any(|s| {
                    matches!(&s.shape, Shape::Rect(r) if r.fill == color && r.rect == bounds)
                        && s.clip_rect == clip
                })
            };
            let start = -1073741824.;
            let background = Color32::from_rgb(0x10, 0x20, 0x30);
            let outline = Color32::from_rgb(0x55, 0x66, 0x77);
            assert!(painted(background, rect(start, start, 138., 148.), view));
            assert!(painted(outline, rect(138., start, 142., 148.), view));
            assert!(painted(outline, rect(start, 148., 142., 152.), view));
            let operation = |detail: &str, geometry: &str| {
                let mut lines = frame.operations.lines();
                assert!(lines.any(|op| op.contains(detail) && op.contains(geometry)));
            };
            let extent = "w=1073741952.00 h=1073741952.00";
            operation("detail=background", extent);
            operation("kind=begin-clip", extent);
            operation("kind=end-clip", extent);
            operation("detail=outline-right", "rect=x=128.00 ");
            operation("detail=outline-bottom", "right=132.00 bottom=132.00");
            if bordered {
                let right = Color32::from_rgb(0x12, 0x34, 0x56);
                let bottom = Color32::from_rgb(0x23, 0x45, 0x67);
                assert!(painted(right, rect(135., start, 138., 148.), view));
                assert!(painted(bottom, rect(start, 143., 138., 148.), view));
                operation("detail=border-right", "rect=x=125.00 ");
                operation("detail=border-bottom", " y=123.00 ");
            }
            let clip = rect(10., 20., 138., 148.);
            let dest = if bordered {
                rect(10., 20., 154., 164.)
            } else {
                clip
            };
            if matches!(state, ImageState::Ready { .. }) {
                let (raster, actual_clip) = mesh(&frame);
                assert_eq!(raster.calc_bounds(), dest);
                assert_eq!(actual_clip, clip);
            } else {
                assert!(frame.trace.contains("box Missing"));
                assert!(painted(Color32::from_gray(220), dest, clip));
            }
        }
    }
}

#[test]
fn ak8_list_marker_keeps_origin_when_padding_cancels_margins() {
    let view = Rect::from_min_max(Pos2::new(10., 20.), Pos2::new(450., 220.));
    for (margin, padding, content_x) in [
        ("0px", "32px", 42.),
        ("-1073741824px", "1073741952px", 138.),
    ] {
        let item = element(
            4,
            "li",
            &[
                ("margin-top", "-1073741824px"),
                ("padding-top", "1073741824px"),
                ("margin-left", margin),
                ("padding-left", padding),
                ("width", "200px"),
                ("height", "128px"),
            ],
            vec![text(5, "Item")],
        );
        let frame = draw(vec![element(3, "ul", &[], vec![item])], READY, view);
        let marker = frame.shapes.iter().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "•" => {
                assert_eq!(s.clip_rect, view);
                Some(t)
            }
            _ => None,
        });
        let marker = marker.expect("unordered list marker");
        assert_eq!(marker.pos.y, 20.);
        assert_eq!(marker.pos.x, content_x - marker.galley.size().x - 4.);
        let operation = frame
            .operations
            .lines()
            .find(|op| op.contains("kind=draw-list-marker"))
            .unwrap();
        assert!(operation.contains(" y=0.00 "));
    }
}

#[test]
fn ak8_scrolled_underline_keeps_the_offset_from_its_fragment_baseline() {
    let block = element(
        3,
        "div",
        &[
            ("display", "block"),
            ("margin-top", "67108864px"),
            ("height", "128px"),
            ("font-size", "20px"),
            ("text-decoration-line", "underline"),
            ("color", "#102030"),
        ],
        vec![text(4, "run")],
    );
    let tail = element(5, "div", &[("height", "2048px")], vec![]);
    let frame = draw_with_input(
        vec![block, tail],
        READY,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(640., 480.)),
        egui::RawInput::default(),
        Pos2::new(10., -67108608.),
    );
    let index = frame
        .shapes
        .iter()
        .position(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "run"))
        .unwrap();
    let Shape::Rect(line) = &frame.shapes[index - 1].shape else {
        panic!("underline must immediately precede the text");
    };
    // The document baseline rounds to 2^26 + 16. The 2px fallback font
    // underline offset survives projection into the viewport.
    assert_eq!(line.fill, Color32::from_rgb(0x10, 0x20, 0x30));
    assert_eq!(line.rect.top(), 274.0);
    assert_eq!(line.rect.height(), 1.0);
    let mut ops = frame.operations.lines();
    let underline = ops
        .find(|op| op.contains("detail=text-decoration"))
        .unwrap();
    let text = ops.next().unwrap();
    assert!(text.contains("text=\"run\""));
    assert!(underline.contains("detail=text-decoration"));
    assert!(underline.contains(" y=67108880.00 "));
    let source = text.split_once("source=").unwrap().1;
    assert!(underline.contains(source.split_once(" rect=").unwrap().0));
}

#[test]
fn ak9_contained_poster_projection_clipping_and_transparency() {
    for (width, height, expected, inset) in [
        ("100px", "100px", [100., 50.], [0., 25.]),
        ("140px", "40px", [80., 40.], [30., 0.]),
        ("40px", "120px", [40., 20.], [0., 50.]),
    ] {
        let video = || {
            element(
                3,
                "video",
                &[
                    ("display", "block"),
                    ("width", width),
                    ("height", height),
                    ("margin-left", "-1073741824px"),
                    ("padding-left", "1073741824px"),
                    ("border-right-width", "3px"),
                    ("border-right-style", "solid"),
                    ("border-right-color", "#112233"),
                    ("background-color", "#314159"),
                ],
                vec![text(4, "hidden")],
            )
        };
        let full = draw(vec![video()], READY, Rect::EVERYTHING);
        let (raster, clip) = mesh(&full);
        let rect = raster.calc_bounds();
        assert_eq!(rect.size(), Vec2::from(expected));
        assert_eq!(rect.min, Pos2::new(10. + inset[0], 20. + inset[1]));
        assert_eq!(clip, rect);
        assert!(full.trace.contains("poster[0]"));
        let partial = rect.shrink(5.);
        let cropped = draw(vec![video()], READY, partial);
        let (raster, clip) = mesh(&cropped);
        assert_eq!(raster.calc_bounds(), rect);
        assert_eq!(clip, partial);
        assert!(raster.vertices.iter().any(|v| v.uv == Pos2::ZERO));
        assert!(raster.vertices.iter().any(|v| v.uv == Pos2::new(1., 1.)));
        for state in [
            ImageState::Missing,
            ImageState::Loading,
            ImageState::Decoding,
            ImageState::Suppressed,
            ImageState::Error(ImageFailure::Malformed),
        ] {
            let fallback = draw(vec![video()], state, Rect::EVERYTHING);
            assert!(fallback.trace.contains("transparent"));
            assert!(fallback.operations.contains("detail=border-right"));
            assert!(fallback.shapes.iter().any(|s| matches!(
                &s.shape,
                Shape::Rect(r) if r.fill == Color32::from_rgb(0x11, 0x22, 0x33)
                    && r.rect.width() == 3.
            )));
            assert!(fallback.shapes.iter().any(
                |s| matches!(&s.shape,Shape::Rect(r) if r.fill==Color32::from_rgb(0x31,0x41,0x59))
            ));
            assert!(!fallback.shapes.iter().any(|s| matches!(
                &s.shape,
                Shape::Text(_) | Shape::Mesh(_) | Shape::LineSegment { .. }
            )));
        }
    }
    let empty = draw(
        vec![element(3, "video", &[("width", "0px")], vec![])],
        READY,
        Rect::EVERYTHING,
    );
    assert!(!empty.trace.contains("Drawn"));
    assert!(poster_size([100., 100.], [0, 1]).is_none());
}

#[test]
fn ak9_poster_center_survives_large_viewport_cancellation() {
    // At 2^59 even a double cannot retain a 25px or 50px offset from center.
    let huge = "1152921504606846976px";
    let half = 2_f32.powi(59);
    for (width, height, origin, min) in [
        ("100px", huge, Pos2::new(0., -half), Pos2::new(64., 39.)),
        (huge, "50px", Pos2::new(-half, 0.), Pos2::new(14., 64.)),
    ] {
        let expected = Rect::from_min_size(min, Vec2::new(100., 50.));
        for clip in [Rect::EVERYTHING, expected.shrink(5.)] {
            let video = element(
                3,
                "video",
                &[
                    ("display", "block"),
                    ("width", width),
                    ("height", height),
                    ("padding-left", "64px"),
                    ("padding-top", "64px"),
                ],
                vec![],
            );
            let frame = draw_with_input(vec![video], READY, clip, Default::default(), origin);
            let (raster, visible) = mesh(&frame);
            assert_eq!(raster.calc_bounds(), expected);
            assert_eq!(visible, expected.intersect(clip));
            assert!(raster.vertices.iter().any(|v| v.uv == Pos2::ZERO));
            assert!(raster.vertices.iter().any(|v| v.uv == Pos2::new(1., 1.)));
        }
    }
}

#[test]
fn aq5_placeholder_status_has_its_own_physical_budget() {
    const EXTREME_SCALE: f32 = 64.;
    for (state, expected) in [
        (ImageState::Missing, None),
        (ImageState::Loading, Some("Loading…")),
        (ImageState::Decoding, Some("Loading…")),
        (
            ImageState::Error(ImageFailure::Malformed),
            Some("Failed to load image"),
        ),
    ] {
        for (scale, font, expected_px, show_status, show_alt) in [
            (3., "25vw", 200., true, false),
            (1., "25vw", 200., true, true),
            (3., "2vw", 16., true, true),
            (EXTREME_SCALE, "0.5vw", 4., false, true),
            (EXTREME_SCALE, "25vw", 200., false, false),
        ] {
            let image = html::internal::node_element_from_parts(
                Id(3),
                html::internal::html_name("img"),
                vec![
                    html::internal::unqualified_attribute("src", "PRIVATE"),
                    html::internal::unqualified_attribute("alt", "W"),
                    html::internal::unqualified_attribute(
                        "style",
                        format!("display:block;width:400px;height:500px;font-size:{font}"),
                    ),
                ],
                vec![],
                vec![],
            );
            let dom = Node::Document {
                id: Id(1),
                doctype: None,
                children: vec![html::internal::node_element_from_parts(
                    Id(2),
                    html::internal::html_name("section"),
                    vec![html::internal::unqualified_attribute(
                        "style",
                        "display:block;width:440px",
                    )],
                    vec![],
                    vec![image],
                )],
            };
            let computed = crate::text_measurer::compute_screen_styles(&dom);
            let style = computed.entries()[1].style();
            assert!(style.depends_on_viewport(css::PropertyId::FontSize));
            assert_eq!(style.font_size(), css::Length::Px(expected_px));
            let styled = css::build_style_tree_from_computed_styles(&dom, &computed).unwrap();
            let mut raw = egui::RawInput {
                max_texture_side: Some(2048),
                ..Default::default()
            };
            raw.viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let clip = Rect::from_min_max(Pos2::new(12., 22.), Pos2::new(400., 400.));
            let origin = Pos2::new(10., 20.);
            let destination = Rect::from_min_size(origin, egui::vec2(400., 500.));
            let ctx = egui::Context::default();
            if scale == EXTREME_SCALE {
                // At extreme scale, avoid rasterizing unrelated UI fonts before
                // the placeholder can exercise its own admission checks.
                ctx.options_mut(|options| options.preload_font_glyphs = false);
            }
            let frame = draw_styled(&ctx, &styled, state, clip, raw, origin);
            assert!(frame.shapes.iter().any(|s| {
                matches!(&s.shape, Shape::Rect(r) if r.rect == destination && r.fill != Color32::TRANSPARENT)
            }));
            assert!(frame.shapes.iter().all(|s| s.clip_rect == clip));
            let labels: Vec<_> = frame
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect();
            let mut want = Vec::new();
            if show_status {
                want.extend(expected);
            }
            if show_alt {
                want.push("W");
            }
            assert_eq!(labels, want);
            if show_alt && !show_status {
                // Omitting the status leaves the first line available for alt.
                assert!(frame.shapes.iter().any(|s| matches!(
                    &s.shape,
                    Shape::Text(t) if t.galley.text() == "W" && t.pos == destination.shrink(6.).min
                )));
            }
        }
    }
}

#[test]
fn am9_frame_replays_decorations_with_positioned_runs_and_line_breaks() {
    let block = element(
        3,
        "div",
        &[
            ("display", "block"),
            ("color", "#a00000"),
            ("font-size", "20px"),
            ("text-align", "right"),
            ("text-decoration-line", "underline"),
            ("text-decoration-thickness", "10%"),
        ],
        vec![
            text(4, "A "),
            element(
                5,
                "span",
                &[
                    ("position", "relative"),
                    ("left", "9px"),
                    ("z-index", "2"),
                    ("color", "#0000a0"),
                    (
                        "text-decoration-line",
                        "underline overline line-through blink",
                    ),
                    ("text-decoration-style", "double"),
                    ("text-decoration-color", "#008000"),
                    ("text-decoration-thickness", "3px"),
                ],
                vec![text(6, "B"), element(7, "br", &[], vec![]), text(8, "C")],
            ),
            element(9, "img", &[("width", "20px"), ("height", "10px")], vec![]),
            element(
                10,
                "span",
                &[("display", "inline-block")],
                vec![text(11, "E")],
            ),
            text(12, "D"),
        ],
    );
    let frame = draw(vec![block], READY, Rect::EVERYTHING);
    let red = Color32::from_rgb(0xa0, 0, 0);
    let green = Color32::from_rgb(0, 0x80, 0);
    let strokes: Vec<_> = frame
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            Shape::Rect(stroke) if [red, green].contains(&stroke.fill) => Some(stroke),
            _ => None,
        })
        .collect();
    // A, the internal space, both positioned text fragments, and D.
    assert_eq!(
        strokes.iter().filter(|stroke| stroke.fill == red).count(),
        5
    );
    assert_eq!(
        strokes.iter().filter(|stroke| stroke.fill == green).count(),
        12
    );
    let mut run_tops = Vec::new();
    for letter in ["B", "C"] {
        let (index, run) = frame
            .shapes
            .iter()
            .enumerate()
            .find_map(|(index, item)| match &item.shape {
                Shape::Text(run) if run.galley.text() == letter => Some((index, run)),
                _ => None,
            })
            .expect("positioned run");
        run_tops.push(run.pos.y);
        for (index, color, thickness) in [
            (index - 5, red, 2.0),
            (index - 4, green, 3.0),
            (index - 3, green, 3.0),
            (index - 2, green, 3.0),
            (index - 1, green, 3.0),
            (index + 1, green, 3.0),
            (index + 2, green, 3.0),
        ] {
            let Shape::Rect(stroke) = &frame.shapes[index].shape else {
                panic!("stroke must replay in the positioned text slot");
            };
            assert_eq!(stroke.fill, color);
            assert_eq!(stroke.rect.left(), run.pos.x);
            assert_eq!(stroke.rect.height(), thickness);
        }
    }
    assert!(run_tops[1] > run_tops[0]);
    assert!(frame.operations.contains("line=overline origin=box#"));
    assert!(frame.operations.contains("line=line-through origin=box#"));
    assert_eq!(
        frame.operations.matches("detail=text-decoration").count(),
        strokes.len()
    );
}
