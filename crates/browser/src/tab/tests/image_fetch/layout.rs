use super::*;
use crate::page::image_discovery::selection::{ImageSelectionOutcome, ImageSourceKind};
use ::layout::{LayoutBox, ReplacedElementPresentation};
use css::cascade::ImageDimensionProvider;

#[derive(Debug, PartialEq)]
struct Image {
    size: (f32, f32),
    alt: Option<String>,
    source: Option<String>,
}

fn images(node: &LayoutBox<'_, '_>, out: &mut Vec<Image>) {
    if let Some(ReplacedElementPresentation::Image(p)) = node.replaced_presentation() {
        out.push(Image {
            size: (node.rect.width, node.rect.height),
            alt: p.alternative_text().map(str::to_owned),
            source: p.resolved_source().map(str::to_owned),
        });
    }
    for child in &node.children {
        images(child, out);
    }
}

// Execute production dispatch, completion consumption and viewport retention.
// Independently rebuild Layout without the retained artifact at the same width.
fn frame(tab: &mut Tab, ctx: &egui::Context) -> (Vec<Image>, String) {
    render_accepted_frame(tab, ctx);
    let artifact = tab.page.retained_layout_artifact().unwrap().clone();
    let prepared = crate::rendering::prepare_page_frame(
        &mut tab.page,
        Default::default(),
        &tab.document_input,
    )
    .unwrap()
    .unwrap();
    let retained = artifact.materialize(prepared.style_output.root()).unwrap();
    ctx.begin_pass(frame_input());
    let fresh = prepared.fresh_image_layout(
        artifact.source_viewport_width(),
        &gfx::EguiTextMeasurer::new(ctx),
    );
    let _ = ctx.end_pass();
    let snapshot = retained.to_image_sizing_debug_snapshot();
    assert_eq!(snapshot, fresh.to_image_sizing_debug_snapshot());
    let mut actual = Vec::new();
    let mut expected = Vec::new();
    images(retained.root(), &mut actual);
    images(fresh.root(), &mut expected);
    assert_eq!(actual, expected);
    (actual, snapshot)
}

#[test]
fn ak7_late_shared_png_is_owner_specific() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><img src=s><img srcset='s 2x'>",
        "<img srcset='s 0x'><img srcset='s 5e-324x'>",
        "<img src=s width=20 height=10 style='width:90px;height:auto'>"
    ));
    let ctx = egui::Context::default();
    let request = take(&rx);
    assert_eq!(request.len(), 1);
    let id = tab.image_bindings.rows[0].operation.unwrap();
    let (initial, debug) = frame(&mut tab, &ctx);
    assert_eq!(initial[0].size, (300., 150.));
    assert!(debug.contains("Pending"));
    assert_eq!(initial[4].size, (90., 45.)); // authored 2:1 before the natural 3:1
    let before = tab.page.style_generations();
    deliver(
        &mut tab,
        request.into_iter().next().unwrap(),
        200,
        ak5_fixture_png(3),
    );
    tab.resources.hold_completion(false, false);
    let (ready, debug) = frame(&mut tab, &ctx);
    assert_eq!(
        ready.iter().map(|row| row.size).collect::<Vec<_>>(),
        [(3., 1.), (1.5, 0.5), (300., 100.), (300., 100.), (90., 30.)]
    );
    assert!(ready[0].source.is_some());
    assert!(ready[1..4].iter().all(|row| row.source.is_some()));
    for label in [
        "ZeroDensity",
        "ScaleOutOfRange",
        "Natural",
        "transfer=[false, true]",
    ] {
        assert!(debug.contains(label), "{debug}");
    }
    let after = tab.page.style_generations();
    assert_eq!(before.style_inputs, after.style_inputs);
    assert!(after.replaced_metadata > before.replaced_metadata);
    let reuse = tab
        .page
        .render_pipeline_debug_snapshot()
        .layout_artifacts
        .stats
        .reuse_count;
    assert_eq!(frame(&mut tab, &ctx).0, ready);
    assert!(
        tab.page
            .render_pipeline_debug_snapshot()
            .layout_artifacts
            .stats
            .reuse_count
            > reuse
    );
    assert_eq!(tab.resources.attempts(id), 1);
    assert!(take(&rx).is_empty());
}

