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
            1
        );
        assert_eq!(trace.layout.kind, RenderPhaseExecutionKind::Requested);
        assert_eq!(trace.paint.kind, RenderPhaseExecutionKind::Requested);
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
                old.layout_input_generation + 1
            );
            assert_eq!(current.style_artifacts.key, previous.style_artifacts.key);
            assert_eq!(
                current.style_artifacts.stats.recompute_count,
                previous.style_artifacts.stats.recompute_count
            );
            assert_eq!(current.retained_identities, previous.retained_identities);
            assert_eq!(
                trace.repaint_execution.scope,
                RepaintExecutionScope::Viewport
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
            "@media (min-width:640px){p{color:blue}} @media (min-height:700px){p{color:white}} @media (resolution:1.5dppx){p{color:black}}",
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
        for (height, dpr, color) in [
            (480.0, 1.0, (0, 0, 255, 255)),
            (800.0, 1.0, (255, 255, 255, 255)),
            (800.0, 1.5, (0, 0, 0, 255)),
        ] {
            for changed in [true, false] {
                let frame = aq2_frame(&mut tab, &ctx, aq2_input(640.125, height, dpr));
                let trace = tab.last_render_trace.as_ref().unwrap();
                assert_eq!(
                    trace
                        .triggered_entry_points
                        .iter()
                        .filter(|&&e| e == RenderInvalidationEntryPoint::ViewportChanged)
                        .count(),
                    usize::from(changed)
                );
                assert!(
                    trace.style.direct_triggers.is_empty() && trace.style.cascaded_from.is_empty()
                );
                if changed {
                    assert_eq!(trace.layout.kind, Requested);
                    assert_eq!(trace.paint.kind, Requested);
                }
                if changed && dependent {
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
