use gfx::paint::PaintPhaseInput;
use html::internal::Id;
use layout::replaced::intrinsic::IntrinsicSize;
use layout::{
    LayoutBox, LayoutPhaseInput, LayoutPhaseOutput, Rectangle, ReplacedElementInfoProvider,
    RetainedLayoutArtifact, layout_document,
};

use super::support::{
    TestMeasurer, find_layout_box_by_element_name, page_with_identified_dom, style_output_for_test,
};

fn by_id<'a, 's, 'd>(node: &'a LayoutBox<'s, 'd>, id: &str) -> &'a LayoutBox<'s, 'd> {
    fn find<'a, 's, 'd>(node: &'a LayoutBox<'s, 'd>, id: &str) -> Option<&'a LayoutBox<'s, 'd>> {
        let matches = node.source_node().is_some_and(|source| {
            matches!(source.node, html::Node::Element { element } if
                element.attributes().iter().any(|attr| attr.local_name() == "id" && attr.value() == id))
        });
        if matches {
            Some(node)
        } else {
            node.children.iter().find_map(|child| find(child, id))
        }
    }
    find(node, id).unwrap_or_else(|| panic!("missing layout box for {id}"))
}

fn paint(output: &LayoutPhaseOutput<'_, '_>) -> String {
    PaintPhaseInput::new(output)
        .to_paint_input(&TestMeasurer)
        .to_operation_debug_snapshot()
}

#[test]
fn ao8_fixed_track_hints_first_row_spans_and_cell_overflow() {
    let mut page = page_with_identified_dom(concat!(
        "<!doctype html><style>body{margin:0}table{table-layout:fixed;width:250px;",
        "background-color:#123456;border-top-style:solid;border-left-style:solid;",
        "border-top-width:2px;border-left-width:2px;padding-top:4px;padding-left:4px;",
        "font-size:10px;line-height:12px;border-spacing:10px 5px}",
        "td{height:20px;vertical-align:top}#tail{overflow:hidden;white-space:nowrap}</style>",
        "<table><colgroup style='width:40px'><col style='width:30px'><col></colgroup>",
        "<tr><td id='span' colspan='3' style='width:100px'><td id='firstEnd'>",
        "<tr><td><td><td id='third' style='width:200px'>",
        "<td id='tail'>UnbreakableContentThatExceedsItsColumn</table>",
    ));
    let key = page.retained_layout_key_seed().for_viewport_width(400.0);
    let styled = style_output_for_test(&mut page);
    let phase = LayoutPhaseInput::from_style_output(&styled, 400.0, &TestMeasurer, None);
    let fresh = layout_document(phase);
    let root = fresh.root();
    assert_eq!(
        by_id(root, "span").rect,
        Rectangle {
            x: 16.0,
            y: 11.0,
            width: 100.0,
            height: 20.0
        }
    );
    assert_eq!(by_id(root, "third").rect.width, 10.0);
    assert_eq!(by_id(root, "firstEnd").rect.width, 120.0);
    assert_eq!(
        find_layout_box_by_element_name(root, "colgroup")
            .unwrap()
            .rect
            .width,
        80.0
    );
    let cell = by_id(root, "tail");
    assert_eq!(
        cell.rect,
        Rectangle {
            x: 126.0,
            y: 36.0,
            width: 120.0,
            height: 20.0
        }
    );
    assert_eq!(cell.overflow_clip().unwrap().rect(), cell.rect);

    let snapshot = fresh.to_table_debug_snapshot();
    for excerpt in [
        "algorithm=fixed spacing=(10.00,5.00)",
        "column[0]: min=30.00 preferred=30.00 used=30.00",
        "column[3]: min=0.00 preferred=120.00 used=120.00",
        "row[0]",
        "columns=0..3 rows=0..1",
    ] {
        assert!(snapshot.contains(excerpt), "{snapshot}");
    }

    let retained = RetainedLayoutArtifact::from_layout_output(key, &fresh)
        .materialize(styled.root())
        .unwrap();
    assert_eq!(snapshot, retained.to_table_debug_snapshot());
    let operations = paint(&fresh);
    assert_eq!(operations, paint(&retained));
    let clip = operations.find("kind=begin-clip").unwrap();
    let text = operations
        .find("text=\"UnbreakableContentThatExceedsItsColumn\"")
        .unwrap();
    let end = operations.find("kind=end-clip").unwrap();
    assert!(clip < text && text < end, "{operations}");
}

