use gfx::paint::PaintPhaseInput;
use layout::{LayoutPhaseInput, LayoutPhaseOutput, RetainedLayoutArtifact, layout_document};

use super::support::{TestMeasurer, page_with_identified_dom, style_output_for_test};

struct Snapshots {
    layout: String,
    input: String,
    order: String,
    operations: String,
    stacking: String,
}

fn fixture_snapshots(source: &str) -> Snapshots {
    let mut page = page_with_identified_dom(source);
    let key = page.retained_layout_key_seed().for_viewport_width(640.0);
    let styles = style_output_for_test(&mut page);
    let fresh = layout_document(LayoutPhaseInput::from_style_output(
        &styles,
        640.0,
        &TestMeasurer,
        None,
    ));
    let retained = RetainedLayoutArtifact::from_layout_output(key, &fresh)
        .materialize(styles.root())
        .unwrap();
    let snapshots = |output: &LayoutPhaseOutput<'_, '_>| {
        let paint = PaintPhaseInput::new(output).to_paint_input(&TestMeasurer);
        Snapshots {
            layout: [
                output.to_debug_snapshot(),
                output.to_flex_debug_snapshot(),
                output.to_grid_debug_snapshot(),
                output.to_table_debug_snapshot(),
                output.to_fragmentation_debug_snapshot(&TestMeasurer),
            ]
            .concat(),
            input: paint.to_debug_snapshot(),
            order: paint.to_order_debug_snapshot(),
            operations: paint.to_operation_debug_snapshot(),
            stacking: paint.to_stacking_context_debug_snapshot(),
        }
    };
    let snapshot = snapshots(&fresh);
    let replay = snapshots(&retained);
    assert_eq!(snapshot.layout, replay.layout);
    assert_eq!(snapshot.input, replay.input);
    assert_eq!(snapshot.order, replay.order);
    assert_eq!(snapshot.operations, replay.operations);
    assert_eq!(snapshot.stacking, replay.stacking);
    snapshot
}

fn assert_in_order(snapshot: &str, expected: &[&str]) {
    let mut rest = snapshot;
    for fragment in expected {
        let (_, next) = rest
            .split_once(fragment)
            .unwrap_or_else(|| panic!("missing {fragment:?} in order\n{snapshot}"));
        rest = next;
    }
}

#[test]
fn ao11_flex_paint_order_uses_order_and_source_ties_with_reverse_geometry() {
    let snapshots = fixture_snapshots(include_str!(
        "../../../../conformance/fixtures/advanced-layout/flex.html"
    ));
    assert_in_order(
        &snapshots.input,
        &[
            "background rect=x=40.00 y=0.00 w=40.00 h=24.00 color=rgba(255,0,0,255)",
            "replaced rect=x=40.00 y=0.00 w=16.00 h=12.00 kind=img",
            "background rect=x=80.00 y=0.00 w=40.00 h=24.00 color=rgba(0,128,0,255)",
            "background rect=x=0.00 y=0.00 w=40.00 h=24.00 color=rgba(0,0,255,255)",
        ],
    );
    let order = [
        "rgba(0,128,0,255)",
        "rgba(255,0,0,255)",
        "rgba(0,0,255,255)",
    ];
    assert_in_order(&snapshots.order, &order);
    assert_in_order(&snapshots.operations, &order);
    assert_in_order(
        &snapshots.operations,
        &[
            "kind=begin-clip",
            "color=rgba(255,0,0,255)",
            "kind=replaced",
            "rect=x=40.00 y=0.00 w=16.00 h=12.00 replaced-kind=img",
            "kind=end-clip",
        ],
    );
}

#[test]
fn ao11_grid_static_z_index_and_order_control_overlapping_items() {
    let snapshots = fixture_snapshots(include_str!(
        "../../../../conformance/fixtures/advanced-layout/grid.html"
    ));
    assert_eq!(snapshots.stacking.matches("static-layout-item(").count(), 2);
    let order = [
        "rgba(0,128,0,255)",
        "rgba(255,0,0,255)",
        "rgba(0,0,255,255)",
        "rgba(128,0,128,255)",
    ];
    assert_in_order(&snapshots.order, &order);
    assert_in_order(&snapshots.operations, &order);
    assert_in_order(
        &snapshots.operations,
        &[
            "kind=begin-clip",
            "rect=x=0.00 y=0.00 w=100.00 h=32.00 scope=contents-and-descendants",
            "rect=x=0.00 y=0.00 w=60.00 h=24.00 color=rgba(255,0,0,255)",
            "kind=end-clip",
            "kind=begin-clip",
            "rect=x=0.00 y=0.00 w=20.00 h=24.00 color=rgba(0,0,255,255)",
            "kind=end-clip",
            "kind=begin-clip",
            "rect=x=0.00 y=0.00 w=10.00 h=12.00 color=rgba(128,0,128,255)",
            "kind=end-clip",
        ],
    );
}

