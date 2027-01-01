mod advanced_layout;

use super::super::Tab;
use super::support::no_quirks_patch_publication_from_output;
use crate::rendering::{
    RenderInvalidationEntryPoint, RenderPhaseExecutionKind, RenderRebuildTrigger, RenderingPhase,
};
use bus::CoreEvent;
use egui::Context;
use html::{HtmlParseOptions, parse_document};

#[test]
fn ui_content_consumes_pending_render_work_through_explicit_orchestration_path() {
    let mut tab = Tab::new(1);
    let request_id = super::support::admit_document(&mut tab, "https://example.com/");

    let output = parse_document(
        "<!doctype html><html><head><style>p { color: red; }</style></head><body><p>Hello</p></body></html>",
        HtmlParseOptions::default(),
    )
    .expect("parse should succeed");

    tab.on_core_event(CoreEvent::DomPatchUpdate {
        tab_id: tab.tab_id,
        request_id,
        publication: no_quirks_patch_publication_from_output(output),
    })
    .unwrap();

    assert_eq!(
        tab.pending_render_work
            .requests()
            .iter()
            .map(|request| request.entry_point())
            .collect::<Vec<_>>(),
        vec![
            RenderInvalidationEntryPoint::StylesheetSetChanged,
            RenderInvalidationEntryPoint::DocumentReplaced,
            RenderInvalidationEntryPoint::DomStructureChanged,
            RenderInvalidationEntryPoint::DomPublicationStyleInvalidated,
        ]
    );

    let ctx = Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        tab.ui_content(ctx).unwrap();
    });

    assert!(tab.pending_render_work.is_empty());
    let trace = tab
        .last_render_trace
        .as_ref()
        .expect("ui frame should store an orchestration trace");
    assert!(
        trace
            .triggered_entry_points
            .contains(&RenderInvalidationEntryPoint::DocumentReplaced)
    );
    assert_eq!(trace.style.kind, RenderPhaseExecutionKind::Requested);
    assert_eq!(
        trace.style.direct_triggers,
        vec![
            RenderRebuildTrigger::StylesheetSetChanged,
            RenderRebuildTrigger::DomPublicationStyleInvalidated,
        ]
    );
    assert_eq!(trace.layout.kind, RenderPhaseExecutionKind::Requested);
    assert!(trace.layout.cascaded_from.contains(&RenderingPhase::Style));
    assert_eq!(
        trace.semantic_phase_order,
        vec![
            RenderingPhase::Style,
            RenderingPhase::Layout,
            RenderingPhase::Paint,
        ]
    );
}

#[test]
fn frame_result_exposes_absent_document_and_style_failure() {
    use crate::tab::PageFrameStatus;
    let ctx = Context::default();
    let mut tab = Tab::new(1);
    ctx.begin_pass(egui::RawInput::default());
    assert_eq!(tab.ui_content(&ctx).unwrap(), PageFrameStatus::NoDocument);
    let _ = ctx.end_pass();
    // Deliberately violate the production publication invariant in this private
    // Browser regression test; no such initialization surface is exported.
    tab.page.dom = Some(Box::new(
        html::parse_document("<p>ok", HtmlParseOptions::default())
            .unwrap()
            .document,
    ));
    ctx.begin_pass(egui::RawInput::default());
    assert!(matches!(
        tab.ui_content(&ctx),
        Err(css::ComputedStyleResolutionError::MissingMatchingEnvironment)
    ));
    let _ = ctx.end_pass();
    assert!(tab.last_render_trace.is_none());
}

fn aq2_tab() -> Tab {
    tab_with_render_document("<!doctype html><div style='height:1000px'>content</div>")
}

fn tab_with_render_document(source: &str) -> Tab {
    let mut tab = Tab::new(1);
    let request_id = super::support::admit_document(&mut tab, "https://example.com/");
    let output = parse_document(source, HtmlParseOptions::default()).unwrap();
    tab.on_core_event(CoreEvent::DomPatchUpdate {
        tab_id: tab.tab_id,
        request_id,
        publication: no_quirks_patch_publication_from_output(output),
    })
    .unwrap();
    tab
}

#[test]
fn al7_runtime_paints_wrapped_and_forced_lines_in_order() {
    let mut tab = aq5_settled_document(concat!(
        "<!doctype html><div style='width:47px;font-size:12px'>",
        "alpha xy<br><em>tail</em></div>",
    ));
    let ctx = Context::default();
    let mut previous = None;
    for _ in 0..2 {
        let output = aq5_frame(&mut tab, &ctx, aq2_input(640.0, 480.0, 1.0));
        let text: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape {
                    Some((text.galley.text(), text.pos))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            text.iter().map(|(text, _)| *text).collect::<Vec<_>>(),
            ["alpha", "xy", "tail"]
        );
        assert!(
            text.windows(2)
                .all(|pair| pair[0].1.x == pair[1].1.x && pair[0].1.y < pair[1].1.y)
        );
        let positions: Vec<_> = text.into_iter().map(|(_, pos)| pos).collect();
        if let Some(first_frame) = &previous {
            assert_eq!(first_frame, &positions);
            assert_eq!(
                tab.last_render_trace.as_ref().unwrap().layout.kind,
                RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts,
            );
        }
        previous = Some(positions);
    }
}

#[test]
fn am6_runtime_paints_normalized_text_on_fresh_and_retained_frames() {
    let mut tab = aq5_settled_document(concat!(
        "<!doctype html><style>pre { text-transform: uppercase; }</style>",
        "<pre>  a\r\n  b<br><span style='text-transform: lowercase'>C</span></pre>",
    ));
    let ctx = Context::default();
    let mut previous = None;
    for _ in 0..2 {
        let output = aq5_frame(&mut tab, &ctx, aq2_input(640.0, 480.0, 1.0));
        let words: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if !text.galley.text().trim().is_empty() => {
                    Some((text.galley.text(), text.pos))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            words.iter().map(|(text, _)| *text).collect::<Vec<_>>(),
            ["A", "B", "c"]
        );
        assert_eq!(words[0].1.x, words[1].1.x);
        assert!(words[1].1.x > words[2].1.x);
        assert!(words[0].1.y < words[1].1.y && words[1].1.y < words[2].1.y);
        let positions: Vec<_> = words.into_iter().map(|(_, pos)| pos).collect();
        if let Some(first_frame) = &previous {
            assert_eq!(first_frame, &positions);
            assert_eq!(
                tab.last_render_trace.as_ref().unwrap().layout.kind,
                RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts,
            );
        }
        previous = Some(positions);
    }
}

fn aq2_input(width: f32, height: f32, scale: f32) -> egui::RawInput {
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, height),
        )),
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .native_pixels_per_point = Some(scale);
    input
}

fn aq2_frame(
    tab: &mut Tab,
    ctx: &Context,
    input: egui::RawInput,
) -> crate::rendering::RetainedRenderStateDebugSnapshot {
    ctx.begin_pass(input);
    let status = tab.ui_content(ctx).unwrap();
    let _ = ctx.end_pass();
    assert_eq!(status, crate::tab::PageFrameStatus::Rendered);
    assert!(tab.pending_render_work.is_empty());
    let snapshot = tab.page.retained_render_state_debug_snapshot();
    assert!(snapshot.dirty_state.entries.is_empty());
    snapshot
}

#[test]
fn an3_height_only_resize_updates_the_initial_containing_block_and_reuses_the_next_frame() {
    let mut tab = tab_with_render_document(
        "<!doctype html><html style='display:block;height:50%'><body></body></html>",
    );
    let ctx = Context::default();
    let mut previous_key = None;
    for (height, repeated) in [(150.0, false), (100.0, false), (100.0, true)] {
        let snapshot = aq2_frame(&mut tab, &ctx, aq2_input(320.0, height, 1.0));
        let layout = tab.page.retained_layout_artifact().unwrap();
        let initial = layout.initial_containing_block();
        assert_eq!(initial.width().get(), 320.0);
        assert_eq!(
            initial.height(),
            layout::AvailableSize::definite(height).unwrap()
        );
        let html_box = layout.root().children().next().unwrap();
        assert_eq!(html_box.border_box().unwrap().height, height / 2.0);
        assert_eq!(Some(layout.key()) == previous_key, repeated);
        assert_eq!(
            snapshot.layout_artifacts.last_action
                == crate::rendering::RetainedLayoutArtifactAction::Reused,
            repeated,
        );
        previous_key = Some(layout.key());
    }
}

#[test]
fn an4_runtime_paints_relative_inset_shorthand_after_resize_and_retained_reuse() {
    let mut tab = aq5_settled_document(concat!(
        "<!doctype html><style>",
        "html, body { display:block; margin:0; padding:0 }",
        "div { display:block; width:100px; height:32px; font-size:12px }",
        "#moved { position:relative; inset:10vh auto auto 15px; background-color:#123456 }",
        "#sibling { background-color:#456789 }",
        "</style><div id=moved>moved</div><div id=sibling>sibling</div>",
    ));
    let ctx = Context::default();
    let mut previous_layout_key = None;
    for (height, repeated) in [(250.0, false), (350.0, false), (350.0, true)] {
        let output = aq5_frame(&mut tab, &ctx, aq2_input(320.0, height, 1.0));
        let fill_origin = |color| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect) if rect.fill == color => Some(rect.rect.min),
                    _ => None,
                })
                .unwrap()
        };
        let text_origin = |label| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos),
                    _ => None,
                })
                .unwrap()
        };
        let moved = fill_origin(egui::Color32::from_rgb(0x12, 0x34, 0x56));
        let sibling = fill_origin(egui::Color32::from_rgb(0x45, 0x67, 0x89));
        let expected = egui::vec2(15.0, height / 10.0 - 32.0);
        assert_eq!(moved - sibling, expected);
        assert_eq!(text_origin("moved") - text_origin("sibling"), expected);

        let key = tab.page.retained_layout_artifact().unwrap().key();
        assert_eq!(Some(key) == previous_layout_key, repeated);
        let trace = tab.last_render_trace.as_ref().unwrap();
        assert_eq!(
            trace.layout.kind == RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts,
            repeated,
        );
        previous_layout_key = Some(key);
    }
}

#[test]
fn an6_runtime_paints_fixed_bottom_after_height_resize_and_retained_reuse() {
    let mut tab = aq5_settled_document(concat!(
        "<!doctype html><style>",
        "html, body { display:block; margin:0; padding:0 }",
        "main { display:block; position:relative; top:7px; width:100px; height:40px }",
        "aside { display:block; position:fixed; inset:auto 20px 10% auto; ",
        "        width:30px; height:20px; background-color:#123456 }",
        "footer { display:block; height:10px; background-color:#456789 }",
        "</style><main><aside></aside><footer></footer></main>",
    ));
    let ctx = Context::default();
    let mut previous_key = None;
    for (height, repeated) in [(200.0, false), (300.0, false), (300.0, true)] {
        let output = aq5_frame(&mut tab, &ctx, aq2_input(320.0, height, 1.0));
        let fill_origin = |color| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect) if rect.fill == color => Some(rect.rect.min),
                    _ => None,
                })
                .unwrap()
        };
        let fixed = fill_origin(egui::Color32::from_rgb(0x12, 0x34, 0x56));
        let flow = fill_origin(egui::Color32::from_rgb(0x45, 0x67, 0x89));
        assert_eq!(fixed - flow, egui::vec2(270.0, height * 0.9 - 27.0));

        let key = tab.page.retained_layout_artifact().unwrap().key();
        assert_eq!(Some(key) == previous_key, repeated);
        assert_eq!(
            tab.last_render_trace.as_ref().unwrap().layout.kind
                == RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts,
            repeated
        );
        previous_key = Some(key);
    }
}

#[test]
fn aq2_real_frames_rebuild_on_subpixel_height_and_scale_changes_only_once() {
    use crate::rendering::RepaintExecutionScope;
    use crate::rendering::environment::{CssViewportSize, Orientation, RenderingTarget};

    let mut tab = aq2_tab();
    let ctx = Context::default();
    let mut previous = tab.page.retained_render_state_debug_snapshot();
    assert!(previous.environment.is_none());
    for (generation, width, height, dpr) in [
        (1, 639.875, 480.0, 1.0),
        (2, 640.125, 480.0, 1.0),
        (3, 640.125, 800.0, 1.0),
        (4, 640.125, 800.0, 1.5),
        (5, 720.0, 800.0, 1.5),
    ] {
        let current = aq2_frame(&mut tab, &ctx, aq2_input(width, height, dpr));
        let state = current.environment.unwrap();
        assert_eq!(state.generation.0, generation);
        assert_eq!(
            state.facts.viewport,
            CssViewportSize::new(width, height).unwrap()
        );
        assert_eq!(state.facts.dpr.value(), dpr);
        assert_eq!(state.facts.resolution_dppx(), Some(dpr));
        assert_eq!(state.facts.target, RenderingTarget::Screen);
        assert_eq!(state.facts.color_bits, None);
        let orientation = if generation <= 2 {
            Orientation::Landscape
        } else {
            Orientation::Portrait
        };
        assert_eq!(state.facts.viewport.orientation(), orientation);
        let trace = tab.last_render_trace.as_ref().unwrap();
        assert_eq!(
            trace
                .triggered_entry_points
                .iter()
                .filter(|&&e| e == RenderInvalidationEntryPoint::ViewportChanged)
                .count(),
            usize::from(generation != 4),
        );
        let expected = if generation == 4 {
            RenderPhaseExecutionKind::RequiredForCurrentFrame
        } else {
            RenderPhaseExecutionKind::Requested
        };
        assert_eq!(trace.layout.kind, expected);
        assert_eq!(trace.paint.kind, expected);
        let layout_key = current.layout_artifacts.key.unwrap();
        assert_eq!(current.paint_artifacts.key.unwrap().layout_key, layout_key);
        assert_eq!(
            tab.page
                .retained_layout_artifact()
                .unwrap()
                .source_viewport_width(),
            width
        );
        assert_eq!(
            current.layout_artifacts.stats.recompute_count,
            previous.layout_artifacts.stats.recompute_count + 1
        );
        assert_eq!(
            current.paint_artifacts.stats.recompute_count,
            previous.paint_artifacts.stats.recompute_count + 1
        );
        if generation > 1 {
            let old = previous.layout_artifacts.key.unwrap();
            if generation <= 4 {
                assert_eq!(old.viewport_width, layout_key.viewport_width);
            }
            assert_eq!(
                layout_key.layout_input_generation,
                old.layout_input_generation + u64::from(generation != 4)
            );
            assert_eq!(current.style_artifacts.key, previous.style_artifacts.key);
            assert_eq!(
                current.style_artifacts.stats.recompute_count,
                previous.style_artifacts.stats.recompute_count
            );
            assert_eq!(current.retained_identities, previous.retained_identities);
            assert_eq!(
                trace.repaint_execution.scope,
                if generation == 4 {
                    RepaintExecutionScope::Document
                } else {
                    RepaintExecutionScope::Viewport
                }
            );
        }
        let repeat = aq2_frame(&mut tab, &ctx, aq2_input(width, height, dpr));
        assert_eq!(repeat.environment, current.environment);
        assert_eq!(repeat.render_epoch, current.render_epoch);
        assert_eq!(repeat.generations, current.generations);
        assert_eq!(repeat.layout_artifacts.key, current.layout_artifacts.key);
        assert_eq!(repeat.paint_artifacts.key, current.paint_artifacts.key);
        assert_eq!(
            repeat.style_artifacts.stats.reuse_count,
            current.style_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            repeat.layout_artifacts.stats.reuse_count,
            current.layout_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            repeat.paint_artifacts.stats.reuse_count,
            current.paint_artifacts.stats.reuse_count + 1
        );
        let trace = tab.last_render_trace.as_ref().unwrap();
        assert!(trace.triggered_entry_points.is_empty());
        assert!(
            trace
                .to_debug_snapshot()
                .contains("environment-work: update=no-op pending: none")
        );
        assert_eq!(
            trace.layout.kind,
            RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts
        );
        assert_eq!(
            trace.paint.kind,
            RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts
        );
        previous = repeat;
    }
}

