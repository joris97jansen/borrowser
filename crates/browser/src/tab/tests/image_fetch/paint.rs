//! Same-pass assertions against real decoder results and production viewport output.
use super::*;
use egui::{Color32, Context, FullOutput, Shape, TextureId, epaint::Mesh};

fn pixels() -> Vec<u8> {
    pixels_with_alpha(128)
}

fn pixels_with_alpha(alpha: u8) -> Vec<u8> {
    let raster =
        image::RgbaImage::from_raw(2, 1, vec![215, 30, 40, 255, 0, 100, 240, alpha]).unwrap();
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(raster)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn frame(tab: &mut Tab, ctx: &Context) -> FullOutput {
    frame_at_scale(tab, ctx, 1.0)
}

fn frame_at_scale(tab: &mut Tab, ctx: &Context, scale: f32) -> FullOutput {
    let mut input = frame_input();
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .native_pixels_per_point = Some(scale);
    ctx.begin_pass(input);
    assert_eq!(
        tab.ui_content(ctx).unwrap(),
        crate::tab::PageFrameStatus::Rendered
    );
    let output = ctx.end_pass();
    assert!(!output.platform_output.requested_discard());
    assert!(tab.pending_render_work.is_empty());
    output
}

fn meshes(output: &FullOutput) -> Vec<&Mesh> {
    output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Mesh(m) if m.texture_id != TextureId::default() => Some(m.as_ref()),
            _ => None,
        })
        .collect()
}

fn labels(output: &FullOutput) -> Vec<&str> {
    output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Text(t) => Some(t.galley.text()),
            Shape::Mesh(m) if m.texture_id != TextureId::default() => Some("[image]"),
            _ => None,
        })
        .collect()
}

fn assert_upload(output: &FullOutput, id: TextureId, alpha: u8) {
    let uploads: Vec<_> = output
        .textures_delta
        .set
        .iter()
        .filter(|(key, _)| *key == id)
        .collect();
    assert_eq!(uploads.len(), 1);
    let delta = &uploads[0].1;
    assert_eq!(delta.options, egui::TextureOptions::LINEAR);
    let egui::ImageData::Color(image) = &delta.image;
    assert_eq!(image.size, [2, 1]);
    assert_eq!(
        image.pixels,
        [
            Color32::from_rgb(215, 30, 40),
            Color32::from_rgba_unmultiplied(0, 100, 240, alpha)
        ]
    );
}

// The fixture has a zero viewport origin, no translation and no image
// insets. Use each owner's final line anchor independently of the mesh.
fn image_anchor(node: &gfx::paint::PaintNode, owner: html::internal::Id) -> Option<egui::Pos2> {
    for primitive in node.primitives() {
        if let gfx::paint::PaintPrimitive::Replaced(item) = primitive
            && item.source.is_some_and(|s| s.node_id == owner)
        {
            return Some(egui::pos2(item.rect.x, item.rect.y));
        }
    }
    node.children()
        .iter()
        .find_map(|child| image_anchor(child, owner))
}

#[test]
fn aq6_dpr_does_not_reselect_or_reacquire_images() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><img id=responsive srcset='small 1x, large 2x' width=10 height=10>",
        "<img id=drawn src=small width=20 height=10>",
    ));
    let requests = take(&rx);
    assert_eq!(requests.len(), 1);
    assert!(requests[0].original_url().as_str().ends_with("/small"));

    let bindings = |tab: &Tab| {
        let dom = tab.page.dom.as_deref().unwrap();
        ["responsive", "drawn"].map(|id| {
            let owner = element_id(dom, id);
            let row = tab
                .image_bindings
                .rows
                .iter()
                .find(|row| row.owner == owner)
                .unwrap();
            (row.owner, row.source, row.density, row.operation)
        })
    };
    let original = bindings(&tab);
    assert_eq!(original[0].2, 1.0);
    assert_eq!(original[0].3, original[1].3);
    let operation = original[0].3.unwrap();
    let epoch = tab.image_bindings.epoch;
    deliver(&mut tab, requests[0].clone(), 200, pixels());
    tab.resources.hold_completion(false, false);
    let ctx = Context::default();
    let initial = frame(&mut tab, &ctx);
    let draws = meshes(&initial);
    assert_eq!(draws.len(), 1);
    let texture = draws[0].texture_id;
    assert_upload(&initial, texture, 128);

    for (scale, reused) in [(2.0, false), (2.0, true), (1.0, false)] {
        let output = frame_at_scale(&mut tab, &ctx, scale);
        assert_eq!(output.pixels_per_point, scale);
        assert_eq!(bindings(&tab), original);
        assert_eq!(tab.image_bindings.epoch, epoch);
        assert_eq!(tab.resources.attempts(operation), 1);
        assert!(take(&rx).is_empty());
        let draws = meshes(&output);
        assert_eq!(draws.len(), 1);
        assert_eq!(draws[0].texture_id, texture);
        assert!(
            output
                .textures_delta
                .set
                .iter()
                .all(|(id, _)| *id != texture)
        );
        let execution = tab.last_render_trace.as_ref().unwrap().environment.unwrap();
        assert_eq!(
            execution.style,
            crate::rendering::RetainedStyleArtifactAction::Reused
        );
        assert_eq!(
            execution.paint == Some(crate::rendering::RetainedPaintFrameAction::Reused),
            reused
        );
    }
}

