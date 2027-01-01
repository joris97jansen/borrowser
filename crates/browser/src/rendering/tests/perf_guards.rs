use crate::input_state::DocumentInputState;
use crate::page::{DomMutationFacts, PageState};
use crate::rendering::*;
use crate::resources::ResourceManager;
use egui::{CentralPanel, Context, Pos2, RawInput, Rect, Vec2};

use super::support::*;

const DEFAULT_VIEWPORT_WIDTH: f32 = 640.0;
const DEFAULT_VIEWPORT_HEIGHT: f32 = 480.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GuardCounters {
    style_reuse: u64,
    style_recompute: u64,
    style_discard: u64,
    layout_reuse: u64,
    layout_recompute: u64,
    layout_discard: u64,
    paint_reuse: u64,
    paint_recompute: u64,
    paint_discard: u64,
    retained_identities: usize,
    dirty_entries: usize,
}

impl GuardCounters {
    fn from_page(page: &PageState) -> Self {
        let snapshot = page.retained_render_state_debug_snapshot();
        Self {
            style_reuse: snapshot.style_artifacts.stats.reuse_count,
            style_recompute: snapshot.style_artifacts.stats.recompute_count,
            style_discard: snapshot.style_artifacts.stats.discard_count,
            layout_reuse: snapshot.layout_artifacts.stats.reuse_count,
            layout_recompute: snapshot.layout_artifacts.stats.recompute_count,
            layout_discard: snapshot.layout_artifacts.stats.discard_count,
            paint_reuse: snapshot.paint_artifacts.stats.reuse_count,
            paint_recompute: snapshot.paint_artifacts.stats.recompute_count,
            paint_discard: snapshot.paint_artifacts.stats.discard_count,
            retained_identities: snapshot.retained_identities.len(),
            dirty_entries: snapshot.dirty_state.entries.len(),
        }
    }
}

struct FrameHarness {
    input_state: DocumentInputState,
    resources: ResourceManager,
}

impl FrameHarness {
    fn new() -> Self {
        Self {
            input_state: DocumentInputState::new(),
            resources: ResourceManager::new(),
        }
    }

    fn execute_and_record(
        &mut self,
        page: &mut PageState,
        pending_work: PendingRenderWork,
        viewport_width: f32,
    ) -> RenderFrameExecutionTrace {
        let prepared = prepare_page_frame(
            page,
            pending_work,
            &crate::input_state::DocumentInputState::default(),
        )
        .expect("frame preparation should succeed")
        .expect("document should produce a frame");
        let ctx = Context::default();
        let mut prepared = Some(prepared);
        let mut outcome = None;
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::new(0.0, 0.0),
                    Vec2::new(viewport_width, DEFAULT_VIEWPORT_HEIGHT),
                )),
                ..RawInput::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    outcome = Some(execute_prepared_page_frame(
                        ui,
                        prepared.take().expect("prepared frame should execute once"),
                        &mut self.input_state,
                        &self.resources,
                        #[cfg(feature = "conformance-observation")]
                        None,
                    ));
                });
            },
        );
        let mut outcome = outcome.expect("frame should execute");
        if let Some(result) = outcome.retained_layout_result.take() {
            page.record_layout_frame_result(result);
        }
        if let Some(result) = outcome.retained_paint_result.take() {
            page.record_paint_frame_result(result);
        }
        outcome.trace
    }
}

fn execute_initial_frame(page: &mut PageState) -> (FrameHarness, GuardCounters) {
    let mut harness = FrameHarness::new();
    harness.execute_and_record(page, PendingRenderWork::default(), DEFAULT_VIEWPORT_WIDTH);
    assert_clean_after_recorded_frame(page);
    let baseline = GuardCounters::from_page(page);
    assert!(baseline.style_recompute > 0);
    assert!(baseline.layout_recompute > 0);
    assert!(baseline.paint_recompute > 0);
    (harness, baseline)
}