#[test]
fn aq2_outer_viewport_excludes_chrome_and_includes_solid_scrollbar() {
    let mut tab = aq2_tab();
    let ctx = Context::default();
    ctx.style_mut(|style| {
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.animation_time = 0.0;
    });
    let bar = ctx.style().spacing.scroll.allocated_width();
    assert!(bar > 0.0);
    // ScrollArea observes overflow in the first pass and reserves space in the next.
    for pass in 0..2 {
        ctx.begin_pass(aq2_input(640.0, 180.0, 1.0));
        egui::TopBottomPanel::top("chrome")
            .exact_height(32.0)
            .frame(egui::Frame::NONE)
            .show(&ctx, |_| {});
        assert_eq!(ctx.available_rect().size(), egui::vec2(640.0, 148.0));
        assert_eq!(
            tab.ui_content(&ctx).unwrap(),
            crate::tab::PageFrameStatus::Rendered
        );
        let _ = ctx.end_pass();
        let state = tab
            .page
            .retained_render_state_debug_snapshot()
            .environment
            .unwrap();
        assert_eq!(state.generation.0, 1);
        assert_eq!(state.facts.viewport.width(), 640.0);
        assert_eq!(state.facts.viewport.height(), 148.0);
        if pass == 1 {
            assert_eq!(
                tab.page
                    .retained_layout_artifact()
                    .unwrap()
                    .source_viewport_width(),
                640.0 - bar
            );
        }
    }
}

#[test]
fn aq2_failed_preparation_retains_all_work_until_successful_retry() {
    use crate::rendering::{
        IntrinsicRenderInvalidationSource, RepaintExecutionScope,
        render_intrinsic_invalidation_request,
    };
    let mut tab = aq2_tab();
    let ctx = Context::default();
    let baseline = aq2_frame(&mut tab, &ctx, aq2_input(640.0, 480.0, 1.0));
    let mode = tab.page.document_mode.take();
    tab.request_render_work(render_intrinsic_invalidation_request(
        IntrinsicRenderInvalidationSource::ResourceStateChanged,
    ));
    ctx.begin_pass(aq2_input(640.0, 520.0, 1.0));
    let error = tab.ui_content(&ctx).unwrap_err();
    let _ = ctx.end_pass();
    assert_eq!(
        error,
        css::ComputedStyleResolutionError::MissingMatchingEnvironment
    );
    assert!(tab.last_render_trace.is_none());
    let failed = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(failed.environment.unwrap().generation.0, 2);
    assert!(failed.layout_dirty && failed.paint_dirty);
    assert_eq!(failed.layout_artifacts.key, baseline.layout_artifacts.key);
    assert_eq!(failed.paint_artifacts.key, baseline.paint_artifacts.key);
    let reasons = vec![
        RenderInvalidationEntryPoint::ResourceStateChanged,
        RenderInvalidationEntryPoint::ViewportChanged,
    ];
    assert_eq!(
        tab.pending_render_work
            .requests()
            .iter()
            .map(|r| r.entry_point())
            .collect::<Vec<_>>(),
        reasons
    );
    tab.page.document_mode = mode;
    let retry = aq2_frame(&mut tab, &ctx, aq2_input(640.0, 520.0, 1.0));
    assert_eq!(retry.environment, failed.environment);
    assert_eq!(retry.generations, failed.generations);
    assert_ne!(retry.layout_artifacts.key, baseline.layout_artifacts.key);
    let trace = tab.last_render_trace.as_ref().unwrap();
    assert_eq!(trace.triggered_entry_points, reasons);
    assert!(
        trace
            .to_debug_snapshot()
            .contains("environment-work: update=retry pending: height")
    );
    assert!(tab.pending_render_work.is_empty());
    assert_eq!(
        trace.repaint_execution.scope,
        RepaintExecutionScope::Document
    );
}

#[test]
fn aq4_real_frames_trace_media_recompute_then_reuse() {
    use crate::rendering::RetainedStyleArtifactAction;
    use RenderPhaseExecutionKind::{
        MaterializedFromRetainedArtifacts, Requested, RequiredForCurrentFrame,
    };
    for (rules, dependent) in [
        (
            "@media (min-width:640px){p{color:blue}} @media (orientation:portrait){p{color:white}} @media (resolution:1.5dppx){p{color:black}}",
            true,
        ),
        ("", false),
    ] {
        let mut tab = tab_with_render_document(&format!(
            "<!doctype html><style>p{{color:red}}{rules}</style><p>same DOM</p>"
        ));
        let ctx = Context::default();
        let first = aq2_frame(&mut tab, &ctx, aq2_input(639.875, 480.0, 1.0));
        assert_eq!(
            tab.last_render_trace.as_ref().unwrap().style.kind,
            Requested
        );
        let red = (255, 0, 0, 255);
        assert_eq!(super::support::current_element_color(&mut tab, "p"), red);
        let mut recomputes = first.style_artifacts.stats.recompute_count;
        for (width, height, dpr, viewport_changed, color) in [
            (640.125, 480.0, 1.0, true, (0, 0, 255, 255)),
            (639.875, 480.0, 1.0, true, red),
            (639.875, 639.875, 1.0, true, (255, 255, 255, 255)),
            (639.875, 639.875, 1.5, false, (0, 0, 0, 255)),
        ] {
            for changed in [true, false] {
                let frame = aq2_frame(&mut tab, &ctx, aq2_input(width, height, dpr));
                let trace = tab.last_render_trace.as_ref().unwrap();
                assert_eq!(
                    trace
                        .triggered_entry_points
                        .iter()
                        .filter(|&&e| e == RenderInvalidationEntryPoint::ViewportChanged)
                        .count(),
                    usize::from(changed && viewport_changed)
                );
                assert!(
                    trace.style.direct_triggers.is_empty() && trace.style.cascaded_from.is_empty()
                );
                assert_eq!(
                    trace.environment.unwrap().work.style_requested,
                    changed && dependent,
                );
                if changed {
                    let expected = if viewport_changed {
                        Requested
                    } else {
                        RequiredForCurrentFrame
                    };
                    assert_eq!(trace.layout.kind, expected);
                    assert_eq!(trace.paint.kind, expected);
                }
                if changed && dependent {
                    assert_eq!(
                        trace.repaint_execution.scope,
                        crate::rendering::RepaintExecutionScope::Document
                    );
                    recomputes += 1;
                    assert_eq!(trace.style.kind, RequiredForCurrentFrame);
                    assert_eq!(
                        frame.style_artifacts.last_action,
                        RetainedStyleArtifactAction::FullRecompute
                    );
                } else {
                    assert_eq!(trace.style.kind, MaterializedFromRetainedArtifacts);
                    assert_eq!(
                        frame.style_artifacts.last_action,
                        RetainedStyleArtifactAction::Reused
                    );
                }
                assert_eq!(frame.style_artifacts.stats.recompute_count, recomputes);
                assert_eq!(frame.style_artifacts.key, first.style_artifacts.key);
                assert_eq!(
                    super::support::current_element_color(&mut tab, "p"),
                    if dependent { color } else { red }
                );
            }
        }
    }
}

#[test]
fn aq10_media_viewport_fixture_tracks_retained_resize() {
    use css::model::Rule;
    use std::fmt::Write as _;

    let mut tab = aq5_settled_document(include_str!(
        "../../../../conformance/fixtures/responsive/media-viewport.html"
    ));
    let document = tab.page.dom.as_deref().unwrap();
    let panel = super::support::element_id(document, "panel");
    let units = super::support::element_id(document, "units");
    let [sheet] = tab.page.css_stylesheets() else {
        panic!("one authored stylesheet");
    };
    let mut snapshot = String::new();
    for rule in &sheet.stylesheet.rules {
        if let Rule::At(rule) = rule
            && let Some(media) = &rule.media
        {
            snapshot.push_str(&media.to_debug_snapshot(&sheet.input));
        }
    }

    fn find_box(
        node: layout::RetainedBoxView<'_>,
        id: html::internal::Id,
    ) -> Option<layout::Rectangle> {
        if node.direct_node_id() == Some(id) {
            node.border_box()
        } else {
            node.children().find_map(|child| find_box(child, id))
        }
    }

    let ctx = Context::default();
    for (label, width, height, generation, boxes) in [
        ("landscape", 640., 480., 1, [(240., 24.), (320., 48.)]),
        (
            "height-only resize",
            640.,
            400.,
            2,
            [(120., 24.), (320., 40.)],
        ),
        (
            "width-only resize to square",
            400.,
            400.,
            3,
            [(120., 40.), (200., 40.)],
        ),
        ("portrait", 400., 480., 4, [(120., 40.), (200., 48.)]),
        ("unchanged", 400., 480., 4, [(120., 40.), (200., 48.)]),
    ] {
        let state = aq2_frame(&mut tab, &ctx, aq2_input(width, height, 1.));
        let environment = state.environment.unwrap();
        assert_eq!(environment.generation.0, generation);
        writeln!(snapshot, "\n## {label}").unwrap();
        environment.write_snapshot(&mut snapshot).unwrap();
        if label != "unchanged" {
            let rules = tab
                .page
                .rule_collection_debug_snapshot(&Default::default(), Default::default())
                .unwrap()
                .unwrap();
            assert!(rules.failure().is_none());
            let diagnostic = rules.to_debug_snapshot();
            for record in diagnostic
                .lines()
                .filter_map(|line| {
                    let (index, record) = line.split_once(": ")?;
                    index.starts_with("record[").then_some(record)
                })
                .filter(|record| {
                    record.starts_with("media-")
                        || record.contains("origin=author")
                        || record.contains("state=inactive-condition")
                })
            {
                writeln!(snapshot, "{record}").unwrap();
            }
            snapshot.push_str(
                &tab.page
                    .viewport_resolution_debug_snapshot()
                    .unwrap()
                    .unwrap(),
            );
        }
        let trace = tab.last_render_trace.as_ref().unwrap();
        if label == "width-only resize to square" || label == "unchanged" {
            snapshot.push_str(&trace.to_debug_snapshot());
        }
        let retained = tab.page.retained_layout_artifact().unwrap();
        for (id, (width, height)) in [panel, units].into_iter().zip(boxes) {
            let rect = find_box(retained.root(), id).unwrap();
            assert_eq!((rect.width, rect.height), (width, height), "{label}");
        }
    }
    assert_eq!(
        snapshot,
        include_str!("../../../../conformance/fixtures/responsive/media-viewport.snap")
    );
}

#[cfg(feature = "conformance-observation")]
#[test]
fn aq4_observation_rejects_each_stale_media_artifact_with_current_frame_keys() {
    let mut tab = tab_with_render_document(
        "<!doctype html><style>p{color:red}@media (min-width:640px){p{color:blue}}</style><p>same DOM</p>",
    );
    let ctx = Context::default();
    let capture = |tab: &mut Tab, width, expected_color: (u8, u8, u8, u8)| {
        let mut draft = None;
        ctx.begin_pass(aq2_input(width, 480.0, 1.0));
        let status = tab.ui_content_inner(&ctx, Some(&mut draft)).unwrap();
        let _ = ctx.end_pass();
        assert_eq!(status, crate::tab::PageFrameStatus::Rendered);
        let draft = draft.expect("observed frame");
        assert!(tab.page.accepts_observed_artifacts(&draft));
        let (resolved, computed) = tab.page.accepted_style_artifacts(&draft).unwrap();
        let paragraph = computed
            .entries()
            .iter()
            .find(|entry| entry.element_name() == "p")
            .unwrap();
        assert_eq!(paragraph.style().color(), expected_color);
        (draft, resolved.clone(), computed.clone())
    };
    let (a, resolved_a, computed_a) = capture(&mut tab, 639.875, (255, 0, 0, 255));
    let (b, resolved_b, computed_b) = capture(&mut tab, 640.125, (0, 0, 255, 255));
    assert_eq!(a.style_key, b.style_key);
    assert_ne!(a.environment_generation, b.environment_generation);

    // Keep B's draft and all lifecycle keys. Only the CSS artifacts change.
    for (case, resolved, computed) in [
        ("stale resolved", &resolved_a, &computed_b),
        ("stale computed", &resolved_b, &computed_a),
        ("both stale", &resolved_a, &computed_a),
    ] {
        let mode = tab.page.document_mode.unwrap();
        assert_eq!(resolved.matching_environment().document_mode(), mode);
        assert_eq!(computed.matching_environment().document_mode(), mode);
        tab.page
            .replace_style_artifacts_for_tests(resolved.clone(), computed.clone());
        let retained = tab.page.retained_render_state_debug_snapshot();
        assert_eq!(
            tab.page.environment_generation(),
            Some(b.environment_generation)
        );
        assert_eq!(retained.style_artifacts.key, Some(b.style_key));
        assert_eq!(retained.layout_artifacts.key, Some(b.layout.key()));
        assert_eq!(retained.paint_artifacts.key, Some(b.paint_key));
        assert!(retained.dirty_state.entries.is_empty());
        assert!(tab.page.accepted_style_artifacts(&b).is_none(), "{case}");
        assert!(!tab.page.accepts_observed_artifacts(&b), "{case}");
    }

    tab.page
        .replace_style_artifacts_for_tests(resolved_b, computed_b);
    assert!(tab.page.accepted_style_artifacts(&b).is_some());
    assert!(tab.page.accepts_observed_artifacts(&b));
}

