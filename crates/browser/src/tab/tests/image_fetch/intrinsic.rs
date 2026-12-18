use super::*;
use crate::page::image_discovery::selection::AltPresence;
use crate::resources::{RasterDisposition as D, RasterPresentation};
use crate::tab::image_intrinsic::{
    AspectRatio, AuthoredDimension::*, DimensionSource, FallbackReason, ImageIntrinsicMetadata,
    IntrinsicError, PARSED_PAIRS,
};

fn row(tab: &Tab, index: usize) -> ImageIntrinsicMetadata<'_> {
    let (owner, result) = tab.image_intrinsics().unwrap().nth(index).unwrap();
    assert_eq!(owner, tab.image_bindings.rows[index].owner);
    result.unwrap()
}

fn consume(tab: &mut Tab) {
    tab.resources.hold_completion(false, false);
    assert!(tab.resources.pump(&egui::Context::default()));
    tab.dispatch_images();
}

fn assert_no_raster(tab: &Tab, index: usize) {
    let image = row(tab, index);
    assert_eq!(image.natural_ratio(), None);
    let fallback = image.natural_css_px.unwrap_err();
    assert_eq!(fallback.reason, FallbackReason::NoRaster);
    assert_eq!(fallback.independent_px, None);
    assert!(std::ptr::eq(fallback.hints, image.authored));
}

#[test]
fn ak6_shared_density_worker() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><img src=s width=8 height=6>",
        "<picture><source srcset='s 2x' width=7><img src=loser height=8></picture>",
        "<img srcset='s 0x'><img srcset='s 5e-324x'><img srcset='s 1.5x'>"
    ));
    let mut requests = take(&rx);
    assert_eq!(requests.len(), 1);
    let id = tab.image_bindings.rows[0].operation.unwrap();
    assert!(
        tab.image_bindings
            .rows
            .iter()
            .all(|a| a.operation == Ok(id))
    );
    assert_eq!(tab.page.image_sources.len(), 1);
    deliver(&mut tab, requests.pop().unwrap(), 404, ak5_fixture_png(3));
    consume(&mut tab);
    assert_eq!(tab.resources.attempts(id), 1);
    assert_eq!(row(&tab, 0).natural_css_px, Ok([3., 1.]));
    assert_eq!(
        row(&tab, 0).authored.dimensions.ratio_hint(),
        Some(AspectRatio(8, 6))
    );
    let picture = row(&tab, 1);
    assert!(!picture.presents && picture.availability.unwrap().visible);
    assert_eq!(picture.density, Some(2.));
    assert_eq!(picture.natural_css_px, Ok([1.5, 0.5]));
    assert_eq!(picture.authored.dimensions.width, Pixels(7));
    assert_eq!(picture.authored.dimensions.height, Missing);
    assert_eq!(row(&tab, 2).density, Some(0.));
    assert_eq!(
        row(&tab, 2).natural_css_px.unwrap_err().reason,
        FallbackReason::ZeroDensity
    );
    assert_eq!(row(&tab, 3).density, Some(f64::from_bits(1)));
    assert_eq!(
        row(&tab, 3).natural_css_px.unwrap_err().reason,
        FallbackReason::ScaleOutOfRange
    );
    assert_eq!(row(&tab, 4).natural_css_px, Ok([2., 2. / 3.]));
    for index in 0..5 {
        assert_eq!(row(&tab, index).natural_ratio(), Some(AspectRatio(3, 1)));
    }
    let snapshot = tab.image_intrinsic_debug_snapshot().unwrap();
    for field in [
        "density=Some(2.0)",
        "natural=Ok([1.5, 0.5])",
        "ZeroDensity",
        "5e-324",
        "ScaleOutOfRange",
    ] {
        assert!(snapshot.contains(field), "{field}: {snapshot}");
    }
    assert!(take(&rx).is_empty());

    let (mut tab, rx) = addressing_tab("<!doctype html><img src=jpeg>");
    let mut jpeg = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(7, 3)
        .write_to(&mut jpeg, image::ImageFormat::Jpeg)
        .unwrap();
    deliver(&mut tab, take(&rx).pop().unwrap(), 500, jpeg.into_inner());
    consume(&mut tab);
    assert_eq!(row(&tab, 0).natural_css_px, Ok([7., 3.]));
    assert_eq!(row(&tab, 0).natural_ratio(), Some(AspectRatio(7, 3)));
}

