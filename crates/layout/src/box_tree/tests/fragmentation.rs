use css::{BreakBetween, BreakInside};
use html::internal::Id;

use super::support::*;
use crate::inline::{InlineFragment, layout_inline_paint_fragments};
use crate::{
    BoxFragment, BoxId, BreakControls, BreakOpportunity, CssPx, FragmentationContext,
    FragmentationOutput, LayoutBox, LayoutPhaseInput, Rectangle, RetainedLayoutArtifact,
    RetainedLayoutKeySeed, SignedCssPx, layout_document,
};

fn find<'a, 's, 'd>(root: &'a LayoutBox<'s, 'd>, id: u32) -> &'a LayoutBox<'s, 'd> {
    find_layout_by_direct_node_id(root, Id(id)).expect("fixture box")
}

fn single_fragment(fragments: &FragmentationOutput<'_, '_>, source: BoxId) -> BoxFragment {
    let mut matching = fragments
        .box_fragments
        .iter()
        .filter(|f| f.source == source);
    let fragment = *matching.next().expect("placed fragment");
    assert!(
        matching.next().is_none(),
        "expected one fragment for {source:?}"
    );
    fragment
}

#[test]
fn aq9_single_page_reuses_break_metadata_and_retains_exact_page_geometry() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![],
        vec![
            element(
                3,
                "div",
                vec![
                    ("width", "50%"),
                    ("height", "30px"),
                    ("break-before", "page"),
                    ("break-after", "left"),
                ],
                vec![text(5, "Print")],
            ),
            element(
                4,
                "div",
                vec![("height", "40px"), ("break-inside", "avoid-page")],
                vec![],
            ),
        ],
    )]);
    let style = css::build_style_tree(&dom, None);
    let dimensions = Some([101.25, 80.0].map(|px| CssPx::new(px).unwrap()));
    let context = |left, right| {
        FragmentationContext::for_print(
            dimensions,
            [12.0, right, 8.0, left].map(|px| SignedCssPx::new(px).unwrap()),
        )
    };
    let input = |fragmentation| {
        LayoutPhaseInput::new(&style, 200.0, &TestMeasurer, None).with_fragmentation(fragmentation)
    };
    let seed = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    };
    let first_page = context(5.0, 10.0);
    let key = seed.for_layout_input(&input(first_page));
    let same_area_size = seed.for_layout_input(&input(context(7.0, 8.0)));
    assert_ne!(
        key, same_area_size,
        "page content offset participates in reuse"
    );
    assert_ne!(key, seed.for_layout_input(&input(context(5.0, 10.125))));
    let output = layout_document(input(first_page));
    let page = output.fragmentation_context().page().unwrap();
    assert_eq!(
        page.content_area(),
        Rectangle {
            x: 5.0,
            y: 12.0,
            width: 86.25,
            height: 60.0
        },
    );
    assert_eq!(
        output.initial_containing_block().height().definite_value(),
        CssPx::new(60.0)
    );

    let fragments = output.fragments(&TestMeasurer);
    assert_eq!(fragments.context, first_page);
    let first = find(output.root(), 3).box_id();
    let second = find(output.root(), 4).box_id();
    let first_fragment = single_fragment(&fragments, first);
    let second_fragment = single_fragment(&fragments, second);
    assert_eq!(first_fragment.geometry.border_rect.width, 43.125);
    assert_eq!(second_fragment.geometry.border_rect.y, 30.0);
    assert_eq!(output.content_height(), 70.0);
    assert_eq!(
        first_fragment.break_controls,
        Some(BreakControls {
            before: BreakBetween::Page,
            after: BreakBetween::Left,
            inside: BreakInside::Auto
        }),
    );
    assert_eq!(
        second_fragment.break_controls.unwrap().inside,
        BreakInside::AvoidPage
    );
    assert!(
        fragments
            .break_opportunities
            .contains(&BreakOpportunity::BetweenBlocks {
                previous: first,
                next: second
            },)
    );
    assert!(
        fragments
            .inline_fragments
            .iter()
            .any(|entry| entry.owner == first)
    );
    let snapshot = output.to_fragmentation_debug_snapshot(&TestMeasurer);
    assert!(
        snapshot.contains("context: print-single-page\nfragmentainers: 1\npage-fragment page=1")
    );
    assert!(snapshot.contains("break-before=Page break-after=Left break-inside=Auto"));
    let retained = RetainedLayoutArtifact::from_layout_output(key, &output);
    let rebuilt_style = css::build_style_tree(&dom, None);
    let materialized = retained.materialize(&rebuilt_style).unwrap();
    assert_eq!(materialized.viewport_width(), 86.25);
    assert_eq!(
        materialized.to_fragmentation_debug_snapshot(&TestMeasurer),
        snapshot
    );
}

