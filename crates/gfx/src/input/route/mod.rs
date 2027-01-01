mod actions;
mod focus;
mod hover;
mod keyboard;
mod pointer;
mod text_input;
mod textarea;
mod types;

pub(crate) use types::FrameInputCtx;
pub use types::{DocumentFocusHandler, FormControlHandler};

use super::{InteractionState, PageAction};
use egui::Rect;
use html::internal::Id;
use input_core::InputStore;
use layout::{LayoutBox, Rectangle};
use std::cell::RefCell;
use std::collections::HashMap;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct FrameInputResult {
    pub(crate) action: Option<PageAction>,
    pub(crate) requested_followup_render: bool,
    pub(crate) native_state_changed: bool,
}

pub(crate) fn route_frame_input<S: InputStore + ?Sized, F: FormControlHandler<S>>(
    ctx: FrameInputCtx<'_, '_, '_, '_, S, F>,
) -> FrameInputResult {
    let FrameInputCtx {
        ui,
        resp,
        content_rect,
        origin,
        layout_root,
        measurer,
        layout_changed,
        fragment_rects,
        base_url,
        input_values,
        form_controls,
        interaction,
        mut document_focus,
    } = ctx;

    let mut request_repaint = false;
    let focus_before_pointer = interaction.focused_node_id;

    refresh_focused_input_rect(interaction, fragment_rects, layout_changed);
    hover::update_hover_and_cursor(hover::HoverCtx {
        ui,
        resp: &resp,
        content_rect,
        origin,
        layout_root,
        measurer,
        layout_changed,
        interaction,
    });

    request_repaint |= pointer::handle_pointer_press(
        pointer::PointerCtx {
            ui,
            resp: &resp,
            content_rect,
            origin,
            layout_root,
            measurer,
        },
        input_values,
        form_controls,
        interaction,
        document_focus.as_deref(),
    );

    request_repaint |= pointer::handle_pointer_drag(
        pointer::PointerCtx {
            ui,
            resp: &resp,
            content_rect,
            origin,
            layout_root,
            measurer,
        },
        layout_changed,
        fragment_rects,
        input_values,
        interaction,
    );

    let release = pointer::handle_pointer_release(
        pointer::PointerCtx {
            ui,
            resp: &resp,
            content_rect,
            origin,
            layout_root,
            measurer,
        },
        base_url,
        input_values,
        form_controls,
        interaction,
        document_focus.as_deref(),
    );
    request_repaint |= release.request_repaint;
    let action = release.action;
    let mut control_changed = release.control_changed;

    if focus_before_pointer != interaction.focused_node_id {
        if let Some(focus) = &mut document_focus {
            focus.pointer_focus_changed();
        }
        request_repaint = true;
    }

    let has_tab_stops = document_focus
        .as_ref()
        .is_some_and(|focus| focus.has_tab_stops());
    let consumed_tab = if interaction.accepts_page_keys(ui.ctx()) && ui.input(|input| input.focused)
    {
        let (keyboard_changes, consumed_tab) = keyboard::route_keyboard_input(
            ui,
            layout_root,
            measurer,
            input_values,
            form_controls,
            interaction,
            document_focus,
        );
        request_repaint |= keyboard_changes.repaint;
        control_changed |= keyboard_changes.control_changed;
        consumed_tab
    } else {
        false
    };
    focus::maintain_egui_focus_bridge(
        ui,
        content_rect,
        origin,
        layout_root,
        interaction,
        has_tab_stops,
        consumed_tab,
    );

    FrameInputResult {
        action,
        requested_followup_render: request_repaint,
        native_state_changed: control_changed
            || focus_before_pointer != interaction.focused_node_id,
    }
}

pub(super) fn refresh_focused_input_rect(
    interaction: &mut InteractionState,
    fragment_rects: &RefCell<HashMap<Id, Rectangle>>,
    layout_changed: bool,
) {
    // Prefer the painted fragment rect for the focused control when available.
    if let Some(focus_id) = interaction.focused_node_id {
        if let Some(r) = fragment_rects.borrow().get(&focus_id).copied() {
            interaction.focused_input_rect = Some(r);
        } else if layout_changed {
            interaction.focused_input_rect = None;
        }
    }
}

pub(super) fn editable_layout_box<'layout, 'dom>(
    layout_root: &'layout LayoutBox<'layout, 'dom>,
    node_id: Id,
) -> Option<&'layout LayoutBox<'layout, 'dom>> {
    crate::text_control::find_layout_box_by_id(layout_root, node_id).filter(|lb| {
        matches!(
            lb.replaced,
            Some(layout::ReplacedKind::InputText | layout::ReplacedKind::TextArea)
        )
    })
}

pub(super) fn control_focus_rect(
    content_rect: Rect,
    origin: egui::Pos2,
    layout_root: &LayoutBox<'_, '_>,
    interaction: &InteractionState,
) -> Rect {
    if let Some(fr) = interaction.focused_input_rect {
        return Rect::from_min_size(
            egui::Pos2 {
                x: origin.x + fr.x,
                y: origin.y + fr.y,
            },
            egui::Vec2 {
                x: fr.width.max(1.0),
                y: fr.height.max(1.0),
            },
        );
    }

    if let Some(focus_id) = interaction.focused_node_id
        && let Some(lb) =
            crate::text_control::find_layout_box_by_id(layout_root, focus_id).filter(|lb| {
                matches!(
                    lb.replaced,
                    Some(
                        layout::ReplacedKind::InputText
                            | layout::ReplacedKind::TextArea
                            | layout::ReplacedKind::InputCheckbox
                            | layout::ReplacedKind::InputRadio
                    )
                )
            })
    {
        return Rect::from_min_size(
            egui::Pos2 {
                x: origin.x + lb.rect.x,
                y: origin.y + lb.rect.y,
            },
            egui::Vec2 {
                x: lb.rect.width.max(1.0),
                y: lb.rect.height.max(1.0),
            },
        );
    }

    content_rect
}

pub(super) type FragmentRects = RefCell<HashMap<Id, Rectangle>>;
