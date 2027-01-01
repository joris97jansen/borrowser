use css::Display;
use gfx::paint::PaintPhaseInput;
use layout::{
    BoxTree, DisplayBoxBehavior::Table, LayoutPhaseInput, RetainedLayoutArtifact,
    TableBoxKind as Part, layout_document,
};

use super::support::{
    TestMeasurer, find_layout_box_by_element_name, page_with_identified_dom, style_output_for_test,
    styled_element_display,
};

#[test]
fn ao7_parser_implied_table_bodies_reach_layout_and_retained_paint() {
    let mut page =
        page_with_identified_dom("<!doctype html><table><tr><td>First<tr><td>Second</table>");
    let key = page.retained_layout_key_seed().for_viewport_width(320.0);
    let styled = style_output_for_test(&mut page);
    let phase = LayoutPhaseInput::from_style_output(&styled, 320.0, &TestMeasurer, None);
    let fresh = layout_document(phase);
    let wrapper = find_layout_box_by_element_name(fresh.root(), "table").unwrap();
    assert_eq!(wrapper.display_behavior(), Table(Part::Wrapper));
    let [grid] = &wrapper.children[..] else {
        panic!("table needs one grid")
    };
    assert_eq!(grid.display_behavior(), Table(Part::Grid));
    let [body] = &grid.children[..] else {
        panic!("expected the parser's implied tbody")
    };
    assert_eq!(body.display_behavior(), Table(Part::RowGroup));
    assert!(
        body.direct_node_id().is_some(),
        "implied tbody has a DOM source"
    );
    assert_eq!(body.children.len(), 2);
    for row in &body.children {
        assert_eq!(row.display_behavior(), Table(Part::Row));
        let [cell] = &row.children[..] else {
            panic!("expected one cell per row")
        };
        assert_eq!(cell.display_behavior(), Table(Part::Cell));
        assert!(cell.direct_node_id().is_some());
    }

    let retained = RetainedLayoutArtifact::from_layout_output(key, &fresh)
        .materialize(styled.root())
        .expect("the same styles support retained table boxes");
    let snapshot = fresh.to_debug_snapshot();
    assert!(snapshot.contains("behavior=table-grid"));
    assert_eq!(snapshot, retained.to_debug_snapshot());
    let paint = |output: &layout::LayoutPhaseOutput<'_, '_>| {
        PaintPhaseInput::new(output)
            .to_paint_input(&TestMeasurer)
            .to_operation_debug_snapshot()
    };
    let paint_snapshot = paint(&fresh);
    assert_eq!(paint_snapshot, paint(&retained));
    for label in ["First", "Second"] {
        assert!(paint_snapshot.lines().any(|line| {
            line.contains("kind=draw-text") && line.ends_with(&format!("text=\"{label}\""))
        }));
    }
}

#[test]
fn ao7_ua_table_roles_cascade_and_authored_sections_keep_tree_order() {
    let mut page = page_with_identified_dom(concat!(
        "<!doctype html><style>td {display:block}</style><table>",
        "<caption>Summary</caption><colgroup><col></colgroup>",
        "<thead><tr><th>Head</th></tr></thead>",
        "<tfoot><tr><td>Foot</td></tr></tfoot>",
        "<tbody><tr><td>Body</td></tr></tbody></table>",
    ));
    let styled = style_output_for_test(&mut page);
    for (name, display) in [
        ("table", Display::Table),
        ("caption", Display::TableCaption),
        ("colgroup", Display::TableColumnGroup),
        ("col", Display::TableColumn),
        ("thead", Display::TableHeaderGroup),
        ("tbody", Display::TableRowGroup),
        ("tfoot", Display::TableFooterGroup),
        ("tr", Display::TableRow),
        ("th", Display::TableCell),
        ("td", Display::Block),
    ] {
        assert_eq!(
            styled_element_display(styled.root(), name),
            display,
            "{name}"
        );
    }
    let tree = BoxTree::generate(styled.root(), None);
    let wrapper = tree
        .nodes()
        .iter()
        .find(|node| node.display_behavior() == Table(Part::Wrapper))
        .unwrap();
    let [caption, grid] = wrapper.children() else {
        panic!("expected a caption and grid")
    };
    assert_eq!(tree.node(*caption).display_behavior(), Table(Part::Caption));
    let grid = tree.node(*grid);
    assert_eq!(grid.display_behavior(), Table(Part::Grid));
    let roles: Vec<_> = grid
        .children()
        .iter()
        .map(|&id| tree.node(id).display_behavior())
        .collect();
    assert_eq!(
        roles,
        [
            Table(Part::ColumnGroup),
            Table(Part::HeaderGroup),
            Table(Part::FooterGroup),
            Table(Part::RowGroup)
        ]
    );
    let row = tree.node(tree.node(grid.children()[2]).children()[0]);
    let anonymous_cell = tree.node(row.children()[0]);
    assert_eq!(anonymous_cell.display_behavior(), Table(Part::Cell));
    assert!(anonymous_cell.direct_node_id().is_none());
    assert_eq!(
        tree.node(anonymous_cell.children()[0]).display_behavior(),
        layout::DisplayBoxBehavior::Block
    );
}