#[test]
fn ak7_jpeg_dimensions_survive_retention_refusal_and_assembly_settles() {
    let (mut tab, rx) = addressing_tab("<!doctype html><img src=j style='display:block'>");
    let mut requests = take(&rx);
    assert_eq!(requests.len(), 1);
    let request = requests.pop().unwrap();
    let generation = tab.active_document_request_id().unwrap();
    finish_document(&mut tab);
    assert!(matches!(
        rx.try_recv().unwrap(),
        CoreCommand::ParseHtmlDone { tab_id, request_id }
            if tab_id == tab.tab_id && request_id == generation
    ));
    tab.resources.restrict_retained(4);
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(7, 3)
        .write_to(&mut bytes, image::ImageFormat::Jpeg)
        .unwrap();
    deliver(&mut tab, request, 200, bytes.into_inner());
    tab.resources.hold_completion(false, false);
    let ctx = egui::Context::default();
    assert_eq!(frame(&mut tab, &ctx).0[0].size, (7., 3.));
    assert_eq!(tab.resources.retained_bytes(), 0);
    #[cfg(feature = "conformance-observation")]
    assert_observed_assembly(&mut tab, &ctx);
    assert!(take(&rx).is_empty());
}

#[test]
fn ak7_authored_ratios_fit_with_both_dimension_hints_overridden() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><div style='display:block;width:400px;height:161px;font-size:10px'>",
        "<img width=67 height=39 style='width:auto;height:auto'></div>",
        "<div style='display:block;width:400px;height:161px;font-size:10px'>",
        "<img width=53 height=31 style='width:auto;height:auto'></div>"
    ));
    let ctx = egui::Context::default();
    let (rows, debug) = frame(&mut tab, &ctx);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].size, (150. * 67. / 39., 150.));
    assert_eq!(rows[1].size, (150. * 53. / 31., 150.));
    assert!(rows.iter().all(|row| row.source.is_none()));
    assert_eq!(debug.matches("Unavailable(Missing)").count(), 2);
    assert_eq!(debug.matches("ratio=Some((Hint,").count(), 2);
    assert_eq!(frame(&mut tab, &ctx).0, rows);
    assert!(take(&rx).is_empty());
}

#[test]
fn ak7_missing_and_failed_owners_use_only_winning_hints() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><img width=0 height=18>",
        "<img width=80 src=bad><img width=30 height=10 style='width:90px;height:auto'>",
        "<img width=70 style='width:auto'><img width=2.5 height=4px>",
        "<picture><source srcset='p 2x' width=12 height=bad><img width=44 height=33></picture>"
    ));
    let requests = take(&rx);
    for r in &requests {
        fail(&mut tab, r, Error::Backend);
    }
    let (result, snapshot) = frame(&mut tab, &egui::Context::default());
    assert_eq!(
        result.iter().map(|row| row.size).collect::<Vec<_>>(),
        [
            (0., 18.),
            (80., 150.),
            (90., 30.),
            (300., 150.),
            (300., 150.),
            (12., 150.)
        ]
    );
    assert!(
        snapshot.contains("Failed") && snapshot.contains("Hint") && snapshot.contains("Missing"),
        "{snapshot}"
    );
    assert!(take(&rx).is_empty());
}