#[test]
fn ak8_shared_late_image_draws_only_for_current_owners_and_reuses_texture() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><div><img id=a src=s style='width:40px;height:7px'>",
        "<img id=b src=s width=20><img id=c srcset='s 2x' width=10 height=10></div>"
    ));
    let ctx = Context::default();
    let requests = take(&rx);
    assert_eq!(requests.len(), 1);
    let operation = tab.image_bindings.rows[0].operation.unwrap();
    let pending = frame(&mut tab, &ctx);
    assert!(meshes(&pending).is_empty());
    deliver(&mut tab, requests[0].clone(), 404, pixels());
    tab.resources.hold_completion(false, false);
    let ready = frame(&mut tab, &ctx);
    let draws = meshes(&ready);
    assert_eq!(draws.len(), 2);
    let texture = draws[0].texture_id;
    assert_upload(&ready, texture, 128);
    let generation = tab.active_document_request_id().unwrap();
    let epoch = tab.image_bindings.epoch;
    let key = requests[0].original_url().as_str();
    let textures = crate::resources::texture_manager_id(&ctx);
    for (gen_id, token, source) in [
        (generation + 1, epoch, key),
        (generation, epoch + 1, key),
        (generation, epoch, "https://example.test/other"),
    ] {
        assert!(matches!(
            tab.resources
                .paint_image(operation, gen_id, token, source, &textures),
            gfx::paint::ImageState::Suppressed
        ));
    }
    let root = tab.page.retained_paint_artifact().unwrap().tree().root();
    let dom = tab.page.dom.as_deref().unwrap();
    for ((mesh, owner), size) in draws
        .iter()
        .zip(["a", "b"])
        .zip([egui::vec2(40., 7.), egui::vec2(20., 10.)])
    {
        assert_eq!(mesh.texture_id, texture);
        // Subtracting the fractional anchor back out of a rounded endpoint
        // need not recover the authored extent. Check both corners exactly.
        let min = image_anchor(root, element_id(dom, owner)).unwrap();
        let max = min + size;
        let bounds = mesh.calc_bounds();
        let actual = [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y];
        let expected = [min.x, min.y, max.x, max.y];
        assert_eq!(
            actual,
            expected,
            "owner {:?}, endpoint bits {:?} vs {:?}",
            owner,
            actual.map(f32::to_bits),
            expected.map(f32::to_bits)
        );
        assert_eq!(mesh.vertices.len(), 4);
        assert_eq!(mesh.vertices[0].uv, egui::Pos2::ZERO);
        assert_eq!(mesh.vertices[3].uv, egui::pos2(1., 1.));
        assert!(mesh.vertices.iter().all(|v| v.color == Color32::WHITE));
    }
    let before = tab.page.render_pipeline_debug_snapshot();
    let reused = frame(&mut tab, &ctx);
    assert_eq!(meshes(&reused), draws);
    assert!(
        reused
            .textures_delta
            .set
            .iter()
            .all(|(id, _)| *id != texture)
    );
    let after = tab.page.render_pipeline_debug_snapshot();
    assert!(after.layout_artifacts.stats.reuse_count > before.layout_artifacts.stats.reuse_count);
    assert!(after.paint_artifacts.stats.reuse_count > before.paint_artifacts.stats.reuse_count);
    assert_eq!(tab.resources.attempts(operation), 1);
    assert_eq!(tab.resources.retained_bytes(), 8);
    assert!(take(&rx).is_empty());

    change(&mut tab, "a", &[("id", "a"), ("src", "replacement")]);
    let replacement = take(&rx).pop().unwrap();
    let one = frame(&mut tab, &ctx);
    assert_eq!(meshes(&one).len(), 1);
    assert_eq!(meshes(&one)[0].texture_id, texture);
    change(&mut tab, "b", &[("id", "b"), ("srcset", "s 1x")]);
    assert!(meshes(&frame(&mut tab, &ctx)).is_empty());
    assert_eq!(tab.resources.retained_bytes(), 8);
    deliver(&mut tab, replacement, 200, pixels());
    tab.resources.hold_completion(false, false);
    let owner = element_id(tab.page.dom.as_deref().unwrap(), "a");
    publish_addressing_patches(
        &mut tab,
        vec![DomPatch::RemoveNode {
            key: PatchKey::from_id(owner),
        }],
    )
    .unwrap();
    assert!(meshes(&frame(&mut tab, &ctx)).is_empty());
    change(&mut tab, "b", &[("id", "b")]);
    change(&mut tab, "c", &[("id", "c")]);
    let retired = frame(&mut tab, &ctx);
    assert!(meshes(&retired).is_empty());
    assert!(retired.textures_delta.free.contains(&texture));
    assert_eq!(tab.resources.retained_bytes(), 0);
}

