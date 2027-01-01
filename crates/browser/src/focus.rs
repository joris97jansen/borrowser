use std::{collections::HashMap, fmt::Write};

use css::{Display, StyledNode};
use gfx::input::{DocumentFocusHandler, InteractionState};
use html::{
    ElementNamespace,
    internal::{ControlKind, Id, InputKind, parse_tabindex},
};
use input_core::InputStore;
use layout::HitKind;

use crate::{form_controls::FormControlIndex, input_state::DocumentInputState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusDirection {
    Forward,
    Backward,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum FocusReason {
    Direct,
    Next,
    Previous,
    Autofocus,
    Pointer,
    Ineligible,
}

#[derive(Clone, Copy, Debug)]
struct FocusArea {
    tabindex: Option<i32>,
    // GFX needs to know which focus targets accept control-specific input.
    kind: Option<HitKind>,
}

#[derive(Clone, Copy, Debug)]
enum FocusExclusion {
    Disabled,
    Hidden,
    Inert,
    Unsupported,
    InvalidTabindex,
    NotFocusable,
}

#[derive(Default, Debug)]
struct FocusIndex {
    rows: Vec<FocusRow>,
    areas: HashMap<Id, usize>,
    // Indices into rows, which are always in tree order.
    tab_order: Vec<usize>,
    autofocus: Option<Id>,
}

#[derive(Debug)]
struct FocusRow {
    node: Id,
    area: Result<FocusArea, FocusExclusion>,
    tab_position: Option<usize>,
}

impl FocusIndex {
    fn build(root: &StyledNode<'_>, controls: &FormControlIndex) -> Self {
        let mut index = Self::default();
        let mut pending = vec![(root, None)];
        while let Some((styled, ancestor_exclusion)) = pending.pop() {
            let node = styled.node;
            let name = node
                .element()
                .filter(|element| element.namespace() == ElementNamespace::Html)
                .map(|element| element.name());
            let exclusion = ancestor_exclusion.or_else(|| {
                if name.is_some() && node.has_attr("inert") {
                    Some(FocusExclusion::Inert)
                } else if styled.style.display() == Display::None {
                    Some(FocusExclusion::Hidden)
                } else {
                    None
                }
            });
            let control = controls.control(styled.node_id);
            let authored_tabindex = node.attr("tabindex");
            let autofocus = node.has_attr("autofocus");
            let link = name == Some("a") && node.has_attr("href");
            if control.is_some() || authored_tabindex.is_some() || autofocus || link {
                let area = focus_area(
                    name.is_some(),
                    exclusion.or_else(|| {
                        (matches!(name, Some("fieldset" | "optgroup")) && node.has_attr("disabled"))
                            .then_some(FocusExclusion::Disabled)
                    }),
                    control.map(|control| (control.kind, control.disabled)),
                    link,
                    authored_tabindex,
                );
                let position = index.rows.len();
                if let Ok(area) = area {
                    index.areas.insert(styled.node_id, position);
                    if area.tabindex.unwrap_or_default() >= 0 {
                        index.tab_order.push(position);
                    }
                    if autofocus && index.autofocus.is_none() {
                        index.autofocus = Some(styled.node_id);
                    }
                }
                index.rows.push(FocusRow {
                    node: styled.node_id,
                    area,
                    tab_position: None,
                });
            }
            pending.extend(styled.children.iter().rev().map(|child| (child, exclusion)));
        }

        index.tab_order.sort_unstable_by_key(|&row| {
            let tabindex = index.rows[row]
                .area
                .expect("tab order contains focusable areas")
                .tabindex
                .unwrap_or_default();
            (tabindex == 0, tabindex, row)
        });
        for (tab_position, &row) in index.tab_order.iter().enumerate() {
            index.rows[row].tab_position = Some(tab_position);
        }
        index
    }

    fn area(&self, node: Id) -> Option<FocusArea> {
        self.rows[*self.areas.get(&node)?].area.ok()
    }

    fn next(&self, active: Option<Id>, direction: FocusDirection) -> Option<Id> {
        let &first = self.tab_order.first()?;
        let &last = self.tab_order.last()?;
        let active = active.and_then(|id| self.areas.get(&id).copied());
        let next = match (active, direction) {
            (None, FocusDirection::Forward) => first,
            (None, FocusDirection::Backward) => last,
            (Some(row), FocusDirection::Forward) => {
                if let Some(position) = self.rows[row].tab_position {
                    self.tab_order.get(position + 1).copied().unwrap_or(first)
                } else {
                    // A directly focused negative tabindex starts from its DOM position.
                    self.tab_order
                        .iter()
                        .copied()
                        .filter(|&candidate| candidate > row)
                        .min()
                        .unwrap_or(first)
                }
            }
            (Some(row), FocusDirection::Backward) => {
                if let Some(position) = self.rows[row].tab_position {
                    position
                        .checked_sub(1)
                        .map_or(last, |pos| self.tab_order[pos])
                } else {
                    self.tab_order
                        .iter()
                        .copied()
                        .filter(|&candidate| candidate < row)
                        .max()
                        .unwrap_or(last)
                }
            }
        };
        Some(self.rows[next].node)
    }
}

fn focus_area(
    html_element: bool,
    exclusion: Option<FocusExclusion>,
    control: Option<(ControlKind, bool)>,
    link: bool,
    authored_tabindex: Option<&str>,
) -> Result<FocusArea, FocusExclusion> {
    use FocusExclusion::*;
    if let Some(reason) = exclusion {
        return Err(reason);
    }
    if !html_element {
        return Err(Unsupported);
    }

    let tabindex = authored_tabindex.and_then(parse_tabindex);
    let kind = match control {
        Some((_, true)) => return Err(Disabled),
        Some((ControlKind::Input(InputKind::Hidden), _)) => return Err(Hidden),
        Some((ControlKind::Option | ControlKind::Input(InputKind::Unsupported), _)) => {
            return Err(Unsupported);
        }
        Some((ControlKind::Input(kind), _)) if kind.is_text_control() => Some(HitKind::Input),
        Some((ControlKind::Textarea, _)) => Some(HitKind::Input),
        Some((ControlKind::Input(InputKind::Checkbox), _)) => Some(HitKind::Checkbox),
        Some((ControlKind::Input(InputKind::Radio), _)) => Some(HitKind::Radio),
        Some((ControlKind::Button(_) | ControlKind::Input(InputKind::Button(_)), _)) => {
            Some(HitKind::Button)
        }
        Some((ControlKind::Select | ControlKind::Input(InputKind::Number), _)) => None,
        Some((ControlKind::Input(_), _)) => return Err(Unsupported),
        None if link => Some(HitKind::Link),
        None if tabindex.is_some() => None,
        None if authored_tabindex.is_some() => return Err(InvalidTabindex),
        None => return Err(NotFocusable),
    };
    Ok(FocusArea { kind, tabindex })
}

#[derive(Default, Debug)]
pub(crate) struct DocumentFocus {
    index: FocusIndex,
    style_revision: Option<u64>,
    pub(crate) reason: Option<FocusReason>,
    pub(crate) autofocus_ready: bool,
    autofocus_processed: bool,
}

impl DocumentFocus {
    pub(crate) fn invalidate_index(&mut self) {
        self.style_revision = None;
        self.index = FocusIndex::default();
    }

    pub(crate) fn contains(&self, node: Id) -> bool {
        self.index.areas.contains_key(&node)
    }

    pub(crate) fn debug_snapshot(&self, active: Option<Id>, max_rows: usize) -> String {
        let index = &self.index;
        let mut output = format!(
            "DocumentFocus {{ active={active:?} reason={:?} indexed={} candidates={} tab_stops={}\n",
            self.reason,
            self.style_revision.is_some(),
            index.rows.len(),
            index.tab_order.len()
        );
        for row in index.rows.iter().take(max_rows) {
            match row.area {
                Ok(area) => writeln!(
                    output,
                    "    node={} tabindex={:?} tab_position={:?}",
                    row.node.0, area.tabindex, row.tab_position
                ),
                Err(reason) => writeln!(output, "    node={} skipped={reason:?}", row.node.0),
            }
            .expect("writing to String");
        }
        if index.rows.len() > max_rows {
            writeln!(output, "    omitted={}", index.rows.len() - max_rows)
                .expect("writing to String");
        }
        output.push('}');
        output
    }
}

impl DocumentInputState {
    pub(crate) fn reconcile_focus(
        &mut self,
        style_revision: u64,
        root: &StyledNode<'_>,
        controls: &FormControlIndex,
    ) -> bool {
        if self.focus.style_revision == Some(style_revision) {
            return false;
        }
        self.focus.index = FocusIndex::build(root, controls);
        self.focus.style_revision = Some(style_revision);

        if let Some(active) = self.interaction.focused_node_id {
            match self.focus.index.area(active) {
                None => return self.set_document_focus(None, FocusReason::Ineligible),
                Some(area) if area.kind != self.interaction.focused_kind => {
                    return self.interaction.change_focus(
                        self.input_values.inner_mut(),
                        Some((active, area.kind, None)),
                    );
                }
                _ => {}
            }
        }
        false
    }

    pub(crate) fn set_document_focus(&mut self, node: Option<Id>, reason: FocusReason) -> bool {
        self.focus.set(
            self.input_values.inner_mut(),
            &mut self.interaction,
            node,
            reason,
        )
    }

    pub(crate) fn step_focus(&mut self, direction: FocusDirection) -> bool {
        self.focus.move_sequentially(
            self.input_values.inner_mut(),
            &mut self.interaction,
            direction,
        )
    }

    pub(crate) fn run_autofocus(&mut self) -> bool {
        if !self.focus.autofocus_ready || self.focus.autofocus_processed {
            return false;
        }
        self.focus.autofocus_processed = true;
        self.focus
            .index
            .autofocus
            .is_some_and(|node| self.set_document_focus(Some(node), FocusReason::Autofocus))
    }
}

impl DocumentFocus {
    fn set(
        &mut self,
        store: &mut (impl InputStore + ?Sized),
        interaction: &mut InteractionState,
        node: Option<Id>,
        reason: FocusReason,
    ) -> bool {
        let target = match node {
            Some(id) => {
                let Some(area) = self.index.area(id) else {
                    return false;
                };
                Some((id, area.kind, None))
            }
            None => None,
        };
        let changed = interaction.change_focus(store, target);
        if changed {
            self.reason = Some(reason);
            self.autofocus_processed = true;
        }
        changed
    }

    fn move_sequentially(
        &mut self,
        store: &mut (impl InputStore + ?Sized),
        interaction: &mut InteractionState,
        direction: FocusDirection,
    ) -> bool {
        let next = self.index.next(interaction.focused_node_id, direction);
        let reason = match direction {
            FocusDirection::Forward => FocusReason::Next,
            FocusDirection::Backward => FocusReason::Previous,
        };
        next.is_some_and(|id| self.set(store, interaction, Some(id), reason))
    }
}

impl<S: InputStore + ?Sized> DocumentFocusHandler<S> for DocumentFocus {
    fn accepts_focus(&self, id: Id) -> bool {
        self.contains(id)
    }

    fn has_tab_stops(&self) -> bool {
        !self.index.tab_order.is_empty()
    }

    fn step(&mut self, store: &mut S, interaction: &mut InteractionState, backward: bool) -> bool {
        let direction = if backward {
            FocusDirection::Backward
        } else {
            FocusDirection::Forward
        };
        self.move_sequentially(store, interaction, direction)
    }

    fn pointer_focus_changed(&mut self) {
        self.reason = Some(FocusReason::Pointer);
        self.autofocus_processed = true;
    }
}
