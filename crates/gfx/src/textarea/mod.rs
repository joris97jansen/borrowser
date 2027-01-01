mod cache;
mod caret;
mod selection;

use crate::EguiTextMeasurer;
use crate::input::to_input_id;
use crate::util::{clamp_to_char_boundary, input_text_padding};
use css::{ComputedStyle, Length};
use html::internal::Id;
use input_core::InputStore;

pub use cache::{TextareaCachedLine, TextareaCachedTextFragment, TextareaLayoutCache};

pub(crate) use cache::{layout_textarea_cached_lines, textarea_text_height};
pub(crate) use caret::{
    TextareaVerticalMoveCtx, textarea_caret_for_x_in_lines, textarea_caret_geometry,
    textarea_line_index_from_y, textarea_move_caret_vertically,
};
pub(crate) use selection::{TextareaSelectionPaintParams, paint_textarea_selection};

#[derive(Default, Debug)]
pub(crate) struct TextareaState {
    layout_cache: Option<TextareaLayoutCache>,
    preferred_x: Option<f32>,
}

impl TextareaState {
    pub(crate) fn clear_focus(&mut self) {
        self.preferred_x = None;
    }

    pub(crate) fn retire_control(&mut self, id: Id) {
        if self
            .layout_cache
            .as_ref()
            .is_some_and(|cache| cache.input_id == id)
        {
            self.layout_cache = None;
        }
    }

    pub(crate) fn clear_for_navigation(&mut self) {
        self.layout_cache = None;
        self.preferred_x = None;
    }

    pub(crate) fn clear_preferred_x(&mut self) {
        self.preferred_x = None;
    }

    pub(crate) fn preferred_x(&self) -> Option<f32> {
        self.preferred_x
    }

    pub(crate) fn set_preferred_x(&mut self, x: Option<f32>) {
        self.preferred_x = x;
    }

    pub(crate) fn focused_lines(&self, input_id: Id) -> Option<&[TextareaCachedLine]> {
        self.layout_cache
            .as_ref()
            .filter(|c| c.input_id == input_id)
            .map(|c| c.lines.as_slice())
    }

    pub(crate) fn ensure_layout_cache<'a, S: InputStore + ?Sized>(
        &'a mut self,
        input_values: &S,
        input_id: Id,
        available_text_w: f32,
        measurer: &EguiTextMeasurer,
        style: &ComputedStyle,
    ) -> &'a [TextareaCachedLine] {
        let core_id = to_input_id(input_id);
        let available_text_w = available_text_w.max(0.0);
        let value_rev = input_values.value_revision(core_id);
        let Length::Px(font_px) = style.font_size();

        let measurement = measurer.measurement(style);
        let cache_valid = self.layout_cache.as_ref().is_some_and(|c| {
            c.input_id == input_id
                && c.available_text_w == available_text_w
                && c.font_px == font_px
                && c.line_height == style.line_height()
                && c.measurement == measurement
                && c.value_rev == value_rev
        });

        if !cache_valid {
            self.clear_preferred_x();
            let value = input_values.get(core_id).unwrap_or("");
            let lines =
                layout_textarea_cached_lines(measurer, style, available_text_w, value, true);
            self.layout_cache = Some(TextareaLayoutCache {
                input_id,
                available_text_w,
                font_px,
                line_height: style.line_height(),
                measurement,
                value_rev,
                lines,
            });
        }

        self.focused_lines(input_id).unwrap_or(&[])
    }
}