#[test]
fn ak8_colliding_texture_ids_only_draw_in_the_installing_manager() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><img id=a src=a width=200 height=80>",
        "<img id=b src=b width=200 height=80>"
    ));
    let [a, b]: [FetchRequest; 2] = take(&rx).try_into().unwrap();
    assert!(a.original_url().as_str().ends_with("/a"));
    assert!(b.original_url().as_str().ends_with("/b"));
    finish_document(&mut tab);
    let x = Context::default();
    let y = Context::default();
    deliver(&mut tab, a, 200, pixels());
    tab.resources.hold_completion(false, false);
    let first = frame(&mut tab, &x);
    let draws = meshes(&first);
    assert_eq!(draws.len(), 1);
    let id = draws[0].texture_id;
    assert_upload(&first, id, 128);
    let root = tab.page.retained_paint_artifact().unwrap().tree().root();
    let dom = tab.page.dom.as_deref().unwrap();
    let anchors = ["a", "b"].map(|name| image_anchor(root, element_id(dom, name)).unwrap());
    assert_ne!(anchors[0], anchors[1]);
    assert_eq!(draws[0].calc_bounds().min, anchors[0]);

    // Both managers allocate the same ID for different 2x1 rasters.
    // A retained pass must check the current manager again in either direction.
    deliver(&mut tab, b, 200, pixels_with_alpha(255));
    tab.resources.hold_completion(false, false);
    let before = tab.page.render_pipeline_debug_snapshot();
    for (ctx, owner, upload) in [
        (&y, 1, true),
        (&y.clone(), 1, false),
        (&x.clone(), 0, false),
        (&y, 1, false),
    ] {
        #[cfg(feature = "conformance-observation")]
        let accepted = tab.render_observed_frame(ctx, frame_input()).unwrap();
        #[cfg(feature = "conformance-observation")]
        let output = {
            let trace = accepted.image_paint_snapshot().unwrap();
            assert_eq!(trace.matches("Drawn").count(), 1);
            assert!(trace.contains(&format!("owner=Some({owner}) inline Drawn")));
            let other = 1 - owner;
            assert!(trace.contains(&format!(
                "owner=Some({other}) inline Failed(ManagerMismatch) alt=Absent raster=None"
            )));
            accepted.output()
        };
        #[cfg(not(feature = "conformance-observation"))]
        let output = &frame(&mut tab, ctx);
        if upload {
            assert_upload(output, id, 255);
        } else {
            assert!(
                output
                    .textures_delta
                    .set
                    .iter()
                    .all(|(key, _)| *key == TextureId::default())
            );
        }
        assert!(!output.textures_delta.free.contains(&id));
        let draws = meshes(output);
        assert_eq!(draws.len(), 1);
        assert_eq!(draws[0].texture_id, id);
        assert_eq!(draws[0].calc_bounds().min, anchors[owner]);
        assert!(labels(output).contains(&"Failed to load image"));
    }
    let after = tab.page.render_pipeline_debug_snapshot();
    assert!(
        after.layout_artifacts.stats.reuse_count >= before.layout_artifacts.stats.reuse_count + 3
    );
    assert!(
        after.paint_artifacts.stats.reuse_count >= before.paint_artifacts.stats.reuse_count + 3
    );
    let rows = tab.image_intrinsics().unwrap();
    assert_eq!(rows.len(), 2);
    for (_, metadata) in rows {
        assert_eq!(metadata.unwrap().natural_css_px, Ok([2., 1.]));
    }
    for row in &tab.image_bindings.rows {
        assert_eq!(tab.resources.attempts(row.operation.unwrap()), 1);
    }
    assert!(
        rx.try_iter()
            .all(|cmd| matches!(cmd, CoreCommand::ParseHtmlDone { .. }))
    );
    assert_eq!(tab.resources.retained_bytes(), 16);
    tab.retire_and_cancel_requests();
    assert_eq!(tab.resources.retained_bytes(), 0);
    for ctx in [&x, &y] {
        assert_eq!(ctx.tex_manager().write().take_delta().free, [id]);
    }
}

