use std::borrow::Cow;

use crate::input::to_input_id;
use crate::util::{clamp_to_char_boundary, input_text_padding};
use html::internal::Id;
use input_core::{InputStore, caret_from_x_with_boundaries, rebuild_cursor_boundaries};
use layout::{LayoutBox, ReplacedElementPresentation, TextControlPresentation, TextMeasurer};

pub(crate) fn text_control_presentation<'a>(
    layout: &'a LayoutBox<'_, '_>,
) -> Option<&'a TextControlPresentation> {
    match layout.replaced_presentation() {
        Some(ReplacedElementPresentation::TextControl(presentation)) => Some(presentation),
        _ => None,
    }
}

/// Single-line display text and the mapping back to live UTF-8 positions.
pub(crate) struct InputTextDisplay<'a> {
    source: &'a str,
    masked: bool,
    pub(crate) text: Cow<'a, str>,
}

impl<'a> InputTextDisplay<'a> {
    const MASK: &'static str = "•";

    pub(crate) fn new(value: &'a str, layout: Option<&LayoutBox<'_, '_>>) -> Self {
        let masked = layout
            .and_then(text_control_presentation)
            .is_some_and(TextControlPresentation::masks_value);
        let text = if masked {
            Cow::Owned(Self::MASK.repeat(value.chars().count()))
        } else if value.contains(['\n', '\r']) {
            // Multiple-email assignment can retain line breaks inside a token.
            // Keep presentation on one line and preserve the source byte offsets.
            Cow::Owned(value.replace(['\n', '\r'], " "))
        } else {
            Cow::Borrowed(value)
        };
        Self {
            source: value,
            masked,
            text,
        }
    }

    pub(crate) fn display_offset(&self, source: usize) -> usize {
        let source = clamp_to_char_boundary(self.source, source);
        if self.masked {
            self.source[..source].chars().count() * Self::MASK.len()
        } else {
            source
        }
    }

    fn source_offset(&self, display: usize) -> usize {
        if self.masked {
            self.source
                .char_indices()
                .nth(display / Self::MASK.len())
                .map_or(self.source.len(), |(offset, _)| offset)
        } else {
            display
        }
    }
}

/// Update scroll position to keep the caret visible in an input field.
///
/// Takes `html::internal::Id` and converts to `InputId` internally for store operations.
pub(crate) fn sync_input_scroll_for_caret<S: InputStore + ?Sized>(
    input_values: &mut S,
    layout: &LayoutBox<'_, '_>,
    input_rect_w: f32,
    measurer: &dyn TextMeasurer,
) {
    let style = layout.style;
    let core_id = to_input_id(layout.node_id());
    let (pad_l, pad_r, _pad_t, _pad_b) = input_text_padding(style);
    let available_text_w = (input_rect_w - pad_l - pad_r).max(0.0);

    let (caret_px, text_w) = match input_values.get_state(core_id) {
        Some((value, caret, _sel, _scroll_x, _scroll_y)) => {
            let display = InputTextDisplay::new(value, Some(layout));
            let caret = display.display_offset(caret);
            (
                measurer.measure(&display.text[..caret], style),
                measurer.measure(&display.text, style),
            )
        }
        None => (0.0, 0.0),
    };

    input_values.update_scroll_for_caret(core_id, caret_px, text_w, available_text_w);
}

/// Set the caret based on a viewport x-coordinate for single-line inputs.
pub(crate) fn set_input_caret_from_viewport_x<S: InputStore + ?Sized>(
    input_values: &mut S,
    layout: &LayoutBox<'_, '_>,
    x_in_viewport: f32,
    selecting: bool,
    measurer: &dyn TextMeasurer,
) -> usize {
    let style = layout.style;
    let core_id = to_input_id(layout.node_id());
    let Some((value, _caret, _sel, scroll_x, _scroll_y)) = input_values.get_state(core_id) else {
        input_values.set_caret(core_id, 0, selecting);
        return 0;
    };

    let display = InputTextDisplay::new(value, Some(layout));
    let mut boundaries = Vec::new();
    rebuild_cursor_boundaries(&display.text, &mut boundaries);

    let x_in_viewport = x_in_viewport.max(0.0);
    let x_in_text = x_in_viewport + scroll_x.max(0.0);

    let offset = caret_from_x_with_boundaries(&display.text, &boundaries, x_in_text, |s| {
        measurer.measure(s, style)
    });
    let caret = display.source_offset(offset);

    input_values.set_caret(core_id, caret, selecting);
    caret
}

pub(crate) fn consume_focus_nav_keys(i: &mut egui::InputState) {
    // Prevent egui / other widgets from hijacking these while a DOM input is focused:
    i.consume_key(egui::Modifiers::NONE, egui::Key::Tab);
    i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab);
    i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
}

pub(crate) fn find_layout_box_by_id<'layout, 'dom>(
    root: &'layout LayoutBox<'layout, 'dom>,
    id: Id,
) -> Option<&'layout LayoutBox<'layout, 'dom>> {
    if root.node_id() == id {
        return Some(root);
    }
    for c in &root.children {
        if let Some(found) = find_layout_box_by_id(c, id) {
            return Some(found);
        }
    }
    None
}
