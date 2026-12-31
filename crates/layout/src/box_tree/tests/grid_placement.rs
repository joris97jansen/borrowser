use std::ops::Range;

use html::{DocumentMode, ElementNamespace, Node, internal::Id};

use super::support::{
    TestMeasurer, comment, doc, doc_with_body, element_with_attributes,
    find_layout_by_direct_node_id, text,
};
use crate::{
    BoxKind, FormattingContextKind, LayoutBox, LayoutPhaseInput, RetainedLayoutArtifact,
    RetainedLayoutKeySeed, grid::PlacementPhase, layout_document,
};

fn element(id: u32, name: &str, attributes: Vec<(&str, &str)>, children: Vec<Node>) -> Node {
    element_with_attributes(
        id,
        ElementNamespace::Html,
        name,
        attributes,
        vec![],
        children,
    )
}

fn computed_styles(dom: &Node) -> css::StyledNode<'_> {
    let stylesheet = css::parse_stylesheet_with_options(
        "html, body, div { display: block }",
        &css::ParseOptions::stylesheet(),
    );
    css::build_style_tree_with_stylesheets(
        dom,
        css::SelectorMatchingEnvironment::new(DocumentMode::NoQuirks),
        &[stylesheet],
    )
    .unwrap()
}

fn item(id: u32, style: &str) -> Node {
    element(id, "div", vec![("style", style)], vec![])
}

fn positions(grid: &LayoutBox<'_, '_>) -> Vec<(usize, Range<i32>, Range<i32>, PlacementPhase)> {
    grid.grid
        .as_ref()
        .unwrap()
        .items
        .iter()
        .map(|item| {
            (
                item.source_index,
                item.rows.clone(),
                item.columns.clone(),
                item.placement,
            )
        })
        .collect()
}