fn assert_clean_after_recorded_frame(page: &PageState) {
    let snapshot = page.retained_render_state_debug_snapshot();
    assert!(
        snapshot.dirty_state.entries.is_empty(),
        "recorded frame should leave no retained dirty entries: {:?}",
        snapshot.dirty_state.entries
    );
    assert!(!snapshot.style_dirty);
    assert!(!snapshot.layout_dirty);
    assert!(!snapshot.paint_dirty);
    assert_eq!(
        snapshot.style_artifacts.state,
        RenderArtifactState::RetainedFresh
    );
    assert_eq!(
        snapshot.layout_artifacts.state,
        RenderArtifactState::RetainedFresh
    );
    assert_eq!(
        snapshot.paint_artifacts.state,
        RenderArtifactState::RetainedFresh
    );
}

fn empty_pending_work() -> PendingRenderWork {
    PendingRenderWork::default()
}

fn pending_work_for(entry_point: RenderInvalidationEntryPoint) -> PendingRenderWork {
    let mut pending = PendingRenderWork::default();
    pending.push(render_invalidation_request(entry_point));
    pending
}

fn baseline_page(html: &str) -> (PageState, FrameHarness, GuardCounters) {
    let mut page = page_with_dom(html);
    let (harness, baseline) = execute_initial_frame(&mut page);
    (page, harness, baseline)
}

#[test]
fn ac9_initial_render_records_retained_work_baseline() {
    let mut page = page_with_dom(
        "<!doctype html><html><head><style>p { color: red; }</style></head><body><p>Hello</p></body></html>",
    );
    let before = GuardCounters::from_page(&page);
    let (_harness, baseline) = execute_initial_frame(&mut page);

    assert!(baseline.style_recompute > before.style_recompute);
    assert!(baseline.layout_recompute > before.layout_recompute);
    assert!(baseline.paint_recompute > before.paint_recompute);
    assert_eq!(baseline.dirty_entries, 0);
    assert!(page.retained_render_state_debug_snapshot().has_dom);
    assert_eq!(baseline.style_reuse, before.style_reuse);
    assert_eq!(baseline.layout_reuse, before.layout_reuse);
    assert_eq!(baseline.paint_reuse, before.paint_reuse);
}

#[test]
fn ac9_noop_repeated_render_reuses_retained_artifacts_without_recompute_growth() {
    let (mut page, mut harness, baseline) = baseline_page(
        "<!doctype html><html><head><style>p { color: red; }</style></head><body><p>Hello</p></body></html>",
    );

    let trace = harness.execute_and_record(&mut page, empty_pending_work(), DEFAULT_VIEWPORT_WIDTH);
    assert_clean_after_recorded_frame(&page);
    let after = GuardCounters::from_page(&page);

    assert_eq!(after.style_recompute, baseline.style_recompute);
    assert_eq!(after.layout_recompute, baseline.layout_recompute);
    assert_eq!(after.paint_recompute, baseline.paint_recompute);
    assert!(after.style_reuse > baseline.style_reuse);
    assert!(after.layout_reuse > baseline.layout_reuse);
    assert!(after.paint_reuse > baseline.paint_reuse);
    assert_eq!(after.retained_identities, baseline.retained_identities);
    assert_eq!(after.dirty_entries, 0);
    assert_eq!(
        trace.layout.kind,
        RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts
    );
    assert_eq!(
        trace.paint.kind,
        RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts
    );
}

