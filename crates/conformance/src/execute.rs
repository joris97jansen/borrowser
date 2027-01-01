use net::NetworkResponseInfo;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use browser::{Tab, tab::PageFrameStatus};
use bus::{CoreCommand, CoreEvent, HtmlParseFailure};
use core_types::ResourceKind;
use egui::{Color32, FullOutput, RawInput, Rect, Shape, pos2, vec2};

use crate::environment::{CONTENT_TYPE, HEIGHT, URL, WIDTH};
use crate::model::{CanvasColor, HarnessError};

const DEADLINE: Duration = Duration::from_secs(5);

fn viewport() -> Rect {
    Rect::from_min_size(pos2(0.0, 0.0), vec2(WIDTH as f32, HEIGHT as f32))
}

pub(crate) fn forward_commands(
    rx: &Receiver<CoreCommand>,
    parser: &Sender<CoreCommand>,
) -> Result<(), HarnessError> {
    for command in rx.try_iter() {
        match command {
            CoreCommand::ParseHtmlStart { .. }
            | CoreCommand::ParseHtmlChunk { .. }
            | CoreCommand::ParseHtmlDone { .. }
            | CoreCommand::CancelRequest { .. } => {
                parser.send(command).map_err(|_| {
                    HarnessError::new("transport.closed", "parser command receiver closed")
                })?;
            }
            CoreCommand::FetchStream { kind, .. } => {
                return Err(HarnessError::new(
                    "execution.subresource",
                    format!(
                        "unexpected {} request; fixtures must be self-contained",
                        kind.as_str()
                    ),
                ));
            }
            _ => {
                return Err(HarnessError::new(
                    "execution.command",
                    "unexpected stylesheet command",
                ));
            }
        }
    }
    Ok(())
}

fn apply(tab: &mut Tab, event: CoreEvent) -> Result<(), HarnessError> {
    tab.on_core_event(event)
        .map_err(|error| HarnessError::new("publication.failed", format!("{error:?}")))
}

fn parser_failure(error: HtmlParseFailure) -> HarnessError {
    let code = match error {
        HtmlParseFailure::Initialization(_) => "parser.initialization",
        HtmlParseFailure::Execution(_) => "parser.execution",
        HtmlParseFailure::Finalization(_) => "parser.finalization",
        HtmlParseFailure::DomHandleExhausted => "parser.handle-exhausted",
        HtmlParseFailure::PreSelectionBudgetExceeded => "parser.preselection-budget",
        HtmlParseFailure::DocumentModeUnavailable => "parser.mode-unavailable",
        HtmlParseFailure::DocumentModeChanged { .. } => "parser.mode-changed",
        HtmlParseFailure::InputClosed => "parser.input-closed",
    };
    HarnessError::new(code, "document parsing did not complete successfully")
}

#[cfg(test)]
pub(crate) fn execute_html(html: &[u8]) -> Result<CanvasColor, HarnessError> {
    match execute_fixture(html, crate::projection::ObservationRequest::CANVAS)?
        .observations
        .canvas
    {
        crate::projection::Observation::Observed(color) => Ok(color),
        _ => Err(HarnessError::new("capture.missing", "canvas not observed")),
    }
}

pub(crate) fn begin_document(
    tab: &mut Tab,
    command_rx: &Receiver<CoreCommand>,
    requested_url: &str,
) -> Result<net::FetchRequest, HarnessError> {
    tab.navigate_to_new(requested_url.into()).map_err(|error| {
        HarnessError::new(
            "execution.navigation",
            format!("navigation rejected: {error:?}"),
        )
    })?;
    match command_rx.try_recv() {
        Ok(CoreCommand::FetchStream {
            tab_id: 1,
            request,
            stylesheet_slot_id: None,
            kind: ResourceKind::Html,
        }) if request.original_url().as_str() == requested_url => Ok(*request),
        _ => Err(HarnessError::new(
            "execution.navigation",
            "navigation did not request the fixture document",
        )),
    }
}