#[test]
fn explicit_grid_tracks_and_numeric_placement_survive_retained_layout() {
    use PlacementPhase::Explicit;

    let dom = doc_with_body(vec![element(
        2,
        "div",
        vec![(
            "style",
            "display:grid; grid-template-rows:10px 20px auto; grid-template-columns:repeat(2, 1fr 30px); gap:8px 5%; grid-auto-columns:11px 22px",
        )],
        vec![
            item(3, "grid-area:2 / 4 / 1 / 2"),
            item(
                4,
                "grid-row-start:5; grid-row-end:5; grid-column-start:span 2; grid-column-end:-1",
            ),
            item(5, "grid-row:-5 / -4; grid-column:-7 / -5"),
            item(6, "grid-row:1; grid-column:2"),
        ],
    )]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let container = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();

    assert_eq!(
        positions(container),
        [
            (0, 0..1, 1..3, Explicit),
            (1, 4..5, 2..4, Explicit),
            (2, -1..0, -2..0, Explicit),
            (3, 0..1, 1..2, Explicit),
        ],
    );
    let snapshot = output.to_grid_debug_snapshot();
    for line in [
        "rows: explicit=0..3 tracks=10px 20px auto implicit-before=1 implicit-after=2 auto-tracks=auto gap=8px",
        "columns: explicit=0..4 tracks=1fr 30px 1fr 30px implicit-before=2 implicit-after=0 auto-tracks=11px 22px gap=5%",
        "rows=-1..0 columns=-2..0 placement=explicit",
    ] {
        assert!(snapshot.contains(line), "missing {line:?} in {snapshot}");
    }

    let key = RetainedLayoutKeySeed {
        identity_domain: 1,
        layout_input_generation: 1,
        layout_style_generation: 1,
        text_measurement_generation: 0,
        replaced_metadata_generation: 0,
    }
    .for_viewport_width(500.0);
    let retained = RetainedLayoutArtifact::from_layout_output(key, &output);
    let equivalent_style = computed_styles(&dom);
    let restored = retained.materialize(&equivalent_style).unwrap();
    assert_eq!(restored.to_grid_debug_snapshot(), snapshot);
}

#[test]
fn sparse_grid_placement_transposes_and_keeps_order_across_phases() {
    use PlacementPhase::{Automatic, Explicit, LockedCrossAxis, LockedFlowAxis};

    for (axis, major, minor) in [("row", "row", "column"), ("column dense", "column", "row")] {
        let dom = doc_with_body(vec![element(
            2,
            "div",
            vec![(
                "style",
                &format!(
                    "display:grid; grid-template-{major}s:1fr; grid-template-{minor}s:repeat(3,1fr); grid-auto-flow:{axis}"
                ),
            )],
            vec![
                item(3, &format!("grid-{major}:1; grid-{minor}:2")),
                item(4, &format!("grid-{major}:1; grid-{minor}:span 2")),
                item(5, &format!("grid-{major}:1")),
                item(6, &format!("order:-1; grid-{minor}:0; grid-{major}:span 0")),
                item(7, &format!("grid-{minor}:1")),
                item(8, &format!("grid-{minor}:4")),
                item(9, &format!("grid-{minor}:2")),
                item(10, &format!("grid-{minor}:span 2 / span 3")),
            ],
        )]);
        let styled = computed_styles(&dom);
        let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
        let container = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();

        let expected = [
            (3, 0..1, 0..1, Automatic),
            (0, 0..1, 1..2, Explicit),
            (1, 0..1, 2..4, LockedFlowAxis),
            (2, 0..1, 4..5, LockedFlowAxis),
            (4, 1..2, 0..1, LockedCrossAxis),
            (5, 1..2, 3..4, LockedCrossAxis),
            (6, 2..3, 1..2, LockedCrossAxis),
            (7, 2..3, 2..4, Automatic),
        ];
        let expected = expected.map(|(index, rows, columns, phase)| {
            if major == "row" {
                (index, rows, columns, phase)
            } else {
                (index, columns, rows, phase)
            }
        });
        assert_eq!(positions(container), expected);

        let snapshot = output.to_grid_debug_snapshot();
        assert!(
            snapshot.contains(&format!("auto-flow={axis} packing=sparse items=8")),
            "{snapshot}"
        );
    }
}

#[test]
fn generated_grid_items_exclude_nonparticipating_children() {
    let dom = doc(vec![element(
        2,
        "html",
        vec![("style", "display:inline-grid; order:42; grid-area:4/4/5/5")],
        vec![
            text(3, " "),
            item(4, "position:absolute; grid-area:99/99"),
            item(5, "display:none"),
            text(6, "word"),
            comment(7, "does not split a generated text sequence"),
            text(8, " next"),
            element(
                9,
                "span",
                vec![("style", "display:inline-grid; float:left; order:-1")],
                vec![item(10, "")],
            ),
            item(11, "position:fixed; grid-area:99/99"),
            element(12, "span", vec![], vec![item(13, "height:12px")]),
        ],
    )]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let root_grid = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
    assert_eq!(root_grid.kind, BoxKind::Block);
    assert_eq!(
        root_grid.establishes_formatting_context(),
        Some(FormattingContextKind::Grid)
    );
    assert_eq!(
        root_grid
            .children
            .iter()
            .map(LayoutBox::direct_node_id)
            .collect::<Vec<_>>(),
        [Some(Id(4)), None, Some(Id(9)), Some(Id(11)), Some(Id(12))],
    );
    assert_eq!(root_grid.children[1].children.len(), 2);
    assert!(
        root_grid.children[0]
            .positioning_scheme()
            .is_absolutely_positioned()
    );
    assert!(
        root_grid.children[3]
            .positioning_scheme()
            .is_absolutely_positioned()
    );
    let nested = &root_grid.children[2];
    assert_eq!(nested.kind, BoxKind::Block);
    assert!(nested.flow_participation().contributes_to_parent_flow());
    assert_eq!(
        nested.establishes_formatting_context(),
        Some(FormattingContextKind::Grid)
    );
    assert_eq!(nested.grid.as_ref().unwrap().items.len(), 1);
    assert_eq!(root_grid.children[4].kind, BoxKind::Block);
    assert_eq!(root_grid.children[4].rect.height, 12.0);

    let grid = root_grid.grid.as_ref().unwrap();
    assert_eq!(grid.rows.bounds, 0..3);
    assert_eq!(grid.columns.bounds, 0..1);
    assert_eq!(
        grid.items
            .iter()
            .map(|item| (item.source_index, item.order))
            .collect::<Vec<_>>(),
        [(2, -1), (1, 0), (4, 0)]
    );
}

#[test]
fn inline_grid_is_atomic_and_owns_its_generated_children() {
    let dom = doc_with_body(vec![element(
        2,
        "span",
        vec![("style", "display:inline")],
        vec![
            text(3, "before "),
            element(
                4,
                "span",
                vec![("style", "display:inline-grid; width:30px")],
                vec![item(5, "height:20px")],
            ),
            text(6, " after"),
        ],
    )]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let container = find_layout_by_direct_node_id(output.root(), Id(4)).unwrap();
    assert_eq!(container.kind, BoxKind::InlineBlock);
    assert_eq!(
        container.establishes_formatting_context(),
        Some(FormattingContextKind::Grid)
    );
    assert_eq!(
        positions(container),
        [(0, 0..1, 0..1, PlacementPhase::Automatic)]
    );
    // The usual atomic inline entry point measures the fallback box.
    assert_eq!(container.rect.width, 30.0);
    assert_eq!(container.rect.height, 20.0);
}

#[test]
fn grid_placement_clamps_large_references_and_crosses_occupancy_word_boundaries() {
    let dom = doc_with_body(vec![
        element(
            2,
            "div",
            vec![(
                "style",
                "display:grid; grid-template-columns:repeat(70, 1fr)",
            )],
            vec![
                item(3, "grid-area:1 / 1 / 2 / 64"),
                item(4, "grid-area:1 / 65"),
                item(5, "grid-column:span 2"),
            ],
        ),
        element(
            6,
            "div",
            vec![(
                "style",
                "display:grid; grid-template-areas:'only only'; grid-auto-columns:17px",
            )],
            vec![
                item(7, "grid-area:1 / -2147483648 / 2 / -2147483647"),
                item(8, "grid-area:2147483647 / -2 / span 2147483647 / -1"),
                item(9, "grid-area:only"),
            ],
        ),
        element(
            10,
            "div",
            vec![("style", "display:grid")],
            vec![
                item(11, "grid-area:1 / 1 / 2 / 9999"),
                item(12, "grid-row:1; grid-column:span 100"),
                item(13, "grid-row:1"),
            ],
        ),
    ]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let word_grid = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
    assert_eq!(
        positions(word_grid)[2],
        (2, 0..1, 65..67, PlacementPhase::Automatic)
    );

    let limits = find_layout_by_direct_node_id(output.root(), Id(6)).unwrap();
    assert_eq!(
        positions(limits),
        [
            (0, 0..1, -10_000..-9_999, PlacementPhase::Explicit),
            (1, 9_999..10_000, 1..2, PlacementPhase::Explicit),
            (2, 0..1, -9_999..-9_998, PlacementPhase::Automatic),
        ],
    );
    assert_eq!(limits.grid.as_ref().unwrap().columns.explicit.len(), 2);

    let locked = find_layout_by_direct_node_id(output.root(), Id(10)).unwrap();
    assert_eq!(
        positions(locked),
        [
            (0, 0..1, 0..9_998, PlacementPhase::Explicit),
            (1, 0..1, 9_998..10_000, PlacementPhase::LockedFlowAxis),
            (2, 0..1, 9_999..10_000, PlacementPhase::LockedFlowAxis),
        ],
    );
}

#[test]
fn grid_item_control_keeps_native_projection_and_uses_authored_placement() {
    let dom = doc_with_body(vec![element(
        2,
        "div",
        vec![("style", "display:grid")],
        vec![element(
            3,
            "input",
            vec![("style", "display:inline; grid-area:2/3; order:-1")],
            vec![],
        )],
    )]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let container = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
    assert_eq!(
        positions(container),
        [(0, 1..2, 2..3, PlacementPhase::Explicit)]
    );
    assert_eq!(container.grid.as_ref().unwrap().items[0].order, -1);

    let outer = &container.children[0];
    assert_eq!(outer.kind, BoxKind::Block);
    let control = &outer.children[0];
    assert_eq!(control.direct_node_id(), Some(Id(3)));
    assert_eq!(control.replaced, Some(crate::ReplacedKind::InputText));
    assert!(control.rect.height >= 18.0);
}

#[test]
fn saturated_grid_clamps_automatic_placement_to_terminal_track() {
    let dom = doc_with_body(vec![element(
        2,
        "div",
        vec![("style", "display:grid")],
        vec![
            item(3, "grid-area:-10001 / -10001 / 10001 / 10001"),
            item(4, ""),
        ],
    )]);
    let styled = computed_styles(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let container = find_layout_by_direct_node_id(output.root(), Id(2)).unwrap();
    assert_eq!(
        positions(container),
        [
            (
                0,
                -10_000..10_000,
                -10_000..10_000,
                PlacementPhase::Explicit
            ),
            (1, 9_999..10_000, -10_000..-9_999, PlacementPhase::Automatic),
        ],
    );
}