#[test]
fn ac9_repeated_viewport_resize_does_not_restyle_or_grow_retained_state() {
    let (mut page, mut harness, baseline) = baseline_page(
        "<!doctype html><html><head><style>p { display: block; width: 100px; color: red; }</style></head><body><p>Hello</p></body></html>",
    );
    let widths = [560.0, 700.0, 600.0, 680.0, 640.0];

    for width in widths {
        let trace = harness.execute_and_record(&mut page, empty_pending_work(), width);
        assert_clean_after_recorded_frame(&page);
        assert!(
            trace
                .triggered_entry_points
                .contains(&RenderInvalidationEntryPoint::ViewportChanged)
        );
    }

    let after = GuardCounters::from_page(&page);
    assert_eq!(
        after.style_recompute, baseline.style_recompute,
        "viewport-only frames must not restyle by default"
    );
    assert!(after.style_reuse >= baseline.style_reuse + widths.len() as u64);
    assert!(after.layout_recompute <= baseline.layout_recompute + widths.len() as u64);
    assert!(after.paint_recompute <= baseline.paint_recompute + widths.len() as u64);
    assert_eq!(after.retained_identities, baseline.retained_identities);
    assert_eq!(after.dirty_entries, 0);
}

#[test]
fn aq6_late_client_width_key_miss_rebuilds_both_artifacts() {
    let (mut page, mut harness, _) = baseline_page("<!doctype html><p>fixed style</p>");
    let facts = environment::RenderingEnvironment {
        viewport: environment::CssViewportSize::new(700.0, 480.0).unwrap(),
        dpr: environment::DevicePixelRatio::new(1.0).unwrap(),
        target: environment::RenderingTarget::Screen,
        color_bits: None,
    };
    let mut pending = PendingRenderWork::default();
    pending.push(page.update_environment(facts).unwrap().unwrap());
    harness.execute_and_record(&mut page, pending, 640.0);
    page.finish_environment_work();
    let before = page.retained_render_state_debug_snapshot();
    assert_eq!(page.update_environment(facts), Ok(None));
    let plan = page.derive_render_work_plan(&PendingRenderWork::default());
    assert_eq!(plan.relayout_execution, RelayoutExecution::ReuseRetained);
    assert_eq!(plan.repaint_execution, RepaintExecution::ReuseRetained);

    // Stay inside GFX's repaint threshold while changing the completed key.
    let trace = harness.execute_and_record(&mut page, PendingRenderWork::default(), 640.375);
    let after = page.retained_render_state_debug_snapshot();
    let execution = trace.environment.unwrap();
    assert_eq!(
        trace.repaint_execution.scope,
        RepaintExecutionScope::Document
    );
    assert_eq!(execution.style, RetainedStyleArtifactAction::Reused);
    assert_eq!(
        execution.layout,
        Some(layout::RetainedLayoutFrameAction::ConservativeFallback(
            layout::RetainedLayoutFallbackReason::KeyMismatch,
        ))
    );
    assert_eq!(execution.paint, Some(RetainedPaintFrameAction::Recomputed));
    assert_ne!(before.layout_artifacts.key, after.layout_artifacts.key);
    assert_eq!(
        after.paint_artifacts.key.unwrap().layout_key,
        after.layout_artifacts.key.unwrap()
    );
    assert_eq!(before.environment, after.environment);
}

#[test]
fn af4d_text_content_update_performs_one_conservative_full_restyle_and_render_update() {
    let (mut page, mut harness, baseline) = baseline_page(
        "<!doctype html><html><head><style>p { display: block; width: 100px; color: red; }</style></head><body><p>Hello</p></body></html>",
    );

    replace_first_text(
        page.dom
            .as_deref_mut()
            .expect("page DOM should exist for mutation"),
        "Hello",
        "Hello with more text",
    );
    page.mark_dom_changed_for_tests(DomMutationFacts::text_changed_for_tests(Vec::new()));

    harness.execute_and_record(&mut page, empty_pending_work(), DEFAULT_VIEWPORT_WIDTH);
    assert_clean_after_recorded_frame(&page);
    let after = GuardCounters::from_page(&page);

    assert_eq!(after.style_recompute, baseline.style_recompute + 1);
    assert_eq!(after.style_discard, baseline.style_discard + 1);
    assert_eq!(after.style_reuse, baseline.style_reuse);
    assert!(after.layout_recompute > baseline.layout_recompute);
    assert!(after.paint_recompute > baseline.paint_recompute);
    assert_eq!(after.retained_identities, baseline.retained_identities);
    assert_eq!(after.dirty_entries, 0);
}