#[test]
fn ak7_aggregate_selector_and_picture_hint_authorize_style_once() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><style>.hot {height:24px}</style>",
        "<picture><source id=p srcset='s 2x' width=7><img width=5></picture><img id=later src=s>"
    ));
    let ctx = egui::Context::default();
    let issued = take(&rx);
    assert_eq!(issued.len(), 1);
    let operation = tab.image_bindings.rows[0].operation.unwrap();
    assert_eq!(frame(&mut tab, &ctx).0[0].size, (7., 150.));
    let before = tab.page.style_generations();
    let dom = tab.page.dom.as_deref().unwrap();
    let source = element_id(dom, "p");
    let later = element_id(dom, "later");
    publish_addressing_patches(
        &mut tab,
        vec![
            attributes(source, &[("id", "p"), ("srcset", "s 2x"), ("width", "12")]),
            attributes(later, &[("id", "later"), ("src", "s"), ("class", "hot")]),
        ],
    )
    .unwrap();
    let after = tab.page.style_generations();
    assert_eq!(after.style_inputs, before.style_inputs + 1);
    assert_eq!(after.stylesheets, before.stylesheets);
    assert_eq!(
        tab.pending_render_work
            .requests()
            .iter()
            .filter(
                |r| r.entry_point() == RenderInvalidationEntryPoint::DomPublicationStyleInvalidated
            )
            .count(),
        1
    );
    let decision = tab
        .page
        .last_style_invalidation_decision_debug_snapshot()
        .unwrap();
    for field in [
        "class=true",
        "scope: full-document",
        "image-dimensions-changed",
    ] {
        assert!(decision.contains(field), "{decision}");
    }
    assert_eq!(tab.image_bindings.rows[0].operation, Ok(operation));
    let result = frame(&mut tab, &ctx).0;
    assert_eq!(result[0].size, (12., 150.));
    assert_eq!(result[1].size, (300., 24.));
    change(&mut tab, "p", &[("id", "p"), ("srcset", "s 2x")]);
    assert_eq!(frame(&mut tab, &ctx).0[0].size, (5., 150.));
    assert!(take(&rx).is_empty());
}

#[test]
fn ak7_same_operation_density_and_exact_alt_transitions() {
    let (mut tab, rx) = addressing_tab("<!doctype html><img src=s><img id=i srcset='s 2x'>");
    let ctx = egui::Context::default();
    deliver(&mut tab, take(&rx).pop().unwrap(), 200, ak5_fixture_png(3));
    tab.resources.hold_completion(false, false);
    let id = tab.image_bindings.rows[1].operation.unwrap();
    let first = frame(&mut tab, &ctx).0;
    assert_eq!(first[1].size, (1.5, 0.5));
    assert_eq!(first[1].alt, None);
    for (density, alt) in [
        ("s 1x", None),
        ("s 1x", Some("")),
        ("s 1x", Some("one")),
        ("s 1x", Some("two")),
        ("s 1x", None),
    ] {
        let before = tab.page.style_generations();
        let mut attrs = vec![("id", "i"), ("srcset", density)];
        if let Some(value) = alt {
            attrs.push(("alt", value));
        }
        change(&mut tab, "i", &attrs);
        let image = &frame(&mut tab, &ctx).0[1];
        assert_eq!(image.alt.as_deref(), alt);
        assert!(image.source.is_some());
        assert_eq!(image.size, (3., 1.));
        assert_eq!(tab.image_bindings.rows[1].operation, Ok(id));
        let after = tab.page.style_generations();
        assert_eq!(after.style_inputs, before.style_inputs);
        assert!(after.replaced_metadata > before.replaced_metadata);
    }
    assert_eq!(tab.resources.attempts(id), 1);
    assert!(take(&rx).is_empty());
}

#[test]
fn ak7_unissued_responsive_winner_invalidates_only_on_selection_change() {
    let (mut tab, rx) = addressing_tab("<!doctype html><img id=i srcset='file:///a 1x'>");
    let ctx = egui::Context::default();
    let (initial, debug) = frame(&mut tab, &ctx);
    assert_eq!(initial[0].size, (300., 150.));
    assert!(initial[0].source.is_none());
    assert!(debug.contains("Unavailable(Unissued)"), "{debug}");
    let row = &tab.image_bindings.rows[0];
    assert_eq!(row.source.unwrap().kind(), ImageSourceKind::ImgSrcset);
    assert_eq!(row.density, 1.);
    assert_eq!(row.operation, Err(Unissued::ResponsiveFile));
    let owner = row.owner;
    let set = |value: &str| attributes(owner, &[("id", "i"), ("srcset", value)]);
    let b = "file:///b 1x";
    assert_responsive_update(&mut tab, &ctx, 0, "file:///b", true, vec![set(b)]);

    // Keep the winning candidate at the same ordinal, even when editing a loser.
    for patches in [
        vec![set(b)],
        vec![set("file:///a 1x"), set(b)],
        vec![set("file:///b 1x, loser 2x")],
        vec![set("file:///b 1x, other 2x")],
    ] {
        assert_responsive_update(&mut tab, &ctx, 0, "file:///b", false, patches);
    }
    assert_eq!(
        tab.image_bindings.rows[0].operation,
        Err(Unissued::ResponsiveFile)
    );
    assert!(tab.page.image_sources[&owner].resolved_url.is_none());
    assert_eq!(tab.resources.charged_bytes(), 0);
    assert_eq!(tab.resources.retained_bytes(), 0);
    assert!(
        tab.image_decode_debug_snapshot()
            .unwrap()
            .contains("owner=0 unissued=ResponsiveFile")
    );
    assert!(take(&rx).is_empty());
}