#[test]
fn ak8_navigation_and_inventory_failure_cannot_resurrect_a_texture() {
    let (mut tab, rx) = addressing_tab("<!doctype html><img id=i src=s>");
    let ctx = Context::default();
    deliver(&mut tab, take(&rx).pop().unwrap(), 200, pixels());
    tab.resources.hold_completion(false, false);
    assert_eq!(meshes(&frame(&mut tab, &ctx)).len(), 1);
    bindings::REFUSE_STAGING.with(|flag| flag.set(true));
    change(
        &mut tab,
        "i",
        &[("id", "i"), ("src", "s"), ("alt", "fallback")],
    );
    bindings::REFUSE_STAGING.with(|flag| flag.set(false));
    assert!(tab.image_bindings.failure.is_some());
    let refused = frame(&mut tab, &ctx);
    assert!(meshes(&refused).is_empty());
    assert!(labels(&refused).contains(&"fallback"));
    change(&mut tab, "i", &[("id", "i"), ("src", "new")]);
    deliver(&mut tab, take(&rx).pop().unwrap(), 200, pixels());
    tab.resources.hold_completion(false, false);
    tab.navigate_to_new("https://example.test/next".into())
        .unwrap();
    let request_id = admit_pending(&mut tab);
    let output = html::parse_document("<!doctype html><img alt=next>", Default::default()).unwrap();
    tab.on_core_event(CoreEvent::DomPatchUpdate {
        tab_id: 1,
        request_id,
        publication: no_quirks_patch_publication_from_output(output),
    })
    .unwrap();
    let next = frame(&mut tab, &ctx);
    assert!(meshes(&next).is_empty());
    assert!(labels(&next).contains(&"next"));
    assert_eq!(tab.resources.retained_bytes(), 0);
}

#[test]
fn ak8_css_object_declarations_leave_full_fill_and_neighboring_sizes_intact() {
    let mut reference = None;
    for declarations in [
        "",
        "object-fit:contain",
        "object-fit:cover",
        "object-fit:none",
        "object-fit:scale-down",
        "object-position:right bottom",
        "object-fit:contain;object-position:0% 100%",
    ] {
        let (mut tab, rx) = addressing_tab(&format!(
            "<!doctype html><img src=s style='display:block;width:31px;{declarations};height:8px;padding-left:7px'>"
        ));
        let ctx = Context::default();
        deliver(&mut tab, take(&rx).pop().unwrap(), 200, pixels());
        tab.resources.hold_completion(false, false);
        let output = frame(&mut tab, &ctx);
        let draws = meshes(&output);
        assert_eq!(draws.len(), 1);
        let rect = draws[0].calc_bounds();
        assert_eq!(rect.size(), egui::vec2(31., 8.));
        assert_eq!(*reference.get_or_insert(rect), rect);
        assert_eq!(draws[0].vertices[3].uv, egui::pos2(1., 1.));
    }
}

#[test]
fn ak8_alt_distinctions_and_raster_failures_are_deterministic() {
    let (mut tab, _) = addressing_tab("<!doctype html><img><img alt=''><img alt='replacement'>");
    let ctx = Context::default();
    let missing = frame(&mut tab, &ctx);
    let words = labels(&missing);
    assert_eq!(words.iter().filter(|word| **word == "IMG").count(), 1);
    assert!(words.contains(&"replacement"));
    for (body, invalid_output) in [
        (vec![], false),
        (b"GIF89aPRIVATE".to_vec(), false),
        (b"\x89PNG\r\n\x1a\n".to_vec(), false),
        (vec![255, 216, 255, 217], false),
        (pixels(), true),
    ] {
        let (mut tab, rx) = addressing_tab("<!doctype html><img src=broken alt='replacement'>");
        let ctx = Context::default();
        let request = take(&rx).pop().unwrap();
        let pending = frame(&mut tab, &ctx);
        assert!(labels(&pending).contains(&"Loading…"));
        let decode = !body.is_empty();
        deliver(&mut tab, request, 200, body);
        if decode {
            tab.resources.hold_completion(invalid_output, false);
        }
        let failed = frame(&mut tab, &ctx);
        assert!(meshes(&failed).is_empty());
        assert!(labels(&failed).contains(&"Failed to load image"));
        assert!(labels(&failed).contains(&"replacement"));
        assert_eq!(labels(&failed), labels(&frame(&mut tab, &ctx)));
        assert!(take(&rx).is_empty());
    }
}

#[test]
fn ak8_checked_dimensions_do_not_override_texture_or_retention_refusal() {
    for texture_limit in [false, true] {
        let (mut tab, rx) = addressing_tab(
            "<!doctype html><img src=x style='display:block;width:180px;height:70px'>",
        );
        let ctx = Context::default();
        let width = if texture_limit {
            ctx.input(|i| i.max_texture_side) + 1
        } else {
            tab.resources.restrict_retained(4);
            2
        };
        assert!(width <= 8192);
        deliver(
            &mut tab,
            take(&rx).pop().unwrap(),
            200,
            ak5_fixture_png(width as u32),
        );
        tab.resources.hold_completion(false, false);
        let failed = frame(&mut tab, &ctx);
        assert!(meshes(&failed).is_empty());
        assert_eq!(tab.resources.retained_bytes(), 0);
        assert!(labels(&failed).contains(&"Failed to load image"));
        assert_eq!(
            tab.image_intrinsics()
                .unwrap()
                .next()
                .unwrap()
                .1
                .unwrap()
                .natural_css_px,
            Ok([width as f64, 1.])
        );
    }
}

