use std::fmt::Write;

use gfx::input::to_input_id;
use html::internal::{ControlKind, ControlValue, FormGroup, InputKind, OptionValue};

use super::FormControlIndex;
use crate::input_state::DocumentInputState;

impl FormControlIndex {
    pub(crate) fn grouping_debug_snapshot(&self, max_rows: usize) -> String {
        let total = self.grouping.entries.len();
        let mut snapshot = format!("FormGrouping {{ total={total}\n");
        for entry in self.grouping.entries.iter().take(max_rows) {
            match entry {
                FormGroup::Label(label) => writeln!(
                    snapshot,
                    "    node={} kind=Label association={:?}",
                    label.node.0, label.association,
                ),
                FormGroup::Fieldset {
                    node, parent_fieldset, first_legend, disabled_attribute, disabled_by_fieldset,
                } => writeln!(
                    snapshot,
                    "    node={} kind=Fieldset parent={parent_fieldset:?} first_legend={first_legend:?} disabled_attribute={disabled_attribute} disabled_by_fieldset={disabled_by_fieldset:?} disabled={}",
                    node.0, *disabled_attribute || disabled_by_fieldset.is_some(),
                ),
                FormGroup::Legend { node, fieldset } => writeln!(
                    snapshot, "    node={} kind=Legend fieldset={fieldset:?}", node.0,
                ),
            }.expect("writing to String");
        }
        if total > max_rows {
            writeln!(snapshot, "    omitted={}", total - max_rows).expect("writing to String");
        }
        snapshot.push('}');
        snapshot
    }

    pub(crate) fn native_rendering_debug_snapshot(
        &self,
        input: &DocumentInputState,
        max_rows: usize,
    ) -> String {
        use css::NativeSelectorStateProvider;
        use gfx::paint::ControlPaintStateProvider;

        let selector = super::ControlSelectorState {
            controls: self,
            input,
        };
        let paint = self.paint_state(&input.option_picks);
        let total = self.controls.len();
        let mut snapshot = format!("NativeControlRendering {{ total={total}\n");
        for control in self.controls.iter().take(max_rows) {
            let node = control.node;
            let state = selector.native_selector_state(node);
            let presentation = paint.control_paint_state(node);
            let matches = state
                .matching_pseudo_classes()
                .collect::<Vec<_>>()
                .join(",");
            writeln!(
                snapshot,
                "    node={} kind={:?} matches=[{matches}] paint(disabled={} readonly={} focused={} selected_label={})",
                node.0, control.kind, presentation.disabled, presentation.readonly, state.focused,
                presentation.selected_label.is_some(),
            )
            .expect("writing to String");
        }
        if total > max_rows {
            writeln!(snapshot, "    omitted={}", total - max_rows).expect("writing to String");
        }
        snapshot.push('}');
        snapshot
    }

    pub(crate) fn state_debug_snapshot(
        &self,
        input: &DocumentInputState,
        max_rows: usize,
    ) -> String {
        let store = &input.input_values;
        let total = self.controls.len();
        let mut snapshot = format!("FormControlState {{ total={total}\n");
        for control in self.controls.iter().take(max_rows) {
            let id = control.node;
            write!(
                snapshot,
                "    node={} kind={:?} named={} disabled={} readonly={} required={}",
                id.0,
                control.kind,
                control.name.is_some(),
                control.disabled,
                control.readonly,
                control.required,
            )
            .expect("writing to String");
            if let Some(fieldset) = control.fieldset {
                write!(snapshot, " fieldset={}", fieldset.0).expect("writing to String");
            }
            match &control.value {
                ControlValue::Editable { default, .. } => {
                    let current = store.get(id);
                    write!(
                        snapshot,
                        " mode=value default={} current={} dirty={}",
                        redacted(default),
                        current.map_or("absent", redacted),
                        store.inner().is_value_dirty(to_input_id(id)),
                    ).expect("writing to String");
                    if control.is_text_control() {
                        match store.caret(id) {
                            Some(_) if control.kind == ControlKind::Input(InputKind::Password)
                                && current.is_some_and(|value| !value.is_empty()) => {
                                write!(snapshot, " caret=redacted")
                            }
                            Some(caret) => write!(snapshot, " caret={caret}"),
                            None => write!(snapshot, " caret=absent"),
                        }
                    } else {
                        Ok(())
                    }
                }
                ControlValue::Default(value) => write!(snapshot, " mode=default value={}", redacted(value)),
                ControlValue::DefaultOn { value, default_checked } => write!(
                    snapshot,
                    " mode=default/on value={} default_checked={} checked={}",
                    redacted(value), default_checked, store.is_checked(id),
                ),
                ControlValue::Select { multiple } => write!(snapshot, " multiple={multiple}"),
                ControlValue::Option { select, value, default_selected, selected } => {
                    let selected = input.option_selected(id, *select, *selected);
                    write!(
                        snapshot,
                        " select={select:?} value={} default_selected={default_selected} selected={selected}",
                        match value {
                            OptionValue::Attribute(value) => redacted(value),
                            OptionValue::DescendantText => "descendant-text",
                        },
                    )
                }
                ControlValue::Unsupported => Ok(()),
            }.expect("writing to String");
            snapshot.push('\n');
        }
        if total > max_rows {
            writeln!(snapshot, "    omitted={}", total - max_rows).expect("writing to String");
        }
        snapshot.push('}');
        snapshot
    }
}

fn redacted(value: &str) -> &'static str {
    if value.is_empty() {
        "empty"
    } else {
        "redacted"
    }
}
