use gfx::paint::PaintPhaseInput;
use layout::{CssPx, LayoutPhaseInput, LayoutPhaseOutput, RetainedLayoutArtifact, layout_document};

use super::support::{TestMeasurer, page_with_identified_dom, style_output_for_test};

fn fixture_snapshots(source: &str) -> String {
    let mut page = page_with_identified_dom(source);
    let height = CssPx::new(480.0);
    let key = page.retained_layout_key_seed().for_viewport(640.0, height);
    let styles = style_output_for_test(&mut page);
    let fresh = layout_document(
        LayoutPhaseInput::from_style_output(&styles, 640.0, &TestMeasurer, None)
            .with_viewport_height(height),
    );
    let retained = RetainedLayoutArtifact::from_layout_output(key, &fresh)
        .materialize(styles.root())
        .expect("retained layout should materialize against the same styles");
    let snapshots = |output: &LayoutPhaseOutput<'_, '_>| {
        [
            output.to_debug_snapshot(),
            output.to_containing_block_debug_snapshot(),
            output.to_relative_positioning_debug_snapshot(),
            output.to_absolute_positioning_debug_snapshot(),
            output.to_fixed_sticky_positioning_debug_snapshot(),
            output.to_advanced_flow_debug_snapshot(),
            output.to_fragmentation_debug_snapshot(&TestMeasurer),
            PaintPhaseInput::new(output)
                .to_paint_input(&TestMeasurer)
                .to_operation_debug_snapshot(),
        ]
        .concat()
    };
    let snapshot = snapshots(&fresh);
    assert_eq!(snapshot, snapshots(&retained));
    snapshot
}

fn assert_snapshot_contains(snapshot: &str, expected: &[&str]) {
    for expected in expected {
        assert!(
            snapshot.contains(expected),
            "missing {expected:?}\n{snapshot}"
        );
    }
}

#[test]
fn an10_positioned_fragments_reach_paint_in_stacking_order() {
    let snapshot = fixture_snapshots(include_str!(
        "../../../../conformance/fixtures/layout-positioning-paint.html"
    ));
    assert_snapshot_contains(
        &snapshot,
        &[
            "offset=(8.00,5.00) visual=x=32.00 y=5.00 w=176.00 h=96.00",
            "position=absolute containing-block=padding:",
            "origin=(26.00,2.00) width=172.00px",
            "position=absolute containing-block=initial origin=(0.00,0.00)",
            "out-of-flow-participants: 2",
            "kind=absolute positioned-cb=",
            "space=document border=(x=156.00 y=19.00 w=40.00 h=24.00)",
        ],
    );
    let below = "rect=x=160.00 y=31.00 w=35.00 h=25.00 color=rgba(255,0,0,255)";
    let above = "rect=x=156.00 y=19.00 w=40.00 h=24.00 color=rgba(0,0,255,255)";
    assert_snapshot_contains(&snapshot, &[below, above]);
    assert!(snapshot.find(below) < snapshot.find(above));
}

#[test]
fn an10_fixed_and_sticky_keep_distinct_containing_blocks_and_placements() {
    let snapshot = fixture_snapshots(include_str!(
        "../../../../conformance/fixtures/layout-static-positioning.html"
    ));
    assert_snapshot_contains(
        &snapshot,
        &[
            "kind=fixed positioned-cb=",
            "position=fixed containing-block=fixed-viewport origin=(0.00,0.00)",
            "space=document border=(x=580.00 y=435.00 w=40.00 h=30.00)",
            "scroll-adjustment=deferred insets=(top=5px right=auto bottom=auto left=auto)",
            "space=document border=(x=30.00 y=27.00 w=80.00 h=12.00)",
        ],
    );
}

#[test]
fn an10_float_and_clear_fragments_reach_paint_with_text_avoidance() {
    let snapshot = fixture_snapshots(include_str!(
        "../../../../conformance/fixtures/layout-float-clear-paint.html"
    ));
    assert_snapshot_contains(
        &snapshot,
        &[
            "float-band=(x=0.00 y=0.00 w=180.00 h=64.00)",
            "float-band=(x=48.00 y=0.00 w=132.00 h=24.00)",
            "clearance=(clear=both decision=applied amount=44.00px)",
            "space=document border=(x=0.00 y=64.00 w=180.00 h=10.00)",
            "rect=x=0.00 y=0.00 w=48.00 h=64.00 color=rgba(255,0,0,255)",
            "rect=x=156.00 y=0.00 w=24.00 h=24.00 color=rgba(0,0,255,255)",
            "rect=x=0.00 y=64.00 w=180.00 h=10.00 color=rgba(0,128,0,255)",
        ],
    );
    assert!(
        snapshot.lines().any(|line| line.contains("kind=draw-text")
            && line.contains("rect=x=52.00 ")
            && line.ends_with("text=\"Avoid\"")),
        "{snapshot}"
    );
}

#[test]
fn an10_continuous_fragments_preserve_break_hints_and_paint_each_line_slice() {
    let snapshot = fixture_snapshots(include_str!(
        "../../../../conformance/fixtures/layout-continuous-fragments.html"
    ));
    assert_snapshot_contains(
        &snapshot,
        &[
            "context: continuous\nfragmentainers: 0",
            "break-before=Auto break-after=Column break-inside=Auto",
            "break-before=Page break-after=Auto break-inside=AvoidPage",
            "break-opportunity between-blocks",
            "break-opportunity between-lines",
            "rect=x=0.00 y=30.00 w=100.00 h=80.00 color=rgba(0,0,255,255)",
        ],
    );
    let operations = snapshot.split_once("paint-operation-snapshot\n").unwrap().1;
    let clip = operations.find("kind=begin-clip").unwrap();
    let end = operations.find("kind=end-clip").unwrap();
    assert!(
        operations[clip..]
            .lines()
            .next()
            .unwrap()
            .contains("rect=x=0.00 y=30.00 w=100.00 h=80.00 scope=contents-and-descendants")
    );
    let slices: Vec<_> = operations[clip..end]
        .lines()
        .filter(|line| {
            line.contains("detail=background") && line.ends_with("color=rgba(255,165,0,255)")
        })
        .collect();
    assert_eq!(slices.len(), 2, "{operations}");
    for (slice, rectangle) in slices.iter().zip([
        "x=4.00 y=35.00 w=90.00 h=10.00",
        "x=4.00 y=47.00 w=40.00 h=10.00",
    ]) {
        assert!(snapshot.contains(&format!("space=document border=({rectangle})")));
        assert!(slice.contains(&format!("rect={rectangle} ")), "{slice}");
    }
}