fn aq5_frame(tab: &mut Tab, ctx: &Context, mut input: egui::RawInput) -> egui::FullOutput {
    let events = !input.events.is_empty();
    let atlas = *input.max_texture_side.get_or_insert(2048);
    ctx.begin_pass(input);
    ctx.fonts(|fonts| assert_eq!(fonts.font_image_size()[0], atlas));
    let status = tab.ui_content(ctx).unwrap();
    let output = ctx.end_pass();
    assert!(!output.platform_output.requested_discard());
    assert!(tab.last_render_trace.is_some());
    if !events {
        assert_eq!(status, crate::tab::PageFrameStatus::Rendered);
        assert!(tab.pending_render_work.is_empty());
    }
    output
}

// Finish the fixture through Browser's normal events before comparing page
// shapes. The foreground status area otherwise changes after its sizing pass.
fn aq5_settled_document(source: &str) -> Tab {
    let (mut tab, commands) =
        super::support::addressing_tab_with_url(source, "https://example.com/");
    let request_id = tab.active_document_request_id().unwrap();
    super::support::complete_document_body(&mut tab);
    assert!(matches!(
        commands.try_recv().unwrap(),
        bus::CoreCommand::ParseHtmlDone { tab_id, request_id: id }
            if tab_id == tab.tab_id && id == request_id
    ));
    tab.on_core_event(CoreEvent::HtmlParseFinished {
        tab_id: tab.tab_id,
        request_id,
        diagnostics: Some(super::support::finalized_parser_diagnostics()),
        decode_report: Some(html::internal::HtmlDecodeReport {
            eof_processed: true,
            replacements: Default::default(),
        }),
        result: Ok(bus::HtmlParseCompletion {
            handle: tab.dom_handle.unwrap(),
            version: tab.dom_version,
            document_mode: tab.page.document_mode.unwrap(),
        }),
    })
    .unwrap();
    assert_eq!(
        tab.static_input_settlement().unwrap(),
        super::super::load_observation::StaticInputSettlement::SettledInputsOnly
    );
    assert!(!tab.loading && !tab.navigation_pending());
    tab.last_status = None;
    assert!(tab.visible_load_status().is_none());
    tab
}

fn aq5_focused(tag: &str, value: &str) -> (Tab, html::internal::Id) {
    aq5_focused_with_style(tag, value, "width:50vh;height:48px;font-size:2vw", 120)
}

fn aq5_focused_with_style(
    tag: &str,
    value: &str,
    style: &str,
    wrapper_height: u32,
) -> (Tab, html::internal::Id) {
    let mut tab = aq5_settled_document(&format!(
        "<!doctype html><style>div{{display:block;width:500px;height:{wrapper_height}px}} #field{{{style};margin-left:17px;color:#123456}}</style><div><{tag} id=field></{tag}></div>"
    ));
    let id = super::support::element_id(tab.page.dom.as_deref().unwrap(), "field");
    let state = &mut tab.document_input;
    state.input_values.set(id, value.into());
    state.input_values.focus(id);
    state.interaction.focused_node_id = Some(id);
    state.interaction.focused_kind = Some(layout::HitKind::Input);
    (tab, id)
}

fn aq5_control_shapes(output: &egui::FullOutput) -> Vec<(String, egui::Rect, egui::Rect)> {
    let mut result = Vec::new();
    let mut visible_text = false;
    for shape in &output.shapes {
        match &shape.shape {
            egui::Shape::Text(t) if shape.clip_rect.width() <= 301. => {
                let bounds = t.galley.rect.translate(t.pos.to_vec2());
                visible_text |=
                    !t.galley.text().trim().is_empty() && shape.clip_rect.intersects(bounds);
                result.push((t.galley.text().to_owned(), bounds, shape.clip_rect));
            }
            egui::Shape::Rect(r)
                if r.fill == egui::Color32::from_rgb(0x12, 0x34, 0x56) && r.rect.width() == 1. =>
            {
                assert!(shape.clip_rect.intersects(r.rect));
                result.push(("caret".into(), r.rect, shape.clip_rect));
            }
            egui::Shape::Rect(r)
                if r.fill.a() > 0 && r.fill.a() <= 96 && shape.clip_rect.width() <= 301. =>
            {
                result.push(("selection".into(), r.rect, shape.clip_rect));
            }
            _ => {}
        }
    }
    assert!(visible_text, "focused value must paint inside its clip");
    assert!(result.iter().any(|(s, _, _)| s == "caret"));
    result
}

#[test]
fn aq5_first_resized_control_frame_uses_current_dimensions_before_input_routing() {
    let value = "café words in a long field with enough words to wrap across several lines and another long phrase";
    for tag in ["textarea", "input"] {
        let focused = || {
            let (mut tab, id) = aq5_focused(tag, value);
            tab.document_input
                .input_values
                .set_caret(id, value.len() - 5, false);
            tab.document_input
                .input_values
                .set_caret(id, value.len(), true);
            (tab, id)
        };
        let (mut tab, id) = focused();
        let ctx = Context::default();
        let wide = aq5_frame(&mut tab, &ctx, aq2_input(800., 600., 1.));
        let state = &tab.document_input.interaction;
        let old = state.focused_input_rect.unwrap();
        assert_eq!(old.width, 300.);
        let root = state.last_layout_root_size;
        let client = state.last_viewport_width;
        let (_, _, _, sx, sy) = tab.document_input.input_values.get_state(id).unwrap();
        let first = aq5_frame(&mut tab, &ctx, aq2_input(800., 300., 1.));
        let state = &tab.document_input.interaction;
        assert_eq!(state.last_layout_root_size, root);
        assert_eq!(state.last_viewport_width, client);
        assert_eq!(state.focused_node_id, Some(id));
        let rect = state.focused_input_rect.unwrap();
        assert_eq!(rect.width, 150.);
        assert_eq!(rect.x, old.x);
        assert!(rect.x >= 17.);
        let (actual, caret, selection, x, y) =
            tab.document_input.input_values.get_state(id).unwrap();
        assert_eq!((actual, caret), (value, value.len()));
        let selection = selection.unwrap();
        assert_eq!(
            (selection.start, selection.end),
            (value.len() - 5, value.len())
        );
        if tag == "textarea" {
            assert!(y > sy);
        } else {
            assert!(x > sx);
        }
        let painted = aq5_control_shapes(&first);
        assert!(painted.iter().any(|(s, _, _)| s == "selection"));
        assert_ne!(painted, aq5_control_shapes(&wide));
        let (mut cold, cold_id) = focused();
        let reference = aq5_frame(&mut cold, &Context::default(), aq2_input(800., 300., 1.));
        assert_eq!(painted, aq5_control_shapes(&reference));
        assert_eq!(
            tab.document_input.input_values.get_state(id),
            cold.document_input.input_values.get_state(cold_id)
        );
        let before = tab.page.retained_render_state_debug_snapshot();
        let repeat = aq5_frame(&mut tab, &ctx, aq2_input(800., 300., 1.));
        assert_eq!(painted, aq5_control_shapes(&repeat));
        let after = tab.page.retained_render_state_debug_snapshot();
        assert_eq!(
            after.layout_artifacts.stats.reuse_count,
            before.layout_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            after.paint_artifacts.stats.reuse_count,
            before.paint_artifacts.stats.reuse_count + 1
        );
        let _ = aq5_frame(&mut tab, &ctx, aq2_input(800., 299.75, 1.));
        assert_eq!(
            tab.document_input
                .interaction
                .focused_input_rect
                .unwrap()
                .width,
            149.875
        );
        // Pointer coordinates come from the placed fragment, including its margin.
        let pos = egui::pos2(rect.x + 8., rect.y + 10.);
        let mut press = aq2_input(800., 300., 1.);
        press.events = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ];
        let _ = aq5_frame(&mut tab, &ctx, press);
        assert_eq!(tab.document_input.interaction.focused_node_id, Some(id));
        let start = tab.document_input.input_values.caret(id).unwrap();
        assert!(start < value.len() && value.is_char_boundary(start));
        let mut drag = aq2_input(800., 280., 1.);
        drag.events
            .push(egui::Event::PointerMoved(pos + egui::vec2(80., 0.)));
        let _ = aq5_frame(&mut tab, &ctx, drag);
        let interaction = &tab.document_input.interaction;
        assert_eq!(interaction.input_drag.as_ref().unwrap().rect.width, 140.);
        assert!(
            tab.document_input
                .input_values
                .get_state(id)
                .unwrap()
                .2
                .is_some()
        );
    }
}

fn aq5_keys(key: egui::Key, shift: bool) -> [egui::Event; 2] {
    [true, false].map(|pressed| egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers: egui::Modifiers {
            shift,
            ..Default::default()
        },
    })
}

#[test]
fn aq5_vertical_navigation_orders_unicode_edits_outside_the_egui_lock() {
    use egui::Key::{ArrowDown, ArrowUp};
    let text = "cafééé\nx\ncafééé";
    let (mut tab, id) = aq5_focused("textarea", text);
    let ctx = Context::default();
    let column = "café".len();
    tab.document_input.input_values.set_caret(id, column, false);
    let _ = aq5_frame(&mut tab, &ctx, aq2_input(800., 600., 1.));
    let event = |tab: &mut Tab, key, shift, scale| {
        let mut input = aq2_input(800., 600., scale);
        input.events.extend(aq5_keys(key, shift));
        let _ = aq5_frame(tab, &ctx, input);
        assert_eq!(tab.document_input.interaction.focused_node_id, Some(id));
        let caret = tab.document_input.input_values.caret(id).unwrap();
        assert!(text.is_char_boundary(caret));
        assert!(!tab.pending_render_work.is_empty());
        let next = aq5_frame(tab, &ctx, aq2_input(800., 600., scale));
        aq5_control_shapes(&next);
        caret
    };
    let middle = "cafééé\nx".len();
    let last = middle + 1 + column;
    assert_eq!(event(&mut tab, ArrowDown, true, 1.), middle);
    assert_eq!(event(&mut tab, ArrowDown, true, 1.), last);
    let selection = tab
        .document_input
        .input_values
        .get_state(id)
        .unwrap()
        .2
        .unwrap();
    assert_eq!((selection.start, selection.end), (column, last));
    assert_eq!(event(&mut tab, ArrowUp, true, 2.), middle);
    assert_eq!(event(&mut tab, ArrowUp, true, 2.), column);
    assert!(
        tab.document_input
            .input_values
            .get_state(id)
            .unwrap()
            .2
            .is_none()
    );
    assert_eq!(tab.document_input.input_values.get(id), Some(text));
    // The edit invalidates cached lines between two events of one input read.
    tab.document_input.input_values.set_caret(id, 0, false);
    let mut input = aq2_input(800., 600., 2.);
    input.events.push(egui::Event::Text("é".into()));
    input.events.extend(aq5_keys(ArrowDown, false));
    input.events.push(egui::Event::Text("!".into()));
    let _ = aq5_frame(&mut tab, &ctx, input);
    let (value, caret, _, _, _) = tab.document_input.input_values.get_state(id).unwrap();
    assert_eq!(value, "écafééé\nx!\ncafééé");
    assert_eq!(caret, "écafééé\nx!".len());
    let mut enter = aq2_input(800., 600., 2.);
    enter.events.extend(aq5_keys(egui::Key::Enter, false));
    enter.events.push(egui::Event::Text("\n".into()));
    let _ = aq5_frame(&mut tab, &ctx, enter);
    assert_eq!(
        tab.document_input.input_values.get(id),
        Some("écafééé\nx!\n\ncafééé")
    );
}

#[test]
fn aq5_zero_advance_preserves_adjacent_text_and_decoration_on_retained_frames() {
    use gfx::paint::{PaintNode, PaintPrimitive, PaintText};

    fn letter<'a>(node: &'a PaintNode, name: &str) -> Option<&'a PaintText> {
        node.primitives()
            .iter()
            .find_map(|primitive| match primitive {
                PaintPrimitive::Text(text) if text.text == name => Some(text),
                _ => None,
            })
            .or_else(|| node.children().iter().find_map(|child| letter(child, name)))
    }

    let ctx = Context::default();
    let mut input = aq2_input(800., 600., 1.);
    input.max_texture_side = Some(2048);
    ctx.begin_pass(input);
    let width = ctx.fonts(|fonts| {
        let advance = |letter: &str| {
            fonts
                .layout_no_wrap(
                    letter.to_owned(),
                    egui::FontId::proportional(16.),
                    egui::Color32::WHITE,
                )
                .rect
                .width()
        };
        advance("A") + advance("B") + 8.5
    });
    let _ = ctx.end_pass();
    let fixture = |middle: &str| {
        aq5_settled_document(&format!(
            "<!doctype html><style>div{{display:block;width:{width}px;height:120px;font-size:16px}}\
         .marked{{color:#123456;text-decoration-line:underline}}.middle{{font-size:0vw}}\
         @media (max-height:500px){{.middle{{font-size:2vw}}}}</style>\
         <div><span class=marked>A</span>{middle}<span>B</span></div>"
        ))
    };
    let draw = |tab: &mut Tab, height| {
        let output = aq5_frame(tab, &ctx, aq2_input(800., height, 1.));
        let mut glyphs = Vec::new();
        let mut underlines = Vec::new();
        for shape in output.shapes {
            match shape.shape {
                egui::Shape::Text(t) => glyphs.push((t.galley.text().to_owned(), t.pos)),
                egui::Shape::Rect(r) if r.fill == egui::Color32::from_rgb(0x12, 0x34, 0x56) => {
                    underlines.push(r.rect);
                }
                _ => {}
            }
        }
        let root = tab.page.retained_paint_artifact().unwrap().tree().root();
        let rects = ["A", "B"].map(|name| letter(root, name).unwrap().rect);
        (glyphs, underlines, rects)
    };
    let control = draw(&mut fixture(""), 600.);
    let (letters, lines, [a, b]) = &control;
    assert_eq!(a.x + a.width, b.x);
    assert_eq!(a.y, b.y);
    assert!((0.0..1.0).contains(&(width - 8. - a.width - b.width)));
    assert_eq!(letters.len(), 2);
    assert_eq!((letters[0].0.as_str(), letters[1].0.as_str()), ("A", "B"));
    assert_eq!(letters[0].1.y, letters[1].1.y);
    assert!(letters[0].1.x < letters[1].1.x);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].width() > 0.);

    let mut tab = fixture("<span class='marked middle'><span>é é</span></span>");
    for height in [600., 480., 600.] {
        let current = draw(&mut tab, height);
        if height == 480. {
            let (glyphs, underlines, rects) = &current;
            assert_eq!(glyphs.iter().filter(|(s, _)| s == "é").count(), 2);
            assert!(rects[1].y > b.y);
            let drawn_b = glyphs.iter().find(|(s, _)| s == "B").unwrap();
            assert!(drawn_b.1.y > letters[1].1.y);
            assert!(underlines.len() > 1);
        } else {
            assert_eq!(current, control);
        }
        let before = tab.page.retained_render_state_debug_snapshot();
        assert_eq!(draw(&mut tab, height), current);
        let after = tab.page.retained_render_state_debug_snapshot();
        assert_eq!(
            after.style_artifacts.stats.reuse_count,
            before.style_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            after.layout_artifacts.stats.reuse_count,
            before.layout_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            after.paint_artifacts.stats.reuse_count,
            before.paint_artifacts.stats.reuse_count + 1
        );
    }
}