#[test]
fn aq9_print_page_geometry_handles_unmeasured_and_overconstrained_areas() {
    let margins = [30.0, -7.0, 30.0, -3.0].map(|px| SignedCssPx::new(px).unwrap());
    assert_eq!(
        FragmentationContext::for_print(None, margins),
        FragmentationContext::PrintWithoutPage
    );
    let size = Some([90.0, 50.0].map(|px| CssPx::new(px).unwrap()));
    let page = FragmentationContext::for_print(size, margins)
        .page()
        .unwrap();
    assert_eq!(
        page.content_area(),
        Rectangle {
            x: -3.0,
            y: 30.0,
            width: 100.0,
            height: 0.0
        },
    );
    let overflowing = [0.0, -f32::MAX, 0.0, -f32::MAX].map(|px| SignedCssPx::new(px).unwrap());
    assert_eq!(
        FragmentationContext::for_print(size, overflowing),
        FragmentationContext::PrintWithoutPage,
    );
}

#[test]
fn an9_continuous_break_controls_preserve_geometry_past_the_viewport() {
    let fixture = |first_breaks, second_breaks| {
        doc(vec![element(
            2,
            "div",
            vec![],
            vec![
                element(3, "div", first_breaks, vec![]),
                element(4, "div", second_breaks, vec![]),
            ],
        )])
    };
    let dom = fixture(
        vec![
            ("height", "30px"),
            ("break-before", "page"),
            ("break-after", "column"),
        ],
        vec![
            ("height", "40px"),
            ("break-before", "avoid-page"),
            ("break-inside", "avoid-column"),
        ],
    );
    let baseline_dom = fixture(vec![("height", "30px")], vec![("height", "40px")]);
    let styled = css::build_style_tree(&dom, None);
    let baseline_style = css::build_style_tree(&baseline_dom, None);
    let layout = |style| {
        layout_document(
            LayoutPhaseInput::new(style, 100.0, &TestMeasurer, None)
                .with_viewport_height(CssPx::new(20.0)),
        )
    };
    let output = layout(&styled);
    let baseline = layout(&baseline_style);
    let fragments = output.fragments(&TestMeasurer);
    assert_eq!(fragments.context, FragmentationContext::Continuous);
    assert_eq!(output.document_rect(), baseline.document_rect());
    assert_eq!(output.content_height(), 70.0);

    let first = find(output.root(), 3);
    let second = find(output.root(), 4);
    let first_fragment = single_fragment(&fragments, first.box_id());
    let second_fragment = single_fragment(&fragments, second.box_id());
    assert_eq!(
        first_fragment.geometry.border_rect,
        find(baseline.root(), 3).rect
    );
    assert_eq!(
        second_fragment.geometry.border_rect,
        find(baseline.root(), 4).rect
    );
    assert_eq!(second_fragment.geometry.border_rect.y, 30.0);
    assert_eq!(
        first_fragment.break_controls,
        Some(BreakControls {
            before: BreakBetween::Page,
            after: BreakBetween::Column,
            inside: BreakInside::Auto,
        })
    );
    assert_eq!(
        second_fragment.break_controls,
        Some(BreakControls {
            before: BreakBetween::AvoidPage,
            after: BreakBetween::Auto,
            inside: BreakInside::AvoidColumn,
        })
    );
    assert_eq!(
        fragments.break_opportunities,
        [BreakOpportunity::BetweenBlocks {
            previous: first.box_id(),
            next: second.box_id(),
        }]
    );

    let snapshot = output.to_fragmentation_debug_snapshot(&TestMeasurer);
    assert!(
        snapshot.starts_with(
            "version: 1\nlayout-fragmentation\ncontext: continuous\nfragmentainers: 0\n"
        )
    );
    assert!(snapshot.contains("break-before=Page break-after=Column break-inside=Auto\n"));
    assert!(
        snapshot.contains("break-before=AvoidPage break-after=Auto break-inside=AvoidColumn\n")
    );
    let retained = RetainedLayoutArtifact::from_layout_output(
        RetainedLayoutKeySeed {
            identity_domain: 1,
            layout_input_generation: 1,
            layout_style_generation: 1,
            text_measurement_generation: 0,
            replaced_metadata_generation: 0,
        }
        .for_viewport_width(100.0),
        &output,
    );
    let rebuilt_style = css::build_style_tree(&dom, None);
    let materialized = retained
        .materialize(&rebuilt_style)
        .expect("materialize layout");
    assert_eq!(
        materialized.to_fragmentation_debug_snapshot(&TestMeasurer),
        snapshot
    );
}