pub(crate) fn publish_document(
    tab: &mut Tab,
    html: &[u8],
    response: NetworkResponseInfo,
    request_id: core_types::RequestId,
    event_rx: &Receiver<CoreEvent>,
    mut forward: impl FnMut(&mut Tab) -> Result<(), HarnessError>,
) -> Result<(), HarnessError> {
    apply(
        tab,
        CoreEvent::NetworkStart {
            tab_id: 1,
            request_id,
            stylesheet_slot_id: None,
            kind: ResourceKind::Html,
            response: response.clone(),
        },
    )?;
    forward(tab)?;
    // Fixed chunk boundaries are transport inputs, not parser policy.
    for bytes in html.chunks(128) {
        apply(
            tab,
            CoreEvent::NetworkChunk {
                tab_id: 1,
                request_id,
                stylesheet_slot_id: None,
                kind: ResourceKind::Html,
                url: response.requested_url().to_owned(),
                bytes: bytes.to_vec(),
            },
        )?;
        forward(tab)?;
    }
    apply(
        tab,
        CoreEvent::NetworkDone {
            tab_id: 1,
            request_id,
            stylesheet_slot_id: None,
            kind: ResourceKind::Html,
            response,
            body: net::BodyProgress::try_new(ResourceKind::Html, html.len()).map_err(|_| {
                HarnessError::new("execution.body-limit", "fixture document exceeds limit")
            })?,
        },
    )?;
    forward(tab)?;
    let deadline = Instant::now() + DEADLINE;
    loop {
        let event = event_rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => HarnessError::new(
                    "execution.timeout",
                    "parser terminal event was not received",
                ),
                mpsc::RecvTimeoutError::Disconnected => HarnessError::new(
                    "transport.closed",
                    "parser event channel closed before completion",
                ),
            })?;
        let terminal = match &event {
            CoreEvent::DomPatchUpdate {
                tab_id: 1,
                request_id: id,
                ..
            } if *id == request_id => None,
            CoreEvent::HtmlParseFinished {
                tab_id: 1,
                request_id: id,
                result,
                ..
            } if *id == request_id => Some(result.clone()),
            _ => {
                return Err(HarnessError::new(
                    "execution.event",
                    "unexpected parser event or request identity",
                ));
            }
        };
        apply(tab, event)?;
        forward(tab)?;
        if let Some(result) = terminal {
            result.map_err(parser_failure)?;
            break;
        }
    }
    if tab.active_document_request_id() != Some(request_id) {
        return Err(HarnessError::new(
            "execution.navigation",
            "navigation changed before rendering",
        ));
    }
    Ok(())
}

pub(crate) struct LoadedFixture {
    pub(crate) tab: Tab,
    pub(crate) commands: Receiver<CoreCommand>,
    pub(crate) parser: Sender<CoreCommand>,
    pub(crate) events: Receiver<CoreEvent>,
    request_id: core_types::RequestId,
}

pub(crate) fn load_fixture(html: &[u8]) -> Result<LoadedFixture, HarnessError> {
    let (commands, command_rx) = mpsc::channel();
    let (parser, parser_rx) = mpsc::channel();
    let (events, event_rx) = mpsc::channel();
    #[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
    crate::comparison::tests::record(crate::comparison::tests::Event::WorkerStarted);
    runtime_parse::start_parse_runtime(parser_rx, events);
    let mut tab = Tab::new(1);
    tab.set_bus_sender(commands);
    let fetch_request = begin_document(&mut tab, &command_rx, URL)?;
    let request_id = fetch_request.request_id();
    let response = supplied_response(
        &fetch_request,
        ResourceKind::Html,
        Some(URL.into()),
        CONTENT_TYPE,
    )?;
    publish_document(&mut tab, html, response, request_id, &event_rx, |_| {
        forward_commands(&command_rx, &parser)
    })?;
    Ok(LoadedFixture {
        tab,
        commands: command_rx,
        parser,
        events: event_rx,
        request_id,
    })
}

