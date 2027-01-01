use super::super::InteractionState;
use crate::EguiTextMeasurer;
use egui::{Pos2, Rect, Ui};
use html::internal::Id;
use input_core::{InputStore, TextEditCommand};
use layout::{HitKind, LayoutBox, Rectangle};
use std::cell::RefCell;
use std::collections::HashMap;

/// Handler for form control interactions that require DOM-level coordination.
///
/// The store parameter `S` is any `InputStore` implementor using `InputId`.
/// Implementors are responsible for converting `html::internal::Id` to `InputId` as needed.
pub trait FormControlHandler<S: InputStore + ?Sized> {
    fn accepts_text_focus(&self, id: Id) -> bool;
    fn on_text_edit(&self, store: &mut S, id: Id, command: TextEditCommand<'_>) -> bool;
    fn accepts_control_press(&self, id: Id) -> bool;
    fn pointer_label(&self, _source: Id) -> Option<Id> {
        None
    }
    /// Return the state change, or None if the target cannot be activated.
    fn on_checkable_activated(&self, store: &mut S, id: Id, kind: HitKind) -> Option<bool>;
}

/// Browser-owned document focus policy used by native input routing.
pub trait DocumentFocusHandler<S: InputStore + ?Sized> {
    fn accepts_focus(&self, id: Id) -> bool;
    fn has_tab_stops(&self) -> bool;
    fn step(&mut self, store: &mut S, interaction: &mut InteractionState, backward: bool) -> bool;
    fn pointer_focus_changed(&mut self);
}

pub(crate) struct FrameInputCtx<'a, 'layout, 'dom, 'focus, S: InputStore + ?Sized, F> {
    pub ui: &'a mut Ui,
    pub resp: egui::Response,
    pub content_rect: Rect,
    pub origin: Pos2,
    pub layout_root: &'a LayoutBox<'layout, 'dom>,
    pub measurer: &'a EguiTextMeasurer,
    pub layout_changed: bool,
    pub fragment_rects: &'a RefCell<HashMap<Id, Rectangle>>,
    pub base_url: Option<&'a str>,
    pub input_values: &'a mut S,
    pub form_controls: &'a F,
    pub interaction: &'a mut InteractionState,
    pub document_focus: Option<&'focus mut dyn DocumentFocusHandler<S>>,
}