#[test]
fn ac9_paint_only_style_update_reuses_layout_and_recomputes_paint() {
    let (mut page, mut harness, baseline) = baseline_page(
        "<!doctype html><html><head><style>.paint { background-color: red; }</style></head><body><p style=\"display: block; width: 100px;\">Hello</p></body></html>",
    );

    let dirty_id = {
        let dom = page.dom.as_deref_mut().expect("page DOM should exist");
        set_first_element_attr(dom, "p", "class", Some("paint".to_string()))
    };
    page.mark_dom_changed_for_tests(DomMutationFacts::attribute_transition_for_tests(
        dirty_id,
        html::ElementNamespace::Html,
        vec![html::internal::unqualified_attribute(
            "style",
            "display: block; width: 100px;",
        )],
        vec![
            html::internal::unqualified_attribute("style", "display: block; width: 100px;"),
            html::internal::unqualified_attribute("class", "paint"),
        ],
    ));

    harness.execute_and_record(&mut page, empty_pending_work(), DEFAULT_VIEWPORT_WIDTH);
    assert_clean_after_recorded_frame(&page);
    let after = GuardCounters::from_page(&page);

    assert!(after.style_recompute > baseline.style_recompute);
    assert_eq!(
        after.layout_recompute, baseline.layout_recompute,
        "CSS-owned paint-only impact classification should allow retained layout reuse"
    );
    assert!(after.layout_reuse > baseline.layout_reuse);
    assert!(after.paint_recompute > baseline.paint_recompute);
    assert_eq!(after.retained_identities, baseline.retained_identities);
    assert_eq!(after.dirty_entries, 0);
}

#[test]
fn ac9_layout_affecting_style_update_recomputes_layout_and_paint() {
    let (mut page, mut harness, baseline) = baseline_page(
        "<!doctype html><html><body><p style=\"display: block; width: 100px;\">Hello</p></body></html>",
    );

    let dirty_id = {
        let dom = page.dom.as_deref_mut().expect("page DOM should exist");
        set_first_element_attr(
            dom,
            "p",
            "style",
            Some("display: block; width: 180px;".to_string()),
        )
    };
    page.mark_dom_changed_for_tests(DomMutationFacts::attributes_changed_for_tests(vec![
        dirty_id,
    ]));

    harness.execute_and_record(&mut page, empty_pending_work(), DEFAULT_VIEWPORT_WIDTH);
    assert_clean_after_recorded_frame(&page);
    let after = GuardCounters::from_page(&page);

    assert!(after.style_recompute > baseline.style_recompute);
    assert!(after.layout_recompute > baseline.layout_recompute);
    assert!(after.paint_recompute > baseline.paint_recompute);
    assert_eq!(after.retained_identities, baseline.retained_identities);
    assert_eq!(after.dirty_entries, 0);
}

#[test]
fn ac9_stylesheet_update_recomputes_style_with_bounded_downstream_work() {
    let initial_css = "p { display: block; width: 100px; color: red; }";
    let (mut page, mut harness, baseline) = baseline_page(&format!(
        "<!doctype html><html><head><style>{initial_css}</style></head><body><p>Hello</p></body></html>"
    ));

    replace_first_text(
        page.dom
            .as_deref_mut()
            .expect("page DOM should exist for mutation"),
        initial_css,
        "p { display: block; width: 140px; color: blue; }",
    );
    page.mark_dom_changed_for_tests(DomMutationFacts::text_changed_for_tests(Vec::new()));
    let reconcile = page.reconcile_document_stylesheets();
    assert!(reconcile.render_invalidation.is_some());

    harness.execute_and_record(
        &mut page,
        pending_work_for(RenderInvalidationEntryPoint::StylesheetSetChanged),
        DEFAULT_VIEWPORT_WIDTH,
    );
    assert_clean_after_recorded_frame(&page);
    let after = GuardCounters::from_page(&page);

    assert!(after.style_recompute > baseline.style_recompute);
    assert!(after.layout_recompute > baseline.layout_recompute);
    assert!(after.paint_recompute > baseline.paint_recompute);
    assert!(after.style_discard >= baseline.style_discard);
    assert!(after.layout_discard >= baseline.layout_discard);
    assert!(after.paint_discard >= baseline.paint_discard);
    assert_eq!(after.retained_identities, baseline.retained_identities);
    assert_eq!(after.dirty_entries, 0);
}