#[test]
fn aq5_physical_fallback_preserves_participation_replay_and_recovery() {
    let mut tab = aq5_settled_document(concat!(
        "<!doctype html><style>.large{font-size:25vw} .hidden{display:none}",
        "@media (max-height:500px){.hidden{display:block}}",
        "</style><div class=hidden><span class=large>Hidden</span></div>",
        "<div class=large></div><div style='font-size:0vw'>ZeroGlyph</div>",
        "<div>Sibling <span class=large>W</span></div>",
        "<div style='font-size:200px'>Fixed</div>",
        "<img class=large alt='Unused' width=10 height=10>"
    ));
    let ctx = Context::default();
    let draw = |tab: &mut Tab, height, scale| {
        let output = aq5_frame(tab, &ctx, aq2_input(800., height, scale));
        ctx.fonts(|fonts| assert_eq!(fonts.font_image_size()[0], 2048));
        let fonts: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_owned(),
                    t.galley.job.sections.first()?.format.font_id.size,
                )),
                _ => None,
            })
            .collect();
        let size = |name: &str| {
            fonts
                .iter()
                .find(|(s, _)| s.trim() == name)
                .map(|(_, size)| *size)
        };
        assert!(size("Sibling").is_some(), "{fonts:?}");
        assert_eq!(size("Fixed"), Some(200.));
        assert_eq!(size("ZeroGlyph"), None);
        assert_eq!(size("Hidden").is_some(), height <= 500.);
        let actual = size("W").unwrap();
        if scale == 3. {
            assert!(actual > 0. && actual <= 170.34);
        } else {
            assert_eq!(actual, 200.);
        }
        assert!(
            tab.page
                .viewport_resolution_debug_snapshot()
                .unwrap()
                .unwrap()
                .contains("result=200px")
        );
        fonts
    };
    let large = draw(&mut tab, 600., 3.);
    assert_eq!(draw(&mut tab, 600., 3.), large);
    let visible = draw(&mut tab, 480., 3.);
    assert_eq!(draw(&mut tab, 480., 3.), visible);
    let recovered = draw(&mut tab, 480., 1.);
    assert_ne!(recovered, visible);
    assert_eq!(draw(&mut tab, 480., 3.), visible);
}

#[test]
fn aq5_actual_font_is_shared_by_marker_and_replaced_text_on_replay() {
    // Keep each control in view. Test a single glyph so the placeholder
    // fits at both the substituted and the requested size.
    for (markup, label) in [
        (
            "<ul><li style='display:list-item;padding-left:200px;font-size:25vw'>M</li></ul>",
            "•",
        ),
        ("<button style='font-size:25vw'>B</button>", "B"),
        (
            "<input placeholder='P' style='width:400px;height:260px;font-size:25vw'>",
            "P",
        ),
        (
            "<textarea placeholder='T' style='width:400px;height:260px;font-size:25vw'></textarea>",
            "T",
        ),
    ] {
        let mut tab = tab_with_render_document(&format!("<!doctype html><div>{markup}</div>"));
        let ctx = Context::default();
        for scale in [3., 3., 1.] {
            let frame = aq5_frame(&mut tab, &ctx, aq2_input(800., 600., scale));
            let size = frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.galley.job.sections.first()?.format.font_id.size)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label} at scale {scale}"));
            if scale == 3. {
                assert!((170.0..=170.34).contains(&size));
            } else {
                assert_eq!(size, 200.);
            }
        }
    }
}

#[test]
fn aq5_equal_computed_font_pixels_can_change_actual_measurement() {
    let mut tab = tab_with_render_document(concat!(
        "<!doctype html><style>div{font-size:200px}",
        "@media (max-height:500px){div{font-size:25vw}}</style><div>W</div>"
    ));
    let ctx = Context::default();
    for height in [600., 480., 480., 600.] {
        let frame = aq5_frame(&mut tab, &ctx, aq2_input(800., height, 3.));
        let size = frame
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "W" => {
                    Some(t.galley.job.sections.first()?.format.font_id.size)
                }
                _ => None,
            })
            .unwrap();
        let debug = tab
            .page
            .viewport_resolution_debug_snapshot()
            .unwrap()
            .unwrap();
        if height == 480. {
            assert!(debug.contains("property=font-size value=25.0vw"));
            assert!(debug.contains("result=200px dependent=true impact=layout-affecting"));
            assert!((170.0..=170.34).contains(&size));
        } else {
            assert!(!debug.contains("property=font-size"));
            assert_eq!(size, 200.);
        }
    }
}

#[test]
fn aq5_height_only_resize_rebuilds_outline_then_replays() {
    use gfx::paint::{PaintNode, PaintOutline, PaintPrimitive};

    fn outline(node: &PaintNode) -> Option<&PaintOutline> {
        node.post_primitives()
            .iter()
            .find_map(|primitive| match primitive {
                PaintPrimitive::Outline(o) => Some(o),
                _ => None,
            })
            .or_else(|| node.children().iter().find_map(outline))
    }

    let mut tab = tab_with_render_document(
        "<!doctype html><div style='display:block;width:80px;height:20px;outline:solid red 1vh'></div>",
    );
    let ctx = Context::default();
    for (height, expected) in [(600., 6.), (300., 3.), (600., 6.)] {
        let before = tab.page.retained_render_state_debug_snapshot();
        let _ = aq5_frame(&mut tab, &ctx, aq2_input(800., height, 1.));
        let current = tab.page.retained_render_state_debug_snapshot();
        assert_eq!(
            current.layout_artifacts.stats.recompute_count,
            before.layout_artifacts.stats.recompute_count + 1
        );
        assert_eq!(
            current.paint_artifacts.stats.recompute_count,
            before.paint_artifacts.stats.recompute_count + 1
        );
        if before.environment.is_some() {
            assert_eq!(
                current.generations.layout_style_generation,
                before.generations.layout_style_generation
            );
            assert_eq!(
                current.generations.paint_style_generation,
                before.generations.paint_style_generation + 1
            );
        }
        let artifact = tab.page.retained_paint_artifact().unwrap();
        let painted = *outline(artifact.tree().root()).unwrap();
        assert_eq!(painted.width, expected);
        assert_eq!(painted.outer_rect.width, 80. + 2. * expected);
        assert_eq!(painted.outer_rect.height, 20. + 2. * expected);
        let _ = aq5_frame(&mut tab, &ctx, aq2_input(800., height, 1.));
        let repeated = tab.page.retained_render_state_debug_snapshot();
        assert_eq!(
            repeated.style_artifacts.stats.reuse_count,
            current.style_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            repeated.layout_artifacts.stats.reuse_count,
            current.layout_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            repeated.paint_artifacts.stats.reuse_count,
            current.paint_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            outline(tab.page.retained_paint_artifact().unwrap().tree().root()),
            Some(&painted)
        );
    }
}

fn aq5_atlas_input(side: usize) -> egui::RawInput {
    let mut input = aq2_input(800., 600., 3.);
    input.max_texture_side = Some(side);
    input
}

fn aq5_text_run(node: &gfx::paint::PaintNode) -> Option<&gfx::paint::PaintText> {
    use gfx::paint::PaintPrimitive;
    node.primitives()
        .iter()
        .find_map(|primitive| match primitive {
            PaintPrimitive::Text(text) if text.text == "W" => Some(text),
            _ => None,
        })
        .or_else(|| node.children().iter().find_map(aq5_text_run))
}

#[test]
fn aq6_dpr_only_plans_document_measurement_and_refreshes_retained_text() {
    use crate::rendering::{RelayoutExecution, RepaintExecution, RetainedPaintFrameAction};
    let mut tab = aq5_settled_document("<!doctype html><div style='font-size:25vw'>W</div>");
    let ctx = Context::default();
    let mut original_width = None;
    for (i, scale) in [1.0, 3.0, 1.0].into_iter().enumerate() {
        let before = tab.page.retained_render_state_debug_snapshot();
        let screen = aq2_input(800.0, 600.0, scale);
        let output = aq5_frame(&mut tab, &ctx, screen.clone());
        assert_eq!(output.pixels_per_point, scale);
        let current = tab.page.retained_render_state_debug_snapshot();
        let facts = current.environment.unwrap().facts;
        assert_eq!(
            (facts.viewport.width(), facts.viewport.height()),
            (800.0, 600.0)
        );
        assert_eq!(facts.dpr.value(), scale);
        let key = current.layout_artifacts.key.unwrap();
        assert_eq!(current.paint_artifacts.key.unwrap().layout_key, key);

        let execution = tab.last_render_trace.as_ref().unwrap().environment.unwrap();
        if i > 0 {
            use crate::rendering::environment::EnvironmentChange;
            assert!(execution.work.pending.contains(EnvironmentChange::Dpr));
            assert!(!execution.work.pending.contains(EnvironmentChange::Atlas));
            assert!(!execution.work.style_requested);
            assert_eq!(
                execution.planned,
                Some((
                    RelayoutExecution::FullDocument,
                    RepaintExecution::FullDocument
                ))
            );
            assert_eq!(
                execution.style,
                crate::rendering::RetainedStyleArtifactAction::Reused
            );
            assert_eq!(
                execution.layout,
                Some(layout::RetainedLayoutFrameAction::Recomputed)
            );
            assert_eq!(execution.paint, Some(RetainedPaintFrameAction::Recomputed));
            let old = before.layout_artifacts.key.unwrap();
            assert_eq!(old.viewport_width, key.viewport_width);
            assert_eq!(old.layout_input_generation, key.layout_input_generation);
            assert_eq!(
                old.text_measurement_generation + 1,
                key.text_measurement_generation
            );
            assert_eq!(before.style_artifacts.key, current.style_artifacts.key);
            assert_eq!(
                before.style_artifacts.stats.recompute_count,
                current.style_artifacts.stats.recompute_count
            );
            assert_eq!(
                before.layout_artifacts.stats.recompute_count + 1,
                current.layout_artifacts.stats.recompute_count
            );
            assert_eq!(
                before.paint_artifacts.stats.recompute_count + 1,
                current.paint_artifacts.stats.recompute_count
            );
        }

        let run = aq5_text_run(tab.page.retained_paint_artifact().unwrap().tree().root()).unwrap();
        assert_eq!(run.font_size_px, 200.0);
        let galley = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(text) if text.galley.text() == "W" => Some(text),
                _ => None,
            })
            .unwrap();
        let actual = galley.galley.job.sections[0].format.font_id.size;
        let width = run.rect.width;
        assert_eq!(width, galley.galley.rect.width());
        if scale == 3.0 {
            assert!((170.0..=170.34).contains(&actual));
            assert!(width < original_width.unwrap());
        } else {
            assert_eq!(actual, 200.0);
            assert_eq!(width, *original_width.get_or_insert(width));
        }

        let repeat = aq5_frame(&mut tab, &ctx, screen);
        let replay = tab.last_render_trace.as_ref().unwrap().environment.unwrap();
        assert_eq!(
            replay.planned,
            Some((
                RelayoutExecution::ReuseRetained,
                RepaintExecution::ReuseRetained
            ))
        );
        assert_eq!(
            replay.layout,
            Some(layout::RetainedLayoutFrameAction::Reused)
        );
        assert_eq!(replay.paint, Some(RetainedPaintFrameAction::Reused));
        assert!(repeat.shapes.iter().any(|s| {
            matches!(&s.shape, egui::Shape::Text(text) if text.galley.text() == "W"
                && text.galley.rect == galley.galley.rect && text.pos == galley.pos)
        }));
    }
}

#[test]
fn aq5_atlas_only_changes_remeasure_and_repaint_with_compatible_css() {
    let mut tab = tab_with_render_document("<!doctype html><div style='font-size:25vw'>W</div>");
    let ctx = Context::default();
    let mut widths = Vec::new();
    for side in [4096, 2048, 4096] {
        let before = tab.page.retained_render_state_debug_snapshot();
        let output = aq5_frame(&mut tab, &ctx, aq5_atlas_input(side));
        let after = tab.page.retained_render_state_debug_snapshot();
        if before.environment.is_some() {
            assert_eq!(before.environment, after.environment);
            assert_eq!(
                after.style_artifacts.stats.reuse_count,
                before.style_artifacts.stats.reuse_count + 1
            );
            assert_eq!(
                after.generations.text_measurement_generation,
                before.generations.text_measurement_generation + 1
            );
        }
        assert_eq!(
            after.layout_artifacts.stats.recompute_count,
            before.layout_artifacts.stats.recompute_count + 1
        );
        assert_eq!(
            after.paint_artifacts.stats.recompute_count,
            before.paint_artifacts.stats.recompute_count + 1
        );
        let run = aq5_text_run(tab.page.retained_paint_artifact().unwrap().tree().root()).unwrap();
        assert_eq!(run.font_size_px, 200.);
        let galley = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == "W" => Some(&t.galley),
                _ => None,
            })
            .unwrap();
        let actual = galley.job.sections.first().unwrap().format.font_id.size;
        if side == 2048 {
            assert!((170.0..=170.34).contains(&actual));
        } else {
            assert_eq!(actual, 200.);
        }
        assert_eq!(run.rect.width, galley.rect.width());
        widths.push(run.rect.width);
        let replay = aq5_frame(&mut tab, &ctx, aq5_atlas_input(side));
        let repeated = tab.page.retained_render_state_debug_snapshot();
        assert_eq!(repeated.generations, after.generations);
        assert_eq!(
            repeated.style_artifacts.stats.reuse_count,
            after.style_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            repeated.layout_artifacts.stats.reuse_count,
            after.layout_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            repeated.paint_artifacts.stats.reuse_count,
            after.paint_artifacts.stats.reuse_count + 1
        );
        assert!(replay.shapes.iter().any(|shape| {
            let egui::Shape::Text(t) = &shape.shape else {
                return false;
            };
            t.galley.text() == "W"
                && t.galley.rect == galley.rect
                && t.galley.job.sections.first().unwrap().format.font_id.size == actual
        }));
    }
    assert!(widths[1] < widths[0]);
    assert_eq!(widths[0], widths[2]);
}

