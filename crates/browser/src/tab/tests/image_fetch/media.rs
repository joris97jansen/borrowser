use super::*;
use crate::page::image_discovery::{
    media::{Refusal, Role},
    selection::{FallbackInput, ImageSourceKind, MimeEligibility},
};

#[test]
fn ak9_deferred_contexts_and_posters_have_disjoint_authority() {
    let (tab, rx) = addressing_tab(concat!(
        "<!doctype html><base href='/assets/'><template><video poster=hidden></video></template>",
        "<svg><video poster='foreign'/><foreignObject><video></video></foreignObject></svg>",
        "<source src=orphan><track src=orphan>",
        "<audio controls autoplay src=''><source src='PRIVATE.png' type='audio/unknown'>",
        "<source type='broken'><track src='track.vtt'><div><source src=nested></div></audio>",
        "<video poster='p#fragment' src='video.png' preload=none autoplay>",
        "<source src='also.png' type='video/fake; codecs=PRIVATE' media='screen'>",
        "<track src='http://['><img src=fallback></video>",
        "<video poster=q></video><picture><source srcset='picture 1x'><img src=no></picture>",
        "<audio xlink:src='ignored'><source src=' https://PRIVATE:secret@example.test/a '></audio>"
    ));
    let requests = take(&rx);
    assert_eq!(
        requests
            .iter()
            .map(|r| r.original_url().as_str())
            .collect::<Vec<_>>(),
        [
            "https://example.test/assets/p#fragment",
            "https://example.test/assets/fallback",
            "https://example.test/assets/q",
            "https://example.test/assets/picture"
        ]
    );
    let batch = tab.plan_image_fetches().unwrap().unwrap();
    assert_eq!((batch.jobs().len(), batch.selections().len()), (2, 2));
    let evidence = &tab.image_bindings.media;
    let rows = &evidence.rows;
    use Role::*;
    assert_eq!(
        rows.iter().map(|r| (r.role, r.parent)).collect::<Vec<_>>(),
        [
            (Video, None),
            (Audio, None),
            (Source, Some(1)),
            (Source, Some(1)),
            (Track, Some(1)),
            (Video, None),
            (Source, Some(5)),
            (Track, Some(5)),
            (Video, None),
            (Audio, None),
            (Source, Some(9))
        ]
    );
    let deferred = |i: usize| rows[i].deferred.as_ref().unwrap();
    assert_eq!(deferred(1).reference.input, FallbackInput::Empty);
    assert_eq!(deferred(9).reference.input, FallbackInput::Missing);
    assert!(deferred(2).shadowed && deferred(6).shadowed);
    assert!(!deferred(4).shadowed && !deferred(10).shadowed);
    assert_eq!(deferred(2).mime, MimeEligibility::Unsupported);
    assert_eq!(deferred(3).mime, MimeEligibility::Invalid);
    assert_eq!(deferred(6).mime, MimeEligibility::ParametersDeferred);
    assert_eq!(deferred(6).media, FallbackInput::Present);
    assert!(deferred(7).reference.outcome.unwrap().is_err());
    assert_eq!(rows[8].attachment, Some(3));
    let before = tab.pending_render_work.clone();
    let snapshot = tab.media_resource_debug_snapshot().unwrap();
    assert_eq!(snapshot, tab.media_resource_debug_snapshot().unwrap());
    assert_eq!(before, tab.pending_render_work);
    for category in [
        "Video",
        "Audio",
        "Track",
        "shadowed=true",
        "EmbeddedCredentials",
        "Invalid",
        "Unsupported",
        "ParametersDeferred",
    ] {
        assert!(snapshot.contains(category), "{snapshot}");
    }
    for private in ["PRIVATE", "secret", "example.test", "fragment", "track.vtt"] {
        assert!(!snapshot.contains(private));
    }
    assert!(take(&rx).is_empty());
}