#[test]
fn ak6_picture_and_attributes() {
    for (attrs, source, width, height) in [
        ("", DimensionSource::Img, Pixels(11), Pixels(9)),
        ("width=3", DimensionSource::Picture, Pixels(3), Missing),
        ("height=4", DimensionSource::Picture, Missing, Pixels(4)),
        (
            "width=3 height=2",
            DimensionSource::Picture,
            Pixels(3),
            Pixels(2),
        ),
        ("height=''", DimensionSource::Picture, Missing, Empty),
        ("width=bad", DimensionSource::Picture, Invalid, Missing),
        (
            "width=4294967296 height=0",
            DimensionSource::Picture,
            OutOfRange,
            Pixels(0),
        ),
    ] {
        let (tab, rx) = addressing_tab(&format!(
            "<!doctype html><picture><source type='image/gif' width=20 srcset=skip>\
             <source id=win srcset='http://[ 2x' {attrs}><source srcset=lose height=8>\
             <img id=img src=loser width=11 height=9 alt=PRIVATE><source srcset=late width=5></picture>"
        ));
        let image = row(&tab, 0);
        let facts = image.authored;
        assert_eq!(image.density, Some(2.));
        assert!(matches!(image.availability, Err(Unissued::Address(_))));
        assert_eq!(facts.source, source, "{attrs}");
        let expected = if source == DimensionSource::Img {
            "img"
        } else {
            "win"
        };
        assert_eq!(
            facts.element,
            element_id(tab.page.dom.as_deref().unwrap(), expected)
        );
        assert_eq!(
            (facts.dimensions.width, facts.dimensions.height),
            (width, height),
            "{attrs}"
        );
        assert_eq!(facts.alt, AltPresence::Nonempty);
        assert_no_raster(&tab, 0);
        assert!(take(&rx).is_empty());
    }
    let (tab, _) = addressing_tab("<!doctype html><img width=0><img height=5 alt=''><img>");
    assert_eq!(row(&tab, 0).density, None);
    assert_eq!(row(&tab, 0).authored.dimensions.width, Pixels(0));
    assert_eq!(row(&tab, 0).authored.alt, AltPresence::Missing);
    assert_eq!(row(&tab, 1).authored.alt, AltPresence::Empty);
    assert_eq!(row(&tab, 1).authored.dimensions.height, Pixels(5));
    assert!(!row(&tab, 2).authored.dimensions.has_attribute());
    assert_eq!(row(&tab, 2).availability, Err(Unissued::NoCandidate));
    assert_no_raster(&tab, 2);
}