#[test]
fn ao11_table_paints_grid_caption_row_and_cell_geometry() {
    let snapshots = fixture_snapshots(include_str!(
        "../../../../conformance/fixtures/advanced-layout/table.html"
    ));
    assert!(
        snapshots
            .layout
            .contains("side=top rect=x=0.00 y=0.00 w=100.00 h=14.00")
    );
    assert_in_order(
        &snapshots.operations,
        &[
            "rect=x=0.00 y=14.00 w=100.00 h=32.00 color=rgba(255,0,0,255)",
            "rect=x=4.00 y=18.00 w=92.00 h=24.00 color=rgba(0,128,0,255)",
            "rect=x=4.00 y=18.00 w=92.00 h=24.00 color=rgba(0,0,255,255)",
            "rect=x=4.00 y=18.00 w=44.00 h=24.00 color=rgba(128,0,128,255)",
            "kind=begin-clip",
            "rect=x=4.00 y=18.00 w=44.00 h=24.00 scope=contents-and-descendants",
            "text=\"Table\"",
            "kind=end-clip",
            "rect=x=52.00 y=18.00 w=44.00 h=24.00 color=rgba(128,0,128,255)",
        ],
    );
    assert!(
        snapshots
            .operations
            .contains("rect=x=0.00 y=0.00 w=100.00 h=14.00 color=rgba(255,165,0,255)")
    );
}

#[test]
fn ao11_multicol_paints_layout_rule_rectangles_in_the_contents_clip() {
    let snapshots = fixture_snapshots(include_str!(
        "../../../../conformance/fixtures/advanced-layout/multicol.html"
    ));
    for x in [48, 108] {
        assert!(
            snapshots
                .layout
                .contains(&format!("rule-before=(x={x}.00 y=0.00 w=4.00 h=20.00)"))
        );
        assert!(snapshots.input.contains(&format!(
            "primitive column-rule rect=x={x}.00 y=0.00 w=4.00 h=20.00 color=rgba(128,0,128,255)"
        )));
    }
    assert_in_order(
        &snapshots.operations,
        &[
            "color=rgba(245,245,220,255)",
            "kind=begin-clip",
            "rect=x=0.00 y=0.00 w=100.00 h=20.00 scope=contents-and-descendants",
            "rect=x=48.00 y=0.00 w=4.00 h=20.00 color=rgba(128,0,128,255)",
            "rect=x=108.00 y=0.00 w=4.00 h=20.00 color=rgba(128,0,128,255)",
            "rect=x=60.00 y=0.00 w=40.00 h=20.00 color=rgba(0,128,0,255)",
            "text=\"Second\"",
            "kind=end-clip",
        ],
    );
}

#[test]
fn ao11_column_rules_require_visible_solid_rules_between_populated_columns() {
    let snapshots = fixture_snapshots(concat!(
        "<!doctype html><style>",
        "article{width:100px;height:20px;column-count:2;column-gap:20px;column-fill:auto}",
        "article>div{height:20px}",
        "</style>",
        "<article style='column-rule:4px solid red'><div></div></article>",
        "<article style='column-rule:0 solid red'><div></div><div></div></article>",
        "<article style='column-rule:4px solid transparent'><div></div><div></div></article>",
        "<article style='column-rule:4px hidden red'><div></div><div></div></article>",
        "<article style='column-rule:4px dashed red'><div></div><div></div></article>",
    ));
    assert!(!snapshots.input.contains("primitive column-rule"));
    assert!(!snapshots.operations.contains("detail=column-rule"));
}

#[test]
fn ao11_negative_static_items_paint_above_their_context_background_and_border() {
    for display in ["flex", "grid"] {
        let snapshots = fixture_snapshots(&format!(
            "<!doctype html><style>body{{margin:0}} #host{{display:{display};position:relative;z-index:0;\
            width:80px;height:40px;overflow:hidden;background-color:red;border-top-width:2px;\
            border-top-style:solid;border-top-color:purple}}\
            #lower{{z-index:-1;width:80px;height:10px;background-color:blue}}\
            #normal{{width:10px;height:5px;background-color:green}}</style>\
            <div id=host><div id=lower></div><div id=normal></div></div>"
        ));
        assert_eq!(snapshots.stacking.matches("static-layout-item(").count(), 1);
        assert_eq!(
            snapshots
                .operations
                .matches("color=rgba(255,0,0,255)")
                .count(),
            1
        );
        assert_in_order(
            &snapshots.order,
            &[
                "phase=stacking-context-background",
                "color=rgba(255,0,0,255)",
                "phase=box-border",
                "layer=negative-z-index",
                "color=rgba(0,0,255,255)",
                "color=rgba(0,128,0,255)",
            ],
        );
        assert_in_order(
            &snapshots.operations,
            &[
                "color=rgba(255,0,0,255)",
                "detail=border-top",
                "kind=begin-clip",
                "rect=x=0.00 y=0.00 w=80.00 h=42.00 scope=contents-and-descendants",
                "color=rgba(0,0,255,255)",
                "kind=end-clip",
                "color=rgba(0,128,0,255)",
            ],
        );
    }
}

#[test]
fn ao11_grid_controls_have_one_context_at_the_eligible_box() {
    let source = concat!(
        "<!doctype html><div style='display:grid'>",
        "<input style='display:inline;position:relative;z-index:2'>",
        "<input style='display:inline;z-index:3'></div>",
    );
    let snapshots = fixture_snapshots(source);
    let positioned: Vec<_> = snapshots
        .stacking
        .lines()
        .filter(|line| line.contains("source=positioned-element("))
        .collect();
    let static_items: Vec<_> = snapshots
        .stacking
        .lines()
        .filter(|line| line.contains("source=static-layout-item("))
        .collect();
    assert_eq!(positioned.len(), 1, "{}", snapshots.stacking);
    assert_eq!(static_items.len(), 1, "{}", snapshots.stacking);
    assert!(positioned[0].contains("parent=0") && positioned[0].contains("z-index=2"));
    assert!(static_items[0].contains("parent=0") && static_items[0].contains("z-index=3"));
}