#[test]
fn ak9_poster_admission_preserves_empty_whitespace_and_error_distinctions() {
    let (tab, rx) = addressing_tab(concat!(
        "<!doctype html><base href='/base?q#old'><video></video><video poster=''></video>",
        "<video poster='  '></video><img src='  '><video poster='http://['></video>",
        "<video poster='data:,x'></video><video poster='ws://host/'></video>",
        "<video poster='custom:opaque'></video><video poster='https://user:pass@example.test/'></video>"
    ));
    let requests = take(&rx);
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].original_url().as_str(),
        "https://example.test/base?q"
    );
    let rows = &tab.image_bindings.rows;
    let media = &tab.image_bindings.media.rows;
    for (i, input) in [
        FallbackInput::Missing,
        FallbackInput::Empty,
        FallbackInput::AsciiWhitespace,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(media[i].poster.as_ref().unwrap().input, input);
    }
    assert_eq!(rows[3].operation, Err(Unissued::Whitespace));
    assert!(matches!(rows[4].operation, Err(Unissued::Address(_))));
    for row in &rows[5..8] {
        assert!(matches!(row.operation, Err(Unissued::Capability(_))));
    }
    assert_eq!(
        load(&tab, 8).phase,
        Phase::Failed(Failure::Admission(
            net::RequestAdmissionError::UrlCredentialsUnsupported
        ))
    );
}

#[test]
fn ak9_file_policy_precedes_staged_and_installed_sharing() {
    for markup in [
        "<video poster='file:///tmp/p'></video><img src='file:///tmp/p'>",
        "<img src='file:///tmp/p'><video poster='file:///tmp/p'></video>",
        "<base href='file:///tmp/'><img src='file:///tmp/p'><video poster=p></video>",
    ] {
        let (mut tab, rx) =
            addressing_tab(&format!("<!doctype html>{markup}<video id=late></video>"));
        let issued = take(&rx);
        assert_eq!(issued.len(), 1);
        assert_eq!(issued[0].original_url().as_str(), "file:///tmp/p");
        change(
            &mut tab,
            "late",
            &[("id", "late"), ("poster", "file:///tmp/p")],
        );
        let mut posters = 0;
        for row in &tab.image_bindings.rows {
            if row.source.unwrap().kind() == ImageSourceKind::VideoPoster {
                posters += 1;
                assert_eq!(row.operation, Err(Unissued::PosterFile));
                assert!(tab.page.image_sources[&row.owner].resolved_url.is_none());
            }
        }
        assert_eq!(posters, 2);
        assert!(take(&rx).is_empty());
    }
    let (_, rx) = addressing_tab_with_url(
        "<!doctype html><video poster=p></video><img src=p>",
        "file:///tmp/doc",
    );
    let issued = take(&rx);
    assert_eq!(issued.len(), 1);
    assert!(issued[0].requesting_origin().unwrap().is_opaque());
}

#[test]
fn ak9_base_change_replacement_and_stale_terminals() {
    let (mut tab, rx) =
        addressing_tab("<!doctype html><base id=b href='/old/'><video id=v poster=p></video>");
    let first = take(&rx).pop().unwrap();
    let id = tab.image_bindings.rows[0].operation;
    change(&mut tab, "b", &[("id", "b"), ("href", "/new/")]);
    change(
        &mut tab,
        "v",
        &[("id", "v"), ("poster", "p"), ("src", "unused.png")],
    );
    assert_eq!(tab.image_bindings.rows[0].operation, id);
    assert_eq!(
        load(&tab, 0)
            .request
            .as_ref()
            .unwrap()
            .original_url()
            .as_str(),
        "https://example.test/old/p"
    );
    assert!(
        tab.media_resource_debug_snapshot()
            .unwrap()
            .contains("frozen-base-differs=true")
    );
    assert!(take(&rx).is_empty());
    change(&mut tab, "v", &[("id", "v"), ("poster", "q")]);
    let second = take(&rx).pop().unwrap();
    assert_eq!(second.original_url().as_str(), "https://example.test/new/q");
    deliver(&mut tab, first, 200, ak5_fixture_png(7));
    assert_eq!(load(&tab, 0).phase, Phase::AwaitingStart);
    deliver(&mut tab, second, 200, ak5_fixture_png(3));
    tab.resources.hold_completion(false, false);
    let owner = tab.image_bindings.rows[0].owner;
    publish_addressing_patches(
        &mut tab,
        vec![DomPatch::RemoveNode {
            key: PatchKey::from_id(owner),
        }],
    )
    .unwrap();
    assert!(tab.image_bindings.rows.is_empty() && tab.page.image_sources.is_empty());
    assert!(!tab.resources.pump(&egui::Context::default()));
    assert_eq!(tab.resources.retained_bytes(), 0);
    assert!(take(&rx).is_empty());
}