struct TestImage;

impl ReplacedElementInfoProvider for TestImage {
    fn resolve_image_source(&self, _: Id, _: &str) -> Option<String> {
        None
    }

    fn intrinsic_for_img(&self, _: Id) -> Option<IntrinsicSize> {
        Some(IntrinsicSize::raster([33, 10]))
    }
}

#[test]
fn ao8_auto_uses_text_and_replaced_intrinsics_and_honors_table_constraints() {
    let mut page = page_with_identified_dom(concat!(
        "<!doctype html><style>body{margin:0}table{table-layout:fixed;max-width:90px;",
        "font-size:10px;line-height:12px;border-collapse:collapse;border-spacing:2px 3px}",
        "td{vertical-align:top}#image{border-left-style:solid;border-right-style:solid;",
        "border-left-width:1px;border-right-width:1px;padding-left:2px;padding-right:2px}",
        "#natural{max-width:none}</style>",
        "<table id='table'><tr><td id='text'>aaaa bbbb",
        "<td id='image'><img src='test.png' alt=''></table>",
        "<table id='natural'><tr><td id='naturalText'>aaaa bbbb</table>",
    ));
    let styled = style_output_for_test(&mut page);
    let output = layout_document(LayoutPhaseInput::from_style_output(
        &styled,
        100.0,
        &TestMeasurer,
        Some(&TestImage),
    ));
    let root = output.root();
    assert_eq!(by_id(root, "table").rect.width, 90.0);
    let text = by_id(root, "text");
    assert_eq!(text.rect.width, 37.0);
    assert_eq!(text.rect.height, 32.0);
    assert_eq!(
        layout::inline::layout_inline_paint_fragments(&TestMeasurer, text).len(),
        2
    );
    let image = by_id(root, "image");
    assert_eq!(image.rect.width, 47.0);
    assert_eq!(image.visual_content_rect().width, 41.0);
    let debug = output.to_table_debug_snapshot();
    assert!(debug.contains("algorithm=auto"), "{debug}");
    assert!(
        debug.contains("column[0]: min=28.00 preferred=53.00 used=37.00"),
        "{debug}"
    );

    let natural = by_id(root, "naturalText");
    assert_eq!(natural.rect.width, 53.0);
    assert_eq!(
        layout::inline::layout_inline_paint_fragments(&TestMeasurer, natural).len(),
        1
    );

    let narrow = layout_document(LayoutPhaseInput::from_style_output(
        &styled,
        50.0,
        &TestMeasurer,
        Some(&TestImage),
    ));
    assert_eq!(by_id(narrow.root(), "table").rect.width, 81.0);
}

