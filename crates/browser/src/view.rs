use crate::input_state::DocumentInputState;
use crate::page::PageState;
use crate::rendering::environment::{
    CssViewportSize, DevicePixelRatio, EnvironmentUpdateError, RenderingEnvironment,
    RenderingTarget,
};
use crate::rendering::{
    OrchestratedFrameOutcome, PendingRenderWork, execute_prepared_page_frame, prepare_page_frame,
};
use crate::resources::ResourceManager;
use crate::tab::PageFrameStatus;
use egui::{
    Align2, Area, CentralPanel, Color32, Context, CornerRadius, Frame, Id, Margin, Order, RichText,
    Stroke, vec2,
};
pub use gfx::input::PageAction;

pub(crate) struct ViewContentOutcome {
    pub(crate) status: PageFrameStatus,
    pub(crate) action: Option<PageAction>,
    pub(crate) followup_render_request: Option<crate::rendering::RenderInvalidationRequest>,
    pub(crate) trace: Option<crate::rendering::RenderFrameExecutionTrace>,
}

impl ViewContentOutcome {
    pub(crate) fn incomplete() -> Self {
        Self {
            status: PageFrameStatus::FollowupRequired,
            action: None,
            followup_render_request: None,
            trace: None,
        }
    }
}

fn screen_environment(
    rect: egui::Rect,
    scale: f32,
) -> Result<RenderingEnvironment, EnvironmentUpdateError> {
    let size = rect.size();
    if !rect.is_finite() || !size.is_finite() {
        return Err(EnvironmentUpdateError::InvalidDimension);
    }
    // Match the marginless central frame when earlier panels consumed all space.
    Ok(RenderingEnvironment {
        viewport: CssViewportSize::new(size.x.max(0.0), size.y.max(0.0))?,
        dpr: DevicePixelRatio::new(scale)?,
        target: RenderingTarget::Screen,
        color_bits: None,
    })
}

/// Sample the outer document region after chrome and before the scroll area.
pub(crate) fn prepare_screen_environment(
    ctx: &Context,
    page: &mut PageState,
    pending_work: &mut PendingRenderWork,
) -> Result<bool, EnvironmentUpdateError> {
    if page.dom.is_none() {
        return Ok(false);
    }
    let previous = page.environment_generation();
    let facts = screen_environment(ctx.available_rect(), ctx.pixels_per_point())?;
    let atlas_width = ctx.fonts(|fonts| fonts.font_image_size()[0]);
    if let Some(request) = page.update_frame_environment(facts, atlas_width)? {
        pending_work.push(request);
    }
    Ok(previous != page.environment_generation())
}

// The feature adds only a call-local sink to the existing seven-argument
// production entry; a second rendering path or persistent cache is unnecessary.
#[cfg_attr(
    feature = "conformance-observation",
    expect(clippy::too_many_arguments)
)]
pub(crate) fn content(
    ctx: &Context,
    page: &mut PageState,
    input_state: &mut DocumentInputState,
    resources: &ResourceManager,
    status: Option<&String>,
    loading: bool,
    pending_work: &mut PendingRenderWork,
    #[cfg(feature = "conformance-observation")] observation: Option<
        &mut Option<crate::tab::observation::FrameDraft>,
    >,
) -> Result<ViewContentOutcome, css::ComputedStyleResolutionError> {
    #[cfg(feature = "conformance-observation")]
    let mut observation = observation;
    #[cfg(feature = "conformance-observation")]
    if let Some(slot) = observation.as_mut() {
        **slot = None;
    }
    if page.dom.is_none() {
        *pending_work = PendingRenderWork::default();
        let visuals = ctx.style().visuals.clone();
        CentralPanel::default()
            .frame(Frame::default().fill(visuals.panel_fill))
            .show(ctx, |ui| {
                if loading {
                    ui.label("⏳ Loading…");
                }
                if let Some(s) = status {
                    ui.label(s);
                }
            });
        return Ok(ViewContentOutcome {
            status: PageFrameStatus::NoDocument,
            action: None,
            followup_render_request: None,
            trace: None,
        });
    }

    // Requests are deduplicated over a finite set. Keep them through fallible
    // preparation and consume them only after recording both retained results.
    let prepared_frame = match prepare_page_frame(page, pending_work.clone(), input_state) {
        Ok(Some(prepared_frame)) => prepared_frame,
        Ok(None) => {
            *pending_work = PendingRenderWork::default();
            show_status_overlay(ctx, loading, status.map(|status| status.as_str()));
            return Ok(ViewContentOutcome {
                status: PageFrameStatus::NoDocument,
                action: None,
                followup_render_request: None,
                trace: None,
            });
        }
        Err(error) => {
            let visuals = ctx.style().visuals.clone();
            CentralPanel::default()
                .frame(Frame::default().fill(visuals.panel_fill))
                .show(ctx, |ui| {
                    ui.label(format!("Style computation failed: {error}"));
                });
            show_status_overlay(ctx, loading, status.map(|status| status.as_str()));
            return Err(error);
        }
    };
    let base_fill = if let Some((r, g, b, a)) = prepared_frame.page_background {
        Color32::from_rgba_unmultiplied(r, g, b, a)
    } else {
        Color32::WHITE
    };
    let frame_outcome = CentralPanel::default()
        .frame(Frame::default().fill(base_fill))
        .show(ctx, |ui| {
            execute_prepared_page_frame(
                ui,
                prepared_frame,
                input_state,
                resources,
                #[cfg(feature = "conformance-observation")]
                observation.as_deref_mut(),
            )
        })
        .inner;
    let native_state_changed = frame_outcome.native_state_changed;
    let result = record_frame(page, pending_work, frame_outcome);
    if native_state_changed {
        page.invalidate_native_style();
    }
    #[cfg(feature = "conformance-observation")]
    if result.trace.is_none()
        && let Some(slot) = observation
    {
        *slot = None;
    }
    show_status_overlay(ctx, loading, status.map(|status| status.as_str()));
    Ok(result)
}

