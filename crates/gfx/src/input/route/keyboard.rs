use super::super::InteractionState;
use crate::EguiTextMeasurer;
use egui::{Event, Key, Ui};
use input_core::{InputStore, TextEditCommand};
use layout::{HitKind, LayoutBox, Rectangle, ReplacedKind};

#[derive(Default)]
pub(super) struct KeyboardChanges {
    pub(super) repaint: bool,
    pub(super) control_changed: bool,
}

impl KeyboardChanges {
    fn extend(&mut self, other: Self) {
        self.repaint |= other.repaint;
        self.control_changed |= other.control_changed;
    }
}

pub(super) fn route_keyboard_input<S: InputStore + ?Sized, F: super::FormControlHandler<S>>(
    ui: &mut Ui,
    layout_root: &LayoutBox<'_, '_>,
    measurer: &EguiTextMeasurer,
    input_values: &mut S,
    form_controls: &F,
    interaction: &mut InteractionState,
    mut document_focus: Option<&mut dyn super::DocumentFocusHandler<S>>,
) -> (KeyboardChanges, bool) {
    let tabs_belong_to_page = document_focus
        .as_ref()
        .is_some_and(|focus| focus.has_tab_stops());
    if !tabs_belong_to_page && interaction.focused_node_id.is_none() {
        return (KeyboardChanges::default(), false);
    }

    // Shape text and move focus outside egui's input lock. Each run of
    // events goes to the element focused before the next Tab key.
    let events = ui.input_mut(|input| {
        let events: Vec<_> = input
            .events
            .iter()
            .filter(|event| matches!(event, Event::Text(_) | Event::Key { pressed: true, .. }))
            .cloned()
            .collect();
        if tabs_belong_to_page {
            input.events.retain(|event| tab_direction(event).is_none());
        }
        events
    });

    let mut start = 0;
    let mut changes = KeyboardChanges::default();
    if tabs_belong_to_page && let Some(focus) = &mut document_focus {
        for (position, event) in events.iter().enumerate() {
            if let Some(backward) = tab_direction(event) {
                changes.extend(handle_focused_keyboard_input(
                    ui,
                    layout_root,
                    measurer,
                    input_values,
                    form_controls,
                    interaction,
                    &events[start..position],
                ));
                changes.repaint |= focus.step(input_values, interaction, backward);
                start = position + 1;
            }
        }
    }
    changes.extend(handle_focused_keyboard_input(
        ui,
        layout_root,
        measurer,
        input_values,
        form_controls,
        interaction,
        &events[start..],
    ));
    (changes, start != 0)
}

fn tab_direction(event: &Event) -> Option<bool> {
    match event {
        Event::Key {
            key: Key::Tab,
            pressed: true,
            modifiers,
            ..
        } if !(modifiers.alt || modifiers.ctrl || modifiers.command || modifiers.mac_cmd) => {
            Some(modifiers.shift)
        }
        _ => None,
    }
}