#[test]
fn aq5_focused_viewport_font_navigation_tracks_atlas_capacity() {
    use egui::Key::{ArrowDown, ArrowUp};
    let text = "éé\ni\néé";
    let focused = || {
        let (mut tab, id) = aq5_focused_with_style(
            "textarea",
            text,
            "width:300px;height:280px;font-size:25vw",
            360,
        );
        tab.document_input.input_values.set_caret(id, 2, false);
        (tab, id)
    };
    let (mut tab, id) = focused();
    let ctx = Context::default();
    for side in [4096, 2048, 4096] {
        let check_frame = |tab: &Tab, output: &egui::FullOutput, byte| {
            let rect = tab.document_input.interaction.focused_input_rect.unwrap();
            assert_eq!((rect.width, rect.height), (300., 280.));
            let (mut cold, cold_id) = focused();
            if byte != 2 {
                cold.document_input
                    .input_values
                    .set_caret(cold_id, byte, true);
            }
            let reference = aq5_frame(&mut cold, &Context::default(), aq5_atlas_input(side));
            let shapes = aq5_control_shapes(output);
            assert_eq!(shapes, aq5_control_shapes(&reference));
            let current = tab.document_input.input_values.get_state(id).unwrap();
            assert_eq!(
                Some(current),
                cold.document_input.input_values.get_state(cold_id)
            );
            assert_eq!((current.0, current.1), (text, byte));
            assert_eq!(
                current.2.map(|s| (s.start, s.end)),
                (byte != 2).then_some((2, byte))
            );
            assert_eq!(current.4 > 0., byte == 9);
            let (_, caret, clip) = shapes.iter().find(|(kind, _, _)| kind == "caret").unwrap();
            let galley = reference
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "éé" => Some(&t.galley),
                    _ => None,
                })
                .unwrap();
            let expected_size = if side == 2048 { 511.0 / 3.0 } else { 200. };
            assert_eq!(
                galley.job.sections.first().unwrap().format.font_id.size,
                expected_size
            );
            assert_eq!(
                caret.min.x,
                (clip.min.x + galley.rows[0].x_offset(1)).round()
            );
        };
        let first = aq5_frame(&mut tab, &ctx, aq5_atlas_input(side));
        check_frame(&tab, &first, 2);
        // Keep the visual column through the short middle line in both directions.
        for (key, byte) in [(ArrowDown, 6), (ArrowDown, 9), (ArrowUp, 6), (ArrowUp, 2)] {
            let mut input = aq5_atlas_input(side);
            input.events.extend(aq5_keys(key, true));
            let _ = aq5_frame(&mut tab, &ctx, input);
            assert_eq!(tab.document_input.interaction.focused_node_id, Some(id));
            assert_eq!(tab.document_input.input_values.caret(id), Some(byte));
            assert!(text.is_char_boundary(byte));
            assert!(!tab.pending_render_work.is_empty());
            let next = aq5_frame(&mut tab, &ctx, aq5_atlas_input(side));
            if byte != 6 {
                check_frame(&tab, &next, byte);
            } else {
                aq5_control_shapes(&next);
            }
        }
    }
}

#[test]
fn al2_positioned_mixed_runs_keep_separator_in_fresh_and_retained_paint() {
    let draw = |tab: &mut Tab, ctx: &Context| {
        aq5_frame(tab, ctx, aq2_input(800., 600., 1.))
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::Text(text) if matches!(text.galley.text(), "A" | "B") => {
                    Some((text.galley.text().to_owned(), text.pos))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let fixture = |separator, middle: &str| {
        let space = if separator { " " } else { "" };
        aq5_settled_document(&format!(
            "<!doctype html><div style='position:relative;width:200px;font-size:16px'>\
             <span>A{space}</span>{middle}<span>B</span><div style='height:10px'></div></div>"
        ))
    };

    let unspaced = draw(&mut fixture(false, ""), &Context::default());
    let control = draw(&mut fixture(true, ""), &Context::default());
    let [(a, a_pos), (b, b_pos)] = control.as_slice() else {
        panic!("both glyphs must be painted in source order");
    };
    assert_eq!((a.as_str(), b.as_str()), ("A", "B"));
    assert_eq!(a_pos.y, b_pos.y);
    assert_eq!(unspaced.len(), 2);
    assert_eq!(&unspaced[0], &control[0]);
    assert_eq!(unspaced[1].0, "B");
    assert_eq!(unspaced[1].1.y, b_pos.y);
    assert!(b_pos.x > unspaced[1].1.x);

    for middle in [
        "",
        "<div style='display:block;position:absolute'></div>",
        "<div style='display:block;position:fixed'></div>",
    ] {
        let mut tab = fixture(true, middle);
        let ctx = Context::default();
        assert_eq!(draw(&mut tab, &ctx), control, "{middle}");
        let before = tab.page.retained_render_state_debug_snapshot();
        assert_eq!(draw(&mut tab, &ctx), control, "{middle}");
        let after = tab.page.retained_render_state_debug_snapshot();
        assert_eq!(
            after.layout_artifacts.stats.reuse_count,
            before.layout_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            after.paint_artifacts.stats.reuse_count,
            before.paint_artifacts.stats.reuse_count + 1
        );
    }
}

#[test]
fn ao3_runtime_paints_ordered_inline_flex_items_across_retained_frames() {
    let mut tab = aq5_settled_document(concat!(
        "<!doctype html><p><em>before ",
        "<span style='display:inline-flex;gap:12px'> ",
        "<span style='width:20px'>L</span> ",
        "<span style='width:20px;order:-1'>R</span> ",
        "</span> after</em></p>",
    ));
    let ctx = Context::default();
    let draw = |tab: &mut Tab| {
        let mut glyphs: Vec<_> = aq5_frame(tab, &ctx, aq2_input(800., 600., 1.))
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::Text(text) if matches!(text.galley.text(), "L" | "R") => {
                    Some((text.galley.text().to_owned(), text.pos))
                }
                _ => None,
            })
            .collect();
        glyphs.sort_by(|(left, _), (right, _)| left.cmp(right));
        glyphs
    };

    let fresh = draw(&mut tab);
    let [(left_label, left), (right_label, right)] = fresh.as_slice() else {
        panic!("each item glyph should be painted once");
    };
    assert_eq!((left_label.as_str(), right_label.as_str()), ("L", "R"));
    assert_eq!(left.x - right.x, 32.0);
    assert_eq!(left.y, right.y);

    let before = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(draw(&mut tab), fresh);
    let after = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(
        after.layout_artifacts.stats.reuse_count,
        before.layout_artifacts.stats.reuse_count + 1
    );
    assert_eq!(
        after.paint_artifacts.stats.reuse_count,
        before.paint_artifacts.stats.reuse_count + 1
    );
}

#[test]
fn al3_text_mutations_rebuild_then_reuse_normalized_frames() {
    use super::support::{element_id, publish_addressing_patches};
    use html::{DomPatch, Node, PatchKey, internal::Id};
    use layout::RetainedBoxView;

    #[derive(Debug, PartialEq)]
    struct Frame {
        // Direct layout children identified by fixture role across separate documents.
        children: Vec<&'static str>,
        wrapper_height: Option<f32>,
        following_y: f32,
        host_height: f32,
        glyphs: Vec<egui::Pos2>,
    }

    fn find_node(node: &Node, id: Id) -> Option<&Node> {
        if node.id() == id {
            return Some(node);
        }
        node.children()?
            .iter()
            .find_map(|child| find_node(child, id))
    }

    fn find_box(node: RetainedBoxView<'_>, id: Id) -> Option<RetainedBoxView<'_>> {
        if node.direct_node_id() == Some(id) {
            return Some(node);
        }
        node.children().find_map(|child| find_box(child, id))
    }

    let fixture = |middle: &str| {
        tab_with_render_document(&format!(
            "<!doctype html><div id=host style='width:200px'>\
             <div id=first style='height:10px;margin-bottom:30px'></div>{middle}\
             <div id=second style='height:1px;margin-top:20px'></div></div>"
        ))
    };
    let ids = |tab: &Tab| {
        let dom = tab.page.dom.as_deref().unwrap();
        ["host", "first", "second"].map(|role| element_id(dom, role))
    };
    let draw = |tab: &mut Tab, ctx: &Context, text_id: Option<Id>| {
        let output = aq5_frame(tab, ctx, aq2_input(800., 600., 1.));
        let glyphs = output
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "AL3" => Some(text.pos),
                _ => None,
            })
            .collect();

        let [host_id, first_id, second_id] = ids(tab);
        let retained = tab.page.retained_layout_artifact().unwrap();
        let host = find_box(retained.root(), host_id).unwrap();
        let mut wrapper_height = None;
        let children = host
            .children()
            .map(|child| match child.direct_node_id() {
                Some(id) if id == first_id => "first",
                Some(id) if id == second_id => "second",
                None => {
                    let wrapped_sources: Vec<_> = child
                        .children()
                        .map(|entry| entry.direct_node_id())
                        .collect();
                    assert_eq!(wrapped_sources, [text_id]);
                    assert!(
                        wrapper_height
                            .replace(child.border_box().unwrap().height)
                            .is_none()
                    );
                    "anonymous"
                }
                other => panic!("unexpected direct host child {other:?}"),
            })
            .collect();
        let second = find_box(host, second_id).unwrap();
        Frame {
            children,
            wrapper_height,
            following_y: second.border_box().unwrap().y - host.border_box().unwrap().y,
            host_height: host.border_box().unwrap().height,
            glyphs,
        }
    };

    let control = draw(&mut fixture(""), &Context::default(), None);
    assert_eq!(control.children, ["first", "second"]);
    assert_eq!((control.following_y, control.host_height), (40.0, 41.0));

    let indentation = "\n  \t";
    let mut tab = fixture(indentation);
    let context = Context::default();
    let dom_ids = ids(&tab);
    let current_text_id = |tab: &Tab, expected: &str| {
        let dom = tab.page.dom.as_deref().unwrap();
        let host = find_node(dom, dom_ids[0]).unwrap();
        let [first, Node::Text { id, text }, second] = host.children().unwrap() else {
            panic!("expected two block siblings and a direct text node");
        };
        assert_eq!([first.id(), second.id()], [dom_ids[1], dom_ids[2]]);
        assert_eq!(text, expected);
        *id
    };
    let text_id = current_text_id(&tab, indentation);

    for (generation, value) in [indentation, "AL3", indentation].into_iter().enumerate() {
        let before = tab.page.retained_render_state_debug_snapshot();
        if generation != 0 {
            publish_addressing_patches(
                &mut tab,
                vec![DomPatch::SetText {
                    key: PatchKey::from_id(text_id),
                    text: value.into(),
                }],
            )
            .unwrap();
            assert!(tab.pending_render_work.requests().iter().any(|request| {
                request.entry_point() == RenderInvalidationEntryPoint::DomTextChanged
            }));
        }
        assert_eq!(current_text_id(&tab, value), text_id);
        let fresh = draw(&mut tab, &context, Some(text_id));
        let drawn = tab.page.retained_render_state_debug_snapshot();
        assert_eq!(ids(&tab), dom_ids);
        let layout_key = drawn.layout_artifacts.key.unwrap();
        assert_eq!(drawn.paint_artifacts.key.unwrap().layout_key, layout_key);
        assert!(drawn.dirty_state.entries.is_empty());
        assert_eq!(
            drawn.layout_artifacts.stats.recompute_count,
            before.layout_artifacts.stats.recompute_count + 1
        );
        assert_eq!(
            drawn.paint_artifacts.stats.recompute_count,
            before.paint_artifacts.stats.recompute_count + 1
        );
        if let Some(old_key) = before.layout_artifacts.key {
            assert_eq!(layout_key.identity_domain, old_key.identity_domain);
            assert!(layout_key.layout_input_generation > old_key.layout_input_generation);
        }

        if value == "AL3" {
            assert_eq!(fresh.children, ["first", "anonymous", "second"]);
            assert_eq!(fresh.glyphs.len(), 1);
            let wrapper_height = fresh.wrapper_height.unwrap();
            assert!(wrapper_height > 0.0);
            assert!((fresh.following_y - (60.0 + wrapper_height)).abs() < 0.001);
        } else {
            assert_eq!(fresh, control);
        }

        assert_eq!(draw(&mut tab, &context, Some(text_id)), fresh);
        let replayed = tab.page.retained_render_state_debug_snapshot();
        assert_eq!(replayed.layout_artifacts.key, drawn.layout_artifacts.key);
        assert_eq!(replayed.paint_artifacts.key, drawn.paint_artifacts.key);
        assert_eq!(
            replayed.layout_artifacts.stats.reuse_count,
            drawn.layout_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            replayed.paint_artifacts.stats.reuse_count,
            drawn.paint_artifacts.stats.reuse_count + 1
        );
        assert_eq!(
            replayed.layout_artifacts.stats.recompute_count,
            drawn.layout_artifacts.stats.recompute_count
        );
        assert_eq!(
            replayed.paint_artifacts.stats.recompute_count,
            drawn.paint_artifacts.stats.recompute_count
        );
    }
}

