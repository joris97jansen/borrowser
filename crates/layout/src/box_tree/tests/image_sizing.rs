use super::support::*;
use crate::inline::InlineFragment;
use crate::{
    LayoutPhaseInput, LayoutPhaseOutput, Rectangle, RetainedLayoutArtifact, RetainedLayoutKeySeed,
    layout_document, layout_inline_for_paint,
};
use css::{ComputedValue, Length, PropertyId};
use html::{ElementNamespace, internal::Id};

fn layout<'s, 'd>(tree: &'s css::StyledNode<'d>) -> LayoutPhaseOutput<'s, 'd> {
    layout_document(LayoutPhaseInput::new(tree, 320., &TestMeasurer, None))
}

fn flow(children: Vec<html::Node>) -> html::Node {
    doc(vec![
        element(2, "div", vec![("width", "100px")], children),
        element(4, "div", vec![("height", "13px")], vec![]),
    ])
}

#[test]
fn ak7_tall_final_fragment_and_wrapped_continuation_set_auto_height() {
    for wrapped in [false, true] {
        let mut children = vec![element(
            3,
            "img",
            vec![("width", "10px"), ("height", "1000001px")],
            vec![],
        )];
        if wrapped {
            children.push(element(
                5,
                "img",
                vec![("width", "95px"), ("height", "27px")],
                vec![],
            ));
            children.push(text(6, "after"));
        }
        let dom = flow(children);
        let styled = css::build_style_tree(&dom, None);
        let output = layout(&styled);
        let parent = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
        let following = find_layout_by_direct_node_id(output.root(), Id(4)).unwrap();
        let lines = layout_inline_for_paint(&TestMeasurer, parent.rect, parent);
        assert_eq!(lines.len(), if wrapped { 3 } else { 1 });
        let rect = lines[0].fragments[0].paint_rect.rect();
        assert_eq!((rect.width, rect.height), (10., 1_000_001.));
        assert_eq!(lines[0].baseline, rect.y + rect.height);
        assert!(lines[0].rect.height > rect.height);
        let last = lines.last().unwrap().rect;
        assert!(parent.rect.y + parent.rect.height >= last.y + last.height);
        assert!(following.rect.y >= parent.rect.y + parent.rect.height);
    }
}

#[test]
fn ak7_wrapped_image_lines_preserve_cumulative_height_and_first_inset() {
    // At 2^29 the projected y coordinates are 64px apart. The descent,
    // two short lines and both insets together contribute exactly 64px.
    let images = [(60, 536_870_912), (60, 23), (60, 24)];
    assert_wrapped_images(100, &images, 536_870_976., 0);
}

#[test]
fn ak7_wrapped_image_baseline_and_extent_round_once_at_midpoints() {
    let high = 1_u64 << 60;
    let half = 1_u64 << 36;
    // The second baseline and the parent extent are 7px and 14px above
    // the midpoint. Both differences disappear in a binary64 subtotal.
    let images = [(60, high), (60, half)];
    assert_wrapped_images(100, &images, (high + 2 * half) as f32, 0);

    // Three descents and two insets contribute 17px. Complete the exact
    // midpoint from representable heights with even and odd lower neighbors.
    for lower in [high, high + 2 * half] {
        let images = [(60, lower), (60, half - 4096), (60, 4096 - 17)];
        assert_wrapped_images(100, &images, (lower + half) as f32, 0);
    }
}

#[test]
fn ak7_image_wrap_uses_remaining_width_before_coordinate_rounding() {
    let wide = 536_870_912;
    assert_wrapped_images(wide, &[(wide, 25), (24, 25)], 64., 1);
    // An earlier small advance must also count when the next width is
    // large enough to absorb both the advance and the insets in f64.
    let wide = 1_u64 << 60;
    assert_wrapped_images(wide, &[(24, 25), (wide, 25)], 64., 1);
}

