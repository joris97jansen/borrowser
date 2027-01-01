use css::values::ColumnRuleStyle;
use gfx::paint::PaintPhaseInput;
use layout::{
    ColumnContents, HitKind, LayoutPhaseInput, LayoutPhaseOutput, RetainedLayoutArtifact, hit_test,
    layout_document,
};

use super::support::{TestMeasurer, page_with_identified_dom, style_output_for_test};

#[test]
fn ao9_stylesheet_columns_reach_paint_and_hit_testing_after_retained_reuse() {
    let mut page = page_with_identified_dom(concat!(
        "<!doctype html><style>body{margin:0}article{width:100px;padding-left:4px;",
        "columns:2 38px;column-gap:20px;column-rule:3px dashed #045678;",
        "font-size:10px;line-height:12px}</style>",
        "<article>aaaa bbbb <a href='/next'>cccc</a> dddd</article>",
    ));
    let key = page.retained_layout_key_seed().for_viewport_width(400.0);
    let styled = style_output_for_test(&mut page);
    let input = LayoutPhaseInput::from_style_output(&styled, 400.0, &TestMeasurer, None);
    let fresh = layout_document(input);
    let retained = RetainedLayoutArtifact::from_layout_output(key, &fresh)
        .materialize(styled.root())
        .unwrap();
    let fragments = fresh.fragments(&TestMeasurer);
    let multicol = &fragments.multi_columns[0];
    assert_eq!(multicol.used_count, 2);
    assert_eq!(multicol.width.get(), 40.0);
    assert_eq!(multicol.rule.width.get(), 3.0);
    assert_eq!(multicol.rule.style, ColumnRuleStyle::Dashed);
    assert_eq!(multicol.rule.color, (4, 86, 120, 255));
    assert_eq!(multicol.columns[1].rect.x, 64.0);
    assert_eq!(multicol.columns[1].contents, ColumnContents::Lines(2..4));

    let operations = |output: &LayoutPhaseOutput<'_, '_>| {
        PaintPhaseInput::new(output)
            .to_paint_input(&TestMeasurer)
            .to_operation_debug_snapshot()
    };
    let paint = operations(&fresh);
    assert!(
        paint
            .lines()
            .any(|line| line.contains("text=\"cccc\"") && line.contains("x=64.00")),
        "{paint}",
    );
    assert_eq!(operations(&retained), paint);
    for output in [&fresh, &retained] {
        let hit =
            hit_test(output.root(), (66.0, 6.0), &TestMeasurer).expect("link at second column");
        assert_eq!(hit.kind, HitKind::Link);
        assert_eq!(hit.href.as_deref(), Some("/next"));
        assert_eq!(hit.fragment_rect.x, 64.0);
    }
}