#[test]
fn ak6_republication_and_identity() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><base id=b href='/old/'><img id=a src=s width=2>",
        "<picture><source id=p srcset='s 2x' height=4><img width=9></picture>",
        "<img srcset='s#other 2x'>"
    ));
    let requests = take(&rx);
    assert_eq!(requests.len(), 2);
    let id = tab.image_bindings.rows[0].operation;
    assert_eq!(tab.image_bindings.rows[1].operation, id);
    assert_ne!(tab.image_bindings.rows[2].operation, id);
    deliver(&mut tab, requests[0].clone(), 200, ak5_fixture_png(3));
    consume(&mut tab);
    assert_no_raster(&tab, 2);
    change(
        &mut tab,
        "a",
        &[("id", "a"), ("src", "s"), ("width", "10"), ("alt", "")],
    );
    change(
        &mut tab,
        "p",
        &[("id", "p"), ("srcset", "s 2x"), ("width", "12")],
    );
    change(&mut tab, "b", &[("id", "b"), ("href", "/new/")]);
    assert_eq!(row(&tab, 0).authored.alt, AltPresence::Empty);
    assert_eq!(row(&tab, 0).authored.dimensions.width, Pixels(10));
    assert_eq!(row(&tab, 1).authored.dimensions.width, Pixels(12));
    assert_eq!(row(&tab, 1).authored.dimensions.height, Missing);
    assert_eq!(row(&tab, 1).natural_css_px, Ok([1.5, 0.5]));
    assert_eq!(
        load(&tab, 1).request.as_ref().unwrap().original_url(),
        requests[0].original_url()
    );
    assert_eq!(tab.image_bindings.rows[1].operation, id);
    assert!(take(&rx).is_empty());
    change(&mut tab, "p", &[("id", "p"), ("srcset", "s 3x")]);
    assert_eq!(row(&tab, 1).density, Some(3.));
    assert_eq!(row(&tab, 1).authored.dimensions.width, Pixels(9));
    assert_no_raster(&tab, 1);
    let next = take(&rx);
    assert_eq!(next.len(), 1);
    assert_eq!(
        next[0].original_url().as_str(),
        "https://example.test/new/s"
    );
    let stamp = tab.image_bindings.stamp;
    let owner = tab.image_bindings.rows[0].owner;
    assert!(
        publish_addressing_patches(
            &mut tab,
            vec![
                attributes(owner, &[("width", "100")]),
                DomPatch::AppendText {
                    key: PatchKey(99999),
                    text: "invalid".into()
                },
            ]
        )
        .is_err()
    );
    assert_eq!(tab.image_bindings.stamp, stamp);
    assert_eq!(row(&tab, 0).authored.dimensions.width, Pixels(10));
    assert_eq!(row(&tab, 0).natural_css_px, Ok([3., 1.]));
    assert_eq!(
        row(&tab, 1).availability.unwrap().phase,
        Phase::Failed(Failure::DocumentAborted)
    );
    assert_no_raster(&tab, 1);
}

#[test]
fn ak6_retired_worker_and_inventory() {
    let (mut tab, rx) = addressing_tab("<!doctype html><img src=s>");
    deliver(&mut tab, take(&rx).pop().unwrap(), 200, ak5_fixture_png(1));
    tab.resources.hold_completion(false, false);
    let before = tab.image_intrinsic_debug_snapshot().unwrap();
    tab.navigate_to_new("https://example.test/new".into())
        .unwrap();
    assert_eq!(tab.image_intrinsic_debug_snapshot().unwrap(), before);
    admit_pending(&mut tab);
    assert!(matches!(
        tab.image_intrinsics(),
        Err(IntrinsicError::NoDocument)
    ));
    assert!(!tab.resources.pump(&egui::Context::default()));
    assert_eq!(tab.resources.retained_bytes(), 0);
    assert!(
        tab.image_intrinsic_debug_snapshot()
            .unwrap()
            .contains("NoDocument")
    );

    let (mut tab, _) = addressing_tab("<!doctype html><img src=s>");
    tab.image_bindings.epoch += 1;
    assert_eq!(
        tab.image_intrinsics().unwrap().next().unwrap().1,
        Err(IntrinsicError::InconsistentOperation)
    );
    tab.image_bindings.epoch -= 1;
    tab.image_bindings.rows[0].density = f64::NAN;
    assert_eq!(
        tab.image_intrinsics().unwrap().next().unwrap().1,
        Err(IntrinsicError::InvalidDensity)
    );
    tab.dom_version = tab.dom_version.next();
    assert!(matches!(
        tab.image_intrinsics(),
        Err(IntrinsicError::InconsistentDocument)
    ));
}