#[test]
fn ak8_jpeg_on_error_status_and_flex_image_are_painted() {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(7, 3)
        .write_to(&mut bytes, image::ImageFormat::Jpeg)
        .unwrap();
    let jpeg = bytes.into_inner();
    // Shorten the encoded scan while retaining the EOI marker. AK5's
    // pinned decoder recovers the missing tail of this black MCU.
    let mut short = jpeg.clone();
    assert!(short.ends_with(&[0xff, 0xd9]));
    short.remove(short.len() - 3);
    for body in [jpeg, short] {
        let (mut tab, rx) = addressing_tab(
            "<!doctype html><div style='display:flex;width:80px'><img src=j style='width:40px;height:12px'></div>",
        );
        deliver(&mut tab, take(&rx).pop().unwrap(), 500, body);
        tab.resources.hold_completion(false, false);
        let output = frame(&mut tab, &Context::default());
        let draws = meshes(&output);
        assert_eq!(draws.len(), 1);
        assert_eq!(draws[0].calc_bounds().size(), egui::vec2(40., 12.));
        assert_eq!(tab.resources.retained_bytes(), 7 * 3 * 4);
    }
}

#[cfg(feature = "conformance-observation")]
#[test]
fn ak8_observation_matches_the_same_pass_and_survives_retained_replay() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><div>outside<span style='position:relative;z-index:-1;text-decoration-line:underline'>",
        "before<img src=PRIVATE alt=SECRET style='width:40px;height:25px;margin-left:-4px'>after</span>",
        "<img srcset='PRIVATE 2x' width=9 height=8></div>"
    ));
    let request = take(&rx).pop().unwrap();
    finish_document(&mut tab);
    let ctx = Context::default();
    let pending = tab.render_observed_frame(&ctx, frame_input()).unwrap();
    assert!(pending.assembly().is_ok());
    assert!(pending.image_paint_snapshot().unwrap().contains("Loading"));
    assert!(meshes(pending.output()).is_empty());
    drop(pending);
    deliver(&mut tab, request, 200, pixels());
    tab.resources.hold_completion(false, false);
    let mut previous = None;
    for fresh in [true, false] {
        let frame = tab.render_observed_frame(&ctx, frame_input()).unwrap();
        let trace = frame.image_paint_snapshot().unwrap();
        assert_eq!(trace, frame.image_paint_snapshot().unwrap());
        assert!(trace.contains("image[0] owner=Some(0) inline Drawn"));
        assert!(trace.contains("image[1] owner=Some(1) inline Suppressed"));
        assert!(
            !trace.contains("PRIVATE") && !trace.contains("SECRET") && !trace.contains("Texture")
        );
        assert_eq!(trace.matches("Drawn").count(), 1);
        let output = frame.output();
        let draws = meshes(output);
        assert_eq!(draws.len(), 1);
        let rect = draws[0].calc_bounds();
        assert!(trace.contains(&format!(
            "destination=[{:.3},{:.3},{:.3},{:.3}]",
            rect.left(),
            rect.top(),
            rect.right(),
            rect.bottom()
        )));
        assert!(
            labels(output)
                .windows(4)
                .any(|run| run == ["before", "[image]", "after", "outside"])
        );
        if fresh {
            assert_upload(output, draws[0].texture_id, 128);
        } else {
            assert_eq!(previous.as_ref(), Some(&trace));
        }
        previous = Some(trace);
    }
    assert!(
        tab.page
            .render_pipeline_debug_snapshot()
            .paint_artifacts
            .stats
            .reuse_count
            > 0
    );
    assert_eq!(
        tab.resources
            .attempts(tab.image_bindings.rows[0].operation.unwrap()),
        1
    );
    assert!(
        rx.try_iter()
            .all(|cmd| matches!(cmd, CoreCommand::ParseHtmlDone { .. }))
    );
    ctx.on_end_pass(
        "AK8 discard",
        Arc::new(|ctx| ctx.request_discard("image evidence")),
    );
    assert!(matches!(
        tab.render_observed_frame(&ctx, frame_input()),
        Err(crate::tab::FrameObservationError::Discarded)
    ));
}

#[cfg(feature = "conformance-observation")]
#[test]
fn ak8_accepted_evidence_is_bounded_and_reports_omissions() {
    let markup = format!(
        "<!doctype html>{}",
        "<img alt=PRIVATE width=8 height=8>".repeat(90)
    );
    let (mut tab, _rx) = addressing_tab(&markup);
    finish_document(&mut tab);
    let frame = tab
        .render_observed_frame(&Context::default(), frame_input())
        .unwrap();
    let trace = frame.image_paint_snapshot().unwrap();
    assert!(trace.len() <= 16 * 1024);
    assert!(trace.contains("seen=90 written=64 omitted=26"));
    assert!(!trace.contains("PRIVATE"));
}

#[test]
fn ak8_acquisition_failure_changes_pending_to_broken_without_retry() {
    let (mut tab, rx) = addressing_tab("<!doctype html><img src=s>");
    let request = take(&rx).pop().unwrap();
    let ctx = Context::default();
    let pending = frame(&mut tab, &ctx);
    assert!(labels(&pending).contains(&"Loading…"));
    fail(&mut tab, &request, Error::Backend);
    let failed = frame(&mut tab, &ctx);
    assert!(meshes(&failed).is_empty());
    assert!(labels(&failed).contains(&"Failed to load image"));
    assert!(labels(&failed).contains(&"Broken image"));
    assert!(take(&rx).is_empty());
}

