use super::super::{InteractionState, to_input_id};
use super::{control_focus_rect, editable_layout_box};
use crate::EguiTextMeasurer;
use egui::{Rect, Sense, Ui};
use input_core::InputStore;
use layout::{HitKind, LayoutBox, ReplacedKind};

pub(super) fn handle_focusable_pointer_press<S: InputStore + ?Sized>(
    ui: &mut Ui,
    layout_root: &LayoutBox<'_, '_>,
    measurer: &EguiTextMeasurer,
    input_values: &mut S,
    interaction: &mut InteractionState,
    hit: &layout::hit_test::HitResult,
) {
    match hit.kind {
        HitKind::Input => {
            input_values.ensure_initial(to_input_id(hit.node_id), String::new());
        }
        HitKind::Checkbox | HitKind::Radio => {
            input_values.ensure_initial_checked(to_input_id(hit.node_id), false);
        }
        _ => {}
    }
    interaction.change_focus(
        input_values,
        Some((hit.node_id, Some(hit.kind), Some(hit.fragment_rect))),
    );

    let egui_focus_id = ui.make_persistent_id("document-focus");
    interaction.toolkit_focus_id = Some(egui_focus_id);
    ui.memory_mut(|mem| mem.request_focus(egui_focus_id));

    if matches!(hit.kind, HitKind::Input)
        && let Some(lb) = editable_layout_box(layout_root, hit.node_id)
    {
        let selecting = ui.input(|i| i.modifiers.shift);

        match lb.replaced {
            Some(ReplacedKind::InputText) => super::text_input::place_caret_from_pointer_hit(
                input_values,
                hit,
                measurer,
                lb,
                selecting,
            ),
            Some(ReplacedKind::TextArea) => super::textarea::place_caret_from_pointer_hit(
                input_values,
                interaction,
                hit,
                measurer,
                lb.style,
                selecting,
            ),
            _ => {}
        }
    }
}

pub(super) fn maintain_egui_focus_bridge(
    ui: &mut Ui,
    content_rect: Rect,
    origin: egui::Pos2,
    layout_root: &LayoutBox<'_, '_>,
    interaction: &mut InteractionState,
    has_tab_stops: bool,
    consumed_tab: bool,
) {
    let egui_focus_id = ui.make_persistent_id("document-focus");
    interaction.toolkit_focus_id = Some(egui_focus_id);
    if interaction.focused_node_id.is_none() && !has_tab_stops {
        ui.memory_mut(|mem| mem.surrender_focus(egui_focus_id));
        return;
    }

    let rect = control_focus_rect(content_rect, origin, layout_root, interaction);
    // egui resolves traversal before widgets consume events. Register the
    // bridge without departing from it when the page already handled Tab.
    if consumed_tab {
        ui.memory_mut(|mem| mem.surrender_focus(egui_focus_id));
    }
    ui.interact(rect, egui_focus_id, Sense::focusable_noninteractive());
    ui.memory_mut(|mem| {
        if consumed_tab || mem.focused().is_none() {
            mem.request_focus(egui_focus_id);
        }
        mem.set_focus_lock_filter(
            egui_focus_id,
            egui::EventFilter {
                tab: has_tab_stops,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            },
        );
    });
}
