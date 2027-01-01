use crate::EguiTextMeasurer;
use crate::input::{
    DocumentFocusHandler, FormControlHandler, FrameInputCtx, InputValueStore, InteractionState,
    PageAction, route_frame_input,
};
use crate::paint::{
    ControlPaintStateProvider, ImageProvider, ImageTrace, PaintArgs, PaintArtifact,
    PaintPhaseInput, paint_recorded,
};
use crate::text_control::{find_layout_box_by_id, sync_input_scroll_for_caret};
use crate::textarea::sync_textarea_scroll_for_caret;
use crate::util::input_text_padding;
use css::StylePhaseOutput;
use egui::{Color32, Rect, ScrollArea, Sense, Stroke, Ui, Vec2};
use html::internal::Id;
use input_core::InputValueStore as CoreInputValueStore;
use layout::{
    CssPx, FragmentationContext, LayoutPhaseInput, Rectangle, ReplacedElementInfoProvider,
    ReplacedKind, RetainedLayoutArtifact, RetainedLayoutFallbackReason, RetainedLayoutFrameAction,
    RetainedLayoutFrameResult, RetainedLayoutKeySeed, layout_document,
};
use std::cell::RefCell;
use std::collections::HashMap;

pub use crate::input::PageAction as ViewportAction;

#[derive(Clone, Copy, Debug)]
pub struct ViewportConfig {
    pub scroll_id_salt: &'static str,
    pub min_content_height: f32,
    pub auto_shrink: [bool; 2],
}

impl Default for ViewportConfig {
    fn default() -> Self {
        Self {
            scroll_id_salt: "page_viewport_scroll_area",
            min_content_height: 200.0,
            auto_shrink: [false, false],
        }
    }
}

pub struct ViewportCtx<'ui, 'style, R, F> {
    pub ui: &'ui mut Ui,
    pub style: &'ui StylePhaseOutput<'style>,
    pub base_url: Option<&'ui str>,
    pub resource_inputs: ViewportResourceInputs<'ui, R>,
    pub input_values: &'ui mut InputValueStore,
    pub form_controls: &'ui F,
    pub interaction: &'ui mut InteractionState,
    pub config: ViewportConfig,
    fragmentation: FragmentationContext,
    control_state: Option<&'ui dyn ControlPaintStateProvider>,
    document_focus: Option<&'ui mut dyn DocumentFocusHandler<CoreInputValueStore>>,
    pub repaint_policy: ViewportRepaintPolicy,
    pub retained_layout: Option<ViewportRetainedLayout<'ui>>,
    pub retained_paint: Option<ViewportRetainedPaint<'ui>>,
}

#[derive(Clone, Copy)]
pub struct ViewportResourceInputs<'a, R> {
    image_resources: &'a R,
    image_trace: Option<&'a RefCell<ImageTrace>>,
    replaced_elements: &'a dyn ReplacedElementInfoProvider,
}

impl<'a, R> ViewportResourceInputs<'a, R> {
    pub fn with_image_trace(mut self, trace: Option<&'a RefCell<ImageTrace>>) -> Self {
        self.image_trace = trace;
        self
    }

    pub fn new(
        image_resources: &'a R,
        replaced_elements: &'a dyn ReplacedElementInfoProvider,
    ) -> Self {
        Self {
            image_resources,
            image_trace: None,
            replaced_elements,
        }
    }
}

impl<'ui, 'style, R, F> ViewportCtx<'ui, 'style, R, F> {
    pub fn new(
        ui: &'ui mut Ui,
        style: &'ui StylePhaseOutput<'style>,
        base_url: Option<&'ui str>,
        resource_inputs: ViewportResourceInputs<'ui, R>,
        input_values: &'ui mut InputValueStore,
        form_controls: &'ui F,
        interaction: &'ui mut InteractionState,
    ) -> Self {
        Self {
            ui,
            style,
            base_url,
            resource_inputs,
            input_values,
            form_controls,
            interaction,
            config: ViewportConfig::default(),
            fragmentation: FragmentationContext::Continuous,
            control_state: None,
            document_focus: None,
            repaint_policy: ViewportRepaintPolicy::default(),
            retained_layout: None,
            retained_paint: None,
        }
    }