#[test]
fn al9_normal_flow_repaints_current_geometry_and_reuses_no_op_frames() {
    use super::support::{element_id, publish_addressing_patches};
    use crate::rendering::RetainedLayoutArtifactAction;
    use html::{DomPatch, PatchKey};

    #[derive(Debug, PartialEq)]
    struct Painted {
        inline_backgrounds: Vec<egui::Rect>,
        images: Vec<egui::Rect>,
        following: egui::Rect,
        snapshot: String,
    }

    let mut tab = tab_with_render_document(include_str!(
        "../../../../conformance/fixtures/layout-normal-inline-flow.html"
    ));
    let ctx = Context::default();
    let dom = tab.page.dom.as_deref().unwrap();
    let [host, run, following] = ["host", "run", "following"].map(|id| element_id(dom, id));
    let draw = |tab: &mut Tab, run_color: egui::Color32| {
        let output = aq5_frame(tab, &ctx, aq2_input(640., 480., 1.));
        let shapes_for = |color| {
            output
                .shapes
                .iter()
                .filter_map(move |shape| match &shape.shape {
                    egui::Shape::Rect(rect) if rect.fill == color => Some(rect.rect),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let [following_shape] = shapes_for(egui::Color32::from_rgb(0, 136, 0))
            .try_into()
            .expect("single following block fill");
        let layout = tab.page.retained_layout_artifact().unwrap();
        let rect = retained_border_box(layout.root(), following).unwrap();
        assert_eq!(
            following_shape,
            egui::Rect::from_min_size(
                egui::pos2(rect.x, rect.y),
                egui::vec2(rect.width, rect.height)
            )
        );
        let images = shapes_for(egui::Color32::from_gray(220));
        assert_eq!(images.len(), 2);
        assert!(
            images
                .iter()
                .all(|rect| rect.size() == egui::vec2(12., 24.))
        );
        Painted {
            inline_backgrounds: shapes_for(run_color),
            images,
            following: following_shape,
            snapshot: tab
                .page
                .retained_paint_artifact()
                .unwrap()
                .to_debug_snapshot(),
        }
    };
    let change_class = |tab: &mut Tab, id, key, class| {
        publish_addressing_patches(
            tab,
            vec![DomPatch::SetAttributes {
                key: PatchKey::from_id(id),
                attributes: vec![
                    html::internal::unqualified_attribute("id", key),
                    html::internal::unqualified_attribute("class", class),
                ],
            }],
        )
        .unwrap();
    };
    let original_color = egui::Color32::from_rgb(255, 238, 170);
    let tint = egui::Color32::from_rgb(170, 204, 255);
    let narrow = draw(&mut tab, original_color);
    let before = tab.page.retained_render_state_debug_snapshot();
    let key = before.layout_artifacts.key.unwrap();
    assert_eq!(narrow.inline_backgrounds.len(), 2);
    assert!(narrow.images[0].min.y < narrow.images[1].min.y);
    assert!(narrow.images[1].max.y < narrow.following.min.y);

    change_class(&mut tab, run, "run", "tint");
    let recolored = draw(&mut tab, tint);
    let after_tint = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(after_tint.layout_artifacts.key, Some(key));
    assert_eq!(
        after_tint.generations.paint_style_generation,
        before.generations.paint_style_generation + 1
    );
    assert_eq!(recolored.inline_backgrounds, narrow.inline_backgrounds);
    assert_eq!(recolored.images, narrow.images);
    assert_eq!(recolored.following, narrow.following);
    assert_ne!(recolored.snapshot, narrow.snapshot);
    assert_eq!(
        after_tint.paint_artifacts.stats.recompute_count,
        before.paint_artifacts.stats.recompute_count + 1
    );

    change_class(&mut tab, host, "host", "wide");
    let wide = draw(&mut tab, tint);
    let after_wrap = tab.page.retained_render_state_debug_snapshot();
    let wide_key = after_wrap.layout_artifacts.key.unwrap();
    assert_eq!(
        wide_key.layout_input_generation,
        key.layout_input_generation
    );
    assert_eq!(
        wide_key.layout_style_generation,
        key.layout_style_generation + 1
    );
    assert_eq!(
        after_wrap.layout_artifacts.last_action,
        RetainedLayoutArtifactAction::FullDocumentRelayout
    );
    assert_eq!(after_wrap.paint_artifacts.key.unwrap().layout_key, wide_key);
    assert_eq!(
        after_wrap.paint_artifacts.stats.recompute_count,
        after_tint.paint_artifacts.stats.recompute_count + 1
    );
    assert_eq!(wide.inline_backgrounds.len(), 1);
    assert_eq!(wide.images[0].min.y, wide.images[1].min.y);
    assert!(wide.images[0].min.x < wide.images[1].min.x);
    assert_eq!(narrow.following.min.y, 80.0);
    assert_eq!(wide.following.min.y, 53.0);

    assert_eq!(draw(&mut tab, tint), wide);
    let replayed = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(replayed.layout_artifacts.key, Some(wide_key));
    assert_eq!(replayed.paint_artifacts.key, after_wrap.paint_artifacts.key);
    assert_eq!(
        replayed.layout_artifacts.last_action,
        RetainedLayoutArtifactAction::Reused
    );
    assert_eq!(
        replayed.layout_artifacts.stats.reuse_count,
        after_wrap.layout_artifacts.stats.reuse_count + 1
    );
    assert_eq!(
        replayed.paint_artifacts.stats.reuse_count,
        after_wrap.paint_artifacts.stats.reuse_count + 1
    );
}

#[test]
fn ao4_runtime_paints_wrapped_reverse_flex_geometry_in_retained_frames() {
    let mut tab = aq5_settled_document(concat!(
        "<!doctype html><div style='display:flex;flex-flow:row-reverse wrap;",
        "width:110px;gap:12px 10px'>",
        "<div style='flex:0 0 50px;height:20px'>L</div>",
        "<div style='flex:0 0 50px;height:20px'>R</div>",
        "<div style='flex:0 0 50px;height:20px'>B</div>",
        "</div>",
    ));
    let ctx = Context::default();
    let draw = |tab: &mut Tab| {
        let mut glyphs: Vec<_> = aq5_frame(tab, &ctx, aq2_input(800., 600., 1.))
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::Text(text) if matches!(text.galley.text(), "L" | "R" | "B") => {
                    Some((text.galley.text().to_owned(), text.pos))
                }
                _ => None,
            })
            .collect();
        glyphs.sort_by(|(left, _), (right, _)| left.cmp(right));
        glyphs
    };

    let fresh = draw(&mut tab);
    let [(_, bottom), (_, left), (_, right)] = fresh.as_slice() else {
        panic!("each item glyph should be painted once");
    };
    assert_eq!(left.x - right.x, 60.0);
    assert_eq!(left.y, right.y);
    assert_eq!(bottom.x, left.x);
    assert_eq!(bottom.y - left.y, 32.0);

    let before = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(draw(&mut tab), fresh);
    let after = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(
        after.layout_artifacts.stats.reuse_count,
        before.layout_artifacts.stats.reuse_count + 1
    );
    assert_eq!(
        after.paint_artifacts.stats.reuse_count,
        before.paint_artifacts.stats.reuse_count + 1
    );
}

#[test]
fn ao5_runtime_paints_grid_children_across_retained_frames() {
    let mut tab = aq5_settled_document(concat!(
        "<!doctype html><div style='display:grid;grid-template-columns:repeat(2,1fr)'>",
        "A<span style='display:inline'>B</span>",
        "<input type='text' style='grid-column:2' placeholder='D'>",
        "</div>",
        "<div><span>Before <span style='display:inline-grid;width:80px'>C</span></span></div>",
    ));
    let ctx = Context::default();
    let draw = |tab: &mut Tab| {
        let mut glyphs: Vec<_> = aq5_frame(tab, &ctx, aq2_input(800., 600., 1.))
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::Text(text) if matches!(text.galley.text(), "A" | "B" | "C" | "D") => {
                    Some((text.galley.text().to_owned(), text.pos))
                }
                _ => None,
            })
            .collect();
        glyphs.sort_by(|(left, _), (right, _)| left.cmp(right));
        glyphs
    };

    let fresh = draw(&mut tab);
    assert_eq!(
        fresh
            .iter()
            .map(|(text, _)| text.as_str())
            .collect::<Vec<_>>(),
        ["A", "B", "C", "D"],
        "{}",
        tab.page
            .retained_paint_artifact()
            .unwrap()
            .to_debug_snapshot(),
    );
    let before = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(draw(&mut tab), fresh);
    let after = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(
        after.layout_artifacts.stats.reuse_count,
        before.layout_artifacts.stats.reuse_count + 1
    );
    assert_eq!(
        after.paint_artifacts.stats.reuse_count,
        before.paint_artifacts.stats.reuse_count + 1
    );
}

#[test]
fn ao6_grid_paints_aligned_items_and_replays_current_geometry() {
    use super::support::{element_id, publish_addressing_patches};
    use html::{DomPatch, PatchKey};

    let mut tab = tab_with_render_document(include_str!(
        "../../../../conformance/fixtures/layout-grid-sizing.html"
    ));
    let ctx = Context::default();
    let item = element_id(tab.page.dom.as_deref().unwrap(), "item");
    let draw = |tab: &mut Tab| {
        let output = aq5_frame(tab, &ctx, aq2_input(640., 480., 1.));
        let color = egui::Color32::from_rgb(136, 68, 170);
        let filled: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) if rect.fill == color => Some(rect.rect),
                _ => None,
            })
            .collect();
        let [rect]: [_; 1] = filled.try_into().expect("single Grid item fill");
        rect
    };
    let expected = |x| egui::Rect::from_min_size(egui::pos2(x, 15.), egui::vec2(20., 10.));
    assert_eq!(draw(&mut tab), expected(40.));

    publish_addressing_patches(
        &mut tab,
        vec![DomPatch::SetAttributes {
            key: PatchKey::from_id(item),
            attributes: vec![
                html::internal::unqualified_attribute("id", "item"),
                html::internal::unqualified_attribute("class", "end"),
            ],
        }],
    )
    .unwrap();
    assert_eq!(draw(&mut tab), expected(120.));
    let before = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(draw(&mut tab), expected(120.));
    let after = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(before.layout_artifacts.key, after.layout_artifacts.key);
    assert_eq!(
        after.layout_artifacts.stats.reuse_count,
        before.layout_artifacts.stats.reuse_count + 1
    );
    assert_eq!(before.paint_artifacts.key, after.paint_artifacts.key);
    assert_eq!(
        after.paint_artifacts.stats.reuse_count,
        before.paint_artifacts.stats.reuse_count + 1
    );
}

#[test]
fn ao8_span_mutation_rebuilds_table_geometry_without_style_changes() {
    use super::support::{element_id, publish_addressing_patches};
    use html::{DomPatch, PatchKey};

    let mut tab = tab_with_render_document(concat!(
        "<!doctype html><style>body{margin:0}table{width:120px;table-layout:fixed}",
        "td{height:20px}#cell{background-color:#8844aa}</style>",
        "<table><tr><td id='cell'><td><td></table>",
    ));
    let ctx = Context::default();
    let cell = element_id(tab.page.dom.as_deref().unwrap(), "cell");
    let draw = |tab: &mut Tab| {
        let frame = aq5_frame(tab, &ctx, aq2_input(640., 480., 1.));
        let color = egui::Color32::from_rgb(136, 68, 170);
        let fills: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) if rect.fill == color => Some(rect.rect.width()),
                _ => None,
            })
            .collect();
        let [width]: [_; 1] = fills.try_into().expect("single table cell fill");
        width
    };
    assert_eq!(draw(&mut tab), 40.0);
    let initial = tab.page.retained_render_state_debug_snapshot();
    publish_addressing_patches(
        &mut tab,
        vec![DomPatch::SetAttributes {
            key: PatchKey::from_id(cell),
            attributes: vec![
                html::internal::unqualified_attribute("id", "cell"),
                html::internal::unqualified_attribute("colspan", "2"),
            ],
        }],
    )
    .unwrap();
    assert_eq!(draw(&mut tab), 60.0);
    let rebuilt = tab.page.retained_render_state_debug_snapshot();
    assert_ne!(rebuilt.layout_artifacts.key, initial.layout_artifacts.key);
    assert_eq!(draw(&mut tab), 60.0);
    let replayed = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(
        replayed.layout_artifacts.stats.reuse_count,
        rebuilt.layout_artifacts.stats.reuse_count + 1
    );
    assert_eq!(
        replayed.paint_artifacts.stats.reuse_count,
        rebuilt.paint_artifacts.stats.reuse_count + 1
    );
}

#[test]
fn ar4_keyboard_and_internal_commands_repaint_live_values_with_retained_layout() {
    use super::support::element_id;
    use crate::form_controls::TextEditCommand;

    let mut tab = aq5_settled_document(
        "<!doctype html><style>input {width:180px;height:26px} textarea {width:180px;height:60px}</style>
         <input id=p type=password value='é密' placeholder='empty placeholder'>
         <textarea id=t></textarea>",
    );
    let dom = tab.page.dom.as_deref().unwrap();
    let password = element_id(dom, "p");
    let textarea = element_id(dom, "t");
    let ctx = Context::default();
    let input = || aq2_input(800., 600., 1.);
    let painted_text = |output: &egui::FullOutput| {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let initial = aq5_frame(&mut tab, &ctx, input());
    let mask = initial
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "••" => Some(text),
            _ => None,
        })
        .expect("password is painted as bullets before focus");
    assert!(
        !painted_text(&initial)
            .iter()
            .any(|text| text.contains(['é', '密']))
    );
    let first_bullet_end = mask
        .galley
        .pos_from_cursor(egui::text::CCursor::new(1))
        .center();
    let pos = mask.pos + first_bullet_end.to_vec2();
    let mut click = input();
    click.events = vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    let _ = aq5_frame(&mut tab, &ctx, click);
    assert_eq!(
        tab.document_input.interaction.focused_node_id,
        Some(password)
    );
    assert_eq!(
        tab.document_input.input_values.caret(password),
        Some("é".len())
    );
    let _ = aq5_frame(&mut tab, &ctx, input());

    let mut typed = input();
    typed.events.push(egui::Event::Text("x".into()));
    let _ = aq5_frame(&mut tab, &ctx, typed);
    assert_eq!(tab.document_input.input_values.get(password), Some("éx密"));
    assert!(tab.pending_render_work.requests().iter().any(|request| {
        request.entry_point() == RenderInvalidationEntryPoint::InputStateChanged
    }));
    let edited = aq5_frame(&mut tab, &ctx, input());
    let painted = painted_text(&edited);
    assert!(painted.iter().any(|text| text == "•••"));
    assert!(!painted.iter().any(|text| text.contains("éx密")));
    let trace = tab.last_render_trace.as_ref().unwrap();
    for phase in [&trace.style, &trace.layout] {
        assert_eq!(
            phase.kind,
            RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts
        );
    }
    assert_eq!(trace.paint.kind, RenderPhaseExecutionKind::Requested);
    assert_eq!(
        trace.paint.direct_triggers,
        vec![RenderRebuildTrigger::InputStateChanged]
    );

    let password_target = tab.text_edit_target(password).unwrap();
    assert_eq!(
        tab.edit_text_control(password_target, TextEditCommand::SetValue("")),
        Ok(true)
    );
    let textarea_target = tab.text_edit_target(textarea).unwrap();
    assert_eq!(
        tab.edit_text_control(textarea_target, TextEditCommand::SetValue("UP\r\nDOWN")),
        Ok(true)
    );
    let output = aq5_frame(&mut tab, &ctx, input());
    let lines = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some((text.galley.text(), text.pos.y)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(lines.iter().any(|(text, _)| *text == "empty placeholder"));
    let up = lines.iter().find(|(text, _)| *text == "UP").unwrap().1;
    let down = lines.iter().find(|(text, _)| *text == "DOWN").unwrap().1;
    assert!(up < down);
    assert_eq!(
        tab.document_input.input_values.get(textarea),
        Some("UP\nDOWN")
    );

    let mut empty_backspace = input();
    empty_backspace
        .events
        .extend(aq5_keys(egui::Key::Backspace, false));
    let _ = aq5_frame(&mut tab, &ctx, empty_backspace);
    assert!(tab.pending_render_work.is_empty());
}