fn assert_wrapped_images(width: u64, sizes: &[(u64, u64)], height: f32, hit_line: usize) {
    let width_px = format!("{width}px");
    let style = vec![
        ("display", "block"),
        ("width", width_px.as_str()),
        ("font-size", "10px"),
    ];
    let images = sizes
        .iter()
        .enumerate()
        .map(|(i, (w, h))| {
            let w = format!("{w}px");
            let h = format!("{h}px");
            let size = vec![("width", w.as_str()), ("height", h.as_str())];
            element(5 + i as u32, "img", size, vec![])
        })
        .collect();
    let dom = doc(vec![
        element(2, "div", style, images),
        element(4, "div", vec![("height", "13px")], vec![]),
    ]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    let retained = retain(&output).materialize(&styled).unwrap();
    assert_eq!(
        output.to_sizing_debug_snapshot(),
        retained.to_sizing_debug_snapshot()
    );
    for result in [&output, &retained] {
        let parent = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
        let following = find_layout_by_direct_node_id(result.root(), Id(4)).unwrap();
        let rect = content_rect(parent);
        assert_eq!((rect.x, rect.y), (0., 0.));
        assert_eq!((rect.width, rect.height), (width as f32, height));
        let block = parent.used_content_size.unwrap().block();
        let auto = crate::SizeResolutionReason::AutoContentBased;
        assert_eq!(block.preferred_reason(), auto);
        assert_eq!(block.value().get(), height);
        assert_eq!(parent.rect.height, height);
        assert_eq!(following.rect.y, height);

        let lines = layout_inline_for_paint(&TestMeasurer, rect, parent);
        assert_eq!(lines.len(), sizes.len());
        // Compute the expected coordinates in integer CSS px, rounding
        // each output only once. The 10px font contributes 3px descent.
        let mut top = 4;
        for (i, (line, &(w, h))) in lines.iter().zip(sizes).enumerate() {
            let expected = Rectangle {
                x: 4.,
                y: top as f32,
                width: w as f32,
                height: h as f32,
            };
            assert_eq!((line.rect.x, line.rect.y), (4., top as f32));
            assert_eq!(line.rect.width, w as f32);
            assert_eq!(line.rect.height, (h + 3) as f32);
            assert_eq!(line.baseline, (top + h) as f32);
            assert_eq!(line.fragments.len(), 1);
            let fragment = &line.fragments[0];
            assert_eq!(fragment.ascent, h as f32);
            assert_eq!(fragment.paint_rect.rect(), expected);
            assert_eq!(fragment.advance_rect.rect(), expected);
            if i == hit_line {
                let point = (5., expected.y + 1.);
                let hit = crate::hit_test(parent, point, &TestMeasurer).unwrap();
                assert_eq!(hit.kind, crate::HitKind::Image);
                assert_eq!(hit.node_id, Id(5 + i as u32));
                assert_eq!(hit.fragment_rect, expected);
            }
            top += h + 3;
        }
        assert_eq!((top + 4) as f32, height);
    }
}

#[test]
fn ak7_subpixel_advance_survives_large_remaining_width_and_insets() {
    let wide = 1_u64 << 60;
    let half = 1_u64 << 36;
    let width_px = format!("{wide}px");
    let second = format!("{}px", wide - half);
    let third = format!("{}px", half - 4096);
    // The last three widths consume exactly the space between the insets.
    // Any positive first advance must move the last image to a new line.
    for (first, advance, count, height) in [
        ("0px", 0., 1, 36.),
        ("0.0000000000000001px", 1e-16_f32, 2, 64.),
    ] {
        let style = vec![
            ("display", "block"),
            ("width", width_px.as_str()),
            ("font-size", "10px"),
        ];
        let widths = [first, second.as_str(), third.as_str(), "4088px"];
        let images = widths
            .into_iter()
            .enumerate()
            .map(|(i, width)| {
                let size = vec![("width", width), ("height", "25px")];
                element(5 + i as u32, "img", size, vec![])
            })
            .collect();
        let dom = doc(vec![
            element(2, "div", style, images),
            element(4, "div", vec![("height", "13px")], vec![]),
        ]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout(&styled);
        let retained = retain(&output).materialize(&styled).unwrap();
        for result in [&output, &retained] {
            let parent = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
            let following = find_layout_by_direct_node_id(result.root(), Id(4)).unwrap();
            let rect = content_rect(parent);
            assert_eq!(rect.width, wide as f32);
            let lines = layout_inline_for_paint(&TestMeasurer, rect, parent);
            let widths = [advance, (wide - half) as f32, (half - 4096) as f32, 4088.];
            let fragments = lines.iter().flat_map(|line| &line.fragments);
            for (fragment, width) in fragments.zip(widths) {
                assert_eq!(fragment.advance_rect.rect().width, width);
                assert_eq!(fragment.paint_rect.rect().width, width);
            }
            assert_eq!(lines.len(), count, "first width {first}");
            assert_eq!(lines[0].baseline, 29.);
            assert_eq!(rect.height, height);
            assert_eq!(parent.rect.height, height);
            assert_eq!(following.rect.y, height);
            let hit = crate::hit_test(parent, (5., 5.), &TestMeasurer).unwrap();
            assert_eq!(hit.kind, crate::HitKind::Image);
            assert_eq!(hit.node_id, Id(6));
            if count == 1 {
                assert_eq!(lines[0].fragments.len(), 4);
            } else {
                assert_eq!(lines[0].fragments.len(), 3);
                assert_eq!(lines[1].fragments.len(), 1);
                assert_eq!(lines[1].baseline, 57.);
                let last = &lines[1].fragments[0];
                let paint = last.paint_rect.rect();
                assert_eq!((paint.x, paint.y), (4., 32.));
                assert_eq!(last.advance_rect.rect(), paint);
                let hit = crate::hit_test(parent, (5., 33.), &TestMeasurer).unwrap();
                assert_eq!(hit.kind, crate::HitKind::Image);
                assert_eq!(hit.node_id, Id(8));
                assert_eq!(hit.fragment_rect, paint);
            }
        }
    }
}

#[test]
fn ak7_text_and_images_share_exact_remaining_capacity() {
    // The first image leaves 56px inside the insets. The 25px word and
    // 31px image fit exactly, then even a 1px image needs the next line.
    let style = vec![
        ("display", "block"),
        ("width", "536870912px"),
        ("font-size", "10px"),
    ];
    let image = |id, width| {
        let size = vec![("width", width), ("height", "25px")];
        element(id, "img", size, vec![])
    };
    let children = vec![
        image(3, "536870848px"),
        text(5, "abcde"),
        image(6, "31px"),
        image(7, "1px"),
    ];
    let dom = doc(vec![element(2, "div", style, children)]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    let retained = retain(&output).materialize(&styled).unwrap();
    for result in [&output, &retained] {
        let parent = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
        assert_eq!(parent.rect.height, 64.);
        let lines = layout_inline_for_paint(&TestMeasurer, content_rect(parent), parent);
        assert_eq!(lines.len(), 2);
        let first = &lines[0].fragments;
        assert_eq!(first.len(), 3);
        assert_eq!(first[1].advance_rect.rect().width, 25.);
        let last = first[2].paint_rect.rect();
        assert_eq!((last.x, last.width), (536_870_880., 31.));
        assert_eq!(lines[1].fragments.len(), 1);
        let next = lines[1].fragments[0].paint_rect.rect();
        assert_eq!((next.x, next.y, next.width), (4., 32., 1.));
        let hit = crate::hit_test(parent, (4.5, 33.), &TestMeasurer).unwrap();
        assert_eq!(hit.node_id, Id(7));
        assert_eq!(hit.fragment_rect, next);
    }
}

#[test]
fn ak7_constrained_image_replay_uses_resolved_content_height() {
    use crate::SizeResolutionReason::DefiniteLength;

    let plain: &[(&str, &str)] = &[];
    let fractional = [("padding-bottom", "24.2px")];
    let large = [
        ("border-top-style", "solid"),
        ("border-top-width", "1px"),
        ("padding-top", "3px"),
        ("padding-bottom", "16777216px"),
    ];
    // The 30px image and 3px strut descent need 33px between the two
    // 4px inline insets. Keep clipping active when only 32px are available.
    for (height, edges, top, border, origin, visible) in [
        (41., fractional.as_slice(), 0., 65.2, 0., true),
        (42., large.as_slice(), 4., 16_777_262., 0., true),
        (40., fractional.as_slice(), 0., 64.2, 0., false),
        (40., large.as_slice(), 4., 16_777_260., 0., false),
        (41., plain, 0., 41., 0., true),
        (40., plain, 0., 40., 0., false),
        (41., plain, 0., 41., 33_554_432., true),
        (40., plain, 0., 40., 33_554_432., false),
    ] {
        let height_px = format!("{height}px");
        let mut style = vec![
            ("display", "block"),
            ("width", "100px"),
            ("height", height_px.as_str()),
            ("font-size", "10px"),
        ];
        style.extend_from_slice(edges);
        let image_size = vec![("width", "10px"), ("height", "30px")];
        let image = element(3, "img", image_size, vec![]);
        let mut children = Vec::new();
        if origin > 0. {
            let spacer = vec![("display", "block"), ("height", "33554432px")];
            children.push(element(5, "img", spacer, vec![]));
        }
        children.push(element(2, "div", style, vec![image]));
        children.push(element(4, "div", vec![("height", "13px")], vec![]));
        let dom = doc(children);
        let styled = css::build_style_tree(&dom, None);
        let output = layout(&styled);
        let retained = retain(&output).materialize(&styled).unwrap();
        assert_eq!(
            output.to_sizing_debug_snapshot(),
            retained.to_sizing_debug_snapshot()
        );
        for result in [&output, &retained] {
            let parent = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
            let image = find_layout_by_direct_node_id(parent, Id(3)).unwrap();
            let following = find_layout_by_direct_node_id(result.root(), Id(4)).unwrap();
            let block = parent.used_content_size.unwrap().block();
            assert_eq!(block.preferred_reason(), DefiniteLength);
            assert_eq!(block.value().get(), height);
            assert_eq!(parent.rect.y, origin);
            assert_eq!(parent.rect.height, border);
            assert_eq!(following.rect.y, parent.rect.y + border);
            assert_eq!((image.rect.width, image.rect.height), (10., 30.));

            let rect = content_rect(parent);
            assert_eq!(rect.height, height);
            assert_eq!(rect.width, 100.);
            assert_eq!(rect.y, parent.rect.y + top);
            let lines = layout_inline_for_paint(&TestMeasurer, rect, parent);
            let point = (rect.x + 5., rect.y + 5.);
            let hit = crate::hit_test(parent, point, &TestMeasurer).unwrap();
            if !visible {
                assert!(lines.is_empty());
                assert_eq!(hit.kind, crate::HitKind::BlockBox);
                assert_eq!(hit.node_id, Id(2));
                continue;
            }

            assert_eq!(lines.len(), 1);
            let line = &lines[0];
            let expected = Rectangle {
                x: rect.x + 4.,
                y: rect.y + 4.,
                width: 10.,
                height: 30.,
            };
            assert_eq!((line.rect.x, line.rect.y), (expected.x, expected.y));
            assert_eq!((line.rect.width, line.rect.height), (10., 33.));
            assert_eq!(line.baseline, expected.y + expected.height);
            assert_eq!(line.fragments.len(), 1);
            let fragment = &line.fragments[0];
            assert_eq!(fragment.paint_rect.rect(), expected);
            assert_eq!(fragment.advance_rect.rect(), expected);
            assert_eq!(hit.kind, crate::HitKind::Image);
            assert_eq!(hit.node_id, Id(3));
            assert_eq!(hit.fragment_rect, expected);
        }
    }
}

#[test]
fn al7_tall_inline_block_lines_have_natural_height_independent_of_images() {
    let (absent, in_flow) = compare_image_positions(|images| {
        let mut children = vec![element(
            5,
            "span",
            vec![
                ("display", "inline-block"),
                ("width", "40px"),
                ("height", "1000001px"),
            ],
            vec![],
        )];
        children.extend(images);
        flow(children)
    });
    assert_eq!(absent.atomic.height, 1_000_001.);
    assert!(absent.parent.height > absent.atomic.height);
    assert_eq!(absent.parent, in_flow.parent);
    assert_eq!(absent.fragments, in_flow.fragments[..1]);
    assert_eq!(in_flow.fragments.len(), 2);
    let (_, block) = in_flow.fragments[0];
    let (_, image) = in_flow.fragments[1];
    assert_eq!(block.height, 1_000_001.);
    assert_eq!((image.width, image.height), (10., 12.));
}

#[test]
fn ak7_out_of_flow_images_do_not_trigger_nested_wrapper_prelayout() {
    let (absent, in_flow) = compare_image_positions(|images| {
        let atomic = element(
            5,
            "span",
            vec![
                ("display", "inline-block"),
                ("width", "40px"),
                ("height", "20px"),
            ],
            images,
        );
        flow(vec![element(7, "span", vec![], vec![atomic])])
    });
    assert_eq!(absent.fragments.len(), 1);
    assert_eq!(in_flow.fragments.len(), 1);
    assert_eq!((in_flow.atomic.width, in_flow.atomic.height), (40., 20.));
    let (advance, paint) = in_flow.fragments[0];
    assert_eq!(advance.width, 40.);
    assert_eq!((paint.width, paint.height), (40., 20.));
}

#[derive(Debug, PartialEq)]
struct FlowGeometry {
    parent: Rectangle,
    following: Rectangle,
    atomic: Rectangle,
    atomic_size: Option<crate::UsedContentSize>,
    lines: Vec<(Rectangle, f32, usize)>,
    fragments: Vec<(Rectangle, Rectangle)>,
}

fn image_flow_geometry(
    result: &LayoutPhaseOutput<'_, '_>,
    position: Option<&str>,
    on_ancestor: bool,
) -> FlowGeometry {
    use crate::OutOfFlowKind::{AbsolutelyPositioned, FixedPositioned};

    let parent = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
    let following = find_layout_by_direct_node_id(result.root(), Id(4)).unwrap();
    let atomic = find_layout_by_direct_node_id(parent, Id(5)).unwrap();
    let participants = result.out_of_flow_participants();
    let kind = match position {
        Some("absolute") => Some(AbsolutelyPositioned),
        Some("fixed") => Some(FixedPositioned),
        _ => None,
    };
    if let Some(position) = position {
        let id = if on_ancestor { Id(6) } else { Id(3) };
        let target = find_layout_by_direct_node_id(parent, id).unwrap();
        assert_eq!(target.positioning_scheme().as_debug_label(), position);
        assert!(target.contains_image);
        let image = find_layout_by_direct_node_id(target, Id(3)).unwrap();
        assert!(image.is_image());
        if let Some(kind) = kind {
            assert_eq!(participants.len(), 1);
            assert_eq!(participants[0].box_id(), target.box_id());
            assert_eq!(participants[0].kind(), kind);
            assert_eq!(
                participants[0].positioned_containing_block().box_id(),
                result.root().box_id()
            );
        }
    }
    assert_eq!(participants.is_empty(), kind.is_none());
    assert_eq!(parent.contains_image, position.is_some() && kind.is_none());
    assert_eq!(following.rect.y, parent.rect.y + parent.rect.height);

    let lines = layout_inline_for_paint(&TestMeasurer, parent.rect, parent);
    FlowGeometry {
        parent: parent.rect,
        following: following.rect,
        atomic: atomic.rect,
        atomic_size: atomic.used_content_size,
        lines: lines
            .iter()
            .map(|line| {
                let content = line
                    .fragments
                    .iter()
                    .filter(|f| !matches!(f.kind, InlineFragment::Container { .. }))
                    .count();
                (line.rect, line.baseline, content)
            })
            .collect(),
        fragments: lines
            .iter()
            .flat_map(|line| &line.fragments)
            .filter(|f| !matches!(f.kind, InlineFragment::Container { .. }))
            .map(|f| (f.advance_rect.rect(), f.paint_rect.rect()))
            .collect(),
    }
}

fn compare_image_positions(
    build: impl Fn(Vec<html::Node>) -> html::Node,
) -> (FlowGeometry, FlowGeometry) {
    let measure = |position: Option<&str>, on_ancestor: bool| {
        let mut images = Vec::new();
        if let Some(position) = position {
            let image_position = if on_ancestor { "static" } else { position };
            let image = element(
                3,
                "img",
                vec![
                    ("position", image_position),
                    ("width", "10px"),
                    ("height", "12px"),
                ],
                vec![],
            );
            images.push(if on_ancestor {
                element(6, "span", vec![("position", position)], vec![image])
            } else {
                image
            });
        }
        let dom = build(images);
        let styled = css::build_style_tree(&dom, None);
        let output = layout(&styled);
        let retained = retain(&output).materialize(&styled).unwrap();
        assert_eq!(
            output.out_of_flow_participants(),
            retained.out_of_flow_participants()
        );
        let fresh = image_flow_geometry(&output, position, on_ancestor);
        let replay = image_flow_geometry(&retained, position, on_ancestor);
        assert_eq!(fresh, replay);
        fresh
    };

    let absent = measure(None, false);
    for position in ["absolute", "fixed"] {
        let pos = Some(position);
        assert_eq!(measure(pos, false), absent, "{position} image");
        assert_eq!(measure(pos, true), absent, "{position} ancestor");
    }
    let in_flow = measure(Some("static"), false);
    for position in ["relative", "sticky"] {
        let pos = Some(position);
        assert_eq!(measure(pos, false), in_flow, "{position} image");
        assert_eq!(measure(pos, true), in_flow, "{position} ancestor");
    }
    (absent, in_flow)
}

#[test]
fn ak7_decorated_image_advances_once_and_wraps_in_text() {
    let dom = flow(vec![
        text(6, "before"),
        element(
            5,
            "span",
            vec![],
            vec![element(
                3,
                "img",
                vec![
                    ("width", "60px"),
                    ("height", "30px"),
                    ("padding-left", "3px"),
                    ("padding-right", "4px"),
                    ("border-left-width", "5px"),
                    ("border-left-style", "solid"),
                    ("border-left-color", "transparent"),
                    ("border-right-width", "7px"),
                    ("border-right-style", "none"),
                    ("margin-left", "6px"),
                    ("margin-right", "2px"),
                ],
                vec![],
            )],
        ),
    ]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    let parent = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
    let image = find_layout_by_direct_node_id(parent, Id(3)).unwrap();
    assert_eq!(image.used_content_size.unwrap().inline().value().get(), 60.);
    assert_eq!(image.rect.width, 72.);
    let lines = layout_inline_for_paint(&TestMeasurer, parent.rect, parent);
    assert_eq!(lines.len(), 2);
    let fragment = lines[1]
        .fragments
        .iter()
        .find(|f| matches!(f.kind, InlineFragment::Replaced { .. }))
        .unwrap();
    assert_eq!(fragment.paint_rect.rect().width, 72.);
    assert_eq!(fragment.advance_rect.rect().width, 80.);
    assert_eq!(
        fragment.paint_rect.rect().x - fragment.advance_rect.rect().x,
        6.
    );
    let border = fragment.paint_rect.rect();
    let content = image.image_content_rect_at(border).unwrap();
    assert_eq!(content.x, border.x + 8.);
    assert_eq!(content.y, border.y);
    assert_eq!((content.width, content.height), (60., 30.));
    assert!(parent.image_content_rect_at(border).is_none());
    for width in [-1., f32::NAN, f32::INFINITY] {
        assert!(
            image
                .image_content_rect_at(crate::Rectangle { width, ..border })
                .is_none()
        );
    }
    assert_eq!(fragment.ascent, 30.);
}

#[test]
fn ak7_block_image_preserves_overflow_and_moves_sibling() {
    let dom = flow(vec![
        element(
            3,
            "img",
            vec![
                ("display", "block"),
                ("width", "200px"),
                ("height", "35px"),
                ("padding-top", "5px"),
                ("margin-bottom", "7px"),
            ],
            vec![],
        ),
        element(5, "div", vec![("height", "20px")], vec![]),
    ]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    let image = find_layout_by_direct_node_id(output.root(), Id(3)).unwrap();
    let next = find_layout_by_direct_node_id(output.root(), Id(5)).unwrap();
    assert_eq!((image.rect.width, image.rect.height), (200., 40.));
    let content = image.image_content_rect_at(image.rect).unwrap();
    assert_eq!(content.y, image.rect.y + 5.);
    assert_eq!((content.width, content.height), (200., 35.));
    assert_eq!(next.rect.y, image.rect.y + 47.);
    assert!(image.image_sizing.is_some());
}

#[test]
fn ak7_inline_block_measures_nested_image_edges_and_natural_height() {
    let dom = flow(vec![element(
        5,
        "span",
        vec![("display", "inline-block")],
        vec![element(
            3,
            "img",
            vec![
                ("width", "31px"),
                ("height", "1000001px"),
                ("margin-right", "7px"),
                ("padding-left", "3px"),
            ],
            vec![],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    let parent = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
    let nested = find_layout_by_direct_node_id(parent, Id(5)).unwrap();
    assert_eq!(nested.rect.width, 41.);
    assert!(nested.rect.height >= 1_000_001.);
    assert!(parent.rect.height >= nested.rect.height);
    assert_eq!(
        layout_inline_for_paint(&TestMeasurer, parent.rect, parent).len(),
        1
    );
}

#[test]
fn ak7_inline_block_preserves_image_content_across_rounded_edges() {
    // At 2^24, adding each 1px edge separately would lose both of them.
    // The resolved border width and the remaining 2px of content are exact.
    let border = 16_777_220.;
    for margin in [0., 4.] {
        let style = format!(
            "height:auto; padding-left:16777216px; padding-right:1px; \
             border-right-style:solid; border-right-width:1px; margin-right:{margin}px"
        );
        let outer = border + margin;
        assert_image_in_inline_block(2, &style, "", border, outer, outer, outer);
    }
}

#[test]
fn ak7_image_margins_preserve_intrinsic_width_and_signed_advance() {
    // The margin sum rounds down in f32, but the outer size is exact.
    assert_image_in_inline_block(
        1,
        "height:auto; margin-left:8388608px; margin-right:8388609px",
        "",
        1.,
        16_777_218.,
        16_777_218.,
        16_777_218.,
    );
    // Subtracting 1px and 3px in sequence loses content. Negative
    // margins affect the final advance but never the intrinsic minimum.
    for (left, right, advance) in [(1, 3, 16_777_222.), (-2, 4, 16_777_220.)] {
        let style = format!(
            "height:auto; padding-left:16777216px; margin-left:{left}px; margin-right:{right}px"
        );
        let outer = 16_777_222.;
        assert_image_in_inline_block(2, &style, "", 16_777_218., advance, outer, outer);
    }
}

#[test]
fn ak7_decorated_wrapper_preserves_image_percentage_basis() {
    let wrapper = "border-left-style:solid; border-left-width:1px; \
                   padding-left:3px; padding-right:16777216px";
    for style in ["height:auto", "height:auto; max-width:100%"] {
        assert_image_in_inline_block(2, style, wrapper, 2., 2., 2., 16_777_222.);
    }
}

fn image_flow(parent_style: &str, children: Vec<html::Node>) -> html::Node {
    let parent = styled_element(2, "div", parent_style, children);
    let following = styled_element(4, "div", "display:block; height:13px", vec![]);
    let html = styled_element(10, "html", "display:block", vec![parent, following]);
    doc(vec![html])
}

fn assert_image_in_inline_block(
    width: u32,
    style: &str,
    decoration: &str,
    border: f32,
    advance: f32,
    wrapper_content: f32,
    wrapper_border: f32,
) {
    use crate::SizeResolutionReason::ShrinkToFit;

    let ratio = [width, 100];
    let image = image_with_dimensions(ratio, style);
    let wrapper = format!("display:inline-block; {decoration}");
    let atomic = styled_element(5, "span", &wrapper, vec![image]);
    let dom = image_flow("display:block", vec![atomic]);
    let styled = resolve_image_hints(&dom, ratio);
    let output = layout(&styled);
    let retained = retain(&output).materialize(&styled).unwrap();
    assert_eq!(
        output.to_image_sizing_debug_snapshot(),
        retained.to_image_sizing_debug_snapshot()
    );
    for result in [&output, &retained] {
        let parent = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
        let atomic = find_layout_by_direct_node_id(parent, Id(5)).unwrap();
        let image = find_layout_by_direct_node_id(atomic, Id(3)).unwrap();
        let following = find_layout_by_direct_node_id(result.root(), Id(4)).unwrap();
        let inline = atomic.used_content_size.unwrap().inline();
        assert_eq!(inline.preferred_reason(), ShrinkToFit);
        assert_eq!(inline.preferred_value().get(), wrapper_content);
        assert_eq!(inline.value().get(), wrapper_content);
        assert_eq!(atomic.content_x_and_width().1, wrapper_content);
        assert_eq!(atomic.rect.width, wrapper_border);
        assert_eq!(image.style.image_hint_axes(), [true, false]);
        let sizing = image.image_sizing.unwrap();
        let basis = sizing.basis[0].definite_value().unwrap();
        assert_eq!(basis.get(), wrapper_content);
        assert_eq!(sizing.transferred, [false, true]);
        let content = sizing.inline.content();
        assert_eq!(content.preferred_value().get(), width as f32);
        assert_eq!(content.value().get(), width as f32);
        assert_eq!(image.content_x_and_width().1, width as f32);
        assert_eq!(sizing.block.content().value().get(), 100.);
        assert_eq!((image.rect.width, image.rect.height), (border, 100.));
        assert_atomic_line(atomic, image, advance);
        assert_atomic_line(parent, atomic, wrapper_border);
        assert_eq!(following.rect.y, parent.rect.y + parent.rect.height);
    }
}

#[test]
fn ak7_image_edge_sum_preserves_exact_space_and_real_zero_clamp() {
    let ratio = [2, 100];
    let style = "height:auto; padding-left:16777216px; padding-right:3px; \
                 border-left-style:solid; border-left-width:3px";
    for (basis, width, height) in [(16_777_224., 2., 100.), (16_777_222., 0., 0.)] {
        let parent_style = format!("display:block; width:{basis}px");
        let image = image_with_dimensions(ratio, style);
        let dom = image_flow(&parent_style, vec![image]);
        let styled = resolve_image_hints(&dom, ratio);
        let output = layout(&styled);
        let retained = retain(&output).materialize(&styled).unwrap();
        assert_eq!(
            output.to_image_sizing_debug_snapshot(),
            retained.to_image_sizing_debug_snapshot()
        );
        for result in [&output, &retained] {
            let parent = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
            let image = find_layout_by_direct_node_id(parent, Id(3)).unwrap();
            let following = find_layout_by_direct_node_id(result.root(), Id(4)).unwrap();
            assert_eq!(parent.content_x_and_width().1, basis);
            let sizing = image.image_sizing.unwrap();
            assert_eq!(sizing.basis[0].definite_value().unwrap().get(), basis);
            assert_eq!(sizing.transferred, [false, true]);
            assert_eq!(sizing.inline.content().preferred_value().get(), 2.);
            assert_eq!(sizing.inline.content().value().get(), width);
            assert_eq!(image.content_x_and_width().1, width);
            assert_eq!(sizing.block.content().value().get(), height);
            assert_eq!((image.rect.width, image.rect.height), (basis, height));
            assert_atomic_line(parent, image, basis);
            assert_eq!(following.rect.y, parent.rect.y + parent.rect.height);
        }
    }
}

#[test]
fn ak7_signed_cancellation_preserves_available_image_content() {
    let large = 1_u64 << 60;
    let parent_style = format!("display:block; width:{large}px");
    let ratio = [32, 100];
    // At 2^60 even a binary64 subtotal can lose the entire image width.
    // Exercise both margin orders and a cancellation across padding edges.
    let left = format!("margin-left:-32px; margin-right:{large}px");
    let right = format!("margin-left:{large}px; margin-right:-32px");
    let padding = format!("margin-left:-32px; padding-left:{large}px; padding-right:16px");
    for (metrics, width, height, border) in [
        (left, 32., 100., 32.),
        (right, 32., 100., 32.),
        (padding, 16., 50., large as f32),
    ] {
        let style = format!("height:auto; {metrics}");
        let image = image_with_dimensions(ratio, &style);
        let dom = image_flow(&parent_style, vec![image]);
        let styled = resolve_image_hints(&dom, ratio);
        let output = layout(&styled);
        let retained = retain(&output).materialize(&styled).unwrap();
        assert_eq!(
            output.to_image_sizing_debug_snapshot(),
            retained.to_image_sizing_debug_snapshot()
        );
        for result in [&output, &retained] {
            let parent = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
            let image = find_layout_by_direct_node_id(parent, Id(3)).unwrap();
            let following = find_layout_by_direct_node_id(result.root(), Id(4)).unwrap();
            let sizing = image.image_sizing.unwrap();
            let basis = sizing.basis[0].definite_value().unwrap();
            assert_eq!(basis.get(), large as f32);
            assert_eq!(image.style.image_hint_axes(), [true, false]);
            assert_eq!(sizing.inline.content().preferred_value().get(), 32.);
            assert_eq!(sizing.inline.content().value().get(), width);
            assert_eq!(sizing.transferred, [false, true]);
            assert_eq!(sizing.block.content().value().get(), height);
            assert_eq!(image.content_x_and_width().1, width);
            assert_eq!(image.content_height(), height);
            assert_eq!((image.rect.width, image.rect.height), (border, height));
            assert_atomic_line(parent, image, large as f32);
            assert_eq!(following.rect.y, parent.rect.y + parent.rect.height);
        }
    }
}

#[test]
fn ak7_signed_image_advance_preserves_wrapping_and_baseline() {
    let large = 1_u64 << 60;
    let ratio = [1, 1];
    let horizontal = format!("width:{large}px; margin-left:-{large}px; margin-right:32px");
    let vertical = format!("height:auto; margin-top:32px; margin-bottom:-{large}px");
    for (block, height, advance_height, transferred) in [
        ("height:40px", 40., 40., false),
        (vertical.as_str(), large as f32, 32., true),
    ] {
        let style = format!("{horizontal}; {block}");
        let image = image_with_dimensions(ratio, &style);
        let adjacent = "display:inline-block; width:80px; height:24px";
        let atomic = styled_element(5, "span", adjacent, vec![]);
        let dom = image_flow("display:block; width:100px", vec![image, atomic]);
        let styled = resolve_image_hints(&dom, ratio);
        let output = layout(&styled);
        let retained = retain(&output).materialize(&styled).unwrap();
        assert_eq!(
            output.to_image_sizing_debug_snapshot(),
            retained.to_image_sizing_debug_snapshot()
        );
        for result in [&output, &retained] {
            let parent = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
            let image = find_layout_by_direct_node_id(parent, Id(3)).unwrap();
            let following = find_layout_by_direct_node_id(result.root(), Id(4)).unwrap();
            let sizing = image.image_sizing.unwrap();
            assert_eq!(sizing.basis[0].definite_value().unwrap().get(), 100.);
            assert_eq!(sizing.inline.content().value().get(), large as f32);
            assert_eq!(sizing.block.content().value().get(), height);
            assert_eq!(sizing.transferred, [false, transferred]);
            let border = (large as f32, height);
            assert_eq!((image.rect.width, image.rect.height), border);
            let lines = layout_inline_for_paint(&TestMeasurer, parent.rect, parent);
            assert_eq!(lines.len(), 2);
            let first = &lines[0];
            assert_eq!(first.fragments.len(), 1);
            let fragment = &first.fragments[0];
            let advance = fragment.advance_rect.rect();
            let paint = fragment.paint_rect.rect();
            assert_eq!((paint.width, paint.height), border);
            assert_eq!(paint.x, advance.x - large as f32);
            assert_eq!(paint.y, advance.y + image.box_metrics().margin_top);
            assert_eq!((advance.width, advance.height), (32., advance_height));
            assert_eq!(fragment.ascent, advance_height);
            assert_eq!(first.rect.width, 32.);
            assert_eq!(first.baseline, advance.y + advance_height);
            let second = &lines[1];
            assert_eq!(second.fragments.len(), 1);
            assert_eq!(second.rect.y, first.rect.y + first.rect.height);
            let next = second.fragments[0].advance_rect.rect();
            assert_eq!((next.x, next.width), (advance.x, 80.));
            assert_eq!(second.baseline, next.y + 24.);
            let bottom = second.rect.y + second.rect.height;
            assert_eq!(parent.rect.height, (bottom - parent.rect.y) + 4.);
            assert_eq!(following.rect.y, parent.rect.y + parent.rect.height);
        }
    }
}

#[test]
fn ak7_inline_flex_item_prelayouts_direct_inline_block_without_images() {
    use crate::FlexFormattingParticipation::FlexItem;
    use crate::InlineFormattingParticipation::InlineContainer;

    let child = element(
        4,
        "span",
        vec![
            ("display", "inline-block"),
            ("width", "40px"),
            ("height", "20px"),
            ("background-color", "red"),
        ],
        vec![],
    );
    let item = element(
        3,
        "span",
        vec![("display", "inline"), ("width", "100px")],
        vec![child],
    );
    let dom = doc_with_body(vec![element(
        2,
        "div",
        vec![("display", "flex"), ("width", "200px"), ("height", "50px")],
        vec![item],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    let retained = retain(&output).materialize(&styled).unwrap();
    for result in [&output, &retained] {
        let item = find_layout_by_direct_node_id(result.root(), Id(3)).unwrap();
        assert_eq!(item.flex_formatting_participation(), FlexItem);
        assert_eq!(item.inline_formatting_participation(), InlineContainer);
        assert!(!item.contains_image);
        let child = &item.children[0];
        assert_eq!(child.direct_node_id(), Some(Id(4)));
        assert_eq!((child.rect.width, child.rect.height), (40., 20.));
        let used = child.used_content_size.unwrap();
        assert_eq!(used.inline().value().get(), 40.);
        assert_eq!(used.block().value().get(), 20.);
    }

    let sizing = output.to_sizing_debug_snapshot();
    assert_eq!(sizing, retained.to_sizing_debug_snapshot());
    let line = sizing
        .lines()
        .find(|line| line.contains("kind=inline-block"))
        .unwrap();
    assert!(line.contains("w=40.00 h=20.00"), "{line}");
    assert!(line.contains("value=40.00px"), "{line}");
    assert!(line.contains("value=20.00px"), "{line}");
}

#[test]
fn ak7_inline_wrappers_prelayout_atomic_image_flow_before_line_measurement() {
    for depth in [1, 2] {
        let mut content = element(
            5,
            "span",
            vec![("display", "inline-block")],
            vec![element(
                3,
                "img",
                vec![("width", "31px"), ("height", "40px")],
                vec![],
            )],
        );
        for i in 0..depth {
            content = element(6 + i, "span", vec![], vec![content]);
        }
        let dom = flow(vec![content]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout(&styled);
        let parent = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
        let atomic = find_layout_by_direct_node_id(parent, Id(5)).unwrap();
        let image = find_layout_by_direct_node_id(atomic, Id(3)).unwrap();
        let following = find_layout_by_direct_node_id(output.root(), Id(4)).unwrap();
        let sizing = image.image_sizing.expect("image inside inline-block");
        assert_eq!(sizing.inline.content().value().get(), 31.);
        assert_eq!(sizing.block.content().value().get(), 40.);
        assert_eq!((image.rect.width, image.rect.height), (31., 40.));
        assert_eq!(atomic.rect.width, 31.);
        assert!(atomic.rect.height > image.rect.height);

        // The inner line contains the image. Only the atomic box contributes
        // to the outer line. Replay must reproduce each measured auto height.
        assert_atomic_line(atomic, image, image.rect.width);
        assert_atomic_line(parent, atomic, atomic.rect.width);
        assert_eq!(following.rect.y, parent.rect.y + parent.rect.height);
    }
}

fn content_rect(container: &crate::LayoutBox<'_, '_>) -> Rectangle {
    let (x, width) = container.content_x_and_width();
    Rectangle {
        x,
        y: container.content_y(),
        width,
        height: container.content_height(),
    }
}

fn assert_atomic_line(
    container: &crate::LayoutBox<'_, '_>,
    item: &crate::LayoutBox<'_, '_>,
    advance: f32,
) {
    let rect = content_rect(container);
    let lines = layout_inline_for_paint(&TestMeasurer, rect, container);
    assert_eq!(lines.len(), 1);
    let line = &lines[0];
    let mut content = line
        .fragments
        .iter()
        .filter(|f| !matches!(f.kind, InlineFragment::Container { .. }));
    let fragment = content.next().expect("atomic fragment");
    assert!(content.next().is_none());
    let paint = fragment.paint_rect.rect();
    assert_eq!(
        (paint.width, paint.height),
        (item.rect.width, item.rect.height)
    );
    let outer = fragment.advance_rect.rect();
    let start = item.flow_margins().inline_start().get();
    assert_eq!(paint.x, outer.x + start);
    assert_eq!((outer.width, outer.height), (advance, paint.height));
    assert_eq!(line.rect.width, advance);
    assert_eq!(line.baseline, paint.y + paint.height);
    assert!(line.rect.height > paint.height);
    let bottom = line.rect.y + line.rect.height;
    assert_eq!(container.rect.height, (bottom - container.rect.y) + 4.);
}

#[test]
fn ak7_extreme_metrics_bounded_before_block_and_atomic_advance() {
    for display in ["inline", "block"] {
        for sign in [1., -1.] {
            let dom = flow(vec![element(
                3,
                "img",
                vec![("display", display), ("min-width", "10px")],
                vec![],
            )]);
            let mut styled = css::build_style_tree(&dom, None);
            let image = &mut styled.children[0].children[0].style;
            for (p, value) in [
                (PropertyId::MarginLeft, sign * 2e38),
                (PropertyId::MarginRight, sign * 2e38),
                (PropertyId::MarginTop, 2e38),
                (PropertyId::MarginBottom, 2e38),
                (PropertyId::PaddingLeft, 2e38),
                (PropertyId::PaddingRight, 2e38),
            ] {
                *image = image
                    .with_property(p, ComputedValue::Length(Length::Px(value)))
                    .unwrap();
            }
            assert_eq!(image.box_metrics().margin_left, sign * 2e38);
            assert_eq!(image.box_metrics().margin_right, sign * 2e38);
            let output = layout(&styled);
            let parent = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
            let next = find_layout_by_direct_node_id(output.root(), Id(4)).unwrap();
            let image = find_layout_by_direct_node_id(parent, Id(3)).unwrap();
            assert!(image.used_content_size.unwrap().inline().value().get() >= 10.);
            assert!(
                output
                    .to_image_sizing_debug_snapshot()
                    .contains("bounded=true")
            );
            for v in [
                image.rect.x,
                image.rect.width,
                image.rect.y,
                parent.rect.height,
                next.rect.y,
            ] {
                assert!(v.is_finite());
            }
            if display == "inline" {
                let lines = layout_inline_for_paint(&TestMeasurer, parent.rect, parent);
                if sign > 0. {
                    assert!(
                        output
                            .to_image_sizing_debug_snapshot()
                            .contains("constraint=min bounded=true")
                    );
                }
                let fragment = &lines[0].fragments[0];
                assert!(fragment.advance_rect.rect().width.is_finite());
                assert!(fragment.paint_rect.rect().x.is_finite());
                assert!(fragment.advance_rect.rect().height.is_finite());
            }
        }
    }
}

#[test]
fn ak7_hidden_and_foreign_images_do_not_generate_sizing_decisions() {
    let dom = flow(vec![
        element(3, "img", vec![("display", "none")], vec![]),
        namespaced_element(5, ElementNamespace::Svg, "img", vec![], vec![]),
    ]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    assert!(find_layout_by_direct_node_id(output.root(), Id(3)).is_none());
    assert!(
        output
            .to_image_sizing_debug_snapshot()
            .contains("images=0 omitted=0")
    );
}

fn check_flex_image(
    styled: &css::StyledNode<'_>,
    base: f32,
    width: f32,
    border: f32,
    height: f32,
    bounded: bool,
) {
    let output = layout(styled);
    let retained = retain(&output).materialize(styled).unwrap();
    let snapshot = output.to_image_sizing_debug_snapshot();
    assert_eq!(snapshot, retained.to_image_sizing_debug_snapshot());
    assert_eq!(
        output.to_flex_debug_snapshot(),
        retained.to_flex_debug_snapshot()
    );
    let range = format!("bounded={bounded} unavailable=false");
    let geometry = format!("content={width:?}x{height:?} border={border:?}x{height:?}");
    assert!(snapshot.contains(&range), "{snapshot}");
    assert!(snapshot.contains(&geometry), "{snapshot}");
    for result in [&output, &retained] {
        let row = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
        let image = find_layout_by_direct_node_id(row, Id(3)).unwrap();
        let next = find_layout_by_direct_node_id(row, Id(4)).unwrap();
        let main = image.flex_item_main_axis.unwrap();
        let cross = image.flex_item_cross_axis.unwrap();
        let sizing = image.image_sizing.unwrap();
        let used = image.used_content_size.unwrap();
        assert!(image.replaced_intrinsic.is_none());
        assert!(sizing.fallback.is_some());
        assert_eq!(main.base_main_size().get(), base);
        assert_eq!(main.target_main_size().get(), border);
        assert_eq!(main.target_main_size(), sizing.inline.border());
        assert_eq!(image.rect.width, border);
        assert_eq!(image.content_x_and_width().1, width);
        assert_eq!(used.inline(), sizing.inline.content());
        assert_eq!(used.inline().value().get(), width);
        assert_eq!(
            used.inline().preferred_reason(),
            crate::SizeResolutionReason::FlexDistributed
        );
        assert_eq!(cross.hypothetical_cross_size().get(), height);
        assert_eq!(cross.target_cross_size().get(), height);
        assert_eq!(used.block().value().get(), height);
        assert_eq!(image.rect.height, height);
        assert_eq!(row.rect.height, height);
        assert_eq!(next.rect.x, image.rect.x + border);
        assert_eq!(sizing.range.bounded, bounded);
        assert!(!sizing.range.unavailable);
    }
}

fn image_with_dimensions(ratio: [u32; 2], image_style: &str) -> html::Node {
    let w = ratio[0].to_string();
    let h = ratio[1].to_string();
    element_with_attributes(
        3,
        ElementNamespace::Html,
        "img",
        vec![("width", &w), ("height", &h), ("style", image_style)],
        vec![],
        vec![],
    )
}

fn styled_element(id: u32, name: &str, style: &str, children: Vec<html::Node>) -> html::Node {
    element_with_attributes(
        id,
        ElementNamespace::Html,
        name,
        vec![("style", style)],
        vec![],
        children,
    )
}

fn image_row(
    ratio: [u32; 2],
    row_style: &str,
    image_style: &str,
    sibling: Option<html::Node>,
) -> html::Node {
    let mut children = vec![image_with_dimensions(ratio, image_style)];
    children.extend(sibling);
    let row = styled_element(2, "section", row_style, children);
    doc(vec![styled_element(10, "html", "display:block", vec![row])])
}

fn resolve_image_hints(dom: &html::Node, ratio: [u32; 2]) -> css::StyledNode<'_> {
    use css::cascade::{ImageDimensionProvider, ImageDimensions};

    struct Hints([u32; 2]);
    impl ImageDimensionProvider for Hints {
        fn dimensions(&self, owner: Id) -> ImageDimensions {
            assert_eq!(owner, Id(3));
            ImageDimensions {
                width: Some(self.0[0]),
                height: Some(self.0[1]),
            }
        }
    }

    let limits = css::StyleResolutionLimits::default();
    let rules = css::RuleCollection::try_new(&[], &limits).unwrap();
    let env = css::SelectorMatchingEnvironment::new(html::DocumentMode::NoQuirks);
    let pass = css::StyleResolutionExecution::try_new(dom, env, &rules, &limits).unwrap();
    let resolved = pass
        .with_image_hints(&Hints(ratio))
        .resolve_document_styles()
        .unwrap();
    let computed = css::compute_document_styles_from_resolved_styles(dom, &resolved).unwrap();
    css::build_style_tree_from_computed_styles(dom, &computed).unwrap()
}

fn hinted_style(dom: &html::Node, ratio: [u32; 2]) -> css::StyledNode<'_> {
    let styled = resolve_image_hints(dom, ratio);
    let image_style = &styled.children[0].children[0].children[0].style;
    assert_eq!(image_style.image_ratio(), Some(ratio));
    assert_eq!(image_style.image_hint_axes(), [false, false]);
    styled
}

#[test]
fn ak7_flex_image_wrapper_preserves_natural_line_and_real_clips() {
    // The image, strut descent and insets total just over the rounded 41.1px.
    // Only an actual height limit should compare against the unrounded sum.
    for (row, item, height, visible) in [
        ("auto", "auto", 41.1, true),
        ("40px", "auto", 40., false),
        ("41.1px", "auto", 41.1, false),
        ("42px", "auto", 42., true),
        ("auto", "41.1px", 41.1, false),
    ] {
        check_flex_image_line(row, item, &[], 30.1, None, (height, height), visible);
    }
}

#[test]
fn ak7_flex_image_wrapper_preserves_content_under_rounded_padding() {
    let padded = [("padding-bottom", "24.2px")];
    check_flex_image_line("auto", "auto", &padded, 30., None, (41., 65.2), true);
}

#[test]
fn ak7_flex_image_wrapper_preserves_natural_line_across_margins() {
    let margin = [("margin-bottom", "24.2px")];
    check_flex_image_line("auto", "auto", &margin, 30., None, (41., 41.), true);

    // Reversing this margin rounds the border up instead of down.
    let combined = [("padding-bottom", "8.1px"), ("margin-bottom", "15.3px")];
    check_flex_image_line(
        "auto",
        "auto",
        &combined,
        30.1,
        None,
        (41.1, 41.1 + 8.1),
        true,
    );
}

#[test]
fn ak7_flex_image_wrapper_stretches_to_exact_decorated_height() {
    let edges = [
        ("border-top-style", "solid"),
        ("border-top-width", "0.3px"),
        ("padding-top", "58px"),
        ("padding-bottom", "0.7px"),
    ];
    // These edges total exactly 59px. The remaining 41px admit one line.
    check_flex_image_line("100px", "auto", &edges, 30., None, (41., 100.), true);
    check_flex_image_line("99px", "auto", &edges, 30., None, (40., 99.), false);
}

#[test]
fn ak7_taller_peer_cannot_shrink_a_measured_image_line() {
    let edges = [
        ("padding-top", "22px"),
        ("border-top-style", "solid"),
        ("border-top-width", "10.1px"),
        ("padding-bottom", "0.1px"),
    ];
    // The peer is one representable step taller than the measured border.
    let insets = (10.1 + 22.) + 0.1;
    let measured: f32 = 21.1 + insets;
    assert_eq!(measured.next_up(), 53.3);
    check_flex_image_line(
        "auto",
        "auto",
        &edges,
        10.1,
        Some("53.3px"),
        (21.1, measured),
        true,
    );
    check_flex_image_line(
        "auto",
        "auto",
        &edges,
        10.1,
        Some("64px"),
        (31.8, 31.8 + insets),
        true,
    );
}

fn check_flex_image_line(
    row_height: &str,
    item_height: &str,
    edges: &[(&str, &str)],
    image_height: f32,
    peer_height: Option<&str>,
    (height, border_height): (f32, f32),
    visible: bool,
) {
    use crate::SizeResolutionReason::{DefiniteLength, FlexDistributed};

    let reason = if item_height == "auto" {
        FlexDistributed
    } else {
        DefiniteLength
    };
    let image_px = format!("{image_height}px");
    for nested in [false, true] {
        let image = element(
            3,
            "img",
            vec![("width", "10px"), ("height", &image_px)],
            vec![],
        );
        let mut style = vec![
            ("display", "block"),
            ("width", "100px"),
            ("height", item_height),
            ("font-size", "10px"),
        ];
        style.extend_from_slice(edges);
        let item = element(4, "div", style, vec![image]);
        let item = if nested {
            element(
                6,
                "div",
                vec![("display", "flex"), ("width", "100px")],
                vec![item],
            )
        } else {
            item
        };
        let mut items = vec![item];
        if let Some(peer) = peer_height {
            items.push(element(
                5,
                "div",
                vec![("width", "10px"), ("height", peer)],
                vec![],
            ));
        }
        let row = vec![
            ("display", "flex"),
            (
                "width",
                if peer_height.is_some() {
                    "200px"
                } else {
                    "100px"
                },
            ),
            ("height", row_height),
        ];
        let dom = doc_with_body(vec![element(2, "div", row, items)]);
        let styled = css::build_style_tree(&dom, None);
        let output = layout(&styled);
        let retained = retain(&output).materialize(&styled).unwrap();
        assert_eq!(
            output.to_flex_debug_snapshot(),
            retained.to_flex_debug_snapshot()
        );
        for result in [&output, &retained] {
            let item = find_layout_by_direct_node_id(result.root(), Id(4)).unwrap();
            let size = item.used_content_size.unwrap().block();
            assert_eq!(size.preferred_reason(), reason);
            assert_eq!(size.value().get(), height, "nested={nested}");
            let cross = item.flex_item_cross_axis.unwrap();
            assert_eq!(cross.target_cross_size().get(), item.rect.height);
            assert_eq!(item.rect.height, border_height);
            let rect = content_rect(item);
            let lines = layout_inline_for_paint(&TestMeasurer, rect, item);
            let hit = crate::hit_test(item, (rect.x + 5., rect.y + 5.), &TestMeasurer).unwrap();
            if visible {
                let expected = Rectangle {
                    x: rect.x + 4.,
                    y: rect.y + 4.,
                    width: 10.,
                    height: image_height,
                };
                assert_eq!(lines.len(), 1);
                let fragments = &lines[0].fragments;
                assert_eq!(fragments.len(), 1);
                assert_eq!(fragments[0].paint_rect.rect(), expected);
                assert_eq!(fragments[0].advance_rect.rect(), expected);
                assert_eq!(hit.kind, crate::HitKind::Image);
                assert_eq!(hit.node_id, Id(3));
                assert_eq!(hit.fragment_rect, expected);
            } else {
                assert!(lines.is_empty());
                assert_eq!(hit.kind, crate::HitKind::BlockBox);
                assert_eq!(hit.node_id, Id(4));
            }
        }
    }
}

#[test]
fn ak7_flex_image_wrapper_resolves_percentage_against_distributed_content() {
    for (row_width, item_style, ratio, expected) in [
        (
            "300px",
            "width:0px; padding-left:100px; padding-right:0.3px",
            [1, u32::MAX],
            0.,
        ),
        (
            "100px",
            "width:100px; border-left-style:solid; border-left-width:0.7px; padding-left:99px; padding-right:0.3px",
            [1, u32::MAX],
            0.,
        ),
        ("80px", "width:100px; padding-left:10px", [1, 1], 70.),
    ] {
        let image = image_with_dimensions(ratio, "width:100%; height:auto");
        let item = styled_element(
            4,
            "div",
            &format!("display:block; {item_style}"),
            vec![image],
        );
        let row = styled_element(
            2,
            "section",
            &format!("display:flex; width:{row_width}"),
            vec![item],
        );
        let dom = doc(vec![styled_element(10, "html", "display:block", vec![row])]);
        let styled = resolve_image_hints(&dom, ratio);
        let output = layout(&styled);
        let retained = retain(&output).materialize(&styled).unwrap();
        for result in [&output, &retained] {
            let item = find_layout_by_direct_node_id(result.root(), Id(4)).unwrap();
            let image = find_layout_by_direct_node_id(item, Id(3)).unwrap();
            assert_eq!(
                content_rect(item).width,
                expected,
                "image dimensions {:?}",
                (image.rect.width, image.rect.height)
            );
            assert_eq!((image.rect.width, image.rect.height), (expected, expected));
        }
    }
}

#[test]
fn ak7_ratio_only_image_replays_exact_fit_and_clips_below_it() {
    // Two 4px insets and the 3px strut descent bring the fitted 150px
    // image to exactly 161px. Check both directions of width rounding.
    for ratio in [[67, 39], [53, 31]] {
        let width = 150. * ratio[0] as f32 / ratio[1] as f32;
        for height in [161_f32, 161_f32.next_down(), 160.] {
            let style = format!("display:block; width:400px; height:{height}px; font-size:10px");
            let dom = image_row(ratio, &style, "width:auto; height:auto", None);
            let styled = hinted_style(&dom, ratio);
            let output = layout(&styled);
            let retained = retain(&output).materialize(&styled).unwrap();
            assert_eq!(
                output.to_image_sizing_debug_snapshot(),
                retained.to_image_sizing_debug_snapshot()
            );
            for result in [&output, &retained] {
                let parent = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
                let image = find_layout_by_direct_node_id(parent, Id(3)).unwrap();
                let rect = content_rect(parent);
                assert_eq!((rect.width, rect.height), (400., height));
                let lines = layout_inline_for_paint(&TestMeasurer, rect, parent);
                let point = (rect.x + 5., rect.y + 5.);
                let hit = crate::hit_test(parent, point, &TestMeasurer).unwrap();
                if height < 161. {
                    assert!(lines.is_empty());
                    assert_eq!(hit.kind, crate::HitKind::BlockBox);
                    assert_eq!(hit.node_id, Id(2));
                } else {
                    let expected = Rectangle {
                        x: rect.x + 4.,
                        y: rect.y + 4.,
                        width,
                        height: 150.,
                    };
                    assert_eq!(lines.len(), 1);
                    let line = &lines[0];
                    assert_eq!(line.baseline, expected.y + 150.);
                    assert_eq!(line.rect.height, 153.);
                    assert_eq!(line.fragments.len(), 1);
                    assert_eq!(line.fragments[0].paint_rect.rect(), expected);
                    assert_eq!(line.fragments[0].advance_rect.rect(), expected);
                    assert_eq!(hit.kind, crate::HitKind::Image);
                    assert_eq!(hit.node_id, Id(3));
                    assert_eq!(hit.fragment_rect, expected);
                }
                assert_eq!((image.rect.width, image.rect.height), (width, 150.));
            }
        }
    }
}

#[test]
fn ak7_ratio_only_flex_image_transfers_height_only_on_shrink() {
    let ratio = [67, 39];
    let basis = 150. * 67. / 39.;
    for (row, size) in [
        ("display:flex; width:400px", (basis, 150.)),
        ("display:flex; width:134px", (134., 78.)),
    ] {
        let dom = image_row(ratio, row, "width:auto; height:auto", None);
        let styled = hinted_style(&dom, ratio);
        check_single_image(&styled, size, size, Some(basis), false, false);
    }
}

#[test]
fn ak7_flex_image_preserves_zero_and_transfers_only_distributed_width() {
    for (ratio, row_style, image_style, expected) in [
        (
            [1, u32::MAX],
            "display:flex; width:300px",
            "width:0px; height:auto; padding-left:100px; padding-right:0.3px",
            (100.3, 0., 100.3, 0.),
        ),
        // Shrink distributes the 80px deficit using the 100px and 40px content bases.
        (
            [2, 1],
            "display:flex; width:80px",
            "width:100px; height:auto; padding-left:10px; padding-right:10px",
            (120., 300. / 7., 440. / 7., 150. / 7.),
        ),
    ] {
        let sibling = element_with_attributes(
            4,
            ElementNamespace::Html,
            "div",
            vec![("style", "display:block; width:40px; height:0px")],
            vec![],
            vec![],
        );
        let dom = image_row(ratio, row_style, image_style, Some(sibling));
        let styled = hinted_style(&dom, ratio);
        let (base, width, border, height) = expected;
        check_flex_image(&styled, base, width, border, height, false);
    }
}

#[test]
fn ak7_flex_image_rounded_border_preserves_content_limit_and_range() {
    let limit = 18_446_744_073_709_551_616.0_f32;
    let padding = 3. * (1_u64 << 38) as f32;
    let border = limit + 2. * padding;
    assert!(border > limit);
    let px = |value| {
        let length = css::LengthPercentage::Length(Length::Px(value));
        ComputedValue::LengthPercentageOrAuto(Some(length))
    };
    for (width, bounded) in [(limit, false), (2. * limit, true)] {
        let dom = doc_with_body(vec![element(
            2,
            "section",
            vec![("display", "flex")],
            vec![
                element(3, "img", vec![], vec![]),
                element(4, "div", vec![("width", "40px")], vec![]),
            ],
        )]);
        let mut styled = css::build_style_tree(&dom, None);
        let row = &mut styled.children[0].children[0].children[0];
        row.style = row
            .style
            .with_property(PropertyId::Width, px(2. * limit))
            .unwrap();
        let image = &mut row.children[0].style;
        *image = image.with_property(PropertyId::Width, px(width)).unwrap();
        for side in [PropertyId::PaddingLeft, PropertyId::PaddingRight] {
            *image = image
                .with_property(side, ComputedValue::Length(Length::Px(padding)))
                .unwrap();
        }
        check_flex_image(&styled, border, limit, border, 150., bounded);
    }
}

fn check_single_image(
    styled: &css::StyledNode<'_>,
    content: (f32, f32),
    border: (f32, f32),
    flex_base: Option<f32>,
    bounded: bool,
    unavailable: bool,
) {
    let output = layout(styled);
    let retained = retain(&output).materialize(styled).unwrap();
    let snapshot = output.to_image_sizing_debug_snapshot();
    let sizing = output.to_sizing_debug_snapshot();
    let flow = output.to_advanced_flow_debug_snapshot();
    assert_eq!(snapshot, retained.to_image_sizing_debug_snapshot());
    assert_eq!(sizing, retained.to_sizing_debug_snapshot());
    assert_eq!(flow, retained.to_advanced_flow_debug_snapshot());
    assert_eq!(
        output.to_flex_debug_snapshot(),
        retained.to_flex_debug_snapshot()
    );
    let (w, h) = content;
    let (bw, bh) = border;
    let range = format!("bounded={bounded} unavailable={unavailable}");
    let geometry = format!("content={w:?}x{h:?} border={bw:?}x{bh:?}");
    assert!(snapshot.contains(&range), "{snapshot}");
    assert!(snapshot.contains(&geometry), "{snapshot}");
    for debug in [&sizing, &flow] {
        let line = debug
            .lines()
            .find(|line| line.contains("node=element(\"img\")"))
            .unwrap();
        let rect = line.split_once("content-box=").unwrap().1;
        assert!(rect.contains(&format!("w={w:.2} h={h:.2}")), "{line}");
    }
    for result in [&output, &retained] {
        let row = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
        let image = find_layout_by_direct_node_id(row, Id(3)).unwrap();
        let decision = image.image_sizing.unwrap();
        let used = image.used_content_size.unwrap();
        assert_eq!(used.inline(), decision.inline.content());
        assert_eq!(used.block(), decision.block.content());
        assert_eq!(used.inline().value().get(), w);
        assert_eq!(used.block().value().get(), h);
        let content = image.image_content_rect_at(image.rect).unwrap();
        assert_eq!((content.width, content.height), (w, h));
        assert_eq!(image.content_x_and_width().1, w);
        assert_eq!(image.content_height(), h);
        assert_eq!((image.rect.width, image.rect.height), border);
        assert_eq!(decision.inline.border().get(), bw);
        assert_eq!(decision.block.border().get(), bh);
        assert_eq!(row.rect.height, bh);
        assert_eq!(decision.range.bounded, bounded);
        assert_eq!(decision.range.unavailable, unavailable);
        if let Some(base) = flex_base {
            let main = image.flex_item_main_axis.unwrap();
            let cross = image.flex_item_cross_axis.unwrap();
            assert_eq!(main.base_main_size().get(), base);
            assert_eq!(main.target_main_size().get(), bw);
            assert_eq!(cross.hypothetical_cross_size().get(), bh);
            assert_eq!(cross.target_cross_size().get(), bh);
            assert_eq!(cross.stretches(), image.style.height().is_none());
            if cross.stretches() {
                assert_eq!(
                    used.block().preferred_reason(),
                    crate::SizeResolutionReason::FlexDistributed
                );
            }
        } else {
            assert!(image.flex_item_main_axis.is_none());
            assert!(image.flex_item_cross_axis.is_none());
        }
    }
}

#[test]
fn ak7_flex_shrink_to_padding_leaves_zero_for_ratio_transfer() {
    let ratio = [1, u32::MAX];
    let dom = image_row(
        ratio,
        "display:flex; width:100px",
        "width:0.2px; height:auto; padding-left:100px",
        None,
    );
    let styled = hinted_style(&dom, ratio);
    check_single_image(&styled, (0., 0.), (100., 0.), Some(100.2), false, false);
}

#[test]
fn ak7_unchanged_stretch_preserves_zero_beneath_rounded_edges() {
    let ratio = [1, 1];
    let dom = image_row(
        ratio,
        "display:flex; width:100px",
        "width:0px; height:auto; padding-top:33554432px; padding-bottom:3px",
        None,
    );
    let styled = hinted_style(&dom, ratio);
    let border = (0., 33_554_436.);
    check_single_image(&styled, (0., 0.), border, Some(0.), false, false);
}

#[test]
fn ak7_flex_image_stretches_only_when_a_peer_makes_the_auto_row_taller() {
    let ratio = [1, 1];
    let style = "width:0px; height:auto; padding-bottom:1px; margin-bottom:1.4px";
    let taller = styled_element(4, "div", "display:block; height:8px", vec![]);
    for (peer, content) in [(None, 0.), (Some(taller), 5.6)] {
        let dom = image_row(ratio, "display:flex; width:100px", style, peer);
        let styled = hinted_style(&dom, ratio);
        let output = layout(&styled);
        let retained = retain(&output).materialize(&styled).unwrap();
        for result in [&output, &retained] {
            let image = find_layout_by_direct_node_id(result.root(), Id(3)).unwrap();
            let cross = image.flex_item_cross_axis.unwrap();
            assert!(cross.stretches());
            assert_eq!(cross.hypothetical_cross_size().get(), 1.);
            assert_eq!(image.content_height(), content);
            assert_eq!(image.rect.height, content + 1.);
            assert_eq!(cross.target_cross_size().get(), image.rect.height);
        }
    }
}

#[test]
fn ak7_block_image_reports_content_height_beneath_rounded_edges() {
    let ratio = [1, 1];
    let padding = "padding-top:33554432px; padding-bottom:3px";
    for height in [0., 0.25] {
        let style = format!("display:block; width:10px; height:{height}px; {padding}");
        let dom = image_row(ratio, "display:block", &style, None);
        let styled = hinted_style(&dom, ratio);
        let border = (10., 33_554_436.);
        check_single_image(&styled, (10., height), border, None, false, false);
    }
}

#[test]
fn ak7_flex_ratio_range_survives_intrinsic_basis_and_stretch() {
    use css::PropertyId::{Height, Width};

    let limit = 18_446_744_073_709_551_616.0_f32;
    let tiny = f32::from_bits(1);
    let px = |value| {
        let length = css::LengthPercentage::Length(Length::Px(value));
        ComputedValue::LengthPercentageOrAuto(Some(length))
    };
    // The definite axis supplies the ratio transfer. At the lower boundary
    // a failed transfer uses the independent default for the other axis.
    for (axis, ratio, size, bounded, unavailable) in [
        (Width, [1, 4], (limit / 4., limit), false, false),
        (Width, [1, 4], (limit / 2., limit), true, false),
        (Width, [4, 1], (tiny, 150.), false, true),
        (Height, [4, 1], (limit, limit / 4.), false, false),
        (Height, [4, 1], (limit, limit / 2.), true, false),
        (Height, [1, 4], (300., tiny), false, true),
    ] {
        let dom = image_row(ratio, "display:flex", "width:auto; height:auto", None);
        let mut styled = hinted_style(&dom, ratio);
        let row = &mut styled.children[0].children[0];
        row.style = row.style.with_property(Width, px(size.0)).unwrap();
        let image = &mut row.children[0].style;
        let definite = if axis == Width { size.0 } else { size.1 };
        *image = image.with_property(axis, px(definite)).unwrap();
        check_single_image(&styled, size, size, Some(size.0), bounded, unavailable);
    }
}

#[test]
fn ak7_flex_stretch_bounds_image_content_before_edge_expansion() {
    use crate::SizeResolutionReason::{DefiniteLength, FlexDistributed};

    let limit = 18_446_744_073_709_551_616.0_f32;
    for (height, margin, padding, expected, bounded) in [
        (2. * limit, 0., 0., limit, true),
        (1., -limit, 0., limit, true),
        (2. * limit, 0., limit / 2., limit, true),
        (limit, 0., 0., limit, false),
        (60., 3., 4., 50., false),
    ] {
        let dom = doc_with_body(vec![element(
            2,
            "section",
            vec![("display", "flex"), ("width", "300px")],
            vec![
                element(3, "img", vec![("width", "20px")], vec![]),
                element(
                    4,
                    "img",
                    vec![("width", "20px"), ("height", "17px")],
                    vec![],
                ),
                element(5, "div", vec![("width", "20px")], vec![]),
            ],
        )]);
        let mut styled = css::build_style_tree(&dom, None);
        let section = &mut styled.children[0].children[0].children[0];
        let px = css::LengthPercentage::Length(Length::Px(height));
        section.style = section
            .style
            .with_property(
                PropertyId::Height,
                ComputedValue::LengthPercentageOrAuto(Some(px)),
            )
            .unwrap();
        let style = &mut section.children[0].style;
        for (property, value) in [
            (PropertyId::MarginTop, margin),
            (PropertyId::MarginBottom, margin),
            (PropertyId::PaddingTop, padding),
        ] {
            *style = style
                .with_property(property, ComputedValue::Length(Length::Px(value)))
                .unwrap();
        }

        let output = layout(&styled);
        let artifact = retain(&output);
        let retained = artifact.materialize(&styled).unwrap();
        let snapshot = output.to_image_sizing_debug_snapshot();
        assert_eq!(snapshot, retained.to_image_sizing_debug_snapshot());
        let row = snapshot.lines().nth(2).unwrap();
        assert!(row.starts_with("image[0]"));
        let range = format!("bounded={bounded} unavailable=false");
        assert!(row.contains(&range));
        for result in [&output, &retained] {
            let parent = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
            let image = find_layout_by_direct_node_id(parent, Id(3)).unwrap();
            let fixed = find_layout_by_direct_node_id(parent, Id(4)).unwrap();
            let other = find_layout_by_direct_node_id(parent, Id(5)).unwrap();
            let cross = image.flex_item_cross_axis.unwrap();
            let sizing = image.image_sizing.unwrap();
            assert!(cross.stretches());
            assert_eq!(cross.cross_offset().get(), margin);
            assert_eq!(image.rect.y, parent.content_y() + margin);
            assert_eq!(image.rect.width, 20.);
            assert_eq!(sizing.block.content().preferred_reason(), FlexDistributed);
            assert_eq!(sizing.block.content().value().get(), expected);
            let used = image.used_content_size.unwrap().block();
            assert_eq!(sizing.block.content(), used);
            assert_eq!(sizing.block.border().get(), expected + padding);
            assert_eq!(cross.target_cross_size(), sizing.block.border());
            assert_eq!(image.rect.height, cross.target_cross_size().get());
            assert_eq!(sizing.range.bounded, bounded);
            assert!(!sizing.range.unavailable);
            assert!(!fixed.flex_item_cross_axis.unwrap().stretches());
            assert_eq!(fixed.rect.height, 17.);
            let fixed_height = fixed.used_content_size.unwrap().block();
            assert_eq!(fixed_height.preferred_reason(), DefiniteLength);
            assert_eq!(other.rect.height, height);
            assert_eq!(parent.rect.height, height);
        }
    }
}

fn retain(output: &LayoutPhaseOutput<'_, '_>) -> RetainedLayoutArtifact {
    let key = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 1,
    }
    .for_viewport_width(320.);
    RetainedLayoutArtifact::from_layout_output(key, output)
}

#[test]
fn ak7_retained_decisions_replay_and_debug_bounds() {
    let dom = flow(
        (10..80)
            .map(|id| {
                element_with_attributes(
                    id,
                    ElementNamespace::Html,
                    "img",
                    vec![
                        ("src", "PRIVATE-src"),
                        ("alt", "PRIVATE-alt"),
                        ("width", "99.9"),
                    ],
                    vec![("width", "50%"), ("height", "50%"), ("margin-left", "10px")],
                    vec![],
                )
            })
            .collect(),
    );
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    let artifact = retain(&output);
    let retained = artifact.materialize(&styled).unwrap();
    let snapshot = output.to_image_sizing_debug_snapshot();
    assert_eq!(snapshot, retained.to_image_sizing_debug_snapshot());
    assert_eq!(snapshot, output.to_image_sizing_debug_snapshot());
    assert!(snapshot.starts_with("version: 1\nimage-sizing\nimage[0]"));
    assert!(snapshot.contains("images=70 omitted=") && !snapshot.contains("omitted=0"));
    assert!(!snapshot.contains("PRIVATE"));
    assert!(snapshot.contains(
        "reasons=percentage-of-definite-containing-block/deferred-indefinite-percentage"
    ));
    assert!(snapshot.contains("content=50.0x150.0 border=50.0x150.0"));
    assert!(snapshot.len() <= 16 * 1024 && snapshot.matches("image[").count() <= 64);
    let replay = |out: &LayoutPhaseOutput<'_, '_>| {
        let parent = find_layout_by_direct_node_id(out.root(), Id(2)).unwrap();
        let img = find_layout_by_direct_node_id(parent, Id(10)).unwrap();
        assert_eq!((img.rect.width, img.rect.height), (50., 150.));
        assert_eq!(
            img.used_content_size.unwrap().block().preferred_reason(),
            crate::SizeResolutionReason::DeferredIndefinitePercentage
        );
        layout_inline_for_paint(&TestMeasurer, parent.rect, parent)
            .iter()
            .map(|line| (line.baseline, line.fragments[0].paint_rect.rect()))
            .collect::<Vec<_>>()
    };
    let lines = replay(&output);
    assert_eq!(lines.len(), 70);
    assert_eq!(lines, replay(&retained));
}

#[test]
fn ak8_content_insets_survive_signed_cancellation_on_both_axes() {
    let dom = flow(vec![element(
        3,
        "img",
        vec![
            ("display", "block"),
            ("overflow", "clip"),
            ("width", "40px"),
            ("height", "30px"),
            ("border-left-style", "solid"),
            ("border-left-width", "3px"),
            ("border-top-style", "solid"),
            ("padding-top", "5px"),
        ],
        vec![],
    )]);
    let mut styled = css::build_style_tree(&dom, None);
    let style = &mut styled.children[0].children[0].style;
    for property in [PropertyId::PaddingLeft, PropertyId::BorderTopWidth] {
        *style = style
            .with_property(property, ComputedValue::Length(Length::Px(2e38)))
            .unwrap();
    }
    let output = layout(&styled);
    let retained = retain(&output);
    let replay = retained.materialize(&styled).unwrap();
    for tree in [&output, &replay] {
        let image = find_layout_by_direct_node_id(tree.root(), Id(3)).unwrap();
        let limit = crate::replaced::length::LIMIT;
        assert_eq!(image.box_metrics().padding_left, limit);
        assert_eq!(image.box_metrics().border_top, limit);
        let placed = Rectangle {
            x: -limit,
            y: -limit,
            ..image.overflow_clip().unwrap().rect()
        };
        let content = image.image_content_rect_at(placed).unwrap();
        let edges = image.image_box_edges_at(placed, [10., 20.]).unwrap();
        assert_eq!(edges.padding_start(), [10. - limit, 20.]);
        assert_eq!(edges.padding_end(), [53., 55.]);
        assert_eq!(edges.border_end(0.), [53., 55.]);
        // The small anchor and leading insets precede a span large
        // enough to cancel the scroll offset even at the clamp limit.
        let scrolled = image
            .image_box_edges_at(
                Rectangle {
                    x: -1.,
                    y: 2.,
                    ..placed
                },
                [-limit, -limit],
            )
            .unwrap();
        assert_eq!(scrolled.content_start(), [2., 7.]);
        assert_eq!(scrolled.content_end(), [42., 37.]);
        assert_eq!(
            (content.x, content.y, content.width, content.height),
            (3., 5., 40., 30.)
        );
    }
}

#[test]
fn ak8_late_cancellation_preserves_content_and_padding_ends() {
    // The small leading insets disappear in the rounded content anchor.
    // The content width cancels x, and trailing padding cancels y.
    let dom = flow(vec![element(
        3,
        "img",
        vec![
            ("display", "block"),
            ("overflow", "clip"),
            ("margin-left", "-1073741824px"),
            ("margin-top", "-1073741824px"),
            ("width", "1073741824px"),
            ("height", "30px"),
            ("padding-left", "3px"),
            ("padding-top", "5px"),
            ("padding-bottom", "1073741824px"),
            ("border-right-style", "solid"),
            ("border-right-width", "4px"),
        ],
        vec![],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    let retained = retain(&output);
    let replay = retained.materialize(&styled).unwrap();
    for tree in [&output, &replay] {
        let image = find_layout_by_direct_node_id(tree.root(), Id(3)).unwrap();
        let border = image.overflow_clip().unwrap().rect();
        assert_eq!([border.x, border.y], [-1073741824.; 2]);
        let edges = image.image_box_edges_at(border, [10., 20.]).unwrap();
        assert_eq!(edges.content_end()[0], 13.);
        assert_eq!(edges.padding_end(), [13., 55.]);
        assert_eq!(edges.border_end(0.), [17., 55.]);
    }
}

#[test]
fn ak8_translation_precedes_rounding_on_both_image_axes() {
    let dom = flow(vec![element(
        3,
        "img",
        vec![
            ("display", "block"),
            ("width", "40px"),
            ("height", "30px"),
            ("border-left-style", "solid"),
            ("border-left-width", "1px"),
            ("border-top-style", "solid"),
            ("border-top-width", "2px"),
            ("padding-left", "3px"),
            ("padding-top", "5px"),
            ("padding-right", "4px"),
            ("padding-bottom", "6px"),
            ("border-right-style", "solid"),
            ("border-right-width", "7px"),
            ("border-bottom-style", "solid"),
            ("border-bottom-width", "8px"),
        ],
        vec![],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout(&styled);
    let retained = retain(&output);
    let replay = retained.materialize(&styled).unwrap();
    let limit = crate::replaced::length::LIMIT;
    for tree in [&output, &replay] {
        let image = find_layout_by_direct_node_id(tree.root(), Id(3)).unwrap();
        let placed = Rectangle {
            x: limit,
            y: limit,
            ..image.rect
        };
        let edges = image.image_box_edges_at(placed, [-limit, -limit]).unwrap();
        assert_eq!(edges.border_start(0.), [0., 0.]);
        assert_eq!(edges.padding_start(), [1., 2.]);
        assert_eq!(edges.content_start(), [4., 7.]);
        assert_eq!(edges.content_end(), [44., 37.]);
        assert_eq!(edges.padding_end(), [48., 43.]);
        assert_eq!(edges.border_end(0.), [55., 51.]);
        assert_eq!(edges.border_start(-4.), [-4., -4.]);
        assert_eq!(edges.border_end(4.), [59., 55.]);

        // A nested fragment can contribute both a large displacement
        // cancelled by scrolling and a small displacement on either axis.
        let local = Rectangle {
            x: 10.,
            y: 40.,
            ..image.rect
        };
        let edges = image
            .image_box_edges_at(local, [-limit, -limit])
            .unwrap()
            .translated([[3., -4.], [f64::from(limit); 2]]);
        assert_eq!(edges.border_start(-4.), [9., 32.]);
        assert_eq!(edges.padding_start(), [14., 38.]);
        assert_eq!(edges.content_start(), [17., 43.]);
        assert_eq!(edges.content_end(), [57., 73.]);
        assert_eq!(edges.padding_end(), [61., 79.]);
        assert_eq!(edges.border_end(4.), [72., 91.]);
    }
}

#[test]
fn ak9_only_video_participates_in_flow_and_enclosing_link_hits() {
    for display in ["inline", "inline-block", "block"] {
        let video = element(
            3,
            "video",
            vec![("display", display), ("width", "80px"), ("height", "40px")],
            vec![
                element(
                    6,
                    "div",
                    vec![("display", "block")],
                    vec![text(7, "hidden")],
                ),
                element_with_attributes(
                    8,
                    ElementNamespace::Html,
                    "a",
                    vec![("href", "hidden")],
                    vec![("position", "absolute")],
                    vec![element(9, "input", vec![], vec![])],
                ),
                element(10, "source", vec![("display", "block")], vec![]),
                element(11, "track", vec![], vec![]),
            ],
        );
        let audio = element(
            12,
            "audio",
            vec![("display", "block")],
            vec![element(13, "img", vec![("position", "fixed")], vec![])],
        );
        let children = if display == "block" {
            vec![video, audio]
        } else {
            vec![
                element_with_attributes(
                    5,
                    ElementNamespace::Html,
                    "a",
                    vec![("href", "outer")],
                    vec![],
                    vec![video],
                ),
                audio,
                element(
                    14,
                    "video",
                    vec![("display", "inline"), ("width", "60px")],
                    vec![],
                ),
            ]
        };
        let dom = flow(children);
        let styled = css::build_style_tree(&dom, None);
        let output = layout(&styled);
        let replay = retain(&output).materialize(&styled).unwrap();
        for result in [&output, &replay] {
            let parent = find_layout_by_direct_node_id(result.root(), Id(2)).unwrap();
            let following = find_layout_by_direct_node_id(result.root(), Id(4)).unwrap();
            let leaf = find_layout_by_direct_node_id(parent, Id(3)).unwrap();
            assert!(leaf.children.is_empty());
            for id in 6..=13 {
                assert!(find_layout_by_direct_node_id(parent, Id(id)).is_none());
            }
            if display == "block" {
                assert_eq!((leaf.rect.width, leaf.rect.height), (80., 40.));
                assert_eq!(following.rect.y, parent.rect.y + 40.);
            } else {
                let lines = layout_inline_for_paint(&TestMeasurer, parent.rect, parent);
                assert_eq!(lines.len(), 2);
                let r = lines[0].fragments[0].paint_rect.rect();
                let hit = crate::hit_test(parent, (r.x + 2., r.y + 2.), &TestMeasurer).unwrap();
                assert_eq!(hit.kind, crate::HitKind::Link);
                assert_eq!(hit.node_id, Id(5));
                assert_eq!(hit.href.as_deref(), Some("outer"));
            }
        }
    }
}

#[test]
fn ao4_image_flex_basis_drives_ratio_transfer_in_both_axes() {
    let ratio = [2, 1];
    let row = image_row(
        ratio,
        "display:flex; width:160px",
        "width:90px; height:auto; flex:1 1 50%",
        None,
    );
    let styled = hinted_style(&row, ratio);
    check_single_image(&styled, (160., 80.), (160., 80.), Some(80.), false, false);

    let column = image_row(
        ratio,
        "display:flex; flex-direction:column; width:200px; height:120px; align-items:start",
        "width:auto; height:10px; flex:0 0 40px",
        None,
    );
    let styled = hinted_style(&column, ratio);
    let output = layout(&styled);
    let image = find_layout_by_direct_node_id(output.root(), Id(3)).unwrap();
    assert_eq!((image.rect.width, image.rect.height), (80., 40.));
    assert_eq!(
        image.flex_item_main_axis.unwrap().base_main_size().get(),
        40.
    );
    assert_eq!(
        image
            .flex_item_cross_axis
            .unwrap()
            .target_cross_size()
            .get(),
        80.
    );
}

#[test]
fn ao4_definite_row_stretch_transfers_ratio_into_content_basis() {
    // Covers the definite, single-line stretch case from WPT
    // css/css-flexbox/image-as-flexitem-size-003.html using local raster metadata.
    struct Raster;
    impl crate::ReplacedElementInfoProvider for Raster {
        fn resolve_image_source(&self, _: Id, _: &str) -> Option<String> {
            None
        }

        fn intrinsic_for_img(
            &self,
            owner: Id,
        ) -> Option<crate::replaced::intrinsic::IntrinsicSize> {
            (owner == Id(3)).then(|| crate::replaced::intrinsic::IntrinsicSize::raster([16, 16]))
        }
    }
    for (item_style, base, size) in [
        ("width:auto; min-width:0", 40., (40., 40.)),
        (
            "width:7px; flex-basis:content; min-width:0",
            40.,
            (40., 40.),
        ),
        ("width:12px; min-width:0", 12., (12., 40.)),
        ("flex-basis:10px; min-width:0", 10., (10., 40.)),
        ("height:12px; min-width:0", 12., (12., 12.)),
        ("align-self:start; min-width:0", 16., (16., 16.)),
        (
            concat!(
                "margin-top:2px; margin-bottom:2px; padding-top:3px; padding-bottom:3px;",
                "padding-left:1px; padding-right:1px; min-width:0"
            ),
            32.,
            (32., 36.),
        ),
    ] {
        let row = styled_element(
            2,
            "section",
            "display:flex; width:40px; height:40px",
            vec![styled_element(3, "img", item_style, vec![])],
        );
        let dom = doc(vec![styled_element(10, "html", "display:block", vec![row])]);
        let env = css::SelectorMatchingEnvironment::new(html::DocumentMode::NoQuirks);
        let styled = css::build_style_tree_with_stylesheets(&dom, env, &[]).unwrap();
        let output = layout_document(LayoutPhaseInput::new(
            &styled,
            320.,
            &TestMeasurer,
            Some(&Raster),
        ));
        let image = find_layout_by_direct_node_id(output.root(), Id(3)).unwrap();
        assert_eq!(
            image.flex_item_main_axis.unwrap().base_main_size().get(),
            base,
            "{item_style}: {}",
            output.to_flex_debug_snapshot()
        );
        assert_eq!((image.rect.width, image.rect.height), size, "{item_style}");
    }
}
