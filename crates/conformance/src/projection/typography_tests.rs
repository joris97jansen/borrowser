use crate::{execute::observe_fixture, fixtures::fixture};
use gfx::{EguiTextMeasurer, paint::PaintPhaseInput};
use layout::{LayoutPhaseOutput, TextMeasurer};

fn inspect_typography(
    id: &str,
    inspect: impl FnOnce(&LayoutPhaseOutput<'_, '_>, &dyn TextMeasurer) -> String,
) -> String {
    let (input, _) = fixture(id).phase().unwrap();
    observe_fixture(input.html, |frame, context| {
        let assembly = frame.assembly().unwrap();
        let styled =
            css::build_style_tree_from_computed_styles(frame.document(), assembly.computed_style())
                .unwrap();
        let layout = frame.layout().materialize(&styled).unwrap();
        let measurer = EguiTextMeasurer::new(context);
        Ok(inspect(&layout, &measurer))
    })
    .unwrap()
}

#[test]
fn am10_whitespace_and_transformed_runs() {
    let snapshot = inspect_typography("typography/whitespace", |layout, measurer| {
        let mut snapshot = layout.to_inline_items_debug_snapshot();
        snapshot.push('\n');
        snapshot.push_str(&layout.to_inline_breaks_debug_snapshot(measurer));
        snapshot
    });
    assert_eq!(
        snapshot,
        include_str!("../../fixtures/typography/whitespace.snap")
    );
}

#[test]
fn am10_wrapping_opportunities_and_selected_breaks() {
    let snapshot = inspect_typography("typography/wrapping", |layout, measurer| {
        layout.to_inline_breaks_debug_snapshot(measurer)
    });
    assert_eq!(
        snapshot,
        include_str!("../../fixtures/typography/wrapping.snap")
    );
}

#[test]
fn am10_alignment_and_decorations_reach_paint() {
    let snapshot = inspect_typography("typography/alignment-decoration", |layout, measurer| {
        let mut snapshot = layout.to_inline_lines_debug_snapshot(measurer);
        snapshot.push('\n');
        snapshot.push_str(
            &PaintPhaseInput::new(layout)
                .to_paint_input(measurer)
                .to_operation_debug_snapshot(),
        );
        snapshot
    });
    assert_eq!(
        snapshot,
        include_str!("../../fixtures/typography/alignment-decoration.snap")
    );
}