#[test]
fn ak7_responsive_alias_invalidates_without_restarting_shared_decode() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><img src=s><img id=i srcset='s 2x'>",
        "<picture><source id=p srcset='s 2x'><img></picture>"
    ));
    let ctx = egui::Context::default();
    let mut requests = take(&rx);
    assert_eq!(requests.len(), 1);
    let id = tab.image_bindings.rows[0].operation.unwrap();
    deliver(&mut tab, requests.pop().unwrap(), 200, ak5_fixture_png(3));
    tab.resources.hold_completion(false, false);
    let initial = frame(&mut tab, &ctx).0;
    assert_eq!(initial[0].size, (3., 1.));
    assert!(initial[0].source.is_some());
    assert_eq!(tab.resources.attempts(id), 1);
    for (index, name, kind) in [
        (1, "i", ImageSourceKind::ImgSrcset),
        (2, "p", ImageSourceKind::PictureSource),
    ] {
        let target = element_id(tab.page.dom.as_deref().unwrap(), name);
        let row = &tab.image_bindings.rows[index];
        assert_eq!(row.source.unwrap().kind(), kind);
        assert_eq!(row.source.unwrap().element(), target);
        assert_eq!(row.density, 2.);
        assert_eq!(row.operation, Ok(id));
        assert_eq!(initial[index].size, (1.5, 0.5));
        assert!(initial[index].source.is_some());
        let patch = attributes(target, &[("id", name), ("srcset", "./s 2x")]);
        assert_responsive_update(&mut tab, &ctx, index, "./s", true, vec![patch]);
        assert_eq!(tab.resources.attempts(id), 1);
        assert_eq!(tab.page.image_sources.len(), 3);
        assert!(take(&rx).is_empty());
    }
}

// Only the winning token can change here. Neither geometry nor the operation
// distinguishes the two associations, and pending work deduplicates requests.
fn assert_responsive_update(
    tab: &mut Tab,
    ctx: &egui::Context,
    index: usize,
    token: &str,
    changed: bool,
    patches: Vec<DomPatch>,
) {
    let expected = frame(tab, ctx);
    let key = tab.page.retained_layout_artifact().unwrap().key();
    let before = tab.page.style_generations();
    let row = &tab.image_bindings.rows[index];
    let (owner, source) = (row.owner, row.source);
    let (density, operation) = (row.density, row.operation);
    assert!(tab.pending_render_work.is_empty());
    publish_addressing_patches(tab, patches).unwrap();
    let after = tab.page.style_generations();
    let delta = u64::from(changed);
    let generation = before.replaced_metadata + delta;
    assert_eq!(after.replaced_metadata, generation);
    assert_eq!(after.paint_inputs, before.paint_inputs + delta);
    assert_eq!(after.style_inputs, before.style_inputs);
    assert_eq!(after.stylesheets, before.stylesheets);
    let requests = tab.pending_render_work.requests();
    assert_eq!(requests.len(), usize::from(changed));
    if changed {
        assert_eq!(
            requests[0].entry_point(),
            RenderInvalidationEntryPoint::ResourceStateChanged
        );
    }
    let row = &tab.image_bindings.rows[index];
    assert_eq!(row.owner, owner);
    assert_eq!(row.source, source);
    assert_eq!(row.density, density);
    assert_eq!(row.operation, operation);
    assert!(row.presents());
    assert_eq!(
        tab.page.image_sources[&owner].resolved_url.is_some(),
        operation.is_ok()
    );
    assert_eq!(tab.resources.flights(), 0);
    let batch = tab.plan_image_fetches().unwrap().unwrap();
    let selection = batch.selections().nth(index).unwrap();
    let ImageSelectionOutcome::Selected(winner) = selection.outcome() else {
        panic!("expected a responsive selection")
    };
    assert_eq!(winner.token(), token);

    assert_eq!(frame(tab, ctx), expected);
    let updated = tab.page.retained_layout_artifact().unwrap().key();
    assert_eq!(updated != key, changed);
    assert_eq!(updated.replaced_metadata_generation, generation);
    let stats = |tab: &Tab| {
        tab.page
            .render_pipeline_debug_snapshot()
            .layout_artifacts
            .stats
    };
    let warm = stats(tab);
    assert_eq!(frame(tab, ctx), expected);
    let clean = stats(tab);
    assert_eq!(clean.reuse_count, warm.reuse_count + 1);
    assert_eq!(clean.recompute_count, warm.recompute_count);
    let reused = tab.page.retained_layout_artifact().unwrap().key();
    assert_eq!(reused, updated);
    let final_state = tab.page.style_generations();
    assert_eq!(final_state.replaced_metadata, generation);
    assert_eq!(final_state.paint_inputs, after.paint_inputs);
}