    pub fn with_control_state(mut self, state: &'ui dyn ControlPaintStateProvider) -> Self {
        self.control_state = Some(state);
        self
    }

    pub fn with_document_focus(
        mut self,
        focus: &'ui mut dyn DocumentFocusHandler<CoreInputValueStore>,
    ) -> Self {
        self.document_focus = Some(focus);
        self
    }

    pub fn with_fragmentation(mut self, fragmentation: FragmentationContext) -> Self {
        self.fragmentation = fragmentation;
        self
    }

    pub fn with_repaint_policy(mut self, repaint_policy: ViewportRepaintPolicy) -> Self {
        self.repaint_policy = repaint_policy;
        self
    }

    pub fn with_retained_layout(mut self, retained_layout: ViewportRetainedLayout<'ui>) -> Self {
        self.retained_layout = Some(retained_layout);
        self
    }

    pub fn with_retained_paint(mut self, retained_paint: ViewportRetainedPaint<'ui>) -> Self {
        self.retained_paint = Some(retained_paint);
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ViewportRetainedLayout<'a> {
    pub key_seed: RetainedLayoutKeySeed,
    pub retained: Option<&'a RetainedLayoutArtifact>,
    pub reuse_allowed: bool,
    pub conservative_dirty_fallback: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ViewportRetainedPaint<'a> {
    pub retained: Option<&'a PaintArtifact>,
    pub reuse_allowed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportPaintArtifactAction {
    Reused,
    Recomputed,
}

#[derive(Clone, Debug)]
pub struct ViewportPaintArtifactResult {
    pub action: ViewportPaintArtifactAction,
    pub artifact: PaintArtifact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportRepaintScope {
    Viewport,
    Document,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewportRepaintPolicy {
    pending_scope: Option<ViewportRepaintScope>,
}

impl ViewportRepaintPolicy {
    pub fn from_pending_scope(scope: Option<ViewportRepaintScope>) -> Self {
        Self {
            pending_scope: scope,
        }
    }

    pub fn scope_for_frame(self, viewport_changed: bool) -> ViewportRepaintScope {
        match (self.pending_scope, viewport_changed) {
            (Some(ViewportRepaintScope::Document), _) => ViewportRepaintScope::Document,
            (Some(ViewportRepaintScope::Viewport), _) => ViewportRepaintScope::Viewport,
            (None, true) => ViewportRepaintScope::Viewport,
            (None, false) => ViewportRepaintScope::Document,
        }
    }
}

pub struct ViewportFrameOutput {
    /// Actual production layout constraint, before retained-key quantization.
    pub layout_viewport_width: f32,
    pub action: Option<PageAction>,
    pub viewport_changed: bool,
    pub requested_followup_render: bool,
    pub native_state_changed: bool,
    pub repaint_scope: ViewportRepaintScope,
    pub retained_layout_result: Option<RetainedLayoutFrameResult>,
    pub retained_paint_result: Option<ViewportPaintArtifactResult>,
}

pub fn execute_viewport_frame<R: ImageProvider, F: FormControlHandler<CoreInputValueStore>>(
    ctx: ViewportCtx<'_, '_, R, F>,
) -> ViewportFrameOutput {
    let ViewportCtx {
        ui,
        style,
        base_url,
        resource_inputs,
        input_values,
        form_controls,
        interaction,
        config,
        fragmentation,
        document_focus,
        control_state,
        repaint_policy,
        retained_layout,
        retained_paint,
    } = ctx;
    let resources = resource_inputs.image_resources;
    let replaced_info = resource_inputs.replaced_elements;
    let viewport_height = CssPx::new(ui.available_height());

    let is_screen = fragmentation == FragmentationContext::Continuous;
    let scroll_area = if fragmentation.page().is_some() {
        ScrollArea::both().id_salt((config.scroll_id_salt, "print"))
    } else {
        ScrollArea::vertical().id_salt(config.scroll_id_salt)
    };
    scroll_area
        .auto_shrink(config.auto_shrink)
        .show(ui, |ui| {
            let available_width = ui.available_width();
            let min_height = ui.available_height().max(config.min_content_height);

            let measurer = EguiTextMeasurer::for_frame(ui.ctx());
            let layout_input = || {
                LayoutPhaseInput::from_style_output(
                    style,
                    available_width,
                    &measurer,
                    Some(replaced_info),
                )
                .with_viewport_height(viewport_height)
                .with_fragmentation(fragmentation)
            };
            let layout_width = layout_input().available_width();
            let layout = || layout_document(layout_input());

            let (layout_output, retained_layout_result) = match retained_layout {
                Some(retained_layout) => {
                    let key = retained_layout.key_seed.for_layout_input(&layout_input());
                    let retained_attempt = retained_layout
                        .reuse_allowed
                        .then_some(retained_layout.retained)
                        .flatten()
                        .filter(|artifact| artifact.key() == key)
                        .map(|artifact| (artifact, artifact.materialize(style.root())));

                    match retained_attempt {
                        Some((artifact, Ok(output))) => (
                            output,
                            Some(RetainedLayoutFrameResult {
                                key,
                                action: RetainedLayoutFrameAction::Reused,
                                artifact: artifact.clone(),
                            }),
                        ),
                        Some((_artifact, Err(_))) => {
                            let output = layout();
                            let artifact = RetainedLayoutArtifact::from_layout_output(key, &output);
                            (
                                output,
                                Some(RetainedLayoutFrameResult {
                                    key,
                                    action: RetainedLayoutFrameAction::ConservativeFallback(
                                        RetainedLayoutFallbackReason::MaterializationFailed,
                                    ),
                                    artifact,
                                }),
                            )
                        }
                        None => {
                            let output = layout();
                            let artifact = RetainedLayoutArtifact::from_layout_output(key, &output);
                            let action = if retained_layout.conservative_dirty_fallback {
                                RetainedLayoutFrameAction::ConservativeFallback(
                                    RetainedLayoutFallbackReason::DirtyLayout,
                                )
                            } else if retained_layout.reuse_allowed
                                && retained_layout.retained.is_none()
                            {
                                RetainedLayoutFrameAction::ConservativeFallback(
                                    RetainedLayoutFallbackReason::MissingRetainedArtifact,
                                )
                            } else if retained_layout.reuse_allowed {
                                RetainedLayoutFrameAction::ConservativeFallback(
                                    RetainedLayoutFallbackReason::KeyMismatch,
                                )
                            } else {
                                RetainedLayoutFrameAction::Recomputed
                            };
                            (
                                output,
                                Some(RetainedLayoutFrameResult {
                                    key,
                                    action,
                                    artifact,
                                }),
                            )
                        }
                    }
                }
                None => (layout(), None),
            };
            let layout_root = layout_output.root();

            let content_size = layout_output.fragmentation_context().page().map_or_else(
                || {
                    Vec2::new(
                        available_width,
                        layout_output.content_height().max(min_height),
                    )
                },
                |page| {
                    let sheet = page.page_box();
                    Vec2::new(sheet.width, sheet.height)
                },
            );
            let (content_rect, resp) = ui.allocate_exact_size(content_size, Sense::hover());

            let painter = ui.painter_at(content_rect);
            let origin = content_rect.min;

            let viewport_width_changed = interaction
                .last_viewport_width
                .map(|w| (w - layout_width).abs() > 0.5)
                .unwrap_or(true);

            let layout_root_size_changed = interaction
                .last_layout_root_size
                .map(|(w, h)| {
                    (w - layout_root.rect.width).abs() > 0.5
                        || (h - layout_root.rect.height).abs() > 0.5
                })
                .unwrap_or(true);

            // A child can move or resize with unchanged root dimensions.
            let layout_changed = viewport_width_changed
                || layout_root_size_changed
                || !retained_layout_result.as_ref().is_some_and(|result| {
                    matches!(result.action, RetainedLayoutFrameAction::Reused)
                });
            let repaint_scope = repaint_policy.scope_for_frame(viewport_width_changed);

            if is_screen && layout_changed {
                interaction.focused_input_rect = None;
            }

            // Keep the focused text control's scroll stable across frames (e.g. resize)
            // and ensure the caret remains visible within the control viewport.
            if is_screen
                && let Some(focus_id) = interaction.focused_node_id
                && let Some(lb) = find_layout_box_by_id(layout_root, focus_id).filter(|lb| {
                    matches!(
                        lb.replaced,
                        Some(ReplacedKind::InputText | ReplacedKind::TextArea)
                    )
                })
            {
                // Fragment placement is refreshed by the completed paint walk.
                // Its current border dimensions are already available from Layout.
                let viewport = lb.rect;

                match lb.replaced {
                    Some(ReplacedKind::InputText) => {
                        sync_input_scroll_for_caret(
                            input_values.inner_mut(),
                            lb,
                            viewport.width.max(1.0),
                            &measurer,
                        );
                    }
                    Some(ReplacedKind::TextArea) => {
                        let (pad_l, pad_r, _pad_t, _pad_b) = input_text_padding(lb.style);
                        let available_text_w = (viewport.width - pad_l - pad_r).max(0.0);
                        let lines = interaction.textarea.ensure_layout_cache(
                            input_values.inner(),
                            focus_id,
                            available_text_w,
                            &measurer,
                            lb.style,
                        );

                        sync_textarea_scroll_for_caret(
                            input_values.inner_mut(),
                            focus_id,
                            viewport.height.max(1.0),
                            lines,
                            &measurer,
                            lb.style,
                        );
                    }
                    _ => {}
                }
            }

            let fragment_rects: RefCell<HashMap<Id, Rectangle>> = RefCell::new(HashMap::new());

            // Paint
            let focused = interaction.focused_node_id.filter(|_| is_screen);
            let active = interaction.active.filter(|_| is_screen);
            let retained_paint_result = {
                let selection = ui.visuals().selection;
                let bg = selection.bg_fill;
                let selection_bg_fill =
                    Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), bg.a().min(96));
                let selection_stroke =
                    Stroke::new(selection.stroke.width.max(2.0), selection.stroke.color);

                let focused_textarea_lines =
                    focused.and_then(|id| interaction.textarea.focused_lines(id));
                let viewport_clip =
                    viewport_repaint_clip(repaint_scope, content_rect, ui.clip_rect());
                let clipped_painter = viewport_clip.map(|clip| painter.with_clip_rect(clip));
                let paint_painter = clipped_painter.as_ref().unwrap_or(&painter);

                let paint_args = PaintArgs {
                    painter: paint_painter,
                    origin,
                    measurer: &measurer,
                    resources,
                    input_values: &*input_values,
                    control_state,
                    focused,
                    focused_textarea_lines,
                    active,
                    selection_bg_fill,
                    selection_stroke,
                    fragment_rects: is_screen.then_some(&fragment_rects),
                };
                let paint_phase_input = PaintPhaseInput::new(&layout_output);
                let retained_reuse = retained_paint.and_then(|retained| {
                    can_reuse_retained_paint(
                        retained.reuse_allowed,
                        retained_layout_result.as_ref().map(|result| result.action),
                    )
                    .then_some(retained.retained)
                    .flatten()
                });
                let (artifact, action) = match retained_reuse {
                    Some(artifact) => (
                        std::borrow::Cow::Borrowed(artifact),
                        ViewportPaintArtifactAction::Reused,
                    ),
                    None => (
                        std::borrow::Cow::Owned(PaintArtifact::from_phase_input(
                            paint_phase_input,
                            &measurer,
                        )),
                        ViewportPaintArtifactAction::Recomputed,
                    ),
                };
                if !paint_recorded(
                    paint_phase_input,
                    &artifact,
                    paint_args,
                    resource_inputs.image_trace,
                ) {
                    // Without a completed walk there is no frame to accept or
                    // fragment map to route against. Browser keeps pending work.
                    return ViewportFrameOutput {
                        layout_viewport_width: layout_width,
                        action: None,
                        viewport_changed: viewport_width_changed,
                        requested_followup_render: false,
                        native_state_changed: false,
                        repaint_scope,
                        retained_layout_result: None,
                        retained_paint_result: None,
                    };
                }
                retained_paint.map(|_| ViewportPaintArtifactResult {
                    action,
                    artifact: artifact.into_owned(),
                })
            };

            // Consume resize evidence only after a completed traversal.
            interaction.last_viewport_width = Some(layout_width);
            interaction.last_layout_root_size =
                Some((layout_root.rect.width, layout_root.rect.height));
            let input_result = if is_screen {
                route_frame_input(FrameInputCtx {
                    ui,
                    resp,
                    content_rect,
                    origin,
                    layout_root,
                    measurer: &measurer,
                    layout_changed,
                    fragment_rects: &fragment_rects,
                    base_url,
                    input_values: input_values.inner_mut(),
                    form_controls,
                    interaction,
                    document_focus,
                })
            } else {
                crate::input::FrameInputResult::default()
            };

            ViewportFrameOutput {
                layout_viewport_width: layout_width,
                action: input_result.action,
                viewport_changed: viewport_width_changed,
                requested_followup_render: input_result.requested_followup_render,
                native_state_changed: input_result.native_state_changed,
                repaint_scope,
                retained_layout_result,
                retained_paint_result,
            }
        })
        .inner
}

fn viewport_repaint_clip(
    scope: ViewportRepaintScope,
    content_rect: Rect,
    viewport_rect: Rect,
) -> Option<Rect> {
    match scope {
        ViewportRepaintScope::Document => None,
        ViewportRepaintScope::Viewport => Some(content_rect.intersect(viewport_rect)),
    }
}

fn can_reuse_retained_paint(
    reuse_allowed: bool,
    retained_layout_action: Option<RetainedLayoutFrameAction>,
) -> bool {
    reuse_allowed
        && matches!(
            retained_layout_action,
            Some(RetainedLayoutFrameAction::Reused)
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Vec2};

    #[test]
    fn repaint_policy_preserves_document_as_conservative_pending_scope() {
        let policy =
            ViewportRepaintPolicy::from_pending_scope(Some(ViewportRepaintScope::Document));

        assert_eq!(
            policy.scope_for_frame(false),
            ViewportRepaintScope::Document
        );
        assert_eq!(policy.scope_for_frame(true), ViewportRepaintScope::Document);
    }

    #[test]
    fn repaint_policy_uses_viewport_for_pending_or_synthesized_viewport_scope() {
        let pending_viewport =
            ViewportRepaintPolicy::from_pending_scope(Some(ViewportRepaintScope::Viewport));
        assert_eq!(
            pending_viewport.scope_for_frame(false),
            ViewportRepaintScope::Viewport
        );

        let no_pending = ViewportRepaintPolicy::from_pending_scope(None);
        assert_eq!(
            no_pending.scope_for_frame(true),
            ViewportRepaintScope::Viewport
        );
        assert_eq!(
            no_pending.scope_for_frame(false),
            ViewportRepaintScope::Document
        );
    }

    #[test]
    fn viewport_repaint_clip_distinguishes_viewport_from_document_scope() {
        let content = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(200.0, 600.0));
        let viewport = Rect::from_min_size(Pos2::new(0.0, 100.0), Vec2::new(200.0, 150.0));

        assert_eq!(
            viewport_repaint_clip(ViewportRepaintScope::Document, content, viewport),
            None
        );
        assert_eq!(
            viewport_repaint_clip(ViewportRepaintScope::Viewport, content, viewport),
            Some(viewport)
        );
    }

    #[test]
    fn retained_paint_reuse_requires_actual_retained_layout_reuse() {
        assert!(can_reuse_retained_paint(
            true,
            Some(RetainedLayoutFrameAction::Reused)
        ));
        assert!(!can_reuse_retained_paint(
            false,
            Some(RetainedLayoutFrameAction::Reused)
        ));
        assert!(!can_reuse_retained_paint(
            true,
            Some(RetainedLayoutFrameAction::Recomputed)
        ));
        assert!(!can_reuse_retained_paint(
            true,
            Some(RetainedLayoutFrameAction::ConservativeFallback(
                RetainedLayoutFallbackReason::KeyMismatch,
            ))
        ));
        assert!(!can_reuse_retained_paint(
            true,
            Some(RetainedLayoutFrameAction::ConservativeFallback(
                RetainedLayoutFallbackReason::MaterializationFailed,
            ))
        ));
        assert!(!can_reuse_retained_paint(true, None));
    }
}