#[cfg(feature = "conformance-observation")]
#[test]
fn ak8_accepted_block_clips_and_failure_rows_agree_with_shapes() {
    for success in [true, false] {
        let (mut tab, rx) = addressing_tab(concat!(
            "<!doctype html><div style='display:block;width:34px;height:20px;overflow:clip'>",
            "<img src=secret style='display:block;width:60px;height:15px'>",
            "<img src=secret style='display:block;margin-top:12px;width:60px;height:15px'></div>"
        ));
        let requests = take(&rx);
        assert_eq!(requests.len(), 1);
        finish_document(&mut tab);
        let body = if success {
            pixels()
        } else {
            b"GIF89a".to_vec()
        };
        deliver(&mut tab, requests[0].clone(), 200, body);
        tab.resources.hold_completion(false, false);
        let ctx = Context::default();
        for _ in 0..2 {
            let frame = tab.render_observed_frame(&ctx, frame_input()).unwrap();
            let trace = frame.image_paint_snapshot().unwrap();
            assert!(
                trace.contains("image[1] owner=Some(1) box Clipped"),
                "{trace}"
            );
            assert!(trace.contains("seen=2 written=2 omitted=0"));
            let draws = meshes(frame.output());
            if success {
                assert!(trace.contains("image[0] owner=Some(0) box Drawn"));
                assert_eq!(draws.len(), 1);
                let dest = draws[0].calc_bounds();
                assert_eq!(dest.size(), egui::vec2(60., 15.));
                let clip = frame.output().shapes.iter().find(|s|
                    matches!(&s.shape, Shape::Mesh(m) if m.texture_id == draws[0].texture_id)
                ).unwrap().clip_rect;
                assert_eq!(clip.min, dest.min);
                assert_eq!(clip.size(), egui::vec2(34., 15.));
                assert!(trace.contains(&format!(
                    "clip=[{:.3},{:.3},{:.3},{:.3}]",
                    clip.left(),
                    clip.top(),
                    clip.right(),
                    clip.bottom()
                )));
            } else {
                assert!(draws.is_empty());
                assert!(trace.contains("box Failed(Unsupported)"), "{trace}");
                assert!(frame.output().shapes.iter().any(
                    |s| matches!(&s.shape,Shape::Rect(r) if r.fill == Color32::from_gray(220))
                        && s.clip_rect.size() == egui::vec2(34., 15.)
                ));
            }
        }
    }
}

#[test]
fn ak8_identical_src_with_different_frozen_bases_keeps_distinct_textures() {
    let (mut tab, rx) =
        addressing_tab("<!doctype html><base id=b href='/old/'><img src=s><img id=late>");
    let first = take(&rx).pop().unwrap();
    assert!(first.original_url().as_str().ends_with("/old/s"));
    let ctx = Context::default();
    deliver(&mut tab, first, 200, pixels());
    tab.resources.hold_completion(false, false);
    let initial = frame(&mut tab, &ctx);
    let old = meshes(&initial)[0].texture_id;
    change(&mut tab, "b", &[("id", "b"), ("href", "/new/")]);
    change(&mut tab, "late", &[("id", "late"), ("src", "s")]);
    let requests = take(&rx);
    assert_eq!(requests.len(), 1);
    assert!(requests[0].original_url().as_str().ends_with("/new/s"));
    let pending = frame(&mut tab, &ctx);
    assert_eq!(meshes(&pending).len(), 1);
    assert_eq!(meshes(&pending)[0].texture_id, old);
    deliver(&mut tab, requests[0].clone(), 200, ak5_fixture_png(5));
    tab.resources.hold_completion(false, false);
    let ready = frame(&mut tab, &ctx);
    let draws = meshes(&ready);
    assert_eq!(draws.len(), 2);
    assert_eq!(draws[0].texture_id, old);
    assert_ne!(draws[1].texture_id, old);
    assert_eq!(draws[0].calc_bounds().size(), egui::vec2(2., 1.));
    assert_eq!(draws[1].calc_bounds().size(), egui::vec2(5., 1.));
    assert!(take(&rx).is_empty());
}