#[test]
fn ac9_representative_page_repeated_text_updates_have_bounded_resource_growth() {
    let (mut page, mut harness, baseline) = baseline_page(&representative_page_fixture());
    let mut from = "Open invoices: 14";
    let mut to = "Open invoices: 15";
    let updates = 8;

    for _ in 0..updates {
        replace_first_text(
            page.dom
                .as_deref_mut()
                .expect("page DOM should exist for mutation"),
            from,
            to,
        );
        page.mark_dom_changed_for_tests(DomMutationFacts::text_changed_for_tests(Vec::new()));
        harness.execute_and_record(&mut page, empty_pending_work(), DEFAULT_VIEWPORT_WIDTH);
        assert_clean_after_recorded_frame(&page);
        std::mem::swap(&mut from, &mut to);
    }

    let after = GuardCounters::from_page(&page);
    assert_eq!(
        after.style_recompute,
        baseline.style_recompute + updates,
        "each published text change should perform one conservative AF4d full restyle"
    );
    assert_eq!(after.style_discard, baseline.style_discard + updates);
    assert_eq!(after.style_reuse, baseline.style_reuse);
    assert!(after.layout_recompute <= baseline.layout_recompute + updates);
    assert!(after.paint_recompute <= baseline.paint_recompute + updates);
    assert_eq!(after.retained_identities, baseline.retained_identities);
    assert_eq!(after.dirty_entries, 0);
}

fn representative_page_fixture() -> String {
    let cards = (0..12)
        .map(|index| {
            let status = if index % 3 == 0 {
                "warning"
            } else if index % 3 == 1 {
                "good"
            } else {
                "neutral"
            };
            format!(
                "<section class=\"card {status}\"><h2>Account {index}</h2><p>Open invoices: 14</p><p class=\"note\">Updated today</p></section>"
            )
        })
        .collect::<String>();

    format!(
        concat!(
            "<!doctype html><html><head><style>",
            "body {{ display: block; color: black; }}",
            ".dashboard {{ display: block; width: 480px; }}",
            ".card {{ display: block; width: 220px; background-color: white; color: black; }}",
            ".warning {{ background-color: red; }}",
            ".good {{ background-color: green; }}",
            ".neutral {{ background-color: blue; }}",
            ".note {{ color: gray; }}",
            "</style></head><body><main class=\"dashboard\">",
            "{cards}",
            "</main></body></html>"
        ),
        cards = cards
    )
}

