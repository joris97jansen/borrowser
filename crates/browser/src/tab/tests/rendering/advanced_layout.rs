use super::{Tab, aq2_input, aq5_frame, tab_with_render_document};
use crate::rendering::{
    RetainedLayoutArtifactAction, RetainedPaintArtifactAction, RetainedRenderStateDebugSnapshot,
};
use crate::tab::tests::support::{element_id, publish_addressing_patches};
use egui::{Color32, Context, Rect, Shape};
use html::{DomPatch, Node, PatchKey, internal::unqualified_attribute};

fn painted_item(tab: &mut Tab, ctx: &Context, scale: f32) -> Rect {
    let output = aq5_frame(tab, ctx, aq2_input(800., 600., scale));
    let mut fills = output.shapes.iter().filter_map(|shape| match &shape.shape {
        Shape::Rect(rect) if rect.fill == Color32::from_rgb(136, 68, 170) => Some(rect.rect),
        _ => None,
    });
    let rect = fills.next().expect("marked item must be painted");
    assert!(fills.next().is_none());
    rect
}

fn assert_rebuilt(
    before: &RetainedRenderStateDebugSnapshot,
    after: &RetainedRenderStateDebugSnapshot,
) {
    let layout = after.layout_artifacts;
    let paint = after.paint_artifacts;
    assert_ne!(layout.key, before.layout_artifacts.key);
    assert_eq!(paint.key.unwrap().layout_key, layout.key.unwrap());
    assert_eq!(
        layout.stats.recompute_count,
        before.layout_artifacts.stats.recompute_count + 1
    );
    assert_eq!(
        paint.stats.recompute_count,
        before.paint_artifacts.stats.recompute_count + 1
    );
    assert_eq!(paint.last_action, RetainedPaintArtifactAction::Recomputed);
}

fn assert_replay(tab: &mut Tab, ctx: &Context, scale: f32, expected: Rect) {
    let current = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(painted_item(tab, ctx, scale), expected);
    let replay = tab.page.retained_render_state_debug_snapshot();
    assert_eq!(replay.layout_artifacts.key, current.layout_artifacts.key);
    assert_eq!(replay.paint_artifacts.key, current.paint_artifacts.key);
    assert_eq!(
        replay.layout_artifacts.last_action,
        RetainedLayoutArtifactAction::Reused
    );
    assert_eq!(
        replay.paint_artifacts.last_action,
        RetainedPaintArtifactAction::Reused
    );
}

#[test]
fn ao10_advanced_css_properties_relayout_repaint_and_reuse() {
    for (css, body, widths) in [
        (
            "#host{display:flex}#item{flex:0 0 20px}#host.changed #item{flex-basis:55px}",
            "<div id=host><div id=item></div></div>",
            [20., 55.],
        ),
        (
            "#host{display:grid;grid-template-columns:30px}#host.changed{grid-template-columns:70px}",
            "<div id=host><div id=item></div></div>",
            [30., 70.],
        ),
        (
            "#host{table-layout:fixed;width:120px;border-spacing:0}#host.changed{border-spacing:12px}",
            "<table id=host><tr><td id=item><td></table>",
            [60., 42.],
        ),
        (
            "#host{width:120px;column-count:2;column-gap:0}#host.changed{column-count:3}#item{break-before:column}",
            "<div id=host><div style='height:16px'></div><div id=item></div></div>",
            [60., 40.],
        ),
    ] {
        let source = format!(
            "<!doctype html><style>body{{margin:0}}#item{{height:16px;background-color:#8844aa}}{css}</style>{body}"
        );
        let mut tab = tab_with_render_document(&source);
        let ctx = Context::default();
        let initial = painted_item(&mut tab, &ctx, 1.);
        assert_eq!(initial.width(), widths[0], "{css}");
        assert_replay(&mut tab, &ctx, 1., initial);
        let before = tab.page.retained_render_state_debug_snapshot();

        let host = element_id(tab.page.dom.as_deref().unwrap(), "host");
        publish_addressing_patches(
            &mut tab,
            vec![DomPatch::SetAttributes {
                key: PatchKey::from_id(host),
                attributes: vec![
                    unqualified_attribute("id", "host"),
                    unqualified_attribute("class", "changed"),
                ],
            }],
        )
        .unwrap();

        let changed = painted_item(&mut tab, &ctx, 1.);
        assert_eq!(changed.width(), widths[1], "{css}");
        let after = tab.page.retained_render_state_debug_snapshot();
        assert_rebuilt(&before, &after);
        let old = before.layout_artifacts.key.unwrap();
        let new = after.layout_artifacts.key.unwrap();
        assert!(
            new.layout_style_generation > old.layout_style_generation,
            "{css}"
        );
        assert_eq!(
            new.text_measurement_generation,
            old.text_measurement_generation
        );
        assert_eq!(
            new.replaced_metadata_generation,
            old.replaced_metadata_generation
        );
        assert_replay(&mut tab, &ctx, 1., changed);
    }
}

#[test]
fn ao10_grid_text_changes_and_measurement_changes_rebuild_intrinsic_tracks() {
    let mut tab = tab_with_render_document(concat!(
        "<!doctype html><style>body{margin:0}#grid{display:grid;grid-template-columns:max-content}",
        "#item{font-size:25vw;white-space:nowrap;line-height:220px;background-color:#8844aa}</style>",
        "<div id=grid><div id=item>W</div></div>",
    ));
    let ctx = Context::default();
    let initial = painted_item(&mut tab, &ctx, 1.);
    let before = tab.page.retained_render_state_debug_snapshot();

    fn text_node(node: &Node) -> Option<&Node> {
        if matches!(node, Node::Text { text, .. } if text == "W") {
            return Some(node);
        }
        node.children()?.iter().find_map(text_node)
    }

    let text_id = text_node(tab.page.dom.as_deref().unwrap()).unwrap().id();
    publish_addressing_patches(
        &mut tab,
        vec![DomPatch::SetText {
            key: PatchKey::from_id(text_id),
            text: "WW".into(),
        }],
    )
    .unwrap();
    let text_changed = painted_item(&mut tab, &ctx, 1.);
    assert!(text_changed.width() > initial.width());
    let after_text = tab.page.retained_render_state_debug_snapshot();
    assert_rebuilt(&before, &after_text);
    let old = before.layout_artifacts.key.unwrap();
    let new = after_text.layout_artifacts.key.unwrap();
    assert!(new.layout_input_generation > old.layout_input_generation);
    assert_eq!(
        new.text_measurement_generation,
        old.text_measurement_generation
    );
    assert_replay(&mut tab, &ctx, 1., text_changed);

    // egui limits the realizable font size for this DPR. The CSS font size
    // and viewport stay the same while the measured advances get smaller.
    let metrics_changed = painted_item(&mut tab, &ctx, 3.);
    assert!(metrics_changed.width() < text_changed.width());
    let after_metrics = tab.page.retained_render_state_debug_snapshot();
    assert_rebuilt(&after_text, &after_metrics);
    assert_eq!(
        after_metrics.style_artifacts.key,
        after_text.style_artifacts.key
    );
    let new = after_metrics.layout_artifacts.key.unwrap();
    assert_eq!(
        new.text_measurement_generation,
        after_text
            .layout_artifacts
            .key
            .unwrap()
            .text_measurement_generation
            + 1
    );
    assert_replay(&mut tab, &ctx, 3., metrics_changed);
}