#[test]
fn ak8_transparent_raster_keeps_trailing_border_outside_clipped_content() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><div style='display:block;width:60px;height:20px;overflow:clip'>",
        "<img src=s style='display:block;width:40px;height:30px;",
        "border-right-style:solid;border-right-width:1073741824px;border-right-color:#112233'></div>"
    ));
    let ctx = Context::default();
    deliver(
        &mut tab,
        take(&rx).pop().unwrap(),
        200,
        pixels_with_alpha(0),
    );
    tab.resources.hold_completion(false, false);
    for fresh in [true, false] {
        let output = frame(&mut tab, &ctx);
        let draws = meshes(&output);
        assert_eq!(draws.len(), 1);
        let texture = draws[0].texture_id;
        let dest = draws[0].calc_bounds();
        assert_eq!(dest.max, dest.min + egui::vec2(40., 30.));
        let clip = output
            .shapes
            .iter()
            .find(|s| matches!(&s.shape,Shape::Mesh(m) if m.texture_id==texture))
            .unwrap()
            .clip_rect;
        assert_eq!(clip.min, dest.min);
        assert_eq!(clip.max, dest.min + egui::vec2(40., 20.));
        let edge = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Rect(r) if r.fill == Color32::from_rgb(0x11, 0x22, 0x33) => Some(r.rect),
                _ => None,
            })
            .unwrap();
        assert_eq!(edge.left(), dest.right());
        let upload = output
            .textures_delta
            .set
            .iter()
            .find(|(id, _)| *id == texture);
        if fresh {
            let egui::ImageData::Color(image) = &upload.unwrap().1.image;
            assert_eq!(image.pixels[1], Color32::TRANSPARENT);
        } else {
            assert!(upload.is_none());
        }
    }
}

#[cfg(feature = "conformance-observation")]
#[test]
fn ak8_accepted_image_overflow_keeps_visible_ends_after_cancellation() {
    for success in [true, false] {
        let (mut tab, rx) = addressing_tab(concat!(
            "<!doctype html><div style='display:block;width:34px;height:24px;",
            "background-color:#314159;overflow:clip'>",
            "<img src=s style='display:block;width:40px;height:30px;overflow:clip;",
            "margin-left:-1073741824px;padding-left:1073741824px;",
            "margin-top:-1073741824px;padding-top:1073741824px;",
            "border-left-style:solid;border-left-width:3px;",
            "border-top-style:solid;border-top-width:3px'></div>"
        ));
        let request = take(&rx).pop().unwrap();
        finish_document(&mut tab);
        let body = if success {
            pixels_with_alpha(0)
        } else {
            b"GIF89a".to_vec()
        };
        deliver(&mut tab, request, 200, body);
        tab.resources.hold_completion(false, false);
        let ctx = Context::default();
        for _ in 0..2 {
            let frame = tab.render_observed_frame(&ctx, frame_input()).unwrap();
            let trace = frame.image_paint_snapshot().unwrap();
            let output = frame.output();
            let parent = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Rect(r) if r.fill == Color32::from_rgb(0x31, 0x41, 0x59) => Some(r.rect),
                    _ => None,
                })
                .unwrap();
            assert_eq!(parent.size(), egui::vec2(34., 24.));
            let dest =
                egui::Rect::from_min_size(parent.min + egui::vec2(3., 3.), egui::vec2(40., 30.));
            let clip = egui::Rect::from_min_max(dest.min, parent.max);
            assert!(
                trace.contains(&format!(
                    "destination=[{:.3},{:.3},{:.3},{:.3}] clip=[{:.3},{:.3},{:.3},{:.3}]",
                    dest.left(),
                    dest.top(),
                    dest.right(),
                    dest.bottom(),
                    clip.left(),
                    clip.top(),
                    clip.right(),
                    clip.bottom()
                )),
                "{trace}"
            );
            let draws = meshes(output);
            if success {
                assert!(trace.contains("image[0] owner=Some(0) box Drawn"));
                assert_eq!(draws.len(), 1);
                assert_eq!(draws[0].calc_bounds(), dest);
                assert!(output.shapes.iter().any(|s| {
                    matches!(&s.shape, Shape::Mesh(m) if m.texture_id == draws[0].texture_id)
                        && s.clip_rect == clip
                }));
            } else {
                assert!(trace.contains("box Failed(Unsupported)"));
                assert!(draws.is_empty());
                assert!(output.shapes.iter().any(|s| {
                    matches!(&s.shape, Shape::Rect(r) if r.rect == dest && r.fill == Color32::from_gray(220))
                        && s.clip_rect == clip
                }));
            }
        }
        assert!(
            tab.page
                .render_pipeline_debug_snapshot()
                .paint_artifacts
                .stats
                .reuse_count
                > 0
        );
    }
}