#[test]
fn ak9_poster_redirect_provenance_and_rejection() {
    for target in ["https://cdn.test/poster#p", "file:///private"] {
        let (mut tab, rx) = addressing_tab("<!doctype html><video poster='a#p'></video>");
        let r = take(&rx).pop().unwrap();
        let initial = r.original_url().as_str().to_owned();
        let mut network = FakeNetworkBuilder::new();
        network
            .register_response(
                r.original_url(),
                r.method(),
                reply(&initial, 302, &[("location", target)], vec![]),
            )
            .unwrap();
        if target.starts_with("https") {
            network
                .register_response(
                    &url(target),
                    r.method(),
                    reply(target, 404, &[], ak5_fixture_png(2)),
                )
                .unwrap();
            assert_eq!(acquire(&mut tab, r, network), [initial.as_str(), target]);
            let response = load(&tab, 0).selected.as_ref().unwrap();
            assert_eq!(response.requested_url(), initial);
            assert_eq!(response.redirect_chain().len(), 1);
            assert_eq!(response.reported_response_url(), Some(target));
            tab.resources.hold_completion(false, false);
            render_accepted_frame(&mut tab, &egui::Context::default());
            assert!(
                tab.media_resource_debug_snapshot()
                    .unwrap()
                    .contains("result=ready size=2x1")
            );
        } else {
            assert_eq!(acquire(&mut tab, r, network), [initial]);
            assert_eq!(
                load(&tab, 0).transport_error,
                Some(Error::Redirect(RedirectError::UnsupportedScheme))
            );
        }
        assert!(take(&rx).is_empty());
    }
}