#[test]
fn ak7_noop_and_rejected_batch_leave_accepted_image_facts_intact() {
    let (mut tab, rx) = addressing_tab("<!doctype html><img id=i width=10><img src=busy>");
    let _ = take(&rx);
    let ctx = egui::Context::default();
    frame(&mut tab, &ctx);
    let owner = element_id(tab.page.dom.as_deref().unwrap(), "i");
    let before = tab.page.style_generations();
    let transient = || attributes(owner, &[("id", "i"), ("width", "50"), ("alt", "tmp")]);
    publish_addressing_patches(
        &mut tab,
        vec![
            transient(),
            attributes(owner, &[("id", "i"), ("width", "10")]),
        ],
    )
    .unwrap();
    let after = tab.page.style_generations();
    assert_eq!(before.style_inputs, after.style_inputs);
    assert_eq!(before.replaced_metadata, after.replaced_metadata);
    assert_eq!(frame(&mut tab, &ctx).0[0].size, (10., 150.));
    let stamp = tab.image_bindings.stamp;
    assert!(
        publish_addressing_patches(
            &mut tab,
            vec![
                transient(),
                DomPatch::AppendText {
                    key: PatchKey(99999),
                    text: "invalid".into()
                }
            ]
        )
        .is_err()
    );
    assert_eq!(tab.image_bindings.stamp, stamp);
    assert_eq!(tab.page.image_inputs.dimensions(owner).width, Some(10));
    assert_eq!(
        tab.page.style_generations().style_inputs,
        before.style_inputs
    );
    assert_eq!(load(&tab, 1).phase, Phase::Failed(Failure::DocumentAborted));
}

#[test]
fn ak7_detachment_inventory_refusal_and_removal_clear_old_results() {
    let (mut tab, rx) = addressing_tab("<!doctype html><img id=i src=s width=30>");
    let ctx = egui::Context::default();
    deliver(&mut tab, take(&rx).pop().unwrap(), 200, ak5_fixture_png(3));
    tab.resources.hold_completion(false, false);
    assert_eq!(frame(&mut tab, &ctx).0[0].size, (30., 10.));
    change(&mut tab, "i", &[("id", "i"), ("width", "30")]);
    let result = frame(&mut tab, &ctx).0;
    assert_eq!(result[0].size, (30., 150.));
    assert!(result[0].source.is_none());
    bindings::REFUSE_STAGING.with(|flag| flag.set(true));
    change(&mut tab, "i", &[("id", "i"), ("width", "40")]);
    bindings::REFUSE_STAGING.with(|flag| flag.set(false));
    assert!(tab.image_bindings.failure.is_some());
    assert_eq!(frame(&mut tab, &ctx).0[0].size, (300., 150.));
    bindings::REFUSE_STAGING.with(|flag| flag.set(true));
    change(&mut tab, "i", &[("id", "i"), ("alt", "still visible")]);
    bindings::REFUSE_STAGING.with(|flag| flag.set(false));
    assert_eq!(
        frame(&mut tab, &ctx).0[0].alt.as_deref(),
        Some("still visible")
    );
    let owner = element_id(tab.page.dom.as_deref().unwrap(), "i");
    publish_addressing_patches(
        &mut tab,
        vec![DomPatch::RemoveNode {
            key: PatchKey::from_id(owner),
        }],
    )
    .unwrap();
    assert!(frame(&mut tab, &ctx).0.is_empty());
    assert!(take(&rx).is_empty());
}