#[test]
fn an9_wrapping_preserves_inline_slices_and_text_fragment_sources() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("width", "45px"),
            ("font-size", "10px"),
            ("break-inside", "avoid"),
        ],
        vec![element(
            3,
            "span",
            vec![("break-before", "page")],
            vec![text(4, "one two three four")],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let fragments = output.fragments(&TestMeasurer);
    let host = find(output.root(), 2);
    let inline = find(output.root(), 3);
    let text = find(output.root(), 4);
    assert_eq!(
        single_fragment(&fragments, host.box_id())
            .break_controls
            .unwrap()
            .inside,
        BreakInside::Avoid
    );
    let lines = &fragments
        .inline_fragments
        .iter()
        .find(|f| f.owner == host.box_id())
        .unwrap()
        .lines;
    let paint = layout_inline_paint_fragments(&TestMeasurer, host);
    assert_eq!(lines.len(), 3);
    assert_eq!(paint.len(), lines.len());

    let mut expected_slices = Vec::new();
    for (line, paint_line) in lines.iter().zip(paint) {
        assert_eq!(line.baseline, paint_line.baseline);
        assert_eq!(line.rect, paint_line.rect);
        assert!(
            matches!(line.fragments[0].kind, InlineFragment::Container { layout, .. } if layout.box_id() == inline.box_id())
        );
        expected_slices.push(line.fragments[0].paint_rect.rect());
        assert_eq!(line.fragments.len() - 1, paint_line.fragments.len());
        for (fragment, paint_fragment) in line.fragments[1..].iter().zip(paint_line.fragments) {
            assert!(
                matches!(fragment.kind, InlineFragment::Text { container: Some(container), source: Some(source), .. } if container == inline.box_id() && source.box_id == text.box_id() && source.node_id == text.node_id())
            );
            assert_eq!(fragment.paint_rect, paint_fragment.paint_rect);
            assert_eq!(fragment.advance_rect, paint_fragment.advance_rect);
            assert_eq!(fragment.baseline, paint_fragment.baseline);
            assert_eq!(fragment.source_range, paint_fragment.source_range);
        }
    }
    let slices: Vec<_> = fragments
        .box_fragments
        .iter()
        .filter(|f| f.source == inline.box_id())
        .collect();
    assert_eq!(
        slices
            .iter()
            .map(|f| f.geometry.border_rect)
            .collect::<Vec<_>>(),
        expected_slices
    );
    assert!(slices.iter().all(|f| f.break_controls.is_none()));
    assert!(
        fragments
            .box_fragments
            .iter()
            .all(|f| f.source != text.box_id())
    );
    assert_eq!(
        fragments.break_opportunities,
        [
            BreakOpportunity::BetweenLines {
                owner: host.box_id(),
                next_line: 1
            },
            BreakOpportunity::BetweenLines {
                owner: host.box_id(),
                next_line: 2
            },
        ]
    );
    let snapshot = output.to_fragmentation_debug_snapshot(&TestMeasurer);
    assert!(snapshot.contains("text box="));
    assert!(snapshot.contains("baseline="));
    assert!(snapshot.contains("break-opportunity between-lines"));
    assert!(!snapshot.contains("three"));
}

#[test]
fn an9_fragments_distinguish_placed_boxes_and_line_owned_replacements() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("position", "relative"),
            ("left", "4px"),
            ("top", "7px"),
            ("width", "100px"),
            ("overflow", "hidden"),
        ],
        vec![
            element(
                3,
                "div",
                vec![
                    ("position", "absolute"),
                    ("left", "2px"),
                    ("top", "3px"),
                    ("width", "10px"),
                    ("height", "8px"),
                    ("break-after", "page"),
                ],
                vec![],
            ),
            element(
                4,
                "div",
                vec![
                    ("position", "fixed"),
                    ("right", "1px"),
                    ("bottom", "2px"),
                    ("width", "6px"),
                    ("height", "3px"),
                ],
                vec![],
            ),
            element(
                5,
                "div",
                vec![
                    ("float", "left"),
                    ("width", "12px"),
                    ("height", "15px"),
                    ("break-after", "avoid"),
                ],
                vec![],
            ),
            element(
                6,
                "img",
                vec![("display", "block"), ("width", "10px"), ("height", "10px")],
                vec![],
            ),
            element(
                7,
                "div",
                vec![],
                vec![
                    text(8, "before"),
                    element(9, "img", vec![("width", "5px"), ("height", "5px")], vec![]),
                    element(10, "input", vec![("position", "absolute")], vec![]),
                    element(
                        11,
                        "span",
                        vec![("display", "inline-block"), ("overflow", "hidden")],
                        vec![element(
                            12,
                            "div",
                            vec![("width", "5px"), ("height", "2px")],
                            vec![],
                        )],
                    ),
                ],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(
        LayoutPhaseInput::new(&styled, 120.0, &TestMeasurer, None)
            .with_viewport_height(CssPx::new(80.0)),
    );
    let fragments = output.fragments(&TestMeasurer);
    for id in 2..=6 {
        let layout = find(output.root(), id);
        let fragment = single_fragment(&fragments, layout.box_id());
        assert_eq!(Some(fragment.geometry.border_rect), layout.border_box());
        assert_eq!(fragment.geometry.overflow_clip, layout.overflow_clip());
        assert_eq!(fragment.coordinate_space, None);
    }
    assert!(
        single_fragment(&fragments, find(output.root(), 2).box_id())
            .geometry
            .overflow_clip
            .is_some()
    );
    assert!(
        single_fragment(&fragments, find(output.root(), 3).box_id())
            .break_controls
            .is_none()
    );
    assert!(
        single_fragment(&fragments, find(output.root(), 4).box_id())
            .break_controls
            .is_none()
    );
    assert_eq!(
        single_fragment(&fragments, find(output.root(), 5).box_id())
            .break_controls
            .unwrap()
            .after,
        BreakBetween::Avoid
    );

    let replaced = find(output.root(), 9);
    let atomic = find(output.root(), 11);
    let host = find(output.root(), 7);
    let lines = layout_inline_paint_fragments(&TestMeasurer, host);
    for source in [replaced.box_id(), atomic.box_id()] {
        let line_fragment = lines.iter().flat_map(|line| &line.fragments)
            .find(|f| matches!(f.kind, InlineFragment::Box { layout: Some(b), .. } | InlineFragment::Replaced { layout: Some(b), .. } if b.box_id() == source))
            .expect("line placement");
        let projected = single_fragment(&fragments, source);
        assert_eq!(
            projected.geometry.border_rect,
            line_fragment.paint_rect.rect()
        );
        assert_eq!(projected.coordinate_space, None);
        assert!(projected.break_controls.is_none());
    }
    let atomic_fragment = single_fragment(&fragments, atomic.box_id());
    assert_eq!(
        atomic_fragment.geometry.overflow_clip.unwrap().rect(),
        atomic_fragment.geometry.border_rect
    );
    assert_eq!(
        single_fragment(&fragments, find(output.root(), 12).box_id()).coordinate_space,
        Some(atomic.box_id())
    );

    let deferred = find(output.root(), 10);
    assert!(deferred.border_box().is_none());
    assert!(
        fragments
            .box_fragments
            .iter()
            .all(|f| f.source != deferred.box_id())
    );
}

#[test]
fn an9_prelaid_atomic_omitted_from_its_line_has_no_fragment_or_descendant_geometry() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![("height", "1px")],
        vec![element(
            3,
            "span",
            vec![("display", "inline-block"), ("width", "20px")],
            vec![element(4, "div", vec![("height", "10px")], vec![])],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
    let atomic = find(output.root(), 3);
    let child = find(output.root(), 4);
    assert_eq!(atomic.rect.height, 10.0);
    assert_eq!(child.rect.height, 10.0);
    let fragments = output.fragments(&TestMeasurer);
    assert!(fragments.inline_fragments.is_empty());
    assert!(fragments.box_fragments.iter().all(|fragment| {
        fragment.source != atomic.box_id() && fragment.source != child.box_id()
    }));
}

#[test]
fn an9_standalone_root_fragments_require_used_source_geometry() {
    for display in ["inline-block", "none"] {
        let dom = element(
            2,
            "span",
            vec![("display", display), ("width", "20px"), ("height", "10px")],
            vec![],
        );
        let styled = css::build_style_tree(&dom, None);
        let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        let fragments = output.fragments(&TestMeasurer);
        if display == "none" {
            assert!(fragments.box_fragments.is_empty());
        } else {
            let fragment = single_fragment(&fragments, output.root().box_id());
            assert_eq!(fragment.geometry.border_rect, output.root().rect);
            assert_eq!(fragment.coordinate_space, None);
        }
    }
}