#[test]
fn ak6_unavailable_and_failed() {
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><img src='https://user:PRIVATE@example.test'>",
        "<img src=a><img src=b><img src=c><img srcset='d 2x'><img src=e>"
    ));
    let requests = take(&rx);
    assert_eq!(requests.len(), 4);
    assert!(matches!(
        row(&tab, 0).availability.unwrap().phase,
        Phase::Failed(Failure::Admission(_))
    ));
    assert_eq!(
        row(&tab, 1).availability.unwrap().phase,
        Phase::AwaitingStart
    );
    assert_eq!(row(&tab, 5).availability.unwrap().phase, Phase::Queued);
    start(&mut tab, &requests[0]);
    assert_eq!(row(&tab, 1).availability.unwrap().phase, Phase::Receiving);
    fail(&mut tab, &requests[0], Error::Cancelled);
    let sibling = take(&rx).pop().unwrap();
    fail(&mut tab, &requests[1], Error::DnsFailure);
    deliver(&mut tab, requests[2].clone(), 206, vec![1]);
    deliver(&mut tab, requests[3].clone(), 200, ak5_fixture_png(2));
    assert_eq!(row(&tab, 1).availability.unwrap().phase, Phase::Cancelled);
    assert_eq!(
        row(&tab, 2).availability.unwrap().phase,
        Phase::Failed(Failure::Network(Error::DnsFailure))
    );
    assert_eq!(
        row(&tab, 3).availability.unwrap().phase,
        Phase::Failed(Failure::Partial)
    );
    let responsive = row(&tab, 4).availability.unwrap();
    assert_eq!(responsive.phase, Phase::Acquired);
    assert_eq!(responsive.disposition, D::Dormant);
    assert_eq!(
        tab.resources
            .attempts(tab.image_bindings.rows[4].operation.unwrap()),
        0
    );
    deliver(&mut tab, sibling, 200, ak5_fixture_png(1));
    consume(&mut tab);
    assert_eq!(row(&tab, 5).natural_css_px, Ok([1., 1.]));
    for index in 0..5 {
        assert_no_raster(&tab, index);
    }
    assert!(take(&rx).is_empty());
    assert!(
        !tab.image_intrinsic_debug_snapshot()
            .unwrap()
            .contains("PRIVATE")
    );

    let mut oversized = ak5_fixture_png(1);
    oversized[16..20].copy_from_slice(&8193u32.to_be_bytes());
    for (bytes, expected) in [
        (b"GIF89a".to_vec(), D::UnsupportedFormat),
        (ak5_fixture_png(1)[..25].to_vec(), D::Malformed),
        (oversized, D::Dimensions),
    ] {
        let (mut tab, rx) =
            addressing_tab("<!doctype html><img src=broken width=13 height=7 alt=PRIVATE>");
        deliver(&mut tab, take(&rx).pop().unwrap(), 200, bytes);
        consume(&mut tab);
        let image = row(&tab, 0);
        assert_eq!(image.availability.unwrap().disposition, expected);
        assert_no_raster(&tab, 0);
        let fallback = image.natural_css_px.unwrap_err();
        assert_eq!(fallback.hints.alt, AltPresence::Nonempty);
        assert_eq!(
            fallback.hints.dimensions.ratio_hint(),
            Some(AspectRatio(13, 7))
        );
        assert!(take(&rx).is_empty());
    }
}

