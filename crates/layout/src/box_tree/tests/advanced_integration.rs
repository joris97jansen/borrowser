use html::internal::Id;

use super::support::{
    NaturalImage, TestMeasurer, doc, element, find_layout_by_direct_node_id, text,
};
use crate::{
    ContainingBlockReference, LayoutPhaseInput, Rectangle, RetainedLayoutArtifact,
    RetainedLayoutKeySeed, layout_document,
};

#[test]
fn ao10_table_cell_combines_image_and_text_in_the_parent_grid_track() {
    let dom = doc(vec![element(
        2,
        "div",
        vec![
            ("display", "grid"),
            ("grid-template-columns", "max-content"),
        ],
        vec![element(
            3,
            "div",
            vec![("display", "table")],
            vec![element(
                4,
                "div",
                vec![("display", "table-row")],
                vec![element(
                    5,
                    "div",
                    vec![
                        ("display", "table-cell"),
                        ("font-size", "10px"),
                        ("white-space", "nowrap"),
                    ],
                    vec![text(6, "wide"), element(7, "img", vec![], vec![])],
                )],
            )],
        )],
    )]);
    let style = css::build_style_tree(&dom, None);
    for image_width in [30, 50] {
        let images = NaturalImage(Id(7), [image_width, 10]);
        let output = layout_document(LayoutPhaseInput::new(
            &style,
            250.0,
            &TestMeasurer,
            Some(&images),
        ));
        let by_id = |id| find_layout_by_direct_node_id(output.root(), Id(id)).unwrap();
        let image = by_id(7);
        let cell = by_id(5);
        // 20px of text and two 4px line insets in addition to the natural image width.
        let width = image_width as f32 + 28.0;
        assert_eq!(by_id(3).rect.width, width);
        assert_eq!(cell.rect.width, width);
        let fragments = output.fragments(&TestMeasurer);
        let image_fragment = fragments
            .box_fragments
            .iter()
            .find(|fragment| fragment.source == image.box_id())
            .unwrap();
        assert_eq!(
            image_fragment.geometry.border_rect.width,
            image_width as f32
        );
        assert_eq!(image_fragment.geometry.border_rect.height, 10.0);
        assert!(
            fragments
                .inline_fragments
                .iter()
                .any(|lines| { lines.owner == cell.box_id() && lines.lines.len() == 1 })
        );
        let grid = output.to_grid_debug_snapshot();
        assert!(
            grid.contains(&format!("intrinsic inline=(0.00/{width:.2}/{width:.2})")),
            "{grid}"
        );
        let table = output.to_table_debug_snapshot();
        assert!(
            table.contains(&format!(
                "column[0]: min={width:.2} preferred={width:.2} used={width:.2}"
            )),
            "{table}"
        );
    }
}

#[test]
fn ao10_flex_and_grid_keep_positioned_children_out_of_items_and_scope_nested_floats() {
    for display in ["flex", "grid"] {
        let plain = |id, style, children| element(id, "div", style, children);
        let dom = doc(vec![plain(
            2,
            vec![
                ("display", display),
                ("position", "relative"),
                ("width", "100px"),
                ("height", "40px"),
                ("padding-left", "10px"),
                ("padding-right", "10px"),
                ("grid-template-columns", "20px"),
                ("justify-content", "start"),
                ("align-items", "start"),
            ],
            vec![
                plain(
                    3,
                    vec![
                        ("position", "absolute"),
                        ("left", "25%"),
                        ("top", "25%"),
                        ("width", "80px"),
                        ("height", "12px"),
                        ("grid-column", "8"),
                    ],
                    vec![],
                ),
                plain(
                    4,
                    vec![("float", "right"), ("clear", "both"), ("width", "20px")],
                    vec![plain(
                        5,
                        vec![("float", "left"), ("width", "5px"), ("height", "8px")],
                        vec![],
                    )],
                ),
            ],
        )]);
        let style = css::build_style_tree(&dom, None);
        let input = LayoutPhaseInput::new(&style, 250.0, &TestMeasurer, None);
        let key = RetainedLayoutKeySeed {
            identity_domain: 1,
            layout_input_generation: 1,
            layout_style_generation: 1,
            text_measurement_generation: 0,
            replaced_metadata_generation: 0,
        }
        .for_layout_input(&input);
        let output = layout_document(input);
        let by_id = |id| find_layout_by_direct_node_id(output.root(), Id(id)).unwrap();
        let [container, abs, item, float] = [2, 3, 4, 5].map(by_id);
        assert_eq!(output.out_of_flow_participants().len(), 1);
        assert_eq!(output.out_of_flow_participants()[0].box_id(), abs.box_id());
        let reference = output.containing_block_for(abs.box_id()).unwrap();
        assert_eq!(
            reference.id,
            ContainingBlockReference::PaddingBox(container.box_id())
        );
        assert_eq!(reference.inline_size.definite_value().unwrap().get(), 120.0);
        assert_eq!(
            abs.border_box(),
            Some(Rectangle {
                x: 30.,
                y: 10.,
                width: 80.,
                height: 12.
            })
        );
        assert_eq!(
            item.rect,
            Rectangle {
                x: 10.,
                y: 0.,
                width: 20.,
                height: 8.
            }
        );
        assert!(!item.has_float_placement());
        assert!(float.has_float_placement());
        if let Some(grid) = &container.grid_layout {
            assert_eq!(grid.columns.tracks.len(), 1);
            assert_eq!(grid.items.len(), 1);
        } else {
            assert_eq!(container.flex_lines[0].items, 0..1);
        }

        let artifact = RetainedLayoutArtifact::from_layout_output(key, &output);
        let replay = artifact.materialize(&style).unwrap();
        assert_eq!(
            replay.to_absolute_positioning_debug_snapshot(),
            output.to_absolute_positioning_debug_snapshot()
        );
        assert_eq!(
            replay.to_fragmentation_debug_snapshot(&TestMeasurer),
            output.to_fragmentation_debug_snapshot(&TestMeasurer)
        );
    }
}
