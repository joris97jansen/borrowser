use html::internal::Id;

/// Browser-owned facts for drawing a native control face. The paint walk
/// samples these by layout owner, including when geometry is retained.
#[derive(Clone, Copy, Default)]
pub struct ControlPaintState<'a> {
    pub disabled: bool,
    pub readonly: bool,
    pub selected_label: Option<&'a str>,
}

pub trait ControlPaintStateProvider {
    fn control_paint_state(&self, owner: Id) -> ControlPaintState<'_>;
}