#[test]
fn ak7_navigation_retires_pending_completion_before_replacement() {
    let (mut tab, rx) = addressing_tab("<!doctype html><img src=s width=8>");
    let ctx = egui::Context::default();
    assert_eq!(frame(&mut tab, &ctx).0[0].size, (8., 150.));
    let owner = tab.image_bindings.rows[0].owner;
    deliver(&mut tab, take(&rx).pop().unwrap(), 200, ak5_fixture_png(3));
    tab.resources.hold_completion(false, false);
    tab.navigate_to_new("https://example.test/new".into())
        .unwrap();
    let request_id = admit_pending(&mut tab);
    assert!(tab.page.image_inputs.intrinsic(owner).is_none());
    assert!(!tab.resources.pump(&ctx));
    assert_eq!(tab.resources.retained_bytes(), 0);
    let output =
        html::parse_document("<!doctype html><img height=17>", Default::default()).unwrap();
    tab.on_core_event(CoreEvent::DomPatchUpdate {
        tab_id: 1,
        request_id,
        publication: no_quirks_patch_publication_from_output(output),
    })
    .unwrap();
    assert_eq!(frame(&mut tab, &ctx).0[0].size, (300., 17.));
}

#[test]
fn ak7_texture_refusal_preserves_natural_size_and_unrelated_paint_reuses_layout() {
    use crate::resources::{RasterDisposition, RasterPresentation};
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><style>.paint { background-color:red }</style>",
        "<img src=s style='display:block'><div id=other>other</div>"
    ));
    let ctx = egui::Context::default();
    let width = ctx.input(|input| input.max_texture_side) + 1;
    assert!(width <= 8192);
    deliver(
        &mut tab,
        take(&rx).pop().unwrap(),
        200,
        ak5_fixture_png(width as u32),
    );
    tab.resources.hold_completion(false, false);
    let (initial, _) = frame(&mut tab, &ctx);
    assert_eq!(initial[0].size, (width as f32, 1.));
    let (_, row) = tab.image_intrinsics().unwrap().next().unwrap();
    assert!(matches!(
        row.unwrap().availability.unwrap().disposition,
        RasterDisposition::Validated {
            presentation: RasterPresentation::TextureLimit,
            ..
        }
    ));
    let before = tab.page.style_generations();
    let key = tab.page.retained_layout_artifact().unwrap().key();
    let layout_stats = |tab: &Tab| {
        tab.page
            .render_pipeline_debug_snapshot()
            .layout_artifacts
            .stats
    };
    let warm = layout_stats(&tab);
    change(&mut tab, "other", &[("id", "other"), ("class", "paint")]);
    // The pending CSS request conservatively includes document layout even
    // when the resolved change only advances paint style.
    assert!(tab.pending_render_work.requests().iter().any(|request| {
        request.entry_point() == RenderInvalidationEntryPoint::DomPublicationStyleInvalidated
    }));
    assert_eq!(frame(&mut tab, &ctx).0, initial);
    let updated = layout_stats(&tab);
    assert_eq!(updated.recompute_count, warm.recompute_count + 1);
    assert_eq!(updated.reuse_count, warm.reuse_count);
    assert_eq!(tab.page.retained_layout_artifact().unwrap().key(), key);
    let after = tab.page.style_generations();
    assert_eq!(before.replaced_metadata, after.replaced_metadata);
    assert!(after.paint_style > before.paint_style);

    // The next compatible frame must actually materialize the retained box.
    assert_eq!(frame(&mut tab, &ctx).0, initial);
    let clean = layout_stats(&tab);
    assert_eq!(clean.reuse_count, updated.reuse_count + 1);
    assert_eq!(clean.recompute_count, updated.recompute_count);
    assert_eq!(tab.page.retained_layout_artifact().unwrap().key(), key);
    assert_eq!(
        tab.page.style_generations().replaced_metadata,
        after.replaced_metadata
    );
    assert!(take(&rx).is_empty());
}

