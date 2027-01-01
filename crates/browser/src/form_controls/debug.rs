use std::fmt::Write;

use gfx::input::to_input_id;
use html::internal::{ControlKind, ControlValue, InputKind, OptionValue};

use super::FormControlIndex;
use crate::input_state::DocumentInputState;

impl FormControlIndex {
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
                    let selected = select
                        .and_then(|select| input.option_picks.get(&select))
                        .map_or(*selected, |picked| *picked == id);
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