#[test]
fn ao8_rowspan_zero_stays_in_its_group_and_captions_flank_the_grid() {
    let mut page = page_with_identified_dom(concat!(
        "<!doctype html><style>body{margin:0}table{width:100px;",
        "border-spacing:4px;border-top-width:2px;border-top-style:solid;background-color:#123456}",
        "td{vertical-align:top}caption{height:10px}</style>",
        "<table id='table'><caption id='top'></caption>",
        "<caption id='bottom' style='caption-side:bottom'></caption>",
        "<tfoot><tr id='foot' style='height:8px'><td><td></tfoot>",
        "<tbody><tr id='a' style='height:12px'><td id='span' rowspan='0' style='height:50px'><td>",
        "<tr id='b' style='height:20px'><td id='beside'></tbody>",
        "<tbody><tr><td id='next'><td></tbody>",
        "<thead><tr id='head' style='height:6px'><td><td></thead></table>",
    ));
    let styled = style_output_for_test(&mut page);
    let output = layout_document(LayoutPhaseInput::from_style_output(
        &styled,
        200.0,
        &TestMeasurer,
        None,
    ));
    let root = output.root();
    let wrapper = by_id(root, "table");
    let grid = wrapper.children.last().unwrap();
    assert_eq!(by_id(root, "top").rect.y, 0.0);
    assert_eq!(grid.rect.y, 10.0);
    assert_eq!(by_id(root, "head").rect.y, 16.0);
    assert_eq!(by_id(root, "a").rect.height, 19.0);
    assert_eq!(by_id(root, "b").rect.height, 27.0);
    assert_eq!(by_id(root, "span").rect.height, 50.0);
    assert_eq!(by_id(root, "span").rect.x, by_id(root, "next").rect.x);
    assert_eq!(by_id(root, "beside").rect.x, 52.0);
    assert!(by_id(root, "foot").rect.y > by_id(root, "next").rect.y);
    assert_eq!(by_id(root, "bottom").rect.y, grid.rect.y + grid.rect.height);
    assert_eq!(wrapper.rect.height, grid.rect.height + 20.0);
    let debug = output.to_table_debug_snapshot();
    assert!(debug.contains("columns=0..1 rows=1..3"), "{debug}");
    assert!(debug.contains("side=bottom"), "{debug}");

    let operations = paint(&output);
    let grid_fill = operations
        .lines()
        .find(|line| line.contains("rgba(18,52,86,255)"))
        .unwrap();
    assert!(grid_fill.contains("y=10.00"), "{grid_fill}");
    assert!(
        grid_fill.contains(&format!("h={:.2}", grid.rect.height)),
        "{grid_fill}"
    );
}

#[test]
fn ao8_malformed_css_table_repair_and_cell_baselines_use_normal_flow() {
    let mut page = page_with_identified_dom(concat!(
        "<!doctype html><style>body{margin:0}#table{display:table;min-width:80px}",
        ".cell{display:table-cell}</style>",
        "<div id='table'><div class='cell' id='small' style='font-size:10px'>",
        "<div id='contents'>small</div></div>",
        "<div class='cell' id='large' style='font-size:20px'>large</div>",
        "<div class='cell' id='bottom' style='font-size:10px;vertical-align:bottom'>bottom</div>",
        "</div>",
    ));
    let styled = style_output_for_test(&mut page);
    let output = layout_document(LayoutPhaseInput::from_style_output(
        &styled,
        200.0,
        &TestMeasurer,
        None,
    ));
    let root = output.root();
    let table = by_id(root, "table");
    let [grid] = &table.children[..] else {
        panic!("expected grid")
    };
    let [row] = &grid.children[..] else {
        panic!("expected anonymous row")
    };
    assert!(row.is_anonymous());
    assert_eq!(row.children.len(), 3);
    let small = by_id(root, "small");
    let large = by_id(root, "large");
    let bottom = by_id(root, "bottom");
    assert_eq!(small.rect.y, large.rect.y);
    assert_eq!(small.rect.height, large.rect.height);
    assert_eq!(large.rect.height, bottom.rect.height);
    let line = |id| layout::inline::layout_inline_paint_fragments(&TestMeasurer, by_id(root, id));
    let small_lines = line("contents");
    let large_lines = line("large");
    let bottom_lines = line("bottom");
    assert!(small_lines[0].rect.y > large_lines[0].rect.y);
    assert!((small_lines[0].baseline - large_lines[0].baseline).abs() < 0.001);
    assert_eq!(
        bottom_lines[0].rect.y + bottom_lines[0].rect.height,
        bottom.rect.y + bottom.rect.height - 4.0
    );
}