#[test]
fn an10_placement_changes_rebuild_retained_geometry_and_paint_then_allow_reuse() {
    use gfx::paint::{PaintNode, PaintPrimitive, StackingOrderSlot};
    use layout::Rectangle;

    fn find_node(node: &PaintNode, id: html::internal::Id) -> Option<&PaintNode> {
        if node.source().node_id == id && !node.source().anonymous {
            return Some(node);
        }
        node.children()
            .iter()
            .find_map(|child| find_node(child, id))
    }

    let float_style = "float: left; width: 40px; height: 60px; background-color: red;";
    let article_style = "position: static; left: 45px; top: 10px; z-index: 0; width: 100px; height: 20px; background-color: blue;";
    let clear_style = "clear: none; width: 80px; height: 10px; background-color: green;";
    let mut page = page_with_identified_dom(&format!(
        "<!doctype html><body style='margin: 0'><main style='position: relative; width: 200px'>
        <aside style='{float_style}'></aside><article style='{article_style}'>words</article><footer style='{clear_style}'></footer>
        <nav style='position: absolute; left: 45px; top: 10px; z-index: 1; width: 20px; height: 20px; background-color: yellow'></nav></main>"
    ));

    let (mut harness, baseline) = execute_initial_frame(&mut page);
    let text_at = |paint: &gfx::paint::PaintArtifact, x| {
        let snapshot = paint.to_debug_snapshot();
        assert!(
            snapshot.lines().any(
                |line| line.contains(&format!("primitive text rect=x={x:.2} "))
                    && line.ends_with("text=\"words\"")
            ),
            "{snapshot}"
        );
    };
    text_at(page.retained_paint_artifact().unwrap(), 44.0);

    let floated_right = float_style.replace("left", "right");
    let cleared = clear_style.replace("none", "both");
    let absolute = article_style.replace("static", "absolute");
    let shifted = absolute.replace("45px", "52px");
    let raised = shifted.replace("z-index: 0", "z-index: 2");
    let with_breaks = format!("{cleared} break-before: page; break-inside: avoid-page;");
    let cases = [
        (
            "aside",
            float_style,
            floated_right.as_str(),
            [160.0, 0.0, 40.0, 60.0],
        ),
        (
            "footer",
            clear_style,
            cleared.as_str(),
            [0.0, 60.0, 80.0, 10.0],
        ),
        (
            "article",
            article_style,
            absolute.as_str(),
            [45.0, 10.0, 100.0, 20.0],
        ),
        (
            "article",
            absolute.as_str(),
            shifted.as_str(),
            [52.0, 10.0, 100.0, 20.0],
        ),
        (
            "article",
            shifted.as_str(),
            raised.as_str(),
            [52.0, 10.0, 100.0, 20.0],
        ),
        (
            "footer",
            cleared.as_str(),
            with_breaks.as_str(),
            [0.0, 60.0, 80.0, 10.0],
        ),
    ];

    let mut previous = baseline;
    let mut before_stacking_change = None;
    for (element, from, to, [x, y, width, height]) in cases {
        let expected = Rectangle {
            x,
            y,
            width,
            height,
        };
        let id = set_first_element_attr(
            page.dom.as_deref_mut().unwrap(),
            element,
            "style",
            Some(to.to_owned()),
        );
        page.mark_dom_changed_for_tests(DomMutationFacts::attribute_transition_for_tests(
            id,
            html::ElementNamespace::Html,
            vec![html::internal::unqualified_attribute("style", from)],
            vec![html::internal::unqualified_attribute("style", to)],
        ));

        let plan = prepare_page_frame(
            &mut page,
            empty_pending_work(),
            &crate::input_state::DocumentInputState::default(),
        )
        .unwrap()
        .unwrap()
        .work_plan;
        let work = plan.to_debug_snapshot();
        assert!(
            work.lines()
                .any(|line| line == "relayout-execution: strategy=full-document"),
            "{to}\n{work}"
        );
        assert!(
            work.lines()
                .any(|line| line == "repaint-execution: strategy=full-document"),
            "{to}\n{work}"
        );
        harness.execute_and_record(&mut page, empty_pending_work(), DEFAULT_VIEWPORT_WIDTH);
        assert_clean_after_recorded_frame(&page);
        let after = GuardCounters::from_page(&page);
        assert_eq!(
            after.layout_recompute,
            previous.layout_recompute + 1,
            "{to}"
        );
        assert_eq!(after.paint_recompute, previous.paint_recompute + 1, "{to}");
        previous = after;

        let painted = page.retained_paint_artifact().unwrap();
        let node = find_node(painted.tree().root(), id).unwrap();
        assert!(
            node.primitives().iter().any(|primitive| {
                matches!(primitive, PaintPrimitive::Background(bg) if bg.rect == expected)
            }),
            "{to}\n{}",
            painted.to_debug_snapshot()
        );

        if to == floated_right {
            text_at(painted, 4.0);
        }

        if to == shifted || to == raised {
            let contexts = painted.stacking_contexts();
            let ordered: Vec<_> = contexts
                .ordered_slots(contexts.root_id())
                .into_iter()
                .filter_map(|slot| {
                    let StackingOrderSlot::ChildContext(child) = slot else {
                        return None;
                    };
                    Some(
                        contexts
                            .context(child)
                            .unwrap()
                            .source()
                            .paint_source()
                            .node_id,
                    )
                })
                .collect();
            assert_eq!(ordered.len(), 2);
            if to == shifted {
                assert_eq!(ordered[0], id);
                before_stacking_change = Some(ordered);
            } else {
                assert_eq!(ordered[1], id);
                assert_eq!(Some(vec![ordered[1], ordered[0]]), before_stacking_change);
            }
        }

        let retained = page.retained_layout_artifact().unwrap().clone();
        let styles = style_output_for_test(&mut page);
        let layout = retained.materialize(styles.root()).unwrap();
        let node = find_layout_box_by_id(layout.root(), id).unwrap();
        let fragments = layout.fragments(&TestMeasurer);
        let fragment = fragments
            .box_fragments
            .iter()
            .find(|f| f.source == node.box_id())
            .unwrap();
        assert_eq!(fragment.geometry.border_rect, expected, "{to}");
        if to == with_breaks {
            let controls = fragment.break_controls.unwrap();
            assert_eq!(controls.before, css::BreakBetween::Page);
            assert_eq!(controls.inside, css::BreakInside::AvoidPage);
        }
    }

    let trace = harness.execute_and_record(&mut page, empty_pending_work(), DEFAULT_VIEWPORT_WIDTH);
    assert_eq!(
        trace.layout.kind,
        RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts
    );
    assert_eq!(
        trace.paint.kind,
        RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts
    );
    let state = page.retained_render_state_debug_snapshot();
    assert_eq!(
        state.layout_artifacts.last_action,
        RetainedLayoutArtifactAction::Reused
    );
    assert_eq!(
        state.paint_artifacts.last_action,
        RetainedPaintArtifactAction::Reused
    );
    assert_clean_after_recorded_frame(&page);
}

