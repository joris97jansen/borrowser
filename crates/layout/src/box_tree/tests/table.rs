use html::{DocumentMode, Node, internal::Id};

use crate::{
    AnonymousBoxKind, BoxGenerationRole, BoxKind, BoxNode, BoxTree, DisplayBoxBehavior,
    FormattingContextKind, InlineFormattingParticipation, TableBoxKind as Part,
};

use super::support::{box_by_node_id, comment, doc_with_body, element, text};

fn table_part(id: u32, display: &str, children: Vec<Node>) -> Node {
    element(id, "div", vec![("display", display)], children)
}

fn computed_styles<'a>(dom: &'a Node, rules: &str) -> css::StyledNode<'a> {
    let stylesheet = css::parse_stylesheet_with_options(rules, &css::ParseOptions::stylesheet());
    css::build_style_tree_with_stylesheets(
        dom,
        css::SelectorMatchingEnvironment::new(DocumentMode::NoQuirks),
        &[stylesheet],
    )
    .unwrap()
}

fn assert_children(
    tree: &BoxTree<'_, '_>,
    parent: &BoxNode<'_, '_>,
    expected: &[(DisplayBoxBehavior, Option<Id>)],
) {
    let children: Vec<_> = parent
        .children()
        .iter()
        .map(|&id| {
            let child = tree.node(id);
            assert_eq!(child.parent(), Some(parent.id()));
            (child.display_behavior(), child.direct_node_id())
        })
        .collect();
    assert_eq!(children, expected);
}