#[test]
fn ao8_slot_recovery_respects_occupied_ranges_and_bounds_column_growth() {
    let mut page = page_with_identified_dom(concat!(
        "<!doctype html><style>body{margin:0}table{width:4096px;table-layout:fixed}</style>",
        "<table id='overlap'><tr><td><td id='down' rowspan='2'><tr><td id='across' colspan='2'></table>",
        "<table id='wide'><tr><td colspan='1000'><td colspan='1000'><td colspan='1000'>",
        "<td colspan='1000'><td id='partial' colspan='9999999999999999999999'>",
        "<td id='beyond' colspan='-4'>end</table>",
    ));
    let styled = style_output_for_test(&mut page);
    let output = layout_document(LayoutPhaseInput::from_style_output(
        &styled,
        500.0,
        &TestMeasurer,
        None,
    ));
    let root = output.root();
    assert_eq!(by_id(root, "down").rect.x, 1024.0);
    assert_eq!(by_id(root, "across").rect.x, 2048.0);
    assert_eq!(by_id(root, "across").rect.width, 2048.0);
    assert_eq!(by_id(root, "wide").rect.width, 4096.0);
    assert_eq!(by_id(root, "partial").rect.width, 96.0);
    assert_eq!(by_id(root, "beyond").rect.x, 4096.0);
    assert_eq!(by_id(root, "beyond").rect.width, 0.0);
}

#[test]
fn ao8_inline_table_resolves_percentage_width_and_replays_its_cells() {
    let mut page = page_with_identified_dom(concat!(
        "<!doctype html><style>body{margin-left:0;margin-top:0}",
        "table{display:inline-table;table-layout:fixed;width:50%;border-spacing:4px 0}",
        "td{height:20px}</style>",
        "<div><span>before <table id='table'><col style='width:25%'><col>",
        "<tr><td id='first'>One<td>Two</table> after</span></div>",
    ));
    let styled = style_output_for_test(&mut page);
    let output = layout_document(LayoutPhaseInput::from_style_output(
        &styled,
        200.0,
        &TestMeasurer,
        None,
    ));
    let root = output.root();
    assert_eq!(by_id(root, "table").rect.width, 100.0);
    assert_eq!(by_id(root, "first").rect.width, 22.0);
    let operations = paint(&output);
    for text in ["before", "One", "Two", "after"] {
        assert!(
            operations.contains(&format!("text=\"{text}\"")),
            "{operations}"
        );
    }
}

#[test]
fn ao8_parent_item_sizes_include_grid_edges_and_table_minimums() {
    for display in ["flex", "grid"] {
        for (columns, cell_width) in [("", 100.0), ("<col style='width:200px'>", 200.0)] {
            let mut page = page_with_identified_dom(&format!(
                "<!doctype html><div style='display:{display};width:400px;grid-template-columns:max-content auto'>\
                 <table id='table' style='table-layout:fixed;width:100px;padding-left:10px;flex-shrink:0'>\
                 {columns}<tr><td id='cell'></table><div id='next' style='width:20px;height:20px'></div></div>"
            ));
            let styled = style_output_for_test(&mut page);
            let output = layout_document(LayoutPhaseInput::from_style_output(
                &styled,
                400.0,
                &TestMeasurer,
                None,
            ));
            let root = output.root();
            let table = by_id(root, "table").rect;
            assert_eq!(by_id(root, "cell").rect.width, cell_width, "{display}");
            assert_eq!(table.width, cell_width + 10.0, "{display}");
            assert_eq!(
                by_id(root, "next").rect.x,
                table.x + table.width,
                "{display}"
            );
        }
    }

    let mut page = page_with_identified_dom(concat!(
        "<!doctype html><div style='display:flex;flex-direction:column;width:400px'>",
        "<table id='table' style='width:100px;height:20px;padding-top:10px'>",
        "<caption style='height:10px'></caption><tr><td></table>",
        "<div id='next' style='height:20px'></div></div>",
    ));
    let styled = style_output_for_test(&mut page);
    let output = layout_document(LayoutPhaseInput::from_style_output(
        &styled,
        400.0,
        &TestMeasurer,
        None,
    ));
    let root = output.root();
    let table = by_id(root, "table").rect;
    assert_eq!(table.height, 40.0);
    assert_eq!(by_id(root, "next").rect.y, table.y + table.height);
}