#[test]
fn ak6_discard_restart_and_refusal() {
    let markup = "<!doctype html><img srcset='s 2x'><img id=a src=s>";
    let detach = |tab: &mut Tab| change(tab, "a", &[("id", "a")]);
    let rejoin = |tab: &mut Tab| change(tab, "a", &[("id", "a"), ("src", "s")]);
    let ctx = egui::Context::default();
    for discards in 0..=2 {
        let (mut tab, rx) = addressing_tab(markup);
        let id = tab.image_bindings.rows[0].operation.unwrap();
        deliver(&mut tab, take(&rx).pop().unwrap(), 200, ak5_fixture_png(3));
        detach(&mut tab);
        tab.resources.hold_completion(false, false);
        assert_no_raster(&tab, 0);
        if discards > 0 {
            assert!(!tab.resources.pump(&ctx));
            assert_eq!(row(&tab, 0).availability.unwrap().disposition, D::Discarded);
            assert_no_raster(&tab, 0);
        }
        rejoin(&mut tab);
        assert_eq!(row(&tab, 0).availability.unwrap().disposition, D::Decoding);
        assert_no_raster(&tab, 0);
        if discards > 0 {
            tab.resources.hold_completion(false, true);
            assert_no_raster(&tab, 0);
        }
        if discards == 2 {
            detach(&mut tab);
            assert!(!tab.resources.pump(&ctx));
            rejoin(&mut tab);
            assert_eq!(
                row(&tab, 0).availability.unwrap().disposition,
                D::RestartExhausted
            );
            assert_no_raster(&tab, 0);
        } else {
            assert!(tab.resources.pump(&ctx));
            detach(&mut tab);
            assert!(matches!(tab.resources.image_state(id), ImageState::Missing));
            let hidden = row(&tab, 0);
            assert!(!hidden.availability.unwrap().visible);
            assert_eq!(hidden.natural_css_px, Ok([1.5, 0.5]));
            rejoin(&mut tab);
            assert_eq!(row(&tab, 1).natural_css_px, Ok([3., 1.]));
        }
        assert_eq!(
            tab.resources.attempts(id),
            if discards == 0 { 1 } else { 2 }
        );
        assert!(take(&rx).is_empty());
    }

    let (mut tab, rx) = addressing_tab(markup);
    tab.resources.restrict_retained(4);
    deliver(&mut tab, take(&rx).pop().unwrap(), 200, ak5_fixture_png(3));
    consume(&mut tab);
    assert_eq!(
        row(&tab, 0).availability.unwrap().disposition,
        D::Validated {
            pixels: [3, 1],
            presentation: RasterPresentation::RetainedLimit,
        }
    );
    assert_eq!(row(&tab, 0).natural_css_px, Ok([1.5, 0.5]));
    assert_eq!(tab.resources.retained_bytes(), 0);
}

#[test]
fn ak6_passive_bounded_snapshot() {
    let mut snapshots = Vec::new();
    for order in [[0, 1], [1, 0]] {
        let (mut tab, rx) = addressing_tab(concat!(
            "<!doctype html><p>frame</p><img src=PRIVATE width=badPRIVATE alt=PRIVATE>",
            "<img src=second height=7>"
        ));
        let requests = take(&rx);
        for i in order {
            deliver(
                &mut tab,
                requests[i].clone(),
                200,
                ak5_fixture_png(i as u32 + 1),
            );
        }
        assert_eq!(
            row(&tab, order[1]).availability.unwrap().disposition,
            D::Waiting
        );
        assert_no_raster(&tab, order[1]);
        let ctx = egui::Context::default();
        for i in order {
            let id = tab.image_bindings.rows[i].operation.unwrap();
            tab.resources.hold_completion(false, false);
            let work = tab.pending_render_work.clone();
            let settlement = tab.static_input_settlement().unwrap();
            let retained = tab.resources.retained_bytes();
            let pending = tab.image_intrinsic_debug_snapshot().unwrap();
            assert_eq!(pending, tab.image_intrinsic_debug_snapshot().unwrap());
            assert_no_raster(&tab, i);
            assert!(pending.contains("Decoding"));
            assert_eq!(tab.pending_render_work, work);
            assert_eq!(tab.static_input_settlement().unwrap(), settlement);
            assert_eq!(tab.resources.retained_bytes(), retained);
            assert_eq!(tab.resources.attempts(id), 1);
            assert!(take(&rx).is_empty());
            assert!(tab.resources.pump(&ctx));
            tab.dispatch_images();
        }
        let snapshot = tab.image_intrinsic_debug_snapshot().unwrap();
        let mut lines = snapshot.lines();
        let first = lines.next().unwrap();
        assert!(first.starts_with("owner=0 ") && first.contains("w=Invalid"));
        assert!(first.contains("natural=Ok([1.0, 1.0])"));
        let second = lines.next().unwrap();
        assert!(second.starts_with("owner=1 ") && second.contains("h=Pixels(7)"));
        assert!(second.contains("ratio=Some(AspectRatio(2, 1))"));
        assert_eq!(lines.next(), Some("owners=2 omitted=0 reason=None"));
        for secret in [
            "PRIVATE",
            "example.test",
            "ImageId",
            "TextureId",
            "ThreadId",
        ] {
            assert!(!snapshot.contains(secret), "{secret}");
        }
        finish_document(&mut tab);
        render_accepted_frame(&mut tab, &ctx);
        #[cfg(feature = "conformance-observation")]
        assert_observed_assembly(&mut tab, &ctx);
        let work = tab.pending_render_work.clone();
        let retained = tab.resources.retained_bytes();
        let settlement = tab.static_input_settlement().unwrap();
        assert_eq!(snapshot, tab.image_intrinsic_debug_snapshot().unwrap());
        assert_eq!(tab.pending_render_work, work);
        assert_eq!(tab.resources.retained_bytes(), retained);
        assert_eq!(tab.static_input_settlement().unwrap(), settlement);
        assert!(
            rx.try_iter()
                .all(|c| !matches!(c, CoreCommand::FetchStream { .. }))
        );
        snapshots.push(snapshot);
    }
    assert_eq!(snapshots[0], snapshots[1]);

    let (empty, _) = addressing_tab("<!doctype html><p>empty");
    assert_eq!(
        empty.image_intrinsic_debug_snapshot().unwrap(),
        "owners=0 omitted=0 reason=None\n"
    );
    for (markup, reason) in [
        ("<img>", "RowCount"),
        (
            "<img src=PRIVATE width=4294967295 height=4294967295 alt=PRIVATE>",
            "Bytes",
        ),
    ] {
        let (tab, _) = addressing_tab(&format!("<!doctype html>{}", markup.repeat(90)));
        let snapshot = tab.image_intrinsic_debug_snapshot().unwrap();
        assert!(snapshot.len() <= 16 * 1024);
        let rows = snapshot.lines().count() - 1;
        assert!(rows <= 64 && rows > 0);
        assert!(
            snapshot.ends_with(&format!(
                "owners=90 omitted={} reason=Some({reason})\n",
                90 - rows
            )),
            "{snapshot}"
        );
        assert!(!snapshot.contains("PRIVATE"));
    }
}

