use super::super::InteractionState;
use crate::EguiTextMeasurer;
use crate::text_control::consume_focus_nav_keys;
use egui::{Event, Key, Ui};
use input_core::{InputStore, TextEditCommand};
use layout::{HitKind, LayoutBox, Rectangle, ReplacedKind};

pub(super) fn handle_focused_keyboard_input<
    S: InputStore + ?Sized,
    F: super::FormControlHandler<S>,
>(
    ui: &mut Ui,
    layout_root: &LayoutBox<'_, '_>,
    measurer: &EguiTextMeasurer,
    input_values: &mut S,
    form_controls: &F,
    interaction: &mut InteractionState,
) -> bool {
    let Some(focus_id) = interaction.focused_node_id else {
        return false;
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
        return false;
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

    ui.input_mut(|i| {
        consume_focus_nav_keys(i);

        if matches!(focused_kind, Some(HitKind::Checkbox | HitKind::Radio)) {
            i.consume_key(egui::Modifiers::NONE, Key::Space);
            i.consume_key(egui::Modifiers::SHIFT, Key::Space);
        }
    });

    // Vertical caret movement can shape text. Never re-enter egui's Context
    // while holding its input lock, even on a nominal cache hit.
    let mut cursor = 0;
    while let Some(event) = ui.input(|input| {
        while let Some(event) = input.events.get(cursor) {
            cursor += 1;
            if matches!(event, Event::Text(_) | Event::Key { pressed: true, .. }) {
                return Some(event.clone());
            }
        }
        None
    }) {
        let evt = &event;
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
                        let paired_newline = ui.input(|input| {
                            input.events[cursor..].iter().find(|event| matches!(
                                event,
                                Event::Text(_) | Event::Key { pressed: true, .. }
                            )).is_some_and(|event| matches!(
                                event, Event::Text(text) if matches!(text.as_str(), "\n" | "\r" | "\r\n")
                            ))
                        });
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
            Some(HitKind::Checkbox) => {
                if handled_activation {
                    continue;
                }
                match evt {
                    Event::Text(t) if t == " " => {
                        handled_activation = true;
                        non_text_state_changed |= super::actions::activate_checkbox(
                            input_values,
                            focus_id,
                            interaction,
                            activation_rect,
                        );
                    }
                    Event::Key {
                        key: Key::Space,
                        pressed: true,
                        ..
                    } => {
                        handled_activation = true;
                        non_text_state_changed |= super::actions::activate_checkbox(
                            input_values,
                            focus_id,
                            interaction,
                            activation_rect,
                        );
                    }
                    _ => {}
                }
            }
            Some(HitKind::Radio) => {
                if handled_activation {
                    continue;
                }
                match evt {
                    Event::Text(t) if t == " " => {
                        handled_activation = true;
                        non_text_state_changed |= super::actions::activate_radio(
                            form_controls,
                            input_values,
                            focus_id,
                            interaction,
                            activation_rect,
                        );
                    }
                    Event::Key {
                        key: Key::Space,
                        pressed: true,
                        ..
                    } => {
                        handled_activation = true;
                        non_text_state_changed |= super::actions::activate_radio(
                            form_controls,
                            input_values,
                            focus_id,
                            interaction,
                            activation_rect,
                        );
                    }
                    _ => {}
                }
            }
            _ => {}
        }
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

    changed
}