pub(crate) fn fixture_frame_inputs() -> (egui::Context, RawInput) {
    let ctx = egui::Context::default();
    ctx.set_zoom_factor(1.0);
    let mut input = RawInput {
        screen_rect: Some(viewport()),
        time: Some(0.0),
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .expect("root viewport")
        .native_pixels_per_point = Some(1.0);
    (ctx, input)
}

pub(crate) fn observe_fixture<T>(
    html: &[u8],
    inspect: impl FnOnce(
        &browser::tab::CompletedPageFrame<'_>,
        &egui::Context,
    ) -> Result<T, HarnessError>,
) -> Result<T, HarnessError> {
    let mut page = load_fixture(html)?;
    let (ctx, input) = fixture_frame_inputs();
    let frame = page
        .tab
        .render_observed_frame(&ctx, input)
        .map_err(|e| HarnessError::new("render.observation", format!("{e:?}")))?;
    let observation = inspect(&frame, &ctx)?;
    drop(frame);
    forward_commands(&page.commands, &page.parser)?;
    Ok(observation)
}

pub(crate) fn execute_fixture(
    html: &[u8],
    request: crate::projection::ObservationRequest,
) -> Result<crate::projection::BorrowserCapture, HarnessError> {
    crate::projection::validate_request(request)?;
    if request.needs_frame() {
        return observe_fixture(html, |frame, _| {
            crate::projection::from_frame(frame, request)
        });
    }
    let mut page = load_fixture(html)?;
    let (ctx, input) = fixture_frame_inputs();
    ctx.begin_pass(input);
    let frame = page.tab.ui_content(&ctx);
    let output = ctx.end_pass();
    forward_commands(&page.commands, &page.parser)?;
    if page.tab.active_document_request_id() != Some(page.request_id) {
        return Err(HarnessError::new(
            "execution.navigation",
            "navigation changed during rendering",
        ));
    }
    let status = frame
        .map_err(|_| HarnessError::new("render.style", "production style preparation failed"))?;
    accept_frame(status, &output)?;
    let canvas = match request.canvas {
        crate::projection::Request::Compare(()) => {
            crate::projection::Observation::Observed(capture_canvas_color(&output)?)
        }
        crate::projection::Request::Unsupported { reason } => {
            crate::projection::Observation::Unsupported(reason.into())
        }
        crate::projection::Request::NotRequested => crate::projection::Observation::NotRequested,
    };
    Ok(crate::projection::BorrowserCapture {
        observations: crate::projection::ProjectedObservations {
            canvas,
            ..Default::default()
        },
        layout_viewport_width: None,
        layout_artifact_source_width: None,
    })
}

fn accept_frame(status: PageFrameStatus, output: &FullOutput) -> Result<(), HarnessError> {
    match status {
        PageFrameStatus::NoDocument => {
            return Err(HarnessError::new(
                "render.no-document",
                "no page frame was produced",
            ));
        }
        PageFrameStatus::FollowupRequired => {
            return Err(HarnessError::new(
                "render.followup",
                "page frame requires follow-up work",
            ));
        }
        PageFrameStatus::Rendered => {}
    }
    if output.platform_output.requested_discard() {
        return Err(HarnessError::new(
            "render.discard",
            "egui discarded the current pass",
        ));
    }
    Ok(())
}

/// Certify an unobstructed opaque canvas sample. This does not rasterize shapes
/// or infer a DOM element's identity, and never receives the expected color.
pub(crate) fn capture_canvas_color(output: &FullOutput) -> Result<CanvasColor, HarnessError> {
    if output.pixels_per_point != 1.0 {
        return Err(HarnessError::new(
            "capture.scale",
            "expected one physical pixel per logical point",
        ));
    }
    // Includes the sample pixel and a conservative antialiasing guard.
    let guard = Rect::from_min_max(pos2(30.0, 30.0), pos2(35.0, 35.0));
    let mut color = None;
    let mut stack: Vec<_> = output
        .shapes
        .iter()
        .map(|item| (item.clip_rect, &item.shape))
        .collect();
    while let Some((clip, shape)) = stack.pop() {
        match shape {
            Shape::Noop => continue,
            Shape::Vec(children) => {
                stack.extend(children.iter().map(|shape| (clip, shape)));
                continue;
            }
            Shape::Callback(_) => {
                return Err(HarnessError::new(
                    "capture.callback",
                    "custom paint callbacks cannot be certified",
                ));
            }
            _ => {}
        }
        let bounds = shape.visual_bounding_rect();
        if bounds == Rect::NOTHING {
            continue;
        }
        if !bounds.is_finite() || !clip.is_finite() {
            return Err(HarnessError::new(
                "capture.geometry",
                "paint geometry must be finite",
            ));
        }
        if let Shape::Rect(rect) = shape {
            let eligible = rect.rect.contains_rect(viewport())
                && clip.contains_rect(viewport())
                && rect.fill.a() == 255
                && rect.fill != Color32::TRANSPARENT
                && rect.corner_radius == egui::CornerRadius::ZERO
                && rect.stroke.is_empty()
                && rect.blur_width == 0.0
                && rect.brush.is_none();
            if eligible {
                if color.is_some() {
                    return Err(HarnessError::new(
                        "capture.ambiguous",
                        "multiple viewport-covering opaque rectangles",
                    ));
                }
                let [r, g, b, _] = rect.fill.to_array();
                color = Some(CanvasColor([r, g, b]));
                continue;
            }
        }
        if bounds.intersect(clip).intersects(guard) {
            return Err(HarnessError::new(
                "capture.overlap",
                format!(
                    "additional paint intersects sample guard: bounds=({}, {})-({}, {})",
                    bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y
                ),
            ));
        }
    }
    color.ok_or_else(|| {
        HarnessError::new(
            "capture.missing",
            "no eligible opaque viewport canvas rectangle",
        )
    })
}

/// Existing bounded fixture transport supplies a successful local or HTTP response
/// for an actual Browser-issued request. This is not a backend abstraction.
pub(crate) fn supplied_response(
    request: &net::FetchRequest,
    route: ResourceKind,
    reported: Option<String>,
    content_type: &str,
) -> Result<NetworkResponseInfo, HarnessError> {
    request
        .validate_route(route)
        .map_err(|_| HarnessError::new("execution.route", "fixture response route mismatch"))?;
    let issued = request
        .legacy_issued_url(route)
        .map_err(|_| HarnessError::new("execution.route", "fixture response route mismatch"))?;
    let response = if request.original_url().scheme() == "file" {
        NetworkResponseInfo::local_file(
            request.address(),
            issued,
            reported,
            Some(content_type.into()),
        )
    } else {
        let mut headers = net::HttpHeaders::new();
        headers
            .append("content-type", content_type.as_bytes())
            .map_err(|_| HarnessError::new("execution.headers", "invalid fixture content type"))?;
        NetworkResponseInfo::http(
            request.address(),
            issued,
            reported,
            net::HttpStatus::try_from(200).expect("fixed HTTP status"),
            headers,
        )
    };
    response.map_err(|_| HarnessError::new("execution.response", "invalid supplied response"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::epaint::{ClippedShape, RectShape};

    fn output(shapes: Vec<Shape>) -> FullOutput {
        FullOutput {
            pixels_per_point: 1.0,
            shapes: shapes
                .into_iter()
                .map(|shape| ClippedShape {
                    clip_rect: viewport(),
                    shape,
                })
                .collect(),
            ..Default::default()
        }
    }

    fn canvas() -> Shape {
        Shape::rect_filled(viewport(), 0.0, Color32::from_rgb(18, 52, 86))
    }

    #[test]
    fn real_fixture_gate_and_authored_css_sensitivity() {
        let root = include_bytes!("../fixtures/root-canvas-color.html");
        assert_eq!(execute_html(root).unwrap(), CanvasColor([18, 52, 86]));
        assert_eq!(
            execute_html(include_bytes!("../fixtures/cascade-canvas-color.html")).unwrap(),
            CanvasColor([52, 86, 120])
        );
        let changed = std::str::from_utf8(root)
            .unwrap()
            .replace("#123456", "#2468ac");
        assert_eq!(
            execute_html(changed.as_bytes()).unwrap(),
            CanvasColor([36, 104, 172])
        );
        assert_eq!(execute_html(root).unwrap(), CanvasColor([18, 52, 86]));
    }

    #[test]
    fn collector_accepts_only_unambiguous_opaque_canvas() {
        assert_eq!(
            capture_canvas_color(&output(vec![canvas()])).unwrap(),
            CanvasColor([18, 52, 86])
        );
        let decoration = Shape::rect_filled(
            Rect::from_min_size(pos2(500.0, 20.0), vec2(20.0, 20.0)),
            0.0,
            Color32::from_rgb(18, 52, 86),
        );
        assert!(
            capture_canvas_color(&output(vec![Shape::Vec(vec![canvas(), decoration])])).is_ok()
        );
        assert_eq!(
            capture_canvas_color(&output(vec![])).unwrap_err().code,
            "capture.missing"
        );
        assert_eq!(
            capture_canvas_color(&output(vec![canvas(), canvas()]))
                .unwrap_err()
                .code,
            "capture.ambiguous"
        );
        let overlap = Shape::rect_filled(
            Rect::from_min_size(pos2(32.0, 32.0), vec2(5.0, 5.0)),
            0.0,
            Color32::from_rgb(18, 52, 86),
        );
        assert_eq!(
            capture_canvas_color(&output(vec![canvas(), overlap]))
                .unwrap_err()
                .code,
            "capture.overlap"
        );
    }

    #[test]
    fn collector_rejects_clips_effects_shapes_and_invalid_geometry() {
        let mut clipped = output(vec![canvas()]);
        clipped.shapes[0].clip_rect.max.x = 10.0;
        assert_eq!(
            capture_canvas_color(&clipped).unwrap_err().code,
            "capture.missing"
        );
        let mut scaled = output(vec![canvas()]);
        scaled.pixels_per_point = 2.0;
        assert_eq!(
            capture_canvas_color(&scaled).unwrap_err().code,
            "capture.scale"
        );
        let base = RectShape::filled(viewport(), 0.0, Color32::WHITE);
        let mut rounded = base.clone();
        rounded.corner_radius = egui::CornerRadius::same(4);
        let mut stroked = base.clone();
        stroked.stroke = egui::Stroke::new(1.0, Color32::RED);
        let mut blurred = base.clone();
        blurred.blur_width = 2.0;
        let mut transparent = base.clone();
        transparent.fill = Color32::from_white_alpha(128);
        let mut textured = base;
        textured.brush = Some(std::sync::Arc::new(egui::epaint::Brush {
            fill_texture_id: egui::TextureId::Managed(0),
            uv: Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        }));
        for rect in [rounded, stroked, blurred, transparent, textured] {
            assert!(capture_canvas_color(&output(vec![Shape::Rect(rect)])).is_err());
        }
        for shape in [
            Shape::circle_filled(pos2(32.5, 32.5), 2.0, Color32::WHITE),
            Shape::line_segment(
                [pos2(31.0, 31.0), pos2(34.0, 34.0)],
                egui::Stroke::new(1.0, Color32::WHITE),
            ),
            Shape::Callback(egui::PaintCallback {
                rect: viewport(),
                callback: std::sync::Arc::new(()),
            }),
        ] {
            assert!(capture_canvas_color(&output(vec![canvas(), shape])).is_err());
        }
        let mut invalid = output(vec![canvas()]);
        invalid.shapes[0].clip_rect.min.x = f32::NAN;
        assert_eq!(
            capture_canvas_color(&invalid).unwrap_err().code,
            "capture.geometry"
        );
        // Layer transforms are already applied by egui before FullOutput.
        let mut translated = canvas();
        translated.translate(vec2(100.0, 100.0));
        assert!(capture_canvas_color(&output(vec![translated])).is_err());
    }

    #[test]
    fn collector_rejects_text_mesh_and_path_over_the_sample() {
        let mut mesh = egui::epaint::Mesh::default();
        mesh.add_colored_rect(
            Rect::from_min_size(pos2(31.0, 31.0), vec2(5.0, 5.0)),
            Color32::WHITE,
        );
        let path = Shape::convex_polygon(
            vec![pos2(30.0, 30.0), pos2(35.0, 30.0), pos2(32.0, 35.0)],
            Color32::WHITE,
            egui::Stroke::NONE,
        );
        let ctx = egui::Context::default();
        ctx.begin_pass(RawInput::default());
        let text = ctx.fonts(|fonts| {
            Shape::text(
                fonts,
                pos2(32.5, 32.5),
                egui::Align2::CENTER_CENTER,
                "M",
                egui::FontId::proportional(16.0),
                Color32::WHITE,
            )
        });
        let _ = ctx.end_pass();
        for shape in [Shape::mesh(mesh), path, text] {
            assert_eq!(
                capture_canvas_color(&output(vec![canvas(), shape]))
                    .unwrap_err()
                    .code,
                "capture.overlap"
            );
        }
    }

    #[test]
    fn stale_shapes_and_unready_frames_cannot_be_observed() {
        let ctx = egui::Context::default();
        ctx.begin_pass(RawInput {
            screen_rect: Some(viewport()),
            ..Default::default()
        });
        ctx.layer_painter(egui::LayerId::background()).add(canvas());
        assert!(capture_canvas_color(&ctx.end_pass()).is_ok());
        ctx.begin_pass(RawInput {
            screen_rect: Some(viewport()),
            ..Default::default()
        });
        assert!(capture_canvas_color(&ctx.end_pass()).is_err());
        for status in [
            PageFrameStatus::NoDocument,
            PageFrameStatus::FollowupRequired,
        ] {
            assert!(accept_frame(status, &output(vec![canvas()])).is_err());
        }
        ctx.begin_pass(RawInput::default());
        ctx.request_discard("regression test");
        assert_eq!(
            accept_frame(PageFrameStatus::Rendered, &ctx.end_pass())
                .unwrap_err()
                .code,
            "render.discard"
        );
    }

    #[test]
    fn unresolved_stylesheet_and_image_requests_are_execution_errors() {
        for html in [
            b"<!doctype html><link rel=stylesheet href=style.css>".as_slice(),
            b"<!doctype html><img src=image.png>".as_slice(),
        ] {
            assert_eq!(
                execute_html(html).unwrap_err().code,
                "execution.subresource"
            );
        }
    }
}