#[test]
fn ao2_advanced_layout_inputs_invalidate_retained_rendering_by_css_impact() {
    let old_style = "display: grid; column-rule: 1px solid red;";
    let html = format!("<!doctype html><div style='{old_style}'>Hello</div>");

    for (new_style, relayout) in [
        (
            "display: grid; grid-template-columns: minmax(20px, 1fr); column-rule: 1px solid red;",
            true,
        ),
        ("display: grid; column-rule: 1px solid blue;", false),
    ] {
        let (mut page, mut harness, baseline) = baseline_page(&html);
        let dirty_id = set_first_element_attr(
            page.dom.as_deref_mut().expect("page DOM should exist"),
            "div",
            "style",
            Some(new_style.to_string()),
        );
        page.mark_dom_changed_for_tests(DomMutationFacts::attribute_transition_for_tests(
            dirty_id,
            html::ElementNamespace::Html,
            vec![html::internal::unqualified_attribute("style", old_style)],
            vec![html::internal::unqualified_attribute("style", new_style)],
        ));

        harness.execute_and_record(&mut page, empty_pending_work(), DEFAULT_VIEWPORT_WIDTH);
        assert_clean_after_recorded_frame(&page);
        let after = GuardCounters::from_page(&page);
        assert!(after.style_recompute > baseline.style_recompute);
        assert_eq!(
            after.layout_recompute > baseline.layout_recompute,
            relayout,
            "{new_style}"
        );
        assert_eq!(
            after.layout_reuse > baseline.layout_reuse,
            !relayout,
            "{new_style}"
        );
        assert!(after.paint_recompute > baseline.paint_recompute);
    }
}