fn record_frame(
    page: &mut PageState,
    pending_work: &mut PendingRenderWork,
    frame_outcome: OrchestratedFrameOutcome,
) -> ViewContentOutcome {
    let OrchestratedFrameOutcome {
        environment_generation,
        action,
        followup_render_request,
        native_state_changed: _,
        trace,
        retained_layout_result,
        retained_paint_result,
    } = frame_outcome;
    let (Some(layout), Some(paint)) = (retained_layout_result, retained_paint_result) else {
        return ViewContentOutcome::incomplete();
    };
    if environment_generation != page.environment_generation()
        || layout.key != layout.artifact.key()
        || paint.key != page.retained_paint_key_seed().for_layout_key(layout.key)
        || layout.key
            != page.retained_layout_key_seed().for_fragmentation(
                layout.artifact.initial_containing_block(),
                page.layout_fragmentation(),
            )
    {
        return ViewContentOutcome::incomplete();
    }
    page.record_layout_frame_result(layout);
    page.record_paint_frame_result(paint);
    page.finish_environment_work();
    *pending_work = PendingRenderWork::default();
    ViewContentOutcome {
        status: if action.is_some() || followup_render_request.is_some() {
            PageFrameStatus::FollowupRequired
        } else {
            PageFrameStatus::Rendered
        },
        action,
        followup_render_request,
        trace: Some(trace),
    }
}

fn show_status_overlay(ctx: &Context, loading: bool, status: Option<&str>) {
    let lines = overlay_lines(loading, status);
    if lines.is_empty() {
        return;
    }

    Area::new(Id::new("page_status_overlay"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_TOP, vec2(-16.0, 16.0))
        .interactable(false)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_black_alpha(208))
                .stroke(Stroke::new(1.0, Color32::from_white_alpha(40)))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_max_width(420.0);
                    for (idx, line) in lines.iter().enumerate() {
                        let text = if idx == 0 && loading {
                            RichText::new(line).strong().color(Color32::WHITE)
                        } else {
                            RichText::new(line).color(Color32::WHITE)
                        };
                        ui.label(text);
                    }
                });
        });
}

