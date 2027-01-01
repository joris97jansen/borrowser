use super::super::to_input_id;
use crate::EguiTextMeasurer;
use crate::text_control::{set_input_caret_from_viewport_x, sync_input_scroll_for_caret};
use crate::util::input_text_padding;
use input_core::InputStore;

pub(super) fn place_caret_from_pointer_hit<S: InputStore + ?Sized>(
    input_values: &mut S,
    hit: &layout::hit_test::HitResult,
    measurer: &EguiTextMeasurer,
    layout: &layout::LayoutBox<'_, '_>,
    selecting: bool,
) {
    let (pad_l, _pad_r, _pad_t, _pad_b) = input_text_padding(layout.style);
    let x_in_viewport = (hit.local_pos.0 - pad_l).max(0.0);
    set_input_caret_from_viewport_x(input_values, layout, x_in_viewport, selecting, measurer);
    sync_input_scroll_for_caret(
        input_values,
        layout,
        hit.fragment_rect.width.max(1.0),
        measurer,
    );
}

pub(super) fn drag_selection<S: InputStore + ?Sized>(
    input_values: &mut S,
    local_x: f32,
    viewport_width: f32,
    measurer: &EguiTextMeasurer,
    layout: &layout::LayoutBox<'_, '_>,
) {
    let (pad_l, _pad_r, _pad_t, _pad_b) = input_text_padding(layout.style);
    set_input_caret_from_viewport_x(
        input_values,
        layout,
        (local_x - pad_l).max(0.0),
        true,
        measurer,
    );
    sync_input_scroll_for_caret(input_values, layout, viewport_width.max(1.0), measurer);
}

pub(super) fn sync_after_edit<S: InputStore + ?Sized>(
    input_values: &mut S,
    viewport_width: f32,
    measurer: &EguiTextMeasurer,
    layout: &layout::LayoutBox<'_, '_>,
) {
    sync_input_scroll_for_caret(input_values, layout, viewport_width.max(1.0), measurer);
}

pub(super) fn handle_caret_key<S: InputStore + ?Sized>(
    input_values: &mut S,
    focus_id: html::internal::Id,
    key: egui::Key,
    modifiers: egui::Modifiers,
) -> bool {
    match key {
        egui::Key::ArrowLeft => {
            input_values.move_caret_left(to_input_id(focus_id), modifiers.shift);
            true
        }
        egui::Key::ArrowRight => {
            input_values.move_caret_right(to_input_id(focus_id), modifiers.shift);
            true
        }
        egui::Key::Home => {
            input_values.move_caret_to_start(to_input_id(focus_id), modifiers.shift);
            true
        }
        egui::Key::End => {
            input_values.move_caret_to_end(to_input_id(focus_id), modifiers.shift);
            true
        }
        egui::Key::A if modifiers.command || modifiers.ctrl => {
            input_values.select_all(to_input_id(focus_id));
            true
        }
        _ => false,
    }
}