#[test]
fn aq7_responsive_owner_acquires_before_environment_and_decodes_after_it() {
    let (mut tab, rx) = addressing_tab("<!doctype html><img srcset='s 2x'><img id=a>");
    let ctx = egui::Context::default();
    let id = tab.image_bindings.rows[0].operation.unwrap();
    deliver(&mut tab, take(&rx).pop().unwrap(), 200, ak5_fixture_png(3));
    assert_eq!(tab.resources.attempts(id), 0);
    assert!(!tab.image_bindings.rows[0].presents());
    let (initial, debug) = frame(&mut tab, &ctx);
    assert_eq!(initial[0].size, (300., 150.));
    assert!(debug.contains("Pending"));
    tab.resources.hold_completion(false, false);
    let responsive = frame(&mut tab, &ctx).0;
    assert_eq!(responsive[0].size, (1.5, 0.5));
    assert!(responsive[0].source.is_some());
    change(&mut tab, "a", &[("id", "a"), ("src", "s")]);
    let joined = frame(&mut tab, &ctx).0;
    assert_eq!(joined[0], responsive[0]);
    assert_eq!(joined[1].size, (3., 1.));
    assert!(joined[1].source.is_some());
    assert_eq!(tab.resources.attempts(id), 1);
    assert!(take(&rx).is_empty());
}

#[test]
fn ak9_video_axes_and_late_natural_ratio_survive_replay() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><video><img></video><video width=80></video>",
        "<audio controls style='display:block!important'><img></audio>",
        "<video poster=p width=80 height=10 style='display:block;height:auto' alt=ignored>",
        "<div style='position:absolute'><img></div></video>",
        "<video style='display:none' poster=p></video>"
    ));
    let ctx = egui::Context::default();
    let mut requests = take(&rx);
    assert_eq!(requests.len(), 1);
    let (initial, _) = frame(&mut tab, &ctx);
    assert_eq!(
        initial.iter().map(|r| r.size).collect::<Vec<_>>(),
        [(300., 150.), (80., 150.), (80., 10.)]
    );
    assert!(initial.iter().all(|r| r.alt.is_none()));
    let before = tab.page.style_generations();
    deliver(&mut tab, requests.pop().unwrap(), 200, ak5_fixture_png(2));
    tab.resources.hold_completion(false, false);
    let (ready, _) = frame(&mut tab, &ctx);
    assert_eq!(ready[2].size, (80., 40.));
    assert_eq!(
        before.style_inputs,
        tab.page.style_generations().style_inputs
    );
    assert_eq!(frame(&mut tab, &ctx).0, ready);
    assert!(take(&rx).is_empty());
}

#[test]
fn ak9_video_dimensions_ignore_child_hints_and_rejected_publications() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><style>video.hot { width:90px; height:auto }</style>",
        "<video id=v class=hot width=30 height=10 poster=bad><source width=10 height=90></video>",
        "<video width=0 height=18></video><video width=2.5 height=4px></video>",
        "<video width=20 style='width:initial'></video><video height=12></video>"
    ));
    fail(&mut tab, &take(&rx).pop().unwrap(), Error::Backend);
    let ctx = egui::Context::default();
    let (actual, _) = frame(&mut tab, &ctx);
    assert_eq!(
        actual.iter().map(|r| r.size).collect::<Vec<_>>(),
        [
            (90., 30.),
            (0., 18.),
            (300., 150.),
            (300., 150.),
            (300., 12.)
        ]
    );
    let owner = element_id(tab.page.dom.as_deref().unwrap(), "v");
    let stamp = tab.image_bindings.stamp;
    let before = tab.media_resource_debug_snapshot().unwrap();
    assert!(
        publish_addressing_patches(
            &mut tab,
            vec![
                attributes(
                    owner,
                    &[("id", "v"), ("width", "1"), ("poster", "speculative")]
                ),
                DomPatch::AppendText {
                    key: PatchKey(99999),
                    text: "invalid".into()
                }
            ]
        )
        .is_err()
    );
    assert_eq!(tab.image_bindings.stamp, stamp);
    assert_eq!(tab.page.image_inputs.dimensions(owner).width, Some(30));
    assert_eq!(before, tab.media_resource_debug_snapshot().unwrap());
    assert!(
        !rx.try_iter()
            .any(|cmd| matches!(cmd, CoreCommand::FetchStream { .. }))
    );
}
