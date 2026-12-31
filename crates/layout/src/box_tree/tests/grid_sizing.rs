use html::{DocumentMode, Node, internal::Id};

use super::support::{
    TestMeasurer, doc_with_body, element_with_attributes, find_layout_by_direct_node_id, text,
};
use crate::{
    LayoutBox, LayoutPhaseInput, Rectangle, ReplacedElementInfoProvider, layout_document,
    replaced::intrinsic::IntrinsicSize,
};

fn element(id: u32, name: &str, style: &str, children: Vec<Node>) -> Node {
    element_with_attributes(
        id,
        html::ElementNamespace::Html,
        name,
        vec![("style", style)],
        vec![],
        children,
    )
}

fn item(id: u32, style: &str) -> Node {
    element(id, "div", style, vec![])
}

fn styled(dom: &Node) -> css::StyledNode<'_> {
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

fn find<'a, 'style, 'dom>(
    root: &'a LayoutBox<'style, 'dom>,
    id: u32,
) -> &'a LayoutBox<'style, 'dom> {
    find_layout_by_direct_node_id(root, Id(id)).unwrap()
}

fn rect(root: &LayoutBox<'_, '_>, id: u32) -> Rectangle {
    find(root, id).rect
}

fn assert_tracks(grid: &LayoutBox<'_, '_>, columns: &[f64], rows: &[f64]) {
    let used = grid.grid_layout.as_ref().unwrap();
    let sizes = |axis: &crate::grid::sizing::AxisLayout| {
        axis.tracks
            .iter()
            .map(|track| track.size)
            .collect::<Vec<_>>()
    };
    let assert_sizes = |actual: Vec<f64>, expected: &[f64]| {
        assert_eq!(actual.len(), expected.len());
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 0.0001),
            "tracks {actual:?}, expected {expected:?}",
        );
    };
    assert_sizes(sizes(&used.columns), columns);
    assert_sizes(sizes(&used.rows), rows);
}

#[test]
fn grid_sizing_resolves_repeat_percent_fraction_fixed_tracks_and_spanned_gutters() {
    let dom = doc_with_body(vec![element(
        2,
        "div",
        "display:grid;width:300px;height:140px;grid-template-columns:repeat(2, 20px) 25% 1fr 2fr;grid-template-rows:30px 50%;gap:10px 5px",
        vec![
            item(3, "grid-column:3/6;grid-row:1/3"),
            item(4, "grid-column:5;grid-row:2;height:50%"),
        ],
    )]);
    let styled = styled(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let root = output.root();
    assert_tracks(find(root, 2), &[20., 20., 75., 55., 110.], &[30., 70.]);
    assert_eq!(
        rect(root, 3),
        Rectangle {
            x: 50.,
            y: 0.,
            width: 250.,
            height: 110.
        }
    );
    assert_eq!(
        rect(root, 4),
        Rectangle {
            x: 190.,
            y: 40.,
            width: 110.,
            height: 35.
        }
    );
    let debug = output.to_grid_debug_snapshot();
    for excerpt in [
        "used-columns: sizing-space=300.00px gap=5.00px",
        "track[3]: start=130.00px size=55.00px",
        "area=(50.00,0.00,250.00,110.00) justify-self=stretch align-self=stretch",
    ] {
        assert!(debug.contains(excerpt), "{debug}");
    }
}

#[test]
fn grid_sizing_cycles_implicit_definitions_on_both_sides_of_the_template() {
    let dom = doc_with_body(vec![element(
        2,
        "div",
        "display:grid;grid-template-columns:40px;grid-template-rows:10px;grid-auto-columns:11px 22px;gap:3px",
        vec![
            item(3, "grid-column:-4;grid-row:1"),
            item(4, "grid-column:4;grid-row:1"),
        ],
    )]);
    let styled = styled(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 400.0, &TestMeasurer, None));
    assert_tracks(
        find(output.root(), 2),
        &[11., 22., 40., 11., 22., 11.],
        &[10.],
    );
    assert_eq!(rect(output.root(), 4).x, 121.);
    assert_eq!(rect(output.root(), 4).width, 11.);
}

