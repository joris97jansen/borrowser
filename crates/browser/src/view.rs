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
    fn incomplete() -> Self {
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

    // Observe the whole page region after chrome and before the scroll area.
    // GFX will still determine the actual client width for Layout.
    let update =
        screen_environment(ctx.available_rect(), ctx.pixels_per_point()).and_then(|facts| {
            let atlas_width = ctx.fonts(|fonts| fonts.font_image_size()[0]);
            page.update_frame_environment(facts, atlas_width)
        });
    match update {
        Ok(Some(request)) => {
            pending_work.push(request);
        }
        Ok(None) => {}
        Err(_) => return Ok(ViewContentOutcome::incomplete()),
    }
    // Requests are deduplicated over a finite set. Keep them through fallible
    // preparation and consume them only after recording both retained results.
    let prepared_frame = match prepare_page_frame(page, pending_work.clone()) {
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
    let result = record_frame(page, pending_work, frame_outcome);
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
        action,
        followup_render_request,
        trace,
        retained_layout_result,
        retained_paint_result,
    } = frame_outcome;
    let (Some(layout), Some(paint)) = (retained_layout_result, retained_paint_result) else {
        return ViewContentOutcome::incomplete();
    };
    let width = layout.artifact.source_viewport_width();
    if !width.is_finite()
        || width < 0.0
        || layout.key != layout.artifact.key()
        || paint.key != page.retained_paint_key_seed().for_layout_key(layout.key)
        || layout.key != page.retained_layout_key_seed().for_viewport_width(width)
    {
        return ViewContentOutcome::incomplete();
    }
    page.record_layout_frame_result(layout);
    page.record_paint_frame_result(paint);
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

    #[test]
    fn aq2_incomplete_or_inconsistent_results_cannot_commit_either_phase() {
        let mut page = PageState::new();
        let parsed = html::parse_document(
            "<!doctype html><p>test</p>",
            html::HtmlParseOptions::default(),
        )
        .unwrap();
        page.document_mode = Some(parsed.document_mode);
        let _ = page.replace_dom(
            Box::new(parsed.document),
            crate::page::DomMutationFacts::document_replaced_for_tests(),
        );
        let ctx = Context::default();
        ctx.begin_pass(egui::RawInput::default());
        let environment = screen_environment(ctx.available_rect(), ctx.pixels_per_point()).unwrap();
        let mut pending = PendingRenderWork::default();
        pending.push(page.update_environment(environment).unwrap().unwrap());
        let prepared = prepare_page_frame(&mut page, pending.clone())
            .unwrap()
            .unwrap();
        let outcome = CentralPanel::default()
            .show(&ctx, |ui| {
                execute_prepared_page_frame(
                    ui,
                    prepared,
                    &mut DocumentInputState::new(),
                    &ResourceManager::new(),
                    #[cfg(feature = "conformance-observation")]
                    None,
                )
            })
            .inner;
        let _ = ctx.end_pass();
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
                    action: None,
                    followup_render_request: None,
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