#[test]
fn ar4_keyboard_respects_readonly_and_disabled_controls() {
    use super::support::element_id;

    let mut tab = aq5_settled_document(
        "<!doctype html><input id=x readonly value=aa><textarea id=y disabled>bb</textarea>",
    );
    let ctx = Context::default();
    for (name, initial) in [("x", "aa"), ("y", "bb")] {
        let id = element_id(tab.page.dom.as_deref().unwrap(), name);
        // Model a focused control, including a target that became disabled
        // since a host queued the key event.
        tab.document_input.interaction.focused_node_id = Some(id);
        tab.document_input.interaction.focused_kind = Some(layout::HitKind::Input);
        let _ = aq5_frame(&mut tab, &ctx, aq2_input(800., 600., 1.));
        let mut keys = aq2_input(800., 600., 1.);
        keys.events.push(egui::Event::Text("x".into()));
        keys.events.extend(aq5_keys(egui::Key::Backspace, false));
        keys.events.extend(aq5_keys(egui::Key::Delete, false));
        let _ = aq5_frame(&mut tab, &ctx, keys);
        assert_eq!(tab.document_input.input_values.get(id), Some(initial));
        assert!(tab.pending_render_work.is_empty());
        assert_eq!(tab.document_input.input_values.value_revision(id), 0);
    }
}

#[test]
fn ar4_attribute_publication_refreshes_retained_text_control_presentation() {
    use super::support::{addressing_tab, attributes, element_id, publish_addressing_patches};

    let (mut tab, _) = addressing_tab(
        "<!doctype html><input id=x type=text value=plain style='width:180px;height:26px'>",
    );
    let id = element_id(tab.page.dom.as_deref().unwrap(), "x");
    let ctx = Context::default();

    let publish = |tab: &mut Tab, kind, value, placeholder| {
        publish_addressing_patches(
            tab,
            vec![attributes(
                id,
                &[
                    ("id", "x"),
                    ("type", kind),
                    ("value", value),
                    ("placeholder", placeholder),
                    ("style", "width:180px;height:26px"),
                ],
            )],
        )
        .unwrap();
    };

    let frame_text = |tab: &mut Tab| {
        aq5_frame(tab, &ctx, aq2_input(800., 600., 1.))
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };

    for _ in 0..2 {
        assert!(frame_text(&mut tab).iter().any(|text| text == "plain"));
    }
    assert_eq!(
        tab.last_render_trace.as_ref().unwrap().layout.kind,
        RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts
    );

    for (kind, value, placeholder, shown) in [
        ("password", "ésecret", "", "•••••••"),
        ("text", "back", "", "back"),
        ("text", "", "a new placeholder", "a new placeholder"),
    ] {
        publish(&mut tab, kind, value, placeholder);
        let painted = frame_text(&mut tab);
        assert!(
            painted.iter().any(|text| text == shown),
            "{kind} should display {shown}"
        );
        assert!(!painted.iter().any(|text| text.contains("secret")));
        let trace = tab.last_render_trace.as_ref().unwrap();
        assert_eq!(
            trace.style.kind,
            RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts
        );
        assert_eq!(
            trace.layout.direct_triggers,
            vec![RenderRebuildTrigger::DomAttributesChanged]
        );
    }

    publish(&mut tab, "text", "clean default", "a new placeholder");
    assert!(
        frame_text(&mut tab)
            .iter()
            .any(|text| text == "clean default")
    );
    let trace = tab.last_render_trace.as_ref().unwrap();
    assert_eq!(
        trace.layout.kind,
        RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts
    );
    assert_eq!(
        trace.paint.direct_triggers,
        vec![RenderRebuildTrigger::InputStateChanged]
    );

    let target = tab.text_edit_target(id).unwrap();
    tab.edit_text_control(
        target,
        crate::form_controls::TextEditCommand::SetValue("edited"),
    )
    .unwrap();
    assert!(frame_text(&mut tab).iter().any(|text| text == "edited"));
    publish(&mut tab, "text", "new default", "a new placeholder");
    assert!(frame_text(&mut tab).iter().any(|text| text == "edited"));
    assert!(
        !tab.last_render_trace
            .as_ref()
            .unwrap()
            .triggered_entry_points
            .contains(&RenderInvalidationEntryPoint::InputStateChanged)
    );
}

fn retained_border_box(
    node: layout::RetainedBoxView<'_>,
    id: html::internal::Id,
) -> Option<layout::Rectangle> {
    if node.direct_node_id() == Some(id) {
        return node.border_box();
    }
    node.children()
        .find_map(|child| retained_border_box(child, id))
}

#[test]
fn ar5_pointer_and_keyboard_activation_reach_retained_control_paint() {
    use super::support::element_id;

    let mut tab = aq5_settled_document(
        "<!doctype html><style>body{margin:0} input[type=checkbox]{width:24px;height:24px}</style>
         <form><div><input id=disabled type=checkbox disabled></div>
         <div><input id=check type=checkbox></div>
         <input type=reset value='Restore controls'></form>",
    );
    let dom = tab.page.dom.as_deref().unwrap();
    let checkbox = element_id(dom, "check");
    let disabled = element_id(dom, "disabled");
    let ctx = Context::default();
    let input = || aq2_input(800., 600., 1.);
    let first = aq5_frame(&mut tab, &ctx, input());
    let layout = tab.page.retained_layout_artifact().unwrap();
    let center = |id| {
        let rect = retained_border_box(layout.root(), id).unwrap();
        egui::pos2(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5)
    };
    let disabled_pos = center(disabled);
    let checkbox_pos = center(checkbox);
    let reset_pos = first
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Restore controls" => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("input reset is painted with its authored label");
    let click = |tab: &mut Tab, pos| {
        let mut clicked = input();
        clicked.events.push(egui::Event::PointerMoved(pos));
        clicked
            .events
            .extend([true, false].map(|pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }));
        aq5_frame(tab, &ctx, clicked);
    };
    let marks = |output: &egui::FullOutput| {
        output
            .shapes
            .iter()
            .filter(|shape| matches!(shape.shape, egui::Shape::LineSegment { .. }))
            .count()
    };

    click(&mut tab, disabled_pos);
    assert!(!tab.document_input.input_values.is_checked(disabled));
    assert_ne!(
        tab.document_input.interaction.focused_node_id,
        Some(disabled)
    );
    assert!(tab.pending_render_work.is_empty());

    click(&mut tab, checkbox_pos);
    assert!(tab.document_input.input_values.is_checked(checkbox));
    assert!(tab.pending_render_work.requests().iter().any(|request| {
        request.entry_point() == RenderInvalidationEntryPoint::InputStateChanged
    }));
    let toggled = aq5_frame(&mut tab, &ctx, input());
    assert_eq!(marks(&toggled), marks(&first) + 2);
    let trace = tab.last_render_trace.as_ref().unwrap();
    assert_eq!(
        trace.layout.kind,
        RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts
    );
    assert_eq!(
        trace.paint.direct_triggers,
        vec![RenderRebuildTrigger::InputStateChanged]
    );

    let mut space = input();
    space.events.extend(aq5_keys(egui::Key::Space, false));
    aq5_frame(&mut tab, &ctx, space.clone());
    assert!(!tab.document_input.input_values.is_checked(checkbox));
    aq5_frame(&mut tab, &ctx, space);
    assert!(tab.document_input.input_values.is_checked(checkbox));

    click(&mut tab, reset_pos);
    assert!(!tab.document_input.input_values.is_checked(checkbox));
    let reset = aq5_frame(&mut tab, &ctx, input());
    assert_eq!(marks(&reset), marks(&first));
}

#[test]
fn ar6_pointer_label_activation_reaches_retained_paint_once() {
    use super::support::element_id;
    use gfx::paint::{PaintNode, PaintPrimitive, PaintReplacedKind};

    fn checkbox_rect(node: &PaintNode, owner: html::internal::Id) -> Option<layout::Rectangle> {
        node.primitives()
            .iter()
            .find_map(|primitive| {
                if let PaintPrimitive::Replaced(item) = primitive
                    && item.kind == PaintReplacedKind::InputCheckbox
                    && item.source.is_some_and(|source| source.node_id == owner)
                {
                    return Some(item.rect);
                }
                None
            })
            .or_else(|| {
                node.children()
                    .iter()
                    .find_map(|child| checkbox_rect(child, owner))
            })
    }

    let mut tab = aq5_settled_document(
        "<!doctype html><style>body{margin:0} input{width:24px;height:24px}</style>
         <div><label for=explicit><span>Explicit</span></label>
         <input id=explicit type=checkbox></div>
         <div><label><span>Wrapped</span><input id=wrapped type=checkbox>
         <button type=button>Separate</button></label></div>
         <fieldset disabled><label><span>Disabled</span><input id=disabled type=checkbox></label></fieldset>
         <label for=explicit style='display:block'>
         <span style='display:inline-block;width:120px;height:40px'><a href=/info>Details</a></span></label>",
    );
    let dom = tab.page.dom.as_deref().unwrap();
    let explicit = element_id(dom, "explicit");
    let wrapped = element_id(dom, "wrapped");
    let disabled = element_id(dom, "disabled");
    let ctx = Context::default();
    let input = || aq2_input(800., 600., 1.);
    let first = aq5_frame(&mut tab, &ctx, input());
    let label_pos = |caption: &str| {
        first
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == caption => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing painted text {caption}"))
    };
    let paint = tab.page.retained_paint_artifact().unwrap();
    let rect = checkbox_rect(paint.tree().root(), wrapped).expect("painted wrapped checkbox");
    let checkbox_pos = egui::pos2(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    let click = |tab: &mut Tab, pos| {
        let mut clicked = input();
        clicked.events.push(egui::Event::PointerMoved(pos));
        clicked
            .events
            .extend([true, false].map(|pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }));
        aq5_frame(tab, &ctx, clicked);
    };
    let marks = |output: &egui::FullOutput| {
        output
            .shapes
            .iter()
            .filter(|shape| matches!(shape.shape, egui::Shape::LineSegment { .. }))
            .count()
    };

    click(&mut tab, label_pos("Disabled"));
    assert!(!tab.document_input.input_values.is_checked(disabled));
    assert!(tab.pending_render_work.is_empty());
    click(&mut tab, label_pos("Explicit"));
    assert!(tab.document_input.input_values.is_checked(explicit));
    assert!(tab.pending_render_work.requests().iter().any(|request| {
        request.entry_point() == RenderInvalidationEntryPoint::InputStateChanged
    }));
    let toggled = aq5_frame(&mut tab, &ctx, input());
    assert_eq!(marks(&toggled), marks(&first) + 2);
    assert_eq!(
        tab.last_render_trace.as_ref().unwrap().layout.kind,
        RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts,
    );

    click(&mut tab, label_pos("Details"));
    assert!(tab.document_input.input_values.is_checked(explicit));
    assert!(tab.pending_render_work.is_empty());
    click(&mut tab, label_pos("Separate"));
    assert!(!tab.document_input.input_values.is_checked(wrapped));
    click(&mut tab, checkbox_pos);
    assert!(tab.document_input.input_values.is_checked(wrapped));
    click(&mut tab, label_pos("Wrapped"));
    assert!(!tab.document_input.input_values.is_checked(wrapped));
}

#[test]
fn ar5_input_button_label_publication_refreshes_retained_layout() {
    use super::support::{addressing_tab, attributes, element_id, publish_addressing_patches};

    let (mut tab, _) =
        addressing_tab("<!doctype html><input id=reset type=reset value='Restore controls'>");
    let reset_button = element_id(tab.page.dom.as_deref().unwrap(), "reset");
    let ctx = Context::default();
    let paints_label = |tab: &mut Tab, label| {
        aq5_frame(tab, &ctx, aq2_input(800., 600., 1.))
            .shapes
            .iter()
            .any(|shape| {
                matches!(
                    &shape.shape, egui::Shape::Text(text) if text.galley.text() == label
                )
            })
    };
    assert!(paints_label(&mut tab, "Restore controls"));

    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            reset_button,
            &[
                ("id", "reset"),
                ("type", "reset"),
                ("value", "Restore default values"),
            ],
        )],
    )
    .unwrap();
    assert!(paints_label(&mut tab, "Restore default values"));
}

