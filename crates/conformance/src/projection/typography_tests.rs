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

#[test]
fn am10_used_block_geometry_includes_borrowser_inline_insets() {
    // These are exact local border boxes from the accepted production frame.
    // The inline engine's insets contribute to each host's natural height.
    type BlockExpectation = (&'static str, f64, f64);
    let cases: &[(&str, &[BlockExpectation])] = &[
        (
            "typography/font-selection",
            &[
                ("named", 640.0, 36.0),
                ("generic", 640.0, 22.0),
                ("default", 640.0, 22.0),
            ],
        ),
        (
            "typography/whitespace",
            &[
                ("normal", 160.0, 28.0),
                ("pre", 24.0, 48.0),
                ("pre-wrap", 24.0, 88.0),
                ("pre-line", 160.0, 48.0),
            ],
        ),
        (
            "typography/wrapping",
            &[
                ("ordinary", 39.0, 48.0),
                ("overflow", 32.0, 28.0),
                ("anywhere", 32.0, 48.0),
                ("break-word", 32.0, 48.0),
                ("break-all", 32.0, 48.0),
            ],
        ),
        (
            "typography/alignment-decoration",
            &[("centered", 160.0, 43.0), ("right", 160.0, 48.0)],
        ),
    ];
    for &(id, boxes) in cases {
        let (input, _) = fixture(id).phase().unwrap();
        observe_fixture(input.html, |frame, _| {
            let mut top = 0.0;
            for &(target, width, height) in boxes {
                let element =
                    super::dom::target(frame.document(), target)?.expect("fixture block has an id");
                let bottom = top + height;
                assert_eq!(
                    super::layout::borrowser(frame.layout(), element.id())?,
                    [super::BorderBox {
                        left: 0.0,
                        top,
                        right: width,
                        bottom,
                    }],
                    "{id} #{target}"
                );
                top = bottom;
            }
            Ok(())
        })
        .unwrap();
    }
}