#[test]
fn ak9_poster_and_image_share_only_authorized_draws() {
    for reversed in [false, true] {
        let video = "<video id=v poster=s width=100 height=100 alt=PRIVATE><b>hidden</b></video>";
        let images = "<img src=s width=12 height=12><img srcset='s 2x' width=10 height=10>";
        let content = if reversed {
            [images, video]
        } else {
            [video, images]
        };
        let (mut tab, rx) = addressing_tab(&format!("<!doctype html>{}", content.concat()));
        let mut requests = take(&rx);
        assert_eq!(requests.len(), 1);
        let id = tab.image_bindings.rows[0].operation.unwrap();
        assert!(
            tab.image_bindings
                .rows
                .iter()
                .all(|row| row.operation == Ok(id))
        );
        let ctx = Context::default();
        deliver(&mut tab, requests.pop().unwrap(), 404, pixels());
        tab.resources.hold_completion(false, false);
        let output = frame(&mut tab, &ctx);
        let draws = meshes(&output);
        assert_eq!(draws.len(), 2);
        let poster = draws[usize::from(reversed)];
        assert_eq!(poster.texture_id, draws[usize::from(!reversed)].texture_id);
        assert_upload(&output, poster.texture_id, 128);
        let root = tab.page.retained_paint_artifact().unwrap().tree().root();
        let owner = element_id(tab.page.dom.as_deref().unwrap(), "v");
        let anchor = image_anchor(root, owner).unwrap();
        assert_eq!(poster.calc_bounds().min, anchor + egui::vec2(0., 25.));
        assert_eq!(poster.calc_bounds().max, anchor + egui::vec2(100., 75.));
        assert_eq!(tab.resources.attempts(id), 1);
        assert!(meshes(&frame(&mut tab, &Context::default())).is_empty());
        assert_eq!(meshes(&frame(&mut tab, &ctx)).len(), 2);
        change(&mut tab, "v", &[("id", "v"), ("poster", "other")]);
        assert_eq!(meshes(&frame(&mut tab, &ctx)).len(), 1);
        assert_eq!(take(&rx).len(), 1);
    }
}

fn settle_poster_fixture(tab: &mut Tab, rx: &mpsc::Receiver<CoreCommand>) {
    let generation = tab.active_document_request_id().unwrap();
    finish_document(tab);
    assert!(matches!(
        rx.try_recv().unwrap(),
        CoreCommand::ParseHtmlDone { tab_id, request_id }
            if tab_id == tab.tab_id && request_id == generation
    ));
    assert!(!tab.loading && !tab.navigation_pending());
    // Hide only the settled document's overlay. Page placeholders must still reach labels().
    tab.last_status = None;
}

#[test]
fn ak9_flex_jpeg_and_transparent_failed_sibling() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><div style='display:flex;width:220px'>",
        "<video poster=j style='width:100px;height:40px'></video>",
        "<video poster=f alt=hidden style='width:30px;height:20px'>fallback</video></div>"
    ));
    let mut requests = take(&rx);
    assert_eq!(requests.len(), 2);
    settle_poster_fixture(&mut tab, &rx);
    let ctx = Context::default();
    assert!(labels(&frame(&mut tab, &ctx)).is_empty());
    fail(&mut tab, &requests.pop().unwrap(), Error::Backend);
    assert_eq!(
        load(&tab, 1).phase,
        Phase::Failed(Failure::Network(Error::Backend))
    );
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(2, 1)
        .write_to(&mut bytes, image::ImageFormat::Jpeg)
        .unwrap();
    deliver(&mut tab, requests.pop().unwrap(), 500, bytes.into_inner());
    tab.resources.hold_completion(false, false);
    let output = frame(&mut tab, &ctx);
    assert_eq!(labels(&output), ["[image]"]);
    let draws = meshes(&output);
    assert_eq!(draws.len(), 1);
    assert_eq!(draws[0].calc_bounds().size(), egui::vec2(80., 40.));
    assert!(take(&rx).is_empty());
}

#[cfg(feature = "conformance-observation")]
#[test]
fn ak9_accepted_poster_replay_is_passive_and_independent_of_assembly() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><div style='display:inline-block;padding-left:7px'>",
        "<video poster=PRIVATE width=100 height=100></video><video width=20 height=12></video></div>"
    ));
    let mut requests = take(&rx);
    assert_eq!(requests.len(), 1);
    let request = requests.pop().unwrap();
    settle_poster_fixture(&mut tab, &rx);
    let ctx = Context::default();
    let pending = tab.render_observed_frame(&ctx, frame_input()).unwrap();
    assert!(pending.assembly().is_ok());
    assert!(
        pending
            .image_paint_snapshot()
            .unwrap()
            .contains("transparent Loading")
    );
    assert!(labels(pending.output()).is_empty());
    drop(pending);
    deliver(&mut tab, request, 200, pixels());
    tab.resources.hold_completion(false, false);
    let mut previous = None;
    for _ in 0..2 {
        let current = tab.render_observed_frame(&ctx, frame_input()).unwrap();
        assert!(current.assembly().is_ok());
        let trace = current.image_paint_snapshot().unwrap();
        assert_eq!(trace, current.image_paint_snapshot().unwrap());
        assert!(
            trace.contains("poster[0] owner=Some(0) inline Drawn"),
            "{trace}"
        );
        assert!(trace.contains("transparent Missing") && !trace.contains("PRIVATE"));
        assert_eq!(labels(current.output()), ["[image]"]);
        let draws = meshes(current.output());
        assert_eq!(draws.len(), 1);
        let rect = draws[0].calc_bounds();
        assert_eq!(rect.size(), egui::vec2(100., 50.));
        assert!(trace.contains(&format!(
            "destination=[{:.3},{:.3},{:.3},{:.3}]",
            rect.left(),
            rect.top(),
            rect.right(),
            rect.bottom()
        )));
        if let Some(first) = previous.replace(trace.to_owned()) {
            assert_eq!(first, trace);
        }
    }
    assert!(take(&rx).is_empty());
}