#[test]
fn ar7_focus_rechecks_checkbox_eligibility_between_press_and_release() {
    use super::support::{addressing_tab, attributes, element_id, publish_addressing_patches};

    let (mut tab, _) = addressing_tab(
        "<!doctype html><style>body{margin:0} input{width:24px;height:24px}</style>
         <div id=group><input id=check type=checkbox></div>",
    );
    let dom = tab.page.dom.as_deref().unwrap();
    let group = element_id(dom, "group");
    let checkbox = element_id(dom, "check");
    let ctx = Context::default();
    aq5_frame(&mut tab, &ctx, aq2_input(800., 600., 1.));
    let rect = retained_border_box(
        tab.page.retained_layout_artifact().unwrap().root(),
        checkbox,
    )
    .unwrap();
    let pos = egui::pos2(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    let pointer = |pressed| {
        let mut input = aq2_input(800., 600., 1.);
        input.events = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        input
    };
    aq5_frame(&mut tab, &ctx, pointer(true));
    assert_eq!(
        tab.document_input.interaction.focused_node_id,
        Some(checkbox)
    );
    publish_addressing_patches(
        &mut tab,
        vec![attributes(group, &[("id", "group"), ("inert", "")])],
    )
    .unwrap();
    aq5_frame(&mut tab, &ctx, pointer(false));
    assert_eq!(tab.document_input.interaction.focused_node_id, None);
    assert!(!tab.document_input.input_values.is_checked(checkbox));
}

#[test]
fn ar8_live_selectors_drive_cascade_and_retained_rendering() {
    use super::support::{attributes, element_id, publish_addressing_patches};
    use crate::form_controls::{ControlActivation, TextEditCommand};

    let mut tab = tab_with_render_document(
        "<!doctype html><style>
          #check {width:24px;height:24px}
          #peer {display:block;width:30px;height:20px;background-color:#ab1234}
          #check:checked + #peer {width:60px}
          input:focus {background-color:#214365}
          input:required:invalid {color:#861947}
          input:valid {color:#158219}
          input:placeholder-shown {border-color:#581175}
          #effective {width:40px;height:12px}
          input:enabled:read-write + #effective {background-color:#224466}
          input:disabled:read-only + #effective {background-color:#664422}
          #legend-set:enabled {background-color:#666611}
          #nested-set:disabled {background-color:#661166}
         </style><form>
          <div><input id=check type=checkbox><div id=peer></div></div>
          <div><input id=entry required placeholder='empty' tabindex=1></div>
          <fieldset id=group disabled><legend><fieldset id=legend-set><input id=allowed></fieldset></legend>
            <fieldset id=nested-set><input id=guarded value='fixed'><div id=effective></div></fieldset>
          </fieldset><input id=reset type=reset>
         </form>",
    );
    let dom = tab.page.dom.as_deref().unwrap();
    let checkbox = element_id(dom, "check");
    let entry = element_id(dom, "entry");
    let guarded = element_id(dom, "guarded");
    let allowed = element_id(dom, "allowed");
    let group = element_id(dom, "group");
    let reset = element_id(dom, "reset");
    let ctx = Context::default();
    let input = || aq2_input(800., 600., 1.);
    let marker_width = |output: &egui::FullOutput| {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.fill == egui::Color32::from_rgb(0xab, 0x12, 0x34) =>
                {
                    Some(rect.rect.width())
                }
                _ => None,
            })
            .expect("sibling marker was painted")
    };
    let has_fill = |output: &egui::FullOutput, color| {
        output
            .shapes
            .iter()
            .any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.fill == color))
    };
    let has_matches = |tab: &Tab, node: html::internal::Id, selectors: &str| {
        let snapshot = tab.native_control_rendering_debug_snapshot(16).unwrap();
        assert!(
            snapshot
                .lines()
                .any(|line| line.starts_with(&format!("    node={} ", node.0))
                    && line.contains(&format!("matches=[{selectors}]"))),
            "{snapshot}"
        );
    };

    let first = aq5_frame(&mut tab, &ctx, input());
    assert_eq!(marker_width(&first), 30.0);
    assert!(has_fill(&first, egui::Color32::from_rgb(0x66, 0x44, 0x22)));
    has_matches(
        &tab,
        entry,
        "enabled,required,invalid,placeholder-shown,read-write",
    );
    has_matches(&tab, guarded, "disabled,optional,read-only");
    has_matches(&tab, allowed, "enabled,optional,valid,read-write");

    let target = tab.control_activation_target(checkbox).unwrap();
    assert_eq!(
        tab.activate_control(target),
        ControlActivation::StateChanged
    );
    let toggled = aq5_frame(&mut tab, &ctx, input());
    assert_eq!(marker_width(&toggled), 60.0);
    has_matches(&tab, checkbox, "checked,enabled,optional,valid,read-only");

    let mut keyboard = input();
    keyboard.events.extend(aq5_keys(egui::Key::Tab, false));
    aq5_frame(&mut tab, &ctx, keyboard);
    let focused = aq5_frame(&mut tab, &ctx, input());
    assert!(has_fill(
        &focused,
        egui::Color32::from_rgb(0x21, 0x43, 0x65)
    ));
    has_matches(
        &tab,
        entry,
        "enabled,focus,required,invalid,placeholder-shown,read-write",
    );

    let target = tab.text_edit_target(entry).unwrap();
    assert_eq!(
        tab.edit_text_control(target, TextEditCommand::SetValue("rendered input")),
        Ok(true)
    );
    let edited = aq5_frame(&mut tab, &ctx, input());
    assert!(edited.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "rendered input"
            && text.fallback_color == egui::Color32::from_rgb(0x15, 0x82, 0x19)
    )));
    assert!(has_fill(&first, egui::Color32::from_rgb(0x66, 0x66, 0x11)));
    assert!(has_fill(&first, egui::Color32::from_rgb(0x66, 0x11, 0x66)));
    has_matches(&tab, entry, "enabled,focus,required,valid,read-write");

    let before_caret = tab.page.retained_render_state_debug_snapshot();
    let mut keyboard = input();
    keyboard
        .events
        .extend(aq5_keys(egui::Key::ArrowLeft, false));
    aq5_frame(&mut tab, &ctx, keyboard);
    aq5_frame(&mut tab, &ctx, input());
    let after_caret = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(
        after_caret.style_artifacts.stats.recompute_count,
        before_caret.style_artifacts.stats.recompute_count
    );

    publish_addressing_patches(&mut tab, vec![attributes(group, &[("id", "group")])]).unwrap();
    let enabled = aq5_frame(&mut tab, &ctx, input());
    assert!(has_fill(
        &enabled,
        egui::Color32::from_rgb(0x22, 0x44, 0x66)
    ));
    has_matches(&tab, guarded, "enabled,optional,valid,read-write");

    let reset = tab.control_activation_target(reset).unwrap();
    assert_eq!(tab.activate_control(reset), ControlActivation::StateChanged);
    assert_eq!(marker_width(&aq5_frame(&mut tab, &ctx, input())), 30.0);
    has_matches(
        &tab,
        entry,
        "enabled,focus,required,invalid,placeholder-shown,read-write",
    );
}

#[test]
fn ar8_select_caption_and_focus_repaint_with_stable_layout() {
    use super::support::element_id;
    use crate::form_controls::ControlActivation;

    let mut tab = aq5_settled_document(
        "<!doctype html><style>body{margin:0}select{width:120px;height:24px}</style>
         <select id=select><option>Initial caption</option>
         <optgroup><option id=second label='Chosen caption'>Alternative text</option></optgroup></select>
         <input value=READ readonly><input value=DISABLED disabled>
         <button id=button>A button</button>",
    );
    let dom = tab.page.dom.as_deref().unwrap();
    let select = element_id(dom, "select");
    let second = element_id(dom, "second");
    let button = element_id(dom, "button");
    let ctx = Context::default();
    let input = || aq2_input(800., 600., 1.);
    let has_text = |output: &egui::FullOutput, label| {
        output.shapes.iter().any(|shape| {
            matches!(&shape.shape,
                egui::Shape::Text(text) if text.galley.text() == label
            )
        })
    };
    let first = aq5_frame(&mut tab, &ctx, input());
    assert!(has_text(&first, "Initial caption"));
    assert!(has_text(&first, "A button"));
    assert!(!has_text(&first, "Alternative text"));
    for gray in [200, 238] {
        assert!(first.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Rect(rect) if rect.fill == egui::Color32::from_gray(gray)
        )));
    }
    let layout = tab.page.retained_layout_artifact().unwrap();
    let rect = retained_border_box(layout.root(), select).unwrap();
    assert_eq!((rect.width, rect.height), (120.0, 24.0));
    let before = tab.page.retained_render_state_debug_snapshot();
    let option = tab.control_activation_target(second).unwrap();
    assert_eq!(
        tab.activate_control(option),
        ControlActivation::StateChanged
    );
    let focus = tab.focus_target(button).unwrap().unwrap();
    assert!(tab.focus_element(focus).unwrap());

    let repainted = aq5_frame(&mut tab, &ctx, input());
    assert!(has_text(&repainted, "Chosen caption"));
    assert!(!has_text(&repainted, "Initial caption"));
    let focus_color = ctx.style().visuals.selection.stroke.color;
    assert!(repainted.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.stroke.color == focus_color && rect.stroke.width >= 2.0
    )));
    let after = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(
        after.style_artifacts.stats.recompute_count,
        before.style_artifacts.stats.recompute_count
    );
    assert_eq!(after.layout_artifacts.key, before.layout_artifacts.key);
    assert_eq!(
        after.layout_artifacts.stats.reuse_count,
        before.layout_artifacts.stats.reuse_count + 1
    );
    let snapshot = tab.native_control_rendering_debug_snapshot(10).unwrap();
    assert!(
        snapshot
            .lines()
            .any(|line| line.starts_with(&format!("    node={} ", second.0))
                && line.contains("matches=[checked,enabled,read-only]"))
    );
    assert!(!snapshot.contains("Chosen caption"));
    assert!(
        tab.native_control_rendering_debug_snapshot(0)
            .unwrap()
            .contains("omitted=6")
    );
}

#[test]
fn ar8_select_dom_patches_distinguish_retained_layout_and_paint() {
    use super::support::{attributes, element_id, publish_addressing_patches};

    let mut tab = tab_with_render_document(
        "<!doctype html><style>body{margin:0}select.block{display:block}</style>
         <div><select id=select><option id=option label=First>Fallback</option>
         <option>Second</option></select></div>
         <select class=block><option>BlockOption</option></select>
         <input id=entry value=Fixed><input id=check type=checkbox>",
    );
    let dom = tab.page.dom.as_deref().unwrap();
    let select = element_id(dom, "select");
    let option = element_id(dom, "option");
    let entry = element_id(dom, "entry");
    let checkbox = element_id(dom, "check");
    let ctx = Context::default();
    let input = || aq2_input(800., 600., 1.);
    let has_text = |output: &egui::FullOutput, label| {
        output.shapes.iter().any(|shape| {
            matches!(&shape.shape,
                egui::Shape::Text(text) if text.galley.text() == label
            )
        })
    };
    let marks = |output: &egui::FullOutput| {
        output
            .shapes
            .iter()
            .filter(|shape| matches!(shape.shape, egui::Shape::LineSegment { .. }))
            .count()
    };
    let assert_paint_only = |tab: &Tab| {
        let trace = tab.last_render_trace.as_ref().unwrap();
        assert_eq!(
            trace.layout.kind,
            RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts
        );
        assert_eq!(
            trace.paint.direct_triggers,
            vec![RenderRebuildTrigger::InputStateChanged]
        );
    };

    let first = aq5_frame(&mut tab, &ctx, input());
    assert!(has_text(&first, "First"));
    assert!(has_text(&first, "BlockOption"));
    assert!(!has_text(&first, "Second"));

    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            option,
            &[("id", "option"), ("label", "Renamed")],
        )],
    )
    .unwrap();
    let changed_caption = aq5_frame(&mut tab, &ctx, input());
    assert!(has_text(&changed_caption, "Renamed"));
    assert!(!has_text(&changed_caption, "First"));
    assert_paint_only(&tab);

    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            entry,
            &[("id", "entry"), ("value", "Fixed"), ("readonly", "")],
        )],
    )
    .unwrap();
    let readonly = aq5_frame(&mut tab, &ctx, input());
    assert!(readonly.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.fill == egui::Color32::from_gray(238)
    )));
    assert_paint_only(&tab);

    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            checkbox,
            &[("id", "check"), ("type", "checkbox"), ("checked", "")],
        )],
    )
    .unwrap();
    let checked = aq5_frame(&mut tab, &ctx, input());
    assert_eq!(marks(&checked), marks(&readonly) + 2);
    assert_paint_only(&tab);

    for list_attribute in [("size", "2"), ("multiple", "")] {
        publish_addressing_patches(
            &mut tab,
            vec![attributes(select, &[("id", "select"), list_attribute])],
        )
        .unwrap();
        let list = aq5_frame(&mut tab, &ctx, input());
        assert!(has_text(&list, "Second"));
        assert!(!has_text(&list, "Renamed"));
        assert_eq!(
            tab.last_render_trace
                .as_ref()
                .unwrap()
                .layout
                .direct_triggers,
            vec![RenderRebuildTrigger::DomAttributesChanged]
        );

        publish_addressing_patches(&mut tab, vec![attributes(select, &[("id", "select")])])
            .unwrap();
        let closed_face = aq5_frame(&mut tab, &ctx, input());
        assert!(has_text(&closed_face, "Renamed"));
        assert!(!has_text(&closed_face, "Second"));
    }
}

#[test]
fn ar9_validity_restyles_form_and_fieldset_after_live_edits_reset_and_publication() {
    use super::support::{attributes, element_id, publish_addressing_patches};
    use crate::form_controls::{ControlActivation, TextEditCommand};

    let mut tab = tab_with_render_document(
        "<!doctype html><style>
          #marker {display:block;width:20px;height:20px;background-color:#a12345}
          form:valid + #marker {width:40px}
          form:invalid + #marker {width:80px}
          fieldset:invalid #field-marker {background-color:#216543}
          #field-marker {display:block;width:20px;height:20px}
         </style><form id=owner><button id=reset type=reset>Reset</button></form>
         <div id=marker></div><fieldset><div id=field-marker></div>
         <input id=text form=owner minlength=3 value=x>
         </fieldset>",
    );
    let dom = tab.page.dom.as_deref().unwrap();
    let reset = element_id(dom, "reset");
    let text = element_id(dom, "text");
    let ctx = Context::default();
    let assert_frame = |tab: &mut Tab, width, invalid| {
        let output = aq5_frame(tab, &ctx, aq2_input(800., 600., 1.));
        let rects = || {
            output.shapes.iter().filter_map(|shape| {
                if let egui::Shape::Rect(rect) = &shape.shape {
                    Some(rect)
                } else {
                    None
                }
            })
        };
        assert!(rects().any(
            |rect| rect.fill == egui::Color32::from_rgb(0xa1, 0x23, 0x45)
                && rect.rect.width() == width
        ));
        assert_eq!(
            rects().any(|rect| rect.fill == egui::Color32::from_rgb(0x21, 0x65, 0x43)),
            invalid
        );
    };
    assert_frame(&mut tab, 40.0, false);
    let target = tab.text_edit_target(text).unwrap();
    assert_eq!(
        tab.edit_text_control(target, TextEditCommand::Insert("y")),
        Ok(true)
    );
    assert_eq!(
        tab.edit_text_control(target, TextEditCommand::Backspace),
        Ok(true)
    );
    assert_frame(&mut tab, 80.0, true);
    assert_eq!(
        tab.activate_control(tab.control_activation_target(reset).unwrap()),
        ControlActivation::StateChanged
    );
    assert_frame(&mut tab, 40.0, false);

    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            text,
            &[("id", "text"), ("form", "owner"), ("required", "")],
        )],
    )
    .unwrap();
    assert_frame(&mut tab, 80.0, true);
    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            text,
            &[
                ("id", "text"),
                ("form", "owner"),
                ("required", ""),
                ("disabled", ""),
            ],
        )],
    )
    .unwrap();
    assert_frame(&mut tab, 40.0, false);
}