#[test]
fn ak9_poster_failures_stay_local_and_never_promote_media() {
    use crate::resources::RasterDisposition as D;
    for (status, body, mime, phase, disposition, detail) in [
        (
            200,
            b"GIF89a".to_vec(),
            "image/gif",
            Phase::Acquired,
            D::UnsupportedFormat,
            "declared=Other signature=Some(Gif) selected=None mismatch=None result=failed reason=UnsupportedFormat",
        ),
        (
            200,
            ak5_fixture_png(1),
            "application/xml",
            Phase::Acquired,
            D::UnsupportedFormat,
            "declared=Xml signature=Some(Png) selected=None mismatch=Some(true) result=failed reason=UnsupportedFormat",
        ),
        (
            200,
            b"\x89PNG\r\n\x1a\n".to_vec(),
            "image/png",
            Phase::Acquired,
            D::Malformed,
            "declared=Png signature=Some(Png) selected=Some(Png) mismatch=Some(false) result=failed reason=CorruptStructure",
        ),
        (
            206,
            ak5_fixture_png(1),
            "image/png",
            Phase::Failed(Failure::Partial),
            D::NotAcquired,
            "result=unissued",
        ),
        (
            200,
            vec![],
            "image/png",
            Phase::Failed(Failure::Empty),
            D::NotAcquired,
            "result=unissued",
        ),
    ] {
        let (mut tab, rx) = addressing_tab(
            "<!doctype html><video src=unused poster=bad><source src=unused></video><video poster=ok></video>",
        );
        let mut requests = take(&rx);
        assert_eq!(requests.len(), 2);
        let ok = requests.pop().unwrap();
        let bad = requests.pop().unwrap();
        assert_eq!(bad.original_url().as_str(), "https://example.test/dir/bad");
        assert_eq!(ok.original_url().as_str(), "https://example.test/dir/ok");
        let response = reply(
            bad.original_url().as_str(),
            status,
            &[("content-type", mime)],
            body,
        );
        single(&mut tab, bad, response);
        assert_eq!(load(&tab, 0).phase, phase);
        let decode = phase == Phase::Acquired;
        assert_eq!(load(&tab, 0).bytes().is_some(), decode);
        let ctx = egui::Context::default();
        if decode {
            tab.resources.hold_completion(false, false);
            render_accepted_frame(&mut tab, &ctx);
        }
        let (owner, result) = tab.image_intrinsics().unwrap().next().unwrap();
        assert_eq!(owner, tab.image_bindings.rows[0].owner);
        assert_eq!(owner, tab.image_bindings.media.rows[0].element);
        let metadata = result.unwrap();
        assert_eq!(metadata.availability.unwrap().disposition, disposition);
        assert!(metadata.natural_css_px.is_err());

        let snapshot = tab.media_resource_debug_snapshot().unwrap();
        let failed = snapshot
            .lines()
            .find(|line| line.starts_with("media[0] Video "))
            .unwrap();
        assert!(failed.contains("attachment=Some(0)"));
        assert!(failed.contains(&format!("phase={phase:?} ")));
        assert!(failed.ends_with(detail), "{failed}");
        assert!(take(&rx).is_empty());

        deliver(&mut tab, ok, 200, ak5_fixture_png(3));
        tab.resources.hold_completion(false, false);
        render_accepted_frame(&mut tab, &ctx);
        let (sibling, result) = tab.image_intrinsics().unwrap().nth(1).unwrap();
        assert_eq!(sibling, tab.image_bindings.media.rows[2].element);
        assert_eq!(result.unwrap().natural_css_px, Ok([3., 1.]));
        let after = tab.media_resource_debug_snapshot().unwrap();
        assert!(after.lines().any(|line| line == failed));
        let ready = "result=ready size=3x1";
        assert!(after.lines().any(|line| {
            line.starts_with("media[2] Video ")
                && line.contains("attachment=Some(1)")
                && line.ends_with(ready)
        }));
        let decodes = tab.image_decode_debug_snapshot().unwrap();
        for (index, attempts, suffix) in [(0, u8::from(decode), detail), (1, 1, ready)] {
            let id = tab.image_bindings.rows[index].operation.unwrap();
            assert_eq!(tab.resources.attempts(id), attempts);
            let prefix = format!("owner={index} operation={index} ");
            assert!(
                decodes
                    .lines()
                    .any(|line| line.starts_with(&prefix) && line.ends_with(suffix))
            );
        }
        assert_eq!(tab.resources.flights(), 0);
        assert!(take(&rx).is_empty());
    }
}

#[test]
fn ak9_shared_limits_and_queued_survivor_order() {
    let markup = (0..OPERATIONS)
        .map(|i| format!("<video poster='p{i}'></video>"))
        .collect::<String>();
    let (mut tab, rx) = addressing_tab(&format!(
        "<!doctype html><img src=first>{markup}<video id=late></video>"
    ));
    let issued = take(&rx);
    assert_eq!(issued.len(), TRANSFERS);
    assert_eq!(
        tab.image_bindings.rows[OPERATIONS].operation,
        Err(Unissued::Rejected(Failure::OperationLimit))
    );
    let queued = tab.image_bindings.rows[4].operation;
    change(&mut tab, "late", &[("id", "late"), ("poster", "p3")]);
    assert_eq!(tab.image_bindings.rows.last().unwrap().operation, queued);
    fail(&mut tab, &issued[2], Error::Backend);
    // The third terminal cannot release credit ahead of the first request.
    assert!(take(&rx).is_empty());
    assert_eq!(load(&tab, 4).phase, Phase::Queued);
    fail(&mut tab, &issued[0], Error::Backend);
    let sent = take(&rx);
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].original_url().as_str(),
        "https://example.test/dir/p3"
    );
    let debug = tab.media_resource_debug_snapshot().unwrap();
    assert!(debug.len() <= 16 * 1024 && debug.contains("omitted="));
    assert!(debug.matches("media[").count() <= 64);
    let (tab, rx) = addressing_tab(&format!(
        "<!doctype html><img src=ok>{}",
        "<video></video>".repeat(4096)
    ));
    assert_eq!(tab.image_bindings.media.failure, Some(Refusal::Attachments));
    assert_eq!(tab.image_bindings.rows.len(), 1);
    assert_eq!(take(&rx).len(), 1);
}