#[test]
fn ao7_direct_rows_columns_and_captions_keep_source_order() {
    use DisplayBoxBehavior::Table;
    let dom = doc_with_body(vec![table_part(
        10,
        "table",
        vec![
            table_part(11, "table-column", vec![]),
            table_part(
                12,
                "table-row",
                vec![
                    table_part(13, "table-cell", vec![]),
                    text(14, "\n  "),
                    table_part(15, "table-cell", vec![]),
                ],
            ),
            table_part(16, "table-caption", vec![]),
            table_part(17, "table-row", vec![]),
            table_part(18, "table-caption", vec![]),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let tree = BoxTree::generate(&styled, None);
    let wrapper = box_by_node_id(&tree, Id(10));
    assert_eq!(wrapper.display_behavior(), Table(Part::Wrapper));
    assert_children(
        &tree,
        wrapper,
        &[
            (Table(Part::Caption), Some(Id(16))),
            (Table(Part::Caption), Some(Id(18))),
            (Table(Part::Grid), None),
        ],
    );
    let grid = tree.node(wrapper.children()[2]);
    assert_eq!(grid.anchor_node_id(), Id(10));
    assert_eq!(
        grid.establishes_formatting_context(),
        Some(FormattingContextKind::Table)
    );
    assert_children(
        &tree,
        grid,
        &[
            (Table(Part::Column), Some(Id(11))),
            (Table(Part::Row), Some(Id(12))),
            (Table(Part::Row), Some(Id(17))),
        ],
    );
    assert_children(
        &tree,
        box_by_node_id(&tree, Id(12)),
        &[
            (Table(Part::Cell), Some(Id(13))),
            (Table(Part::Cell), Some(Id(15))),
        ],
    );
}

#[test]
fn ao7_anonymous_fixup_groups_improper_children_and_suppresses_column_subtrees() {
    use DisplayBoxBehavior::{Block, Table, TextRun};
    let dom = doc_with_body(vec![table_part(
        10,
        "table",
        vec![
            text(11, " \n "),
            table_part(12, "table-cell", vec![]),
            text(13, "\t"),
            table_part(14, "table-cell", vec![]),
            element(15, "div", vec![], vec![]),
            element(16, "div", vec![], vec![]),
            table_part(
                17,
                "table-column-group",
                vec![
                    table_part(
                        18,
                        "table-column",
                        vec![table_part(19, "table-cell", vec![])],
                    ),
                    table_part(20, "table-row", vec![]),
                    text(21, "discarded"),
                ],
            ),
            table_part(
                22,
                "table-row-group",
                vec![text(23, "retained"), table_part(24, "table-row", vec![])],
            ),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let tree = BoxTree::generate(&styled, None);
    let grid = tree.node(box_by_node_id(&tree, Id(10)).children()[0]);
    assert_children(
        &tree,
        grid,
        &[
            (Table(Part::Row), None),
            (Table(Part::ColumnGroup), Some(Id(17))),
            (Table(Part::RowGroup), Some(Id(22))),
        ],
    );
    let row = tree.node(grid.children()[0]);
    assert_eq!(
        row.role(),
        BoxGenerationRole::Anonymous(AnonymousBoxKind::Table(Part::Row))
    );
    assert_children(
        &tree,
        row,
        &[
            (Table(Part::Cell), Some(Id(12))),
            (Table(Part::Cell), Some(Id(14))),
            (Table(Part::Cell), None),
        ],
    );
    let cell = tree.node(row.children()[2]);
    assert_children(&tree, cell, &[(Block, Some(Id(15))), (Block, Some(Id(16)))]);
    let column_group = box_by_node_id(&tree, Id(17));
    assert_children(&tree, column_group, &[(Table(Part::Column), Some(Id(18)))]);
    assert_children(&tree, tree.node(column_group.children()[0]), &[]);
    let row_group = box_by_node_id(&tree, Id(22));
    assert_children(
        &tree,
        row_group,
        &[(Table(Part::Row), None), (Table(Part::Row), Some(Id(24)))],
    );
    let row = tree.node(row_group.children()[0]);
    assert_children(&tree, row, &[(Table(Part::Cell), None)]);
    assert_children(
        &tree,
        tree.node(row.children()[0]),
        &[(TextRun, Some(Id(23)))],
    );
    let snapshot = tree.to_debug_snapshot();
    assert_eq!(
        snapshot,
        BoxTree::generate(&styled, None).to_debug_snapshot()
    );
    assert!(snapshot.contains("source-id=none source=element(\"div\") anchor-id=22 role=anonymous-table-part kind=block display=table-cell behavior=table-cell"));
}

#[test]
fn ao7_orphan_runs_follow_computed_display_and_inline_parentage() {
    use DisplayBoxBehavior::{Inline, Table, TextRun};
    let dom = doc_with_body(vec![element(
        10,
        "span",
        vec![],
        vec![
            text(11, "before"),
            element(12, "b", vec![], vec![]),
            comment(13, "no box"),
            text(14, " \n"),
            element(15, "i", vec![], vec![]),
            text(16, "between"),
            element(17, "u", vec![], vec![]),
        ],
    )]);
    let styled = computed_styles(
        &dom,
        "body {display:block} b, i {display:table-cell} u {display:table-row}",
    );
    let tree = BoxTree::generate(&styled, None);
    let parent = box_by_node_id(&tree, Id(10));
    assert_children(
        &tree,
        parent,
        &[
            (TextRun, Some(Id(11))),
            (Table(Part::Wrapper), None),
            (TextRun, Some(Id(16))),
            (Table(Part::Wrapper), None),
        ],
    );
    let wrapper = tree.node(parent.children()[1]);
    assert_eq!(wrapper.kind(), BoxKind::InlineBlock);
    assert_eq!(
        wrapper.inline_formatting_participation(),
        InlineFormattingParticipation::AtomicInline
    );
    assert_eq!(wrapper.anchor_node_id(), Id(10));
    let grid = tree.node(wrapper.children()[0]);
    assert_children(&tree, grid, &[(Table(Part::Row), None)]);
    assert_children(
        &tree,
        tree.node(grid.children()[0]),
        &[
            (Table(Part::Cell), Some(Id(12))),
            (Table(Part::Cell), Some(Id(15))),
        ],
    );
    let grid = tree.node(tree.node(parent.children()[3]).children()[0]);
    assert_children(&tree, grid, &[(Table(Part::Row), Some(Id(17)))]);

    let restyled = computed_styles(&dom, "body {display:block} b, i, u {display:inline}");
    let tree = BoxTree::generate(&restyled, None);
    assert_children(
        &tree,
        box_by_node_id(&tree, Id(10)),
        &[
            (TextRun, Some(Id(11))),
            (Inline, Some(Id(12))),
            (TextRun, Some(Id(14))),
            (Inline, Some(Id(15))),
            (TextRun, Some(Id(16))),
            (Inline, Some(Id(17))),
        ],
    );
}

#[test]
fn ao7_misparented_row_group_inside_a_row_gets_a_nested_table() {
    use DisplayBoxBehavior::Table;
    let dom = doc_with_body(vec![table_part(
        10,
        "table",
        vec![table_part(
            11,
            "table-row",
            vec![table_part(12, "table-footer-group", vec![])],
        )],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let tree = BoxTree::generate(&styled, None);
    let row = box_by_node_id(&tree, Id(11));
    assert_children(&tree, row, &[(Table(Part::Cell), None)]);
    let cell = tree.node(row.children()[0]);
    assert_children(&tree, cell, &[(Table(Part::Wrapper), None)]);
    let wrapper = tree.node(cell.children()[0]);
    assert_eq!(wrapper.kind(), BoxKind::Block);
    let grid = tree.node(wrapper.children()[0]);
    assert_children(&tree, grid, &[(Table(Part::FooterGroup), Some(Id(12)))]);
}

#[test]
fn ao7_list_marker_sequence_crosses_anonymous_table_cells() {
    let dom = doc_with_body(vec![element(
        10,
        "ol",
        vec![("display", "table")],
        vec![
            element(11, "li", vec![("display", "list-item")], vec![]),
            element(12, "li", vec![("display", "table-row")], vec![]),
            element(13, "li", vec![("display", "list-item")], vec![]),
        ],
    )]);
    let styled = css::build_style_tree(&dom, None);
    let tree = BoxTree::generate(&styled, None);
    let first = box_by_node_id(&tree, Id(11));
    let last = box_by_node_id(&tree, Id(13));
    assert_ne!(first.parent(), last.parent());
    assert_eq!(first.list_marker(), Some(crate::ListMarker::Ordered(1)));
    assert_eq!(last.list_marker(), Some(crate::ListMarker::Ordered(2)));
}

#[test]
fn ao7_standalone_table_cell_root_gets_a_table_context() {
    use DisplayBoxBehavior::Table;
    let dom = table_part(10, "table-cell", vec![text(11, "content")]);
    let styled = css::build_style_tree(&dom, None);
    let tree = BoxTree::generate(&styled, None);
    let wrapper = tree.root();
    assert_eq!(wrapper.parent(), None);
    assert_eq!(wrapper.display_behavior(), Table(Part::Wrapper));
    assert_eq!(wrapper.direct_node_id(), None);
    assert_eq!(wrapper.anchor_node_id(), Id(10));
    assert_children(&tree, wrapper, &[(Table(Part::Grid), None)]);
    let grid = tree.node(wrapper.children()[0]);
    assert_eq!(
        grid.establishes_formatting_context(),
        Some(FormattingContextKind::Table)
    );
    assert_children(&tree, grid, &[(Table(Part::Row), None)]);
    assert_children(
        &tree,
        tree.node(grid.children()[0]),
        &[(Table(Part::Cell), Some(Id(10)))],
    );
}