#[test]
fn grid_sizing_freezes_flexible_minimums_and_leaves_partial_fraction_space() {
    let dom = doc_with_body(vec![
        element(
            2,
            "div",
            "display:grid;width:180px;grid-template-columns:minmax(90px,1fr) 1fr .25fr;grid-template-rows:10px",
            vec![],
        ),
        element(
            3,
            "div",
            "display:grid;width:180px;grid-template-columns:minmax(30px,20px) .25fr 0fr;grid-template-rows:10px",
            vec![item(4, "grid-column:3;width:10px")],
        ),
    ]);
    let styled = styled(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    assert_tracks(find(output.root(), 2), &[90., 72., 18.], &[10.]);
    assert_tracks(find(output.root(), 3), &[30., 35., 10.], &[10.]);
}

struct Images;

impl ReplacedElementInfoProvider for Images {
    fn resolve_image_source(&self, _: Id, _: &str) -> Option<String> {
        None
    }

    fn intrinsic_for_img(&self, _: Id) -> Option<IntrinsicSize> {
        Some(IntrinsicSize::raster([60, 30]))
    }
}

#[test]
fn grid_sizing_uses_text_images_and_final_column_width_for_rows() {
    let dom = doc_with_body(vec![element(
        2,
        "div",
        "display:grid;font-size:10px;line-height:12px;grid-template-columns:auto auto 20px;justify-content:start;column-gap:4px",
        vec![
            text(3, "alpha beta"),
            element(4, "img", "justify-self:center;align-self:end", vec![]),
            element(5, "div", "", vec![text(6, "abc def ghi")]),
        ],
    )]);
    let styled = styled(&dom);
    let output = layout_document(LayoutPhaseInput::new(
        &styled,
        500.0,
        &TestMeasurer,
        Some(&Images),
    ));
    let root = output.root();
    assert_tracks(find(root, 2), &[50., 60., 20.], &[44.]);
    assert_eq!(
        rect(root, 4),
        Rectangle {
            x: 54.,
            y: 14.,
            width: 60.,
            height: 30.
        }
    );
    assert_eq!(rect(root, 5).height, 44.);
    let debug = output.to_grid_debug_snapshot();
    assert!(
        debug.contains("intrinsic inline=(25.00/25.00/50.00)"),
        "{debug}"
    );
    assert!(
        debug.contains("intrinsic inline=(60.00/60.00/60.00)"),
        "{debug}"
    );
}

#[test]
fn grid_sizing_shares_spanning_contributions_and_keeps_fit_content_capped() {
    let dom = doc_with_body(vec![
        element(
            2,
            "div",
            "display:grid;justify-content:start;grid-template-columns:auto auto;gap:10px",
            vec![item(3, "grid-column:1/3;width:100px;height:15px")],
        ),
        element(
            4,
            "div",
            "display:grid;font-size:10px;grid-template-columns:fit-content(35px) min-content max-content",
            vec![
                element(5, "div", "", vec![text(6, "abcd efgh")]),
                element(7, "div", "", vec![text(8, "abcd efgh")]),
                element(9, "div", "", vec![text(10, "abcd efgh")]),
            ],
        ),
    ]);
    let styled = styled(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    assert_tracks(find(output.root(), 2), &[45., 45.], &[15.]);
    assert_tracks(find(output.root(), 4), &[35., 20., 45.], &[32.]);
}

#[test]
fn grid_sizing_aligns_the_tracks_and_item_margin_boxes() {
    let dom = doc_with_body(vec![element(
        2,
        "div",
        "display:grid;width:200px;height:130px;grid-template-columns:40px 30px;grid-template-rows:40px 20px;gap:10px;justify-content:space-between;align-content:center;justify-items:end;align-items:center",
        vec![
            item(3, "width:10px;height:10px;margin-right:3px"),
            item(
                4,
                "grid-area:2/2;width:10px;height:10px;justify-self:center;align-self:end",
            ),
            item(
                5,
                "grid-area:2/1;justify-self:stretch;align-self:stretch;margin-top:2px;margin-bottom:2px;margin-left:3px;margin-right:3px;padding-left:1px",
            ),
        ],
    )]);
    let styled = styled(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let root = output.root();
    assert_eq!(
        rect(root, 3),
        Rectangle {
            x: 27.,
            y: 45.,
            width: 10.,
            height: 10.
        }
    );
    assert_eq!(
        rect(root, 4),
        Rectangle {
            x: 180.,
            y: 90.,
            width: 10.,
            height: 10.
        }
    );
    assert_eq!(
        rect(root, 5),
        Rectangle {
            x: 3.,
            y: 82.,
            width: 34.,
            height: 16.
        }
    );
}

#[test]
fn grid_sizing_resolves_cyclic_percentages_after_intrinsic_height_and_preserves_overflow() {
    let dom = doc_with_body(vec![element(
        2,
        "div",
        "display:grid;grid-template-columns:35px;grid-template-columns:subgrid;grid-template-rows:50% auto;row-gap:20%;justify-items:safe center",
        vec![
            item(3, "width:50px;height:30px"),
            item(4, "width:50px;height:20px;justify-self:unsafe center"),
        ],
    )]);
    let styled = styled(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let root = output.root();
    assert_tracks(find(root, 2), &[35.], &[25., 20.]);
    assert_eq!(rect(root, 2).height, 50.);
    assert_eq!(
        rect(root, 3),
        Rectangle {
            x: 0.,
            y: 0.,
            width: 50.,
            height: 30.
        }
    );
    assert_eq!(
        rect(root, 4),
        Rectangle {
            x: -7.5,
            y: 35.,
            width: 50.,
            height: 20.
        }
    );
}

#[test]
fn grid_sizing_shrinkwraps_inline_grid_and_reuses_nested_row_measurement() {
    let mut child = item(15, "width:20px;height:18px");
    for id in (4..15).rev() {
        child = element(id, "span", "display:grid", vec![child]);
    }
    let dom = doc_with_body(vec![element(
        2,
        "span",
        "display:inline-grid;grid-template-columns:auto 20px;gap:5px",
        vec![child, item(16, "height:12px")],
    )]);
    let styled = styled(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 500.0, &TestMeasurer, None));
    let root = output.root();
    assert_tracks(find(root, 2), &[20., 20.], &[18.]);
    assert_eq!((rect(root, 2).width, rect(root, 2).height), (45., 18.));
    assert_eq!((rect(root, 14).width, rect(root, 14).height), (20., 18.));
}

#[test]
fn grid_sizing_resolves_row_fractions_with_and_without_a_definite_height() {
    for (height, expected) in [("", [12., 24.]), ("height:100px", [30., 60.])] {
        let dom = doc_with_body(vec![element(
            2,
            "div",
            &format!("display:grid;grid-template-rows:1fr 2fr;row-gap:10px;{height}"),
            vec![item(3, "height:12px"), item(4, "height:18px")],
        )]);
        let styled = styled(&dom);
        let output = layout_document(LayoutPhaseInput::new(&styled, 100.0, &TestMeasurer, None));
        let root = output.root();
        assert_tracks(find(root, 2), &[100.], &expected);
        assert_eq!(
            rect(root, 2).height,
            (expected[0] + expected[1] + 10.) as f32
        );
        assert_eq!(rect(root, 4).y, (expected[0] + 10.) as f32);
    }
}

#[test]
fn grid_sizing_resolves_relative_insets_against_the_items_grid_area() {
    use crate::{AvailableSize, ContainingBlockReference, CssPx};

    let dom = doc_with_body(vec![element(
        2,
        "div",
        "display:grid;width:200px;grid-template-columns:80px 120px;grid-template-rows:20px 60px;row-gap:10px",
        vec![item(
            3,
            "grid-area:2/2;position:relative;left:25%;top:50%;width:50%;height:50%",
        )],
    )]);
    let styled = styled(&dom);
    let output = layout_document(LayoutPhaseInput::new(&styled, 400.0, &TestMeasurer, None));
    let root = output.root();
    let item = find(root, 3);
    assert_eq!(
        item.flow_border_box(),
        Some(Rectangle {
            x: 80.,
            y: 30.,
            width: 60.,
            height: 30.
        })
    );
    assert_eq!(
        item.border_box(),
        Some(Rectangle {
            x: 110.,
            y: 60.,
            width: 60.,
            height: 30.
        })
    );
    let reference = output.containing_block_for(item.box_id()).unwrap();
    assert_eq!(
        reference.id,
        ContainingBlockReference::GridArea {
            grid: find(root, 2).box_id(),
            item: item.box_id(),
        }
    );
    let definite = |px| AvailableSize::Definite(CssPx::new(px).unwrap());
    assert_eq!(reference.origin, Some([80., 30.]));
    assert_eq!(reference.inline_size, definite(120.));
    assert_eq!(reference.percentage_block_basis, definite(60.));
}

#[test]
fn grid_sizing_reuses_inline_contributions_during_nested_row_relayout() {
    use std::cell::Cell;

    struct CountingMeasurer(Cell<usize>);

    impl crate::TextMeasurer for CountingMeasurer {
        fn measure(&self, text: &str, style: &css::ComputedStyle) -> f32 {
            self.0.set(self.0.get() + 1);
            TestMeasurer.measure(text, style)
        }

        fn line_height(&self, style: &css::ComputedStyle) -> f32 {
            TestMeasurer.line_height(style)
        }
    }

    let measurements = |depth: u32| {
        let leaf = element(depth + 2, "div", "", vec![text(depth + 3, "content")]);
        let nested = (2..depth + 2).rev().fold(leaf, |child, id| {
            element(id, "div", "display:grid", vec![child])
        });
        let dom = doc_with_body(vec![nested]);
        let styled = styled(&dom);
        let measurer = CountingMeasurer(Cell::new(0));
        let output = layout_document(LayoutPhaseInput::new(&styled, 400.0, &measurer, None));
        assert!(rect(output.root(), 2).height > 0.0);
        measurer.0.get()
    };
    let shallow = measurements(24);
    let deep = measurements(48);
    // Each level measures its own remaining subtree once. Row and final
    // relayout must reuse those intrinsic widths to avoid a third traversal.
    assert!(
        shallow > 0 && deep <= 5 * shallow,
        "{shallow} versus {deep} measurements"
    );
}