fn overlay_lines(loading: bool, status: Option<&str>) -> Vec<String> {
    let mut lines = Vec::new();
    if loading {
        lines.push("Loading…".to_string());
    }
    if let Some(status) = status {
        lines.push(status.to_string());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rendering::environment::{PageContext, PageMargins};

    #[test]
    fn aq2_screen_preserves_zero_and_rejects_invalid_measurements() {
        use egui::{Pos2, Rect, pos2};
        let consumed = Rect::from_min_max(pos2(0.0, 100.0), pos2(20.0, 90.0));
        assert_eq!(
            screen_environment(consumed, 1.0).unwrap().viewport.height(),
            0.0
        );
        for invalid in [
            Rect::from_min_max(Pos2::ZERO, pos2(f32::NAN, 1.0)),
            Rect::from_min_max(pos2(-f32::MAX, 0.0), pos2(f32::MAX, 1.0)),
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, f32::NEG_INFINITY)),
        ] {
            assert_eq!(
                screen_environment(invalid, 1.0),
                Err(EnvironmentUpdateError::InvalidDimension)
            );
        }
        assert_eq!(
            screen_environment(consumed, 0.0),
            Err(EnvironmentUpdateError::InvalidDevicePixelRatio)
        );
    }

    fn page_for_frame(source: &str) -> PageState {
        let mut page = PageState::new();
        page.start_nav("https://example.com/index.html");
        let mut parsed = html::parse_document(source, html::HtmlParseOptions::default()).unwrap();
        html::internal::assign_missing_full_model_ids_for_test(&mut parsed.document);
        page.document_mode = Some(parsed.document_mode);
        let _ = page.replace_dom(
            Box::new(parsed.document),
            crate::page::DomMutationFacts::document_replaced_for_tests(),
        );
        assert!(page.reconcile_document_stylesheets().fetches.is_empty());
        page
    }

    fn execute_supplied_frame(
        ctx: &Context,
        page: &mut PageState,
        pending: &PendingRenderWork,
        input: &mut DocumentInputState,
        inspect: impl FnOnce(&css::StylePhaseOutput<'_>, &crate::rendering::RenderWorkPlan),
    ) -> OrchestratedFrameOutcome {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(640.0, 480.0),
            )),
            ..Default::default()
        });
        let prepared = prepare_page_frame(page, pending.clone(), input)
            .unwrap()
            .unwrap();
        inspect(&prepared.style_output, &prepared.work_plan);
        let outcome = CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                execute_prepared_page_frame(
                    ui,
                    prepared,
                    input,
                    &ResourceManager::new(),
                    #[cfg(feature = "conformance-observation")]
                    None,
                )
            })
            .inner;
        assert!(!ctx.end_pass().platform_output.requested_discard());
        outcome
    }

    fn block<'a, 'dom>(node: &'a css::StyledNode<'dom>) -> Option<&'a css::StyledNode<'dom>> {
        if node.node.attr("id") == Some("sample") {
            Some(node)
        } else {
            node.children.iter().find_map(block)
        }
    }

    fn box_width(node: layout::RetainedBoxView<'_>, owner: html::internal::Id) -> Option<f32> {
        if node.direct_node_id() == Some(owner) {
            node.border_box().map(|rect| rect.width)
        } else {
            node.children().find_map(|child| box_width(child, owner))
        }
    }

    fn background(
        node: &gfx::paint::PaintNode,
        owner: html::internal::Id,
    ) -> Option<gfx::paint::PaintBackground> {
        node.primitives()
            .iter()
            .find_map(|primitive| {
                if let gfx::paint::PaintPrimitive::Background(value) = primitive
                    && value.source.node_id == owner
                {
                    Some(*value)
                } else {
                    None
                }
            })
            .or_else(|| {
                node.children()
                    .iter()
                    .find_map(|child| background(child, owner))
            })
    }

    #[test]
    fn an7_authored_float_updates_and_reuses_retained_frame_geometry() {
        let mut page = page_for_frame(concat!(
            "<!doctype html><style>",
            "body {margin:0} main {width:100px}",
            "#sample {float:right;width:40px;height:24px;background-color:red}",
            "@media (max-width:500px) {#sample {float:left}}",
            "</style><main><span id=sample></span>one two</main>",
        ));
        let ctx = Context::default();
        let mut pending = PendingRenderWork::default();
        let mut input = DocumentInputState::new();

        for (width, side, expected_x, reuse) in [
            (640.0, css::Float::Right, 60.0, false),
            (400.0, css::Float::Left, 0.0, false),
            (400.0, css::Float::Left, 0.0, true),
        ] {
            let facts = RenderingEnvironment {
                viewport: CssViewportSize::new(width, 480.0).unwrap(),
                dpr: DevicePixelRatio::new(1.0).unwrap(),
                target: RenderingTarget::Screen,
                color_bits: None,
            };
            if let Some(request) = page.update_environment(facts).unwrap() {
                pending.push(request);
            }
            let mut owner = None;
            let outcome =
                execute_supplied_frame(&ctx, &mut page, &pending, &mut input, |style, _| {
                    let sample = block(style.root()).unwrap();
                    owner = Some(sample.node_id);
                    assert_eq!(sample.style.float(), side);
                });
            let paint = outcome.retained_paint_result.as_ref().unwrap();
            let rect = background(paint.artifact.tree().root(), owner.unwrap())
                .unwrap()
                .rect;
            assert_eq!(
                (rect.x, rect.y, rect.width, rect.height),
                (expected_x, 0.0, 40.0, 24.0)
            );
            let layout = outcome.retained_layout_result.as_ref().unwrap();
            assert_eq!(
                layout.action == layout::RetainedLayoutFrameAction::Reused,
                reuse
            );
            assert_eq!(
                paint.action == crate::rendering::RetainedPaintFrameAction::Reused,
                reuse
            );
            assert_eq!(
                record_frame(&mut page, &mut pending, outcome).status,
                PageFrameStatus::Rendered
            );
        }
    }

    #[test]
    fn an8_authored_clear_updates_and_reuses_retained_paint_geometry() {
        let mut page = page_for_frame(concat!(
            "<!doctype html><style>",
            "body {margin:0} main {width:100px}",
            "aside {float:left;width:40px;height:24px;margin-bottom:6px}",
            "#sample {clear:none;width:80px;height:12px;background-color:red}",
            "@media (max-width:500px) {#sample {clear:left}}",
            "</style><main><aside></aside><div id=sample></div></main>",
        ));
        let ctx = Context::default();
        let mut pending = PendingRenderWork::default();
        let mut input = DocumentInputState::new();
        for (width, clear, y, reused) in [
            (640.0, css::Clear::None, 0.0, false),
            (400.0, css::Clear::Left, 30.0, false),
            (400.0, css::Clear::Left, 30.0, true),
        ] {
            let facts = RenderingEnvironment {
                viewport: CssViewportSize::new(width, 480.0).unwrap(),
                dpr: DevicePixelRatio::new(1.0).unwrap(),
                target: RenderingTarget::Screen,
                color_bits: None,
            };
            if let Some(request) = page.update_environment(facts).unwrap() {
                pending.push(request);
            }
            let mut owner = None;
            let outcome =
                execute_supplied_frame(&ctx, &mut page, &pending, &mut input, |style, _| {
                    let sample = block(style.root()).unwrap();
                    owner = Some(sample.node_id);
                    assert_eq!(sample.style.clear(), clear);
                });
            let layout = outcome.retained_layout_result.as_ref().unwrap();
            let paint = outcome.retained_paint_result.as_ref().unwrap();
            let rect = background(paint.artifact.tree().root(), owner.unwrap())
                .unwrap()
                .rect;
            assert_eq!(
                (rect.x, rect.y, rect.width, rect.height),
                (0.0, y, 80.0, 12.0)
            );
            assert_eq!(
                layout.action == layout::RetainedLayoutFrameAction::Reused,
                reused
            );
            assert_eq!(
                paint.action == crate::rendering::RetainedPaintFrameAction::Reused,
                reused
            );
            assert_eq!(
                record_frame(&mut page, &mut pending, outcome).status,
                PageFrameStatus::Rendered
            );
        }
    }

    #[test]
    fn aq6_supplied_print_facts_change_retained_geometry_and_paint() {
        use crate::rendering::{RelayoutExecution, RepaintExecution, RetainedStyleArtifactAction};

        let mut page = page_for_frame(concat!(
            "<!doctype html><style>#sample{display:block;width:40px;width:10vw;height:20px;background-color:red}",
            "@media print{#sample{width:80px;width:20vw;background-color:blue}}",
            "@media print and (orientation:landscape){#sample{width:120px;background-color:green}}",
            "</style><div id=sample></div>",
        ));
        let viewport = CssViewportSize::new(640.0, 480.0).unwrap();
        let ctx = Context::default();
        let mut pending = PendingRenderWork::default();
        let mut input = DocumentInputState::new();
        let targets = [
            (RenderingTarget::Screen, 64.0, (255, 0, 0, 255)),
            (
                RenderingTarget::Print {
                    page: PageContext::default(),
                },
                80.0,
                (0, 0, 255, 255),
            ),
            (
                RenderingTarget::Print {
                    page: PageContext::new(Some(CssViewportSize::new(500.0, 750.0).unwrap()), None),
                },
                80.0,
                (0, 0, 255, 255),
            ),
            (
                RenderingTarget::Print {
                    page: PageContext::new(Some(CssViewportSize::new(750.0, 500.0).unwrap()), None),
                },
                120.0,
                (0, 128, 0, 255),
            ),
            (RenderingTarget::Screen, 64.0, (255, 0, 0, 255)),
        ];
        for (i, (target, width, color)) in targets.into_iter().enumerate() {
            for repeat in [false, true] {
                let facts = RenderingEnvironment {
                    viewport,
                    dpr: DevicePixelRatio::new(1.0).unwrap(),
                    target,
                    color_bits: None,
                };
                if let Some(request) = page.update_environment(facts).unwrap() {
                    pending.push(request);
                }
                let mut owner = None;
                let outcome =
                    execute_supplied_frame(&ctx, &mut page, &pending, &mut input, |style, plan| {
                        let sample = block(style.root()).unwrap();
                        owner = Some(sample.node_id);
                        assert_eq!(
                            sample.style.width(),
                            Some(css::LengthPercentage::Length(css::Length::Px(width)))
                        );
                        assert_eq!(sample.style.background_color(), color);
                        if repeat {
                            assert_eq!(plan.relayout_execution, RelayoutExecution::ReuseRetained);
                            assert_eq!(plan.repaint_execution, RepaintExecution::ReuseRetained);
                        } else if i > 0 {
                            assert!(plan.environment.unwrap().style_requested);
                            assert_eq!(plan.relayout_execution, RelayoutExecution::FullDocument);
                            assert_eq!(plan.repaint_execution, RepaintExecution::FullDocument);
                        }
                    });
                let owner = owner.unwrap();
                let layout = outcome.retained_layout_result.as_ref().unwrap();
                let paint = outcome.retained_paint_result.as_ref().unwrap();
                let expected_width = facts.media_size().unwrap_or(viewport).width();
                assert_eq!(layout.artifact.source_viewport_width(), expected_width);
                assert_eq!(box_width(layout.artifact.root(), owner), Some(width));
                let painted = background(paint.artifact.tree().root(), owner).unwrap();
                assert_eq!(painted.color, gfx::paint::PaintColor::from_rgba(color));
                assert_eq!(painted.rect.width, width);
                assert_eq!(paint.key.layout_key, layout.key);
                let result = record_frame(&mut page, &mut pending, outcome);
                assert_eq!(result.status, PageFrameStatus::Rendered);
                let execution = result.trace.unwrap().environment.unwrap();
                assert_eq!(
                    execution.style == RetainedStyleArtifactAction::Reused,
                    repeat
                );
                assert_eq!(
                    execution.layout == Some(layout::RetainedLayoutFrameAction::Reused),
                    repeat
                );
                assert_eq!(
                    execution.paint == Some(crate::rendering::RetainedPaintFrameAction::Reused),
                    repeat
                );
                assert!(pending.is_empty());
            }
        }
    }

    #[test]
    fn aq10_print_page_fixture_tracks_supplied_context() {
        use crate::rendering::{RelayoutExecution, RepaintExecution, RetainedStyleArtifactAction};
        use css::model::{Rule, serialize_rule_for_snapshot};
        use std::fmt::Write as _;

        let mut page = page_for_frame(include_str!(
            "../../conformance/fixtures/responsive/print-page.html"
        ));
        let [first_sheet, _] = page.css_stylesheets() else {
            panic!("two authored stylesheets");
        };
        let page_rule = first_sheet
            .stylesheet
            .rules
            .iter()
            .find(|rule| matches!(rule, Rule::At(rule) if rule.page.is_some()))
            .unwrap();
        let mut snapshot = serialize_rule_for_snapshot(&first_sheet.input, page_rule);
        let ctx = Context::default();
        let mut pending = PendingRenderWork::default();
        let mut input = DocumentInputState::new();
        let viewport = CssViewportSize::new(640.0, 480.0).unwrap();
        let landscape_box = CssViewportSize::new(750.0, 500.0).unwrap();
        let print_with_margins = RenderingTarget::Print {
            page: PageContext::new(
                Some(landscape_box),
                Some(PageMargins::new(20.0, 50.0, 30.0, 60.0).unwrap()),
            ),
        };
        let stylesheet_generation = page
            .retained_render_state_debug_snapshot()
            .generations
            .stylesheet_generation;
        let screen = (RenderingTarget::Screen, 60.0, (255, 0, 0, 255));
        let print = (print_with_margins, 120.0, (0, 128, 0, 255));
        for (index, (label, (target, width, color), generation)) in [
            ("screen", screen, 1),
            (
                "print without a page box",
                (
                    RenderingTarget::Print {
                        page: PageContext::default(),
                    },
                    80.0,
                    (0, 0, 255, 255),
                ),
                2,
            ),
            (
                "print without margins",
                (
                    RenderingTarget::Print {
                        page: PageContext::new(Some(landscape_box), None),
                    },
                    120.0,
                    (0, 128, 0, 255),
                ),
                3,
            ),
            ("print with margins", print, 4),
            ("unchanged print", print, 4),
            ("back to screen", screen, 5),
        ]
        .into_iter()
        .enumerate()
        {
            let repeat = index == 4;
            let margin_only = index == 3;
            let facts = RenderingEnvironment {
                viewport,
                dpr: DevicePixelRatio::new(1.0).unwrap(),
                target,
                color_bits: None,
            };
            if let Some(request) = page.update_frame_environment(facts, 2048).unwrap() {
                pending.push(request);
            }
            assert_eq!(page.environment_generation().unwrap().0, generation);
            let mut styled_owner = None;
            let outcome =
                execute_supplied_frame(&ctx, &mut page, &pending, &mut input, |style, plan| {
                    let sample = block(style.root()).unwrap();
                    styled_owner = Some(sample.node_id);
                    assert_eq!(
                        sample.style.width(),
                        Some(css::LengthPercentage::Length(css::Length::Px(width)))
                    );
                    assert_eq!(sample.style.box_metrics().margin_left, 3.0);
                    assert_eq!(sample.style.background_color(), color);
                    let breaks = (
                        sample.style.break_before(),
                        sample.style.break_after(),
                        sample.style.break_inside(),
                    );
                    if target == RenderingTarget::Screen {
                        assert_eq!(
                            breaks,
                            (
                                css::BreakBetween::Auto,
                                css::BreakBetween::Auto,
                                css::BreakInside::Auto
                            )
                        );
                    } else {
                        assert_eq!(
                            breaks,
                            (
                                css::BreakBetween::Page,
                                css::BreakBetween::Right,
                                css::BreakInside::AvoidPage
                            )
                        );
                    }
                    assert_eq!(
                        plan.environment.unwrap().style_requested,
                        index != 0 && !repeat && !margin_only
                    );
                    if repeat {
                        assert_eq!(plan.relayout_execution, RelayoutExecution::ReuseRetained);
                        assert_eq!(plan.repaint_execution, RepaintExecution::ReuseRetained);
                    } else if index != 0 {
                        assert_eq!(plan.relayout_execution, RelayoutExecution::FullDocument);
                        assert_eq!(plan.repaint_execution, RepaintExecution::FullDocument);
                    }
                });
            let owner = styled_owner.unwrap();
            let layout = outcome.retained_layout_result.as_ref().unwrap();
            let paint = outcome.retained_paint_result.as_ref().unwrap();
            let context = layout.artifact.fragmentation_context();
            let fragment = context.page();
            assert_eq!(paint.artifact.page(), fragment);
            let area = match index {
                2 => Some(layout::Rectangle {
                    x: 0.0,
                    y: 0.0,
                    width: 750.0,
                    height: 500.0,
                }),
                3 | 4 => Some(layout::Rectangle {
                    x: 60.0,
                    y: 20.0,
                    width: 640.0,
                    height: 450.0,
                }),
                _ => None,
            };
            assert_eq!(fragment.map(|page| page.content_area()), area);
            assert_eq!(
                fragment.map(|page| page.page_box().width),
                area.map(|_| 750.0)
            );
            assert_eq!(
                layout.artifact.source_viewport_width(),
                area.map_or(640.0, |rect| rect.width)
            );
            if index == 1 {
                assert_eq!(context, layout::FragmentationContext::PrintWithoutPage);
            } else if area.is_none() {
                assert_eq!(context, layout::FragmentationContext::Continuous);
            } else {
                let snapshot = paint.artifact.to_debug_snapshot();
                assert!(snapshot.contains("page-paint background=#ffffffff"));
                assert!(!snapshot.contains("ignored"));
            }
            assert_eq!(box_width(layout.artifact.root(), owner), Some(width));
            let painted = background(paint.artifact.tree().root(), owner).unwrap();
            assert_eq!(painted.color, gfx::paint::PaintColor::from_rgba(color));
            assert_eq!(painted.rect.width, width);
            writeln!(snapshot, "\n## {label}").unwrap();
            if index == 0 || margin_only {
                snapshot.push_str(&paint.artifact.to_debug_snapshot());
            }
            let result = record_frame(&mut page, &mut pending, outcome);
            assert_eq!(result.status, PageFrameStatus::Rendered);
            let trace = result.trace.unwrap();
            if index == 1 || margin_only || repeat {
                snapshot.push_str(&trace.to_debug_snapshot());
            }
            let execution = trace.environment.unwrap();
            assert_eq!(
                execution.style == RetainedStyleArtifactAction::Reused,
                repeat || margin_only
            );
            assert_eq!(
                execution.layout == Some(layout::RetainedLayoutFrameAction::Reused),
                repeat
            );
            assert_eq!(
                execution.paint == Some(crate::rendering::RetainedPaintFrameAction::Reused),
                repeat
            );
            assert!(pending.is_empty());
            let retained = page.retained_render_state_debug_snapshot();
            assert_eq!(
                retained.generations.stylesheet_generation,
                stylesheet_generation
            );
            retained
                .environment
                .unwrap()
                .write_snapshot(&mut snapshot)
                .unwrap();
            if index == 0 || margin_only {
                let layout = page.retained_layout_artifact().unwrap().clone();
                let style = page.build_style_phase_output().unwrap().unwrap();
                snapshot.push_str(
                    &layout
                        .materialize(style.root())
                        .unwrap()
                        .to_fragmentation_debug_snapshot(&gfx::EguiTextMeasurer::new(&ctx)),
                );
            }
        }
        assert_eq!(
            snapshot,
            include_str!("../../conformance/fixtures/responsive/print-page.snap")
        );
    }

    #[test]
    fn aq8_margin_only_change_rejects_stale_frame_and_retries() {
        use crate::rendering::environment::EnvironmentChange;
        use crate::rendering::{
            IntrinsicRenderInvalidationSource, RelayoutExecution, RepaintExecution,
            RetainedPaintFrameAction, RetainedStyleArtifactAction,
            render_intrinsic_invalidation_request,
        };

        let mut page = page_for_frame(concat!(
            "<!doctype html><style>#sample{display:block;width:40px}",
            "@media print{#sample{width:80px;height:20px;background-color:blue}}",
            "</style><div id=sample></div>",
        ));
        let ctx = Context::default();
        let mut pending = PendingRenderWork::default();
        let mut input = DocumentInputState::new();
        let page_box = CssViewportSize::new(750.0, 500.0).unwrap();
        let print = RenderingEnvironment {
            viewport: CssViewportSize::new(640.0, 480.0).unwrap(),
            dpr: DevicePixelRatio::new(1.0).unwrap(),
            target: RenderingTarget::Print {
                page: PageContext::new(Some(page_box), None),
            },
            color_bits: None,
        };
        pending.push(page.update_frame_environment(print, 2048).unwrap().unwrap());
        let initial = execute_supplied_frame(&ctx, &mut page, &pending, &mut input, |_, _| {});
        assert_eq!(
            record_frame(&mut page, &mut pending, initial).status,
            PageFrameStatus::Rendered
        );
        pending.push(render_intrinsic_invalidation_request(
            IntrinsicRenderInvalidationSource::InputStateChanged,
        ));
        let old = execute_supplied_frame(&ctx, &mut page, &pending, &mut input, |_, _| {});
        let old_layout_key = old.retained_layout_result.as_ref().unwrap().key;
        let old_paint_key = old.retained_paint_result.as_ref().unwrap().key;
        let before = page.retained_render_state_debug_snapshot();
        let print_with_margins = RenderingEnvironment {
            target: RenderingTarget::Print {
                page: PageContext::new(
                    Some(page_box),
                    Some(PageMargins::new(20.0, 30.0, 40.0, 50.0).unwrap()),
                ),
            },
            ..print
        };
        assert_eq!(
            page.update_frame_environment(print_with_margins, 2048),
            Ok(None)
        );
        let changed = page.retained_render_state_debug_snapshot();
        let work = page.environment_work().unwrap();
        assert!(work.pending.contains(EnvironmentChange::PageMargins));
        assert!(work.updated);
        assert!(!work.style_requested);
        assert_eq!(
            changed.environment.unwrap().generation.0,
            before.environment.unwrap().generation.0 + 1
        );
        assert_eq!(
            changed.generations.layout_input_generation,
            before.generations.layout_input_generation + 1
        );
        assert_eq!(
            changed.generations.text_measurement_generation,
            before.generations.text_measurement_generation
        );
        let requests = pending.clone();
        let rejected = record_frame(&mut page, &mut pending, old);
        assert_eq!(rejected.status, PageFrameStatus::FollowupRequired);
        assert!(rejected.trace.is_none());
        assert_eq!(page.retained_render_state_debug_snapshot(), changed);
        assert_eq!(page.environment_work(), Some(work));
        assert_eq!(pending, requests);

        assert_eq!(
            page.update_frame_environment(print_with_margins, 2048),
            Ok(None)
        );
        assert_eq!(page.retained_render_state_debug_snapshot(), changed);
        assert_eq!(
            page.environment_work(),
            Some(crate::rendering::environment::EnvironmentWork {
                updated: false,
                ..work
            })
        );
        let mut owner = None;
        let retry = execute_supplied_frame(&ctx, &mut page, &pending, &mut input, |style, plan| {
            let sample = block(style.root()).unwrap();
            owner = Some(sample.node_id);
            assert_eq!(
                sample.style.width(),
                Some(css::LengthPercentage::Length(css::Length::Px(80.0)))
            );
            assert_eq!(sample.style.background_color(), (0, 0, 255, 255));
            assert_eq!(plan.relayout_execution, RelayoutExecution::FullDocument);
            assert_eq!(plan.repaint_execution, RepaintExecution::FullDocument);
        });
        let layout = retry.retained_layout_result.as_ref().unwrap();
        let paint = retry.retained_paint_result.as_ref().unwrap();
        assert_ne!(layout.key, old_layout_key);
        assert_ne!(paint.key, old_paint_key);
        assert_eq!(
            box_width(layout.artifact.root(), owner.unwrap()),
            Some(80.0)
        );
        let painted = background(paint.artifact.tree().root(), owner.unwrap()).unwrap();
        assert_eq!(
            painted.color,
            gfx::paint::PaintColor::from_rgba((0, 0, 255, 255))
        );
        assert_eq!(painted.rect.width, 80.0);
        let keys = (layout.key, paint.key);
        let result = record_frame(&mut page, &mut pending, retry);
        assert_eq!(result.status, PageFrameStatus::Rendered);
        let execution = result.trace.unwrap().environment.unwrap();
        assert_eq!(execution.style, RetainedStyleArtifactAction::Reused);
        assert_eq!(
            execution.layout,
            Some(layout::RetainedLayoutFrameAction::Recomputed)
        );
        assert_eq!(execution.paint, Some(RetainedPaintFrameAction::Recomputed));
        let published = page.retained_render_state_debug_snapshot();
        assert_eq!(
            (
                published.layout_artifacts.key,
                published.paint_artifacts.key
            ),
            (Some(keys.0), Some(keys.1))
        );
        assert!(published.dirty_state.entries.is_empty());
        assert!(page.environment_work().unwrap().pending.is_empty());
        assert!(pending.is_empty());
    }

    #[test]
    fn aq6_color_impact_reuses_layout_and_independent_changes_reject_old_generation() {
        use crate::rendering::{RelayoutExecution, RepaintExecution};

        let ctx = Context::default();
        let mut input = DocumentInputState::new();
        for (source, dependent) in [
            (
                "<!doctype html><div id=sample style='width:40px;height:20px;background-color:red'></div>",
                false,
            ),
            (
                concat!(
                    "<!doctype html><style>#sample{width:40px;height:20px;background-color:red}",
                    "@media (color:0){#sample{background-color:blue}}",
                    "@media (color:8){#sample{background-color:green}}</style><div id=sample></div>",
                ),
                true,
            ),
        ] {
            let mut page = page_for_frame(source);
            let mut pending = PendingRenderWork::default();
            let screen = screen_environment(
                egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(640.0, 480.0)),
                1.0,
            )
            .unwrap();
            pending.push(page.update_environment(screen).unwrap().unwrap());
            let first = execute_supplied_frame(&ctx, &mut page, &pending, &mut input, |_, _| {});
            assert_eq!(
                record_frame(&mut page, &mut pending, first).status,
                PageFrameStatus::Rendered
            );
            for (depth, color) in [(0, (0, 0, 255, 255)), (8, (0, 128, 0, 255))] {
                let old = execute_supplied_frame(&ctx, &mut page, &pending, &mut input, |_, _| {});
                assert_eq!(
                    page.update_environment(RenderingEnvironment {
                        color_bits: Some(depth),
                        ..screen
                    }),
                    Ok(None),
                );
                if !dependent {
                    let before = page.retained_render_state_debug_snapshot();
                    assert_eq!(
                        before.layout_artifacts.key,
                        old.retained_layout_result.as_ref().map(|r| r.key)
                    );
                    assert_eq!(
                        before.paint_artifacts.key,
                        old.retained_paint_result.as_ref().map(|r| r.key)
                    );
                    assert_eq!(
                        record_frame(&mut page, &mut pending, old).status,
                        PageFrameStatus::FollowupRequired
                    );
                    assert_eq!(page.retained_render_state_debug_snapshot(), before);
                }
                let mut owner = None;
                let current =
                    execute_supplied_frame(&ctx, &mut page, &pending, &mut input, |style, plan| {
                        owner = Some(block(style.root()).unwrap().node_id);
                        assert_eq!(plan.relayout_execution, RelayoutExecution::ReuseRetained);
                        assert_eq!(
                            plan.repaint_execution,
                            if dependent {
                                RepaintExecution::FullDocument
                            } else {
                                RepaintExecution::ReuseRetained
                            }
                        );
                    });
                let paint = current.retained_paint_result.as_ref().unwrap();
                let expected = if dependent { color } else { (255, 0, 0, 255) };
                assert_eq!(
                    background(paint.artifact.tree().root(), owner.unwrap())
                        .unwrap()
                        .color,
                    gfx::paint::PaintColor::from_rgba(expected)
                );
                assert_eq!(
                    current.retained_layout_result.as_ref().unwrap().action,
                    layout::RetainedLayoutFrameAction::Reused
                );
                assert_eq!(
                    paint.action == crate::rendering::RetainedPaintFrameAction::Reused,
                    !dependent
                );
                assert_eq!(
                    record_frame(&mut page, &mut pending, current).status,
                    PageFrameStatus::Rendered
                );
            }
        }
    }

    #[test]
    fn am9_restyled_decoration_repaints_on_retained_layout() {
        use gfx::paint::{
            PaintColor, PaintNode, PaintPrimitive, PaintTextDecoration, PaintTextDecorationLine,
        };

        fn underline(node: &PaintNode) -> Option<PaintTextDecoration> {
            node.primitives()
                .iter()
                .find_map(|primitive| match primitive {
                    PaintPrimitive::TextDecoration(stroke) => Some(*stroke),
                    _ => None,
                })
                .or_else(|| node.children().iter().find_map(underline))
        }

        let mut page = page_for_frame(concat!(
            "<!doctype html><style>",
            "#sample {text-decoration-line: underline; text-decoration-color: red; text-decoration-thickness: 2px}",
            "@media (color:8) {#sample {text-decoration-color: green; text-decoration-thickness: 4px}}",
            "span {color: blue; text-decoration-line: none}",
            "</style><div id=sample><span>Sample</span></div>",
        ));
        let ctx = Context::default();
        let mut input = DocumentInputState::new();
        let mut pending = PendingRenderWork::default();
        let screen = screen_environment(
            egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(640.0, 480.0)),
            1.0,
        )
        .unwrap();
        pending.push(page.update_environment(screen).unwrap().unwrap());

        let mut old_rect = None;
        for (color, thickness) in [((255, 0, 0, 255), 2.0), ((0, 128, 0, 255), 4.0)] {
            if old_rect.is_some() {
                assert_eq!(
                    page.update_environment(RenderingEnvironment {
                        color_bits: Some(8),
                        ..screen
                    }),
                    Ok(None),
                );
            }
            let frame = execute_supplied_frame(&ctx, &mut page, &pending, &mut input, |_, _| {});
            let paint = frame.retained_paint_result.as_ref().unwrap();
            let stroke = underline(paint.artifact.tree().root()).unwrap();
            assert_eq!(stroke.line, PaintTextDecorationLine::Underline);
            assert_eq!(stroke.color, PaintColor::from_rgba(color));
            assert_eq!(stroke.rect.height, thickness);
            if let Some(rect) = old_rect {
                assert_eq!(rect, (stroke.rect.x, stroke.rect.y, stroke.rect.width));
                assert_eq!(
                    frame.retained_layout_result.as_ref().unwrap().action,
                    layout::RetainedLayoutFrameAction::Reused
                );
                assert_eq!(
                    paint.action,
                    crate::rendering::RetainedPaintFrameAction::Recomputed
                );
            }
            old_rect = Some((stroke.rect.x, stroke.rect.y, stroke.rect.width));
            assert_eq!(
                record_frame(&mut page, &mut pending, frame).status,
                PageFrameStatus::Rendered
            );
        }
    }

    #[test]
    fn aq2_incomplete_or_inconsistent_results_cannot_commit_either_phase() {
        let mut page = page_for_frame("<!doctype html><p>test</p>");
        let ctx = Context::default();
        let environment = screen_environment(
            egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(640.0, 480.0)),
            1.0,
        )
        .unwrap();
        let mut pending = PendingRenderWork::default();
        pending.push(page.update_environment(environment).unwrap().unwrap());
        let outcome = execute_supplied_frame(
            &ctx,
            &mut page,
            &pending,
            &mut DocumentInputState::new(),
            |_, _| {},
        );
        let before = page.retained_render_state_debug_snapshot();
        let original = pending.clone();
        let layout = outcome.retained_layout_result.clone().unwrap();
        let paint = outcome.retained_paint_result.clone().unwrap();
        let mut wrong_layout = layout.clone();
        wrong_layout.key.layout_input_generation += 1;
        let mut wrong_paint = paint.clone();
        wrong_paint.key.layout_key.layout_input_generation += 1;
        for (layout_result, paint_result) in [
            (None, Some(paint.clone())),
            (Some(layout.clone()), None),
            (Some(wrong_layout), Some(paint)),
            (Some(layout), Some(wrong_paint)),
        ] {
            let result = record_frame(
                &mut page,
                &mut pending,
                OrchestratedFrameOutcome {
                    environment_generation: outcome.environment_generation,
                    action: None,
                    followup_render_request: None,
                    native_state_changed: false,
                    trace: outcome.trace.clone(),
                    retained_layout_result: layout_result,
                    retained_paint_result: paint_result,
                },
            );
            assert_eq!(result.status, PageFrameStatus::FollowupRequired);
            assert!(result.trace.is_none());
            assert_eq!(pending, original);
            assert_eq!(page.retained_render_state_debug_snapshot(), before);
        }
        let result = record_frame(&mut page, &mut pending, outcome);
        assert_eq!(result.status, PageFrameStatus::Rendered);
        assert!(pending.is_empty());
        assert!(
            page.retained_render_state_debug_snapshot()
                .dirty_state
                .entries
                .is_empty()
        );
    }

    #[test]
    fn overlay_lines_include_loading_and_status() {
        let lines = overlay_lines(true, Some("Document parsed • HTTP 200"));
        assert_eq!(lines, vec!["Loading…", "Document parsed • HTTP 200"]);
    }

    #[test]
    fn overlay_lines_are_empty_without_loading_or_status() {
        assert!(overlay_lines(false, None).is_empty());
    }
}
