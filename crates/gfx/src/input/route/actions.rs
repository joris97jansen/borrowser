use super::super::{InteractionState, PageAction};
use crate::util::resolve_relative_url;
use html::internal::Id;
use input_core::InputStore;
use layout::hit_test::HitResult;
use layout::{HitKind, Rectangle};

pub(super) struct ActivationResult {
    pub(super) action: Option<PageAction>,
    pub(super) request_repaint: bool,
    pub(super) control_changed: bool,
}

pub(super) fn activate_release_target<S: InputStore + ?Sized, F>(
    hit: HitResult,
    base_url: Option<&str>,
    input_values: &mut S,
    form_controls: &F,
    interaction: &mut InteractionState,
) -> ActivationResult
where
    F: super::FormControlHandler<S>,
{
    match hit.kind {
        HitKind::Link => {
            let action = hit
                .href
                .as_deref()
                .and_then(|href| resolve_relative_url(base_url, href).map(PageAction::Navigate));
            interaction.change_focus(input_values, None);
            ActivationResult {
                action,
                request_repaint: false,
                control_changed: false,
            }
        }
        HitKind::Checkbox | HitKind::Radio => {
            let changed = activate_checkable(
                form_controls,
                input_values,
                hit.node_id,
                hit.kind,
                interaction,
                hit.fragment_rect,
            );
            ActivationResult {
                action: None,
                request_repaint: changed,
                control_changed: changed,
            }
        }
        HitKind::Select => ActivationResult {
            action: None,
            request_repaint: false,
            control_changed: false,
        },
        HitKind::Button => {
            interaction.change_focus(input_values, None);
            ActivationResult {
                action: Some(PageAction::ActivateControl(hit.node_id)),
                request_repaint: true,
                control_changed: false,
            }
        }
        _ => {
            interaction.change_focus(input_values, None);
            ActivationResult {
                action: None,
                request_repaint: false,
                control_changed: false,
            }
        }
    }
}

pub(super) fn activate_checkable<S: InputStore + ?Sized, F: super::FormControlHandler<S>>(
    form_controls: &F,
    input_values: &mut S,
    node: Id,
    kind: HitKind,
    interaction: &mut InteractionState,
    rect: Rectangle,
) -> bool {
    let Some(changed) = form_controls.on_checkable_activated(input_values, node, kind) else {
        return false;
    };
    interaction.change_focus(input_values, Some((node, Some(kind), Some(rect))));
    changed
}