/// Update scroll position to keep the caret visible in a textarea.
///
/// Takes `html::internal::Id` and converts to `InputId` internally for store operations.
pub(crate) fn sync_textarea_scroll_for_caret<S: InputStore + ?Sized>(
    input_values: &mut S,
    input_id: Id,
    control_rect_h: f32,
    lines: &[TextareaCachedLine],
    measurer: &dyn layout::TextMeasurer,
    style: &ComputedStyle,
) {
    let core_id = to_input_id(input_id);
    let (_pad_l, _pad_r, pad_t, pad_b) = input_text_padding(style);
    let available_text_h = (control_rect_h - pad_t - pad_b).max(0.0);

    let (caret_y, caret_h, text_h) = {
        let Some((value, caret, _sel, _scroll_x, _scroll_y)) = input_values.get_state(core_id)
        else {
            return;
        };

        let caret = clamp_to_char_boundary(value, caret);
        let (_cx, caret_y, caret_h) = textarea_caret_geometry(lines, value, caret, measurer, style);
        let text_h = cache::textarea_text_height(lines, layout::used_line_height(measurer, style));

        (caret_y, caret_h, text_h)
    };

    input_values.update_scroll_for_caret_y(core_id, caret_y, caret_h, text_h, available_text_h);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_measurements_bind_utf8_hit_maps_and_preferred_column() {
        let ctx = egui::Context::default();
        let style = ComputedStyle::initial();
        let id = Id(3);
        let mut values = crate::input::InputValueStore::new();
        let text = "café déjà vu café déjà vu café déjà vu café déjà vu";
        values.set(id, text.into());
        let mut state = TextareaState::default();
        let mut first_count = 0;
        for (index, (width, scale, keeps_column)) in [
            (300., 1., false),
            (150., 1., false),
            (150., 1., true),
            (149.875, 1., false),
            (149.875, 2., false),
        ]
        .into_iter()
        .enumerate()
        {
            let mut raw = egui::RawInput::default();
            raw.viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            ctx.begin_pass(raw);
            let measurer = EguiTextMeasurer::for_frame(&ctx);
            let lines = state.ensure_layout_cache(values.inner(), id, width, &measurer, &style);
            let fresh = layout_textarea_cached_lines(&measurer, &style, width, text, true);
            assert_eq!(lines.len(), fresh.len());
            if index == 0 {
                first_count = lines.len();
            }
            if index == 1 {
                assert!(lines.len() > first_count);
            }
            let mut mapped = 0;
            for (line, reference) in lines.iter().zip(&fresh) {
                assert_eq!(line.source_range, reference.source_range);
                assert_eq!(line.fragments.len(), reference.fragments.len());
                for (frag, expected) in line.fragments.iter().zip(&reference.fragments) {
                    assert_eq!(frag.byte_positions, expected.byte_positions);
                    assert_eq!(frag.x_advances, expected.x_advances);
                    assert_eq!(frag.byte_positions.len(), frag.x_advances.len());
                    assert!(
                        frag.byte_positions
                            .iter()
                            .all(|&b| text.is_char_boundary(b))
                    );
                    mapped += frag.byte_positions.len();
                }
            }
            assert!(mapped > 0);
            assert_eq!(state.preferred_x(), keeps_column.then_some(47.));
            state.set_preferred_x(Some(47.));
            let _ = ctx.end_pass();
        }
    }

    #[test]
    fn am2_textarea_rebuilds_cached_line_geometry_when_line_height_changes() {
        let ctx = egui::Context::default();
        ctx.begin_pass(egui::RawInput::default());
        let measurer = EguiTextMeasurer::for_frame(&ctx);
        let id = Id(2);
        let mut values = crate::input::InputValueStore::new();
        values.set(id, "first\nsecond".into());
        let mut state = TextareaState::default();
        let base = ComputedStyle::initial();
        for height in [20., 30., 20.] {
            let style = base
                .with_property(
                    css::PropertyId::LineHeight,
                    css::ComputedValue::LineHeight(css::values::LineHeight::Length(Length::Px(
                        height,
                    ))),
                )
                .unwrap();
            let lines = state.ensure_layout_cache(values.inner(), id, 100., &measurer, &style);
            assert_eq!(lines.len(), 2);
            assert_eq!(lines[0].rect.height, height);
            assert_eq!(lines[1].rect.y - lines[0].rect.y, height);
        }
        let _ = ctx.end_pass();
    }

    #[test]
    fn viewport_font_hit_maps_follow_atlas_substitution_and_recovery() {
        let id = Id(2);
        let dom = html::Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![html::internal::node_element_from_parts(
                id,
                html::internal::html_name("textarea"),
                vec![html::internal::unqualified_attribute(
                    "style",
                    "font-size:25vw",
                )],
                vec![],
                vec![],
            )],
        };
        let computed = crate::text_measurer::compute_screen_styles(&dom);
        let style = computed.entries()[0].style();
        assert_eq!(style.font_size(), Length::Px(200.));
        assert!(style.depends_on_viewport(css::PropertyId::FontSize));
        let ctx = egui::Context::default();
        let text = "éé\ni\néé";
        let mut values = crate::input::InputValueStore::new();
        values.set(id, text.into());
        values.focus(id);
        let mut state = TextareaState::default();
        for (side, warm) in [(4096, false), (2048, false), (2048, true), (4096, false)] {
            let mut raw = egui::RawInput {
                max_texture_side: Some(side),
                ..Default::default()
            };
            raw.viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(3.);
            ctx.begin_pass(raw);
            let measurer = EguiTextMeasurer::for_frame(&ctx);
            // At 3 pixels per point a 2048px atlas admits at most 511 physical pixels per em.
            let points = if side == 2048 { 511.0 / 3.0 } else { 200. };
            let reference = ctx.fonts(|fonts| {
                fonts.layout_no_wrap(
                    "éé".into(),
                    egui::FontId::proportional(points),
                    egui::Color32::WHITE,
                )
            });
            let advances = [0, 1, 2].map(|i| reference.rows[0].x_offset(i));
            let lines = state.ensure_layout_cache(values.inner(), id, 292., &measurer, style);
            assert_eq!(lines.len(), 3);
            for (row, start) in [(0, 0), (2, 7)] {
                let frag = &lines[row].fragments[0];
                assert_eq!(frag.byte_positions, [start, start + 2, start + 4]);
                assert_eq!(frag.x_advances, advances);
                assert_eq!(
                    textarea_caret_for_x_in_lines(lines, text, row, advances[1]),
                    start + 2
                );
                assert_eq!(
                    textarea_caret_geometry(lines, text, start + 2, &measurer, style).0,
                    advances[1]
                );
            }
            assert_eq!(state.preferred_x(), warm.then_some(advances[1]));
            state.set_preferred_x(Some(advances[1]));
            let _ = ctx.end_pass();
        }
    }
}
