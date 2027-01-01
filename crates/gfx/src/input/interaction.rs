use crate::textarea::TextareaState;
use egui::Context;
use html::internal::Id;
use input_core::InputStore;
use layout::{HitKind, Rectangle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTarget {
    Hit { id: Id, kind: HitKind },
    Label(Id),
}

impl ActiveTarget {
    fn node_id(self) -> Id {
        match self {
            Self::Hit { id, .. } | Self::Label(id) => id,
        }
    }
}

#[derive(Debug, Clone)]
pub struct InputDragState {
    pub input_id: Id,
    pub rect: Rectangle,
}

#[derive(Default, Debug)]
pub struct InteractionState {
    pub hover: Option<Id>,
    pub hover_kind: Option<HitKind>,
    pub active: Option<ActiveTarget>,
    pub focused_node_id: Option<Id>,
    pub focused_kind: Option<HitKind>,
    pub input_drag: Option<InputDragState>,
    pub focused_input_rect: Option<Rectangle>,
    pub(crate) textarea: TextareaState,
    pub(crate) toolkit_focus_id: Option<egui::Id>,
    pub last_viewport_width: Option<f32>,
    pub last_layout_root_size: Option<(f32, f32)>,
}

impl InteractionState {
    pub fn clear_focus(&mut self) {
        self.focused_node_id = None;
        self.focused_kind = None;
        self.focused_input_rect = None;
        self.textarea.clear_focus();
    }

    /// Update the focused element and synchronize the text store. A direct
    /// command has no fragment rectangle until the next paint walk.
    pub fn change_focus(
        &mut self,
        input_values: &mut (impl InputStore + ?Sized),
        target: Option<(Id, Option<HitKind>, Option<Rectangle>)>,
    ) -> bool {
        let next = target
            .map(|(id, kind, _)| (Some(id), kind))
            .unwrap_or_default();
        let changed = (self.focused_node_id, self.focused_kind) != next;
        if changed {
            if let Some(old) = self.focused_node_id
                && self.focused_kind == Some(HitKind::Input)
            {
                input_values.blur(super::to_input_id(old));
            }
            self.clear_focus();
            self.input_drag = None;
            if let Some((id, kind, rect)) = target {
                self.focused_node_id = Some(id);
                self.focused_kind = kind;
                self.focused_input_rect = rect;
                if kind == Some(HitKind::Input) {
                    input_values.focus(super::to_input_id(id));
                }
            }
        } else if let Some((_, _, Some(rect))) = target {
            self.focused_input_rect = Some(rect);
        }
        changed
    }

    pub(crate) fn accepts_page_keys(&self, ctx: &Context) -> bool {
        ctx.memory(|memory| {
            let focused = memory.focused();
            focused.is_none() || focused == self.toolkit_focus_id
        })
    }

    /// Reset vertical caret navigation after an edit to the focused control.
    pub fn text_edit_applied(&mut self, id: Id) {
        if self.focused_node_id == Some(id) {
            self.textarea.clear_preferred_x();
        }
    }

    /// Release cached interaction references to a retired control identity.
    pub fn retire_control(&mut self, id: Id) {
        if self.focused_node_id == Some(id) {
            self.clear_focus();
        }
        if self.hover == Some(id) {
            self.hover = None;
            self.hover_kind = None;
        }
        if self.active.is_some_and(|target| target.node_id() == id) {
            self.active = None;
        }
        if self
            .input_drag
            .as_ref()
            .is_some_and(|drag| drag.input_id == id)
        {
            self.input_drag = None;
        }
        self.textarea.retire_control(id);
    }

    pub fn clear_for_navigation(&mut self) {
        self.hover = None;
        self.hover_kind = None;
        self.active = None;
        self.clear_focus();
        self.input_drag = None;
        self.textarea.clear_for_navigation();
        self.last_viewport_width = None;
        self.last_layout_root_size = None;
    }
}