#[test]
fn ak9_parser_partitions_preserve_order_and_observation() {
    use core_types::{DomHandle, DomVersion};
    let markup = "<!doctype html><base href='/f/'><audio src='a'><source src='other'></audio><video poster=' café.png '><track src='t'></video>";
    let mut baseline = None;
    for chunk in [markup.len(), 1, 7] {
        let mut tab = Tab::new(1);
        let request_id = admit_document(&mut tab, ADDRESS_URL);
        let (tx, rx) = mpsc::channel();
        tab.set_bus_sender(tx);
        let mut parser = html::HtmlParser::new(Default::default()).unwrap();
        let mut patches = vec![];
        let mut from = DomVersion::INITIAL;
        for bytes in markup
            .as_bytes()
            .chunks(chunk)
            .chain(std::iter::once(&[][..]))
        {
            if bytes.is_empty() {
                parser.finish().unwrap();
            } else {
                parser.push_bytes(bytes).unwrap();
                parser.pump().unwrap();
            }
            patches.extend(parser.take_patches().unwrap());
            if let Some(document_mode) = parser.selected_document_mode().unwrap()
                && !patches.is_empty()
            {
                tab.on_core_event(CoreEvent::DomPatchUpdate {
                    tab_id: 1,
                    request_id,
                    publication: bus::DocumentPublication {
                        handle: DomHandle(77),
                        document_mode,
                        payload: bus::DocumentPublicationPayload::Patch {
                            from,
                            to: from.next(),
                            patches: std::mem::take(&mut patches),
                        },
                    },
                })
                .unwrap();
                from = from.next();
            }
        }
        let issued = take(&rx);
        assert_eq!(issued.len(), 1);
        assert_eq!(
            issued[0].original_url().as_str(),
            "https://example.test/f/caf%C3%A9.png"
        );
        let debug = tab.media_resource_debug_snapshot().unwrap();
        if let Some(previous) = baseline.replace(debug.clone()) {
            assert_eq!(previous, debug);
        }
    }
}

#[test]
fn ak9_deferred_notices_are_bounded_and_do_not_spend_transport_slots() {
    assert!(
        Tab::new(1)
            .media_resource_debug_snapshot()
            .unwrap()
            .contains("NoDocument")
    );
    let markup = format!(
        "<!doctype html><audio>{}</audio>",
        "<source src=' PRIVATE '>".repeat(80)
    );
    let (tab, rx) = addressing_tab(&markup);
    let evidence = &tab.image_bindings.media;
    assert_eq!(evidence.rows.len(), 81);
    assert!(evidence.diagnostics.len() >= 80);
    let debug = tab.media_resource_debug_snapshot().unwrap();
    assert_eq!(debug.matches(" ah=").count(), 32);
    assert!(debug.contains(&format!(
        "diagnostics-omitted={}",
        evidence.diagnostics.len() - 32
    )));
    assert!(debug.len() <= 16 * 1024 && !debug.contains("PRIVATE"));
    assert_eq!(tab.resources.flights(), 0);
    assert!(tab.image_bindings.rows.is_empty() && take(&rx).is_empty());
}

#[test]
fn ak9_incomplete_poster_body_cannot_enter_decode() {
    let (mut tab, rx) = addressing_tab("<!doctype html><video poster=partial></video>");
    let request = take(&rx).pop().unwrap();
    let body = ak5_fixture_png(2);
    let response = reply(request.original_url().as_str(), 200, &[], body)
        .with_read_failure_after(12)
        .unwrap();
    single(&mut tab, request, response);
    let result = load(&tab, 0);
    assert_eq!(result.transport_error, Some(Error::Read));
    assert!(result.bytes().is_none());
    assert_eq!(
        tab.resources
            .attempts(tab.image_bindings.rows[0].operation.unwrap()),
        0
    );
    assert!(take(&rx).is_empty());
}