#[test]
fn ak6_publication_bounds() {
    let long = "0".repeat(16 * 1024);
    PARSED_PAIRS.with(|count| count.set(0));
    let (mut tab, rx) = addressing_tab(&format!(
        "<!doctype html><picture><source id=p srcset='s 2x' width='{long}'>{}</picture>",
        "<img>".repeat(4096)
    ));
    assert_eq!(tab.image_intrinsics().unwrap().len(), 4096);
    assert_eq!(row(&tab, 4095).authored.dimensions.width, Pixels(0));
    assert_eq!(PARSED_PAIRS.with(|count| count.get()), 4097);
    assert_eq!(take(&rx).len(), 1);
    let over = format!("{long}0");
    change(
        &mut tab,
        "p",
        &[("id", "p"), ("srcset", "s 2x"), ("width", &over)],
    );
    assert!(matches!(
        tab.image_intrinsics(),
        Err(IntrinsicError::Inventory(
            bindings::InventoryError::Selection(_)
        ))
    ));
    assert!(tab.image_bindings.rows.is_empty() && take(&rx).is_empty());
    bindings::REFUSE_STAGING.with(|flag| flag.set(true));
    change(&mut tab, "p", &[("id", "p"), ("srcset", "fresh 2x")]);
    bindings::REFUSE_STAGING.with(|flag| flag.set(false));
    assert!(matches!(
        tab.image_intrinsics(),
        Err(IntrinsicError::Inventory(
            bindings::InventoryError::Allocation
        ))
    ));
    assert!(take(&rx).is_empty());
    change(
        &mut tab,
        "p",
        &[("id", "p"), ("srcset", "fresh 2x"), ("height", "3")],
    );
    assert_eq!(row(&tab, 0).authored.dimensions.height, Pixels(3));
    assert_eq!(take(&rx).len(), 1);
}