fn handle_focused_keyboard_input<S: InputStore + ?Sized, F: super::FormControlHandler<S>>(
    ui: &mut Ui,
    layout_root: &LayoutBox<'_, '_>,
    measurer: &EguiTextMeasurer,
    input_values: &mut S,
    form_controls: &F,
    interaction: &mut InteractionState,
    events: &[Event],
) -> KeyboardChanges {
    if events.is_empty() {
        return KeyboardChanges::default();
    }
    let Some(focus_id) = interaction.focused_node_id else {
        return KeyboardChanges::default();
    };

    let mut value_changed = false;
    let mut caret_or_selection_changed = false;
    let mut non_text_state_changed = false;
    let mut handled_activation = false;

    let focused_kind = interaction.focused_kind;
    let focused_layout = crate::text_control::find_layout_box_by_id(layout_root, focus_id);
    let is_textarea = focused_layout.is_some_and(|lb| lb.replaced == Some(ReplacedKind::TextArea));
    let text_layout = focused_layout.filter(|lb| {
        matches!(
            lb.replaced,
            Some(ReplacedKind::InputText | ReplacedKind::TextArea)
        )
    });
    if focused_kind == Some(HitKind::Input)
        && (text_layout.is_none() || !form_controls.accepts_text_focus(focus_id))
    {
        return KeyboardChanges::default();
    }
    let activation_rect = interaction
        .focused_input_rect
        .or_else(|| focused_layout.map(|lb| lb.rect))
        .unwrap_or(Rectangle {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        });

    ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape));

    for (position, evt) in events.iter().enumerate() {
        match focused_kind {
            Some(HitKind::Input) => {
                let edit = match evt {
                    Event::Text(text) => Some(TextEditCommand::Insert(text)),
                    Event::Key {
                        key: Key::Backspace,
                        ..
                    } => Some(TextEditCommand::Backspace),
                    Event::Key {
                        key: Key::Delete, ..
                    } => Some(TextEditCommand::Delete),
                    Event::Key {
                        key: Key::Enter, ..
                    } if is_textarea => {
                        // Hosts can send a text newline immediately after the Enter key.
                        // Pair these events without swallowing an independent multiline insert.
                        let paired_newline = matches!(
                            events.get(position + 1),
                            Some(Event::Text(text)) if matches!(text.as_str(), "\n" | "\r" | "\r\n")
                        );
                        (!paired_newline).then_some(TextEditCommand::Insert("\n"))
                    }
                    _ => None,
                };
                if let Some(command) = edit {
                    let changed = form_controls.on_text_edit(input_values, focus_id, command);
                    value_changed |= changed;
                    if changed {
                        interaction.text_edit_applied(focus_id);
                    }
                } else if let Event::Key { key, modifiers, .. } = evt {
                    let moved = super::text_input::handle_caret_key(
                        input_values,
                        focus_id,
                        *key,
                        *modifiers,
                    );
                    caret_or_selection_changed |= moved;
                    if is_textarea {
                        if moved {
                            interaction.textarea.clear_preferred_x();
                        } else if matches!(key, Key::ArrowUp | Key::ArrowDown) {
                            let delta = if *key == Key::ArrowUp { -1 } else { 1 };
                            caret_or_selection_changed |= super::textarea::move_caret_vertically(
                                input_values,
                                interaction,
                                layout_root,
                                focus_id,
                                delta,
                                measurer,
                                *modifiers,
                            );
                        }
                    }
                }
            }
            Some(kind @ (HitKind::Checkbox | HitKind::Radio)) => {
                let space = matches!(evt, Event::Text(text) if text == " ")
                    || matches!(
                        evt,
                        Event::Key {
                            key: Key::Space,
                            ..
                        }
                    );
                if space && !handled_activation {
                    handled_activation = true;
                    non_text_state_changed |= super::actions::activate_checkable(
                        form_controls,
                        input_values,
                        focus_id,
                        kind,
                        interaction,
                        activation_rect,
                    );
                }
            }
            _ => {}
        }
    }

    // egui removes consumed key events from the input list. Let the control
    // see them before preventing other widgets from handling Space.
    if matches!(focused_kind, Some(HitKind::Checkbox | HitKind::Radio)) {
        ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, Key::Space);
            i.consume_key(egui::Modifiers::SHIFT, Key::Space);
        });
    }

    let changed = value_changed || caret_or_selection_changed || non_text_state_changed;
    let needs_text_scroll_sync = value_changed || caret_or_selection_changed;

    if needs_text_scroll_sync && let Some(lb) = text_layout {
        let viewport = lb.rect;
        match lb.replaced {
            Some(ReplacedKind::InputText) => {
                super::text_input::sync_after_edit(input_values, viewport.width, measurer, lb)
            }
            Some(ReplacedKind::TextArea) => super::textarea::sync_after_edit(
                input_values,
                interaction,
                focus_id,
                viewport,
                measurer,
                lb.style,
            ),
            _ => {}
        }
    }

    KeyboardChanges {
        repaint: changed,
        control_changed: value_changed || non_text_state_changed,
    }
}
