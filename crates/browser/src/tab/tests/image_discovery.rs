use super::super::{
    Tab,
    parsed_document_observation::{ParsedDocumentObservation, ParsedTreeScope},
};
use super::support::*;
use crate::page::image_discovery::{
    ImageDiscovery, ImageDiscoveryError, ImageDiscoveryLimits, Limit,
    debug::image_discovery_snapshot,
};
use crate::resources::ImageState;
use bus::{CoreCommand, CoreEvent, HtmlParseCompletion};
use core_types::{DomHandle, DomVersion, RequestId, ResourceKind};
use html::{DomPatch, PatchKey};
use std::sync::mpsc::{self, Receiver};

fn view(tab: &Tab) -> ParsedDocumentObservation<'_> {
    ParsedDocumentObservation::for_test(tab)
}

fn inventory(tab: &Tab) -> ImageDiscovery<'_> {
    view(tab)
        .image_discovery(&ImageDiscoveryLimits::default())
        .unwrap()
        .unwrap()
}

fn urls(tab: &Tab) -> (Vec<String>, Vec<String>) {
    let inventory = inventory(tab);
    let fallback = inventory
        .fallback_addresses()
        .filter_map(|(_, address)| address.map(|address| address.url().as_str().to_owned()))
        .collect();
    let responsive = inventory
        .responsive_addresses()
        .map(|address| address.url().as_str().to_owned())
        .collect();
    (fallback, responsive)
}

fn requests(commands: &Receiver<CoreCommand>) -> Vec<(ResourceKind, RequestId, String)> {
    commands
        .try_iter()
        .map(|command| {
            let CoreCommand::FetchStream {
                kind,
                request,
                stylesheet_slot_id,
                ..
            } = command
            else {
                panic!("unexpected command in resource issuance");
            };
            assert_eq!(stylesheet_slot_id.is_some(), kind == ResourceKind::Css);
            (
                kind,
                request.request_id(),
                request.original_url().as_str().to_owned(),
            )
        })
        .collect()
}

fn observation_state(tab: &Tab, image: &str) -> String {
    format!(
        "{:?}",
        (
            (
                tab.dom_handle,
                tab.dom_version,
                tab.page.dom.as_deref().map(|dom| dom as *const _),
                tab.active_document_request_id(),
                tab.navigation_pending(),
                tab.loading
            ),
            &tab.document_load,
            tab.history()
                .iter()
                .map(|entry| entry.url())
                .collect::<Vec<_>>(),
            tab.page.active_base_url().map(|base| base.as_str()),
            tab.page
                .addresses
                .as_ref()
                .map(|addresses| addresses.document_origin()),
            tab.page.style_generations(),
            tab.page.render_pipeline_debug_snapshot(),
            tab.page.retained_render_state_debug_snapshot(),
            (&tab.pending_render_work, &tab.last_render_trace),
            (
                &tab.stylesheet_loads,
                tab.page.active_external_stylesheet_slots()
            ),
            (
                &tab.page.image_sources.keys().collect::<Vec<_>>(),
                tab.resources.image_state_by_url(image)
            ),
            tab.static_input_settlement(),
        )
    )
}

fn selected(tab: &Tab, owner: html::internal::Id, src: &str) -> Option<String> {
    crate::page::selected_image_source(&tab.page.image_sources, owner, src)
}

#[test]
fn ak2_publication_observation_purity() {
    const HTML: &str = concat!(
        "<!doctype html><link rel=stylesheet href=style.css><base href='/assets/'>",
        "<picture><source srcset='responsive 2x'><img id=owner src=base.png srcset='intrinsic 1x'></picture>",
        "<img src=base.png><img src=' &#9;'><img>",
        "<img srcset='responsive-only 2x'><picture><source srcset='no-fallback 2x'><img></picture>"
    );
    const IMAGE: &str = "https://example.test/assets/base.png";
    let (mut tab, commands) = addressing_tab(HTML);
    let (mut control, control_commands) = addressing_tab(HTML);
    let generation = tab.active_document_request_id().unwrap();
    let expected = vec![
        (
            ResourceKind::Css,
            generation,
            "https://example.test/assets/style.css".into(),
        ),
        (
            ResourceKind::Image,
            generation,
            "https://example.test/assets/responsive".into(),
        ),
        (ResourceKind::Image, generation, IMAGE.into()),
        (
            ResourceKind::Image,
            generation,
            "https://example.test/assets/responsive-only".into(),
        ),
        (
            ResourceKind::Image,
            generation,
            "https://example.test/assets/no-fallback".into(),
        ),
    ];
    assert_eq!(requests(&commands), expected);
    assert_eq!(requests(&control_commands), expected);
    let owner = element_id(tab.page.dom.as_deref().unwrap(), "owner");
    let binding = selected(&tab, owner, "base.png");
    assert!(binding.is_none(), "picture winner excludes the fallback");
    assert!(matches!(
        tab.resources.image_state_by_url(IMAGE),
        ImageState::Loading { .. }
    ));
    let state = observation_state(&tab, IMAGE);
    let snapshot = tab.image_discovery_debug_snapshot().unwrap();
    for _ in 0..3 {
        let before = super::super::load_observation::QUERY_WORK.with(|work| work.get());
        assert_eq!(
            urls(&tab).1,
            [
                "https://example.test/assets/responsive",
                "https://example.test/assets/intrinsic",
                "https://example.test/assets/responsive-only",
                "https://example.test/assets/no-fallback",
            ]
        );
        assert_eq!(tab.image_discovery_debug_snapshot().unwrap(), snapshot);
        assert_eq!(
            super::super::load_observation::QUERY_WORK.with(|work| work.get()),
            before
        );
        assert_eq!(observation_state(&tab, IMAGE), state);
        assert_eq!(selected(&tab, owner, "base.png"), binding);
        assert!(commands.try_recv().is_err());
    }
    let next = "https://example.test/next";
    tab.navigate_to_new(next.into()).unwrap();
    control.navigate_to_new(next.into()).unwrap();
    assert_eq!(pending_id(&tab), generation + 1);
    assert_eq!(requests(&commands), requests(&control_commands));
}

#[test]
fn ak2_publication_base_change_preserves_bindings() {
    let (mut tab, commands) = addressing_tab(concat!(
        "<!doctype html><body id=body><img id=owner src=fallback.png srcset='responsive 0x'>",
        "<base id=base href='/first/'>",
    ));
    let request = tab.active_document_request_id().unwrap();
    let old = "https://example.test/first/fallback.png";
    let new = "https://example.test/second/fallback.png";
    assert_eq!(
        requests(&commands),
        [(ResourceKind::Image, request, old.into())]
    );
    assert_eq!(
        urls(&tab),
        (
            vec![old.into()],
            vec!["https://example.test/first/responsive".into()]
        )
    );
    let dom = tab.page.dom.as_deref().unwrap();
    let owner = element_id(dom, "owner");
    let base = element_id(dom, "base");
    let parent = element_id(dom, "body");
    publish_addressing_patches(
        &mut tab,
        vec![attributes(base, &[("id", "base"), ("href", "/second/")])],
    )
    .unwrap();
    assert_eq!(
        urls(&tab),
        (
            vec![new.into()],
            vec!["https://example.test/second/responsive".into()]
        )
    );
    assert_eq!(
        inventory(&tab).fallback_addresses().next().unwrap().0,
        owner
    );
    assert_eq!(selected(&tab, owner, "fallback.png").as_deref(), Some(old));
    assert!(commands.try_recv().is_err());

    let key = PatchKey(2_000);
    publish_addressing_patches(
        &mut tab,
        vec![DomPatch::RemoveNode {
            key: PatchKey::from_id(owner),
        }],
    )
    .unwrap();
    assert!(inventory(&tab).fallback_addresses().next().is_none());
    assert!(selected(&tab, owner, "fallback.png").is_none());
    assert!(commands.try_recv().is_err());
    publish_addressing_patches(
        &mut tab,
        vec![
            DomPatch::CreateElement {
                key,
                name: html::internal::html_name("img"),
                attributes: vec![html::internal::unqualified_attribute("src", "fallback.png")],
            },
            DomPatch::AppendChild {
                parent: PatchKey::from_id(parent),
                child: key,
            },
        ],
    )
    .unwrap();
    let id = inventory(&tab).fallback_addresses().next().unwrap().0;
    assert_ne!(id, owner);
    assert_eq!(selected(&tab, id, "fallback.png").as_deref(), Some(new));
    assert_eq!(
        requests(&commands),
        [(ResourceKind::Image, request, new.into())]
    );
    assert_eq!(urls(&tab), (vec![new.into()], Vec::new()));
    assert!(commands.try_recv().is_err());
}

fn publish_markup(tab: &mut Tab, request_id: RequestId, markup: &str) {
    let output = html::parse_document(markup, Default::default()).unwrap();
    tab.on_core_event(CoreEvent::DomPatchUpdate {
        tab_id: tab.tab_id,
        request_id,
        publication: no_quirks_patch_publication_from_output(output),
    })
    .unwrap();
}

#[test]
fn ak2_publication_lifecycle() {
    for mask in 0..16 {
        let (mut tab, commands) = addressing_tab("<!doctype html><style></style><img>");
        assert!(commands.try_recv().is_err());
        if mask & 8 == 0 {
            tab.page.dom = None;
        }
        if mask & 4 == 0 {
            tab.dom_handle = None;
        }
        if mask & 2 == 0 {
            tab.page.document_mode = None;
        }
        if mask & 1 == 0 {
            tab.page.addresses = None;
        }
        let view = view(&tab);
        let image = view.image_discovery(&ImageDiscoveryLimits::default());
        let styles = view.stylesheet_discovery();
        let debug = tab.image_discovery_debug_snapshot().unwrap();
        match mask {
            0 | 1 => {
                assert!(matches!(image, Ok(None)));
                assert!(matches!(styles, Ok(None)));
                assert!(debug.contains("no-committed-document"));
            }
            15 => {
                assert_eq!(image.unwrap().unwrap().fallback_addresses().count(), 1);
                assert_eq!(styles.unwrap().unwrap().records().len(), 1);
                assert!(debug.contains("rows=1/1 diagnostics=0/0"));
            }
            _ => {
                assert!(matches!(
                    image,
                    Err(ImageDiscoveryError::CommittedStateInconsistent)
                ));
                assert!(matches!(styles, Err(crate::page::stylesheet_discovery::StylesheetDiscoveryError::CommittedStateInconsistent)));
                assert!(debug.contains("rows=unavailable diagnostics=unavailable"));
            }
        }
        assert!(commands.try_recv().is_err());
    }

    let (mut tab, commands) =
        addressing_tab("<!doctype html><base id=b href='/old/'><img src=old>");
    let id = tab.active_document_request_id().unwrap();
    let preview = tab.image_discovery_debug_snapshot().unwrap();
    assert_eq!(view(&tab).tree_scope(), ParsedTreeScope::Preview);
    assert_eq!(
        requests(&commands),
        [(
            ResourceKind::Image,
            id,
            "https://example.test/old/old".into()
        )]
    );
    let preview_state = observation_state(&tab, "https://example.test/old/old");
    let preview_urls = urls(&tab);
    publish_markup(&mut tab, id - 1, "<!doctype html><img src=stale>");
    assert_eq!(tab.image_discovery_debug_snapshot().unwrap(), preview);
    assert_eq!(urls(&tab), preview_urls);
    assert_eq!(
        observation_state(&tab, "https://example.test/old/old"),
        preview_state
    );
    assert!(commands.try_recv().is_err());

    complete_document_body(&mut tab);
    tab.on_core_event(CoreEvent::HtmlParseFinished {
        tab_id: tab.tab_id,
        request_id: id,
        diagnostics: Some(finalized_parser_diagnostics()),
        decode_report: Some(html::internal::HtmlDecodeReport {
            eof_processed: true,
            replacements: Default::default(),
        }),
        result: Ok(HtmlParseCompletion {
            handle: tab.dom_handle.unwrap(),
            version: tab.dom_version,
            document_mode: tab.page.document_mode.unwrap(),
        }),
    })
    .unwrap();
    assert_eq!(view(&tab).tree_scope(), ParsedTreeScope::Final);
    assert_eq!(tab.image_discovery_debug_snapshot().unwrap(), preview);
    commands.try_iter().for_each(drop);
    tab.navigate_to_new("https://example.test/new/page".into())
        .unwrap();
    assert_eq!(tab.image_discovery_debug_snapshot().unwrap(), preview);
    let new_id = admit_pending(&mut tab);
    assert!(
        tab.image_discovery_debug_snapshot()
            .unwrap()
            .contains("no-committed-document")
    );
    commands.try_iter().for_each(drop);
    publish_markup(
        &mut tab,
        new_id,
        "<!doctype html><base id=b href='/new/'><img src=new>",
    );
    assert_eq!(urls(&tab).0, ["https://example.test/new/new"]);
    assert_eq!(
        requests(&commands),
        [(
            ResourceKind::Image,
            new_id,
            "https://example.test/new/new".into()
        )]
    );
    let replacement = tab.image_discovery_debug_snapshot().unwrap();
    // The safe projection omits URL content, so structure can match across documents.
    assert_eq!(replacement, preview);

    let accepted_handle = tab.dom_handle.unwrap();
    let parsed = html::parse_document("<!doctype html><p>empty", Default::default()).unwrap();
    publish_addressing_patches(
        &mut tab,
        std::iter::once(DomPatch::Clear)
            .chain(
                parsed
                    .patches
                    .into_iter()
                    .filter(|patch| !matches!(patch, DomPatch::Clear)),
            )
            .collect(),
    )
    .unwrap();
    assert_eq!(tab.dom_handle, Some(accepted_handle));
    assert!(
        tab.image_discovery_debug_snapshot()
            .unwrap()
            .contains("rows=0/0 diagnostics=0/0")
    );
    assert!(tab.page.image_sources.is_empty());

    let (mut rejected, commands) =
        addressing_tab("<!doctype html><base id=b href='/retained/'><img src=show>");
    requests(&commands);
    let rejection_base = element_id(rejected.page.dom.as_deref().unwrap(), "b");
    let original = urls(&rejected);
    assert!(
        publish_addressing_patches(
            &mut rejected,
            vec![
                attributes(rejection_base, &[("href", "/rejected/")]),
                DomPatch::AppendText {
                    key: PatchKey(99999),
                    text: "invalid".into()
                },
            ]
        )
        .is_err()
    );
    assert_eq!(urls(&rejected), original);
    assert_eq!(
        view(&rejected).tree_scope(),
        ParsedTreeScope::RetainedPreview
    );
    commands.try_iter().for_each(drop);
    inventory(&rejected);
    assert!(commands.try_recv().is_err());
}

#[test]
fn ak2_publication_stream_partitions() {
    const SOURCE: &str = concat!(
        "<!doctype html><base href='/caf&#233;/'>",
        "<picture><source srcset='café.png 2x, broken 0w, fallbacké.png 2.5x'>",
        "<img src='a&amp;b.png' srcset='query?x=b,c 1x, tail 200w'></picture>",
    );
    let mut baseline = None;
    for chunk_size in [SOURCE.len(), 1, 2, 7, 19] {
        let mut tab = Tab::new(1);
        let id = admit_document(&mut tab, ADDRESS_URL);
        let (sender, commands) = mpsc::channel();
        tab.set_bus_sender(sender);
        let mut parser = html::HtmlParser::new(Default::default()).unwrap();
        let mut pending = Vec::new();
        let mut from = DomVersion::INITIAL;
        let mut publish = |pending: &mut Vec<DomPatch>, mode| {
            if pending.is_empty() {
                return;
            }
            tab.on_core_event(CoreEvent::DomPatchUpdate {
                tab_id: 1,
                request_id: id,
                publication: bus::DocumentPublication {
                    handle: DomHandle(77),
                    document_mode: mode,
                    payload: bus::DocumentPublicationPayload::Patch {
                        from,
                        to: from.next(),
                        patches: std::mem::take(pending),
                    },
                },
            })
            .unwrap();
            from = from.next();
            assert!(
                requests(&commands).is_empty(),
                "a DPR-dependent selection cannot issue during publication"
            );
            tab.image_discovery_debug_snapshot().unwrap();
            assert!(commands.try_recv().is_err());
        };
        for part in SOURCE.as_bytes().chunks(chunk_size) {
            parser.push_bytes(part).unwrap();
            parser.pump().unwrap();
            pending.extend(parser.take_patches().unwrap());
            if let Some(mode) = parser.selected_document_mode().unwrap() {
                publish(&mut pending, mode);
            }
        }
        parser.finish().unwrap();
        pending.extend(parser.take_patches().unwrap());
        publish(
            &mut pending,
            parser.selected_document_mode().unwrap().unwrap(),
        );
        assert!(tab.page.environment_generation().is_none());
        render_ak3_fixture(&mut tab);
        assert_eq!(tab.page.image_environment().unwrap().dpr.value(), 1.0);
        assert_eq!(
            requests(&commands),
            [(
                ResourceKind::Image,
                id,
                "https://example.test/caf%C3%A9/caf%C3%A9.png".into()
            )],
        );
        let exact = urls(&tab);
        assert_eq!(exact.0, ["https://example.test/caf%C3%A9/a&b.png"]);
        assert_eq!(
            exact.1,
            [
                "https://example.test/caf%C3%A9/caf%C3%A9.png",
                "https://example.test/caf%C3%A9/fallback%C3%A9.png",
                "https://example.test/caf%C3%A9/query?x=b,c",
                "https://example.test/caf%C3%A9/tail",
            ]
        );
        let evidence = (exact, tab.image_discovery_debug_snapshot().unwrap());
        if let Some(baseline) = &baseline {
            assert_eq!(baseline, &evidence);
        } else {
            baseline = Some(evidence);
        }
    }
}

#[test]
fn ak2_publication_failure_isolation() {
    const MARKUP: &str = "<!doctype html><img id=owner src=normal.png srcset='responsive 0x'>";
    const IMAGE: &str = "https://example.test/dir/normal.png";
    let (mut tab, commands) = addressing_tab(MARKUP);
    let (mut control, control_commands) = addressing_tab(MARKUP);
    assert_eq!(requests(&commands), requests(&control_commands));
    let state = observation_state(&tab, IMAGE);
    let owner = element_id(tab.page.dom.as_deref().unwrap(), "owner");
    let binding = selected(&tab, owner, "normal.png");
    let snapshot = tab.image_discovery_debug_snapshot().unwrap();
    for _ in 0..3 {
        let result =
            view(&tab).image_discovery(&ImageDiscoveryLimits::for_test_without_node_budget());
        assert!(matches!(
            result,
            Err(ImageDiscoveryError::LimitExceeded {
                dimension: Limit::Nodes,
                maximum: 0
            })
        ));
        let failure = image_discovery_snapshot(result).unwrap();
        assert!(failure.contains("availability=failed semantic-complete=false"));
        assert!(failure.contains("rows=unavailable diagnostics=unavailable"));
        assert_eq!(observation_state(&tab, IMAGE), state);
        assert_eq!(selected(&tab, owner, "normal.png"), binding);
        assert_eq!(tab.image_discovery_debug_snapshot().unwrap(), snapshot);
        assert!(commands.try_recv().is_err());
    }
    let next = "https://example.test/next";
    tab.navigate_to_new(next.into()).unwrap();
    control.navigate_to_new(next.into()).unwrap();
    assert_eq!(pending_id(&tab), pending_id(&control));
    assert_eq!(requests(&commands), requests(&control_commands));

    let oversized_list = "r, ".repeat(1025);
    let (tab, commands) = addressing_tab(&format!(
        "<!doctype html><img src=normal.png srcset='{oversized_list}'>"
    ));
    assert!(requests(&commands).is_empty());
    assert!(
        tab.image_fetch_debug_snapshot()
            .unwrap()
            .contains("Selection")
    );
    let state = observation_state(&tab, IMAGE);
    for _ in 0..3 {
        let before = super::super::load_observation::QUERY_WORK.with(|work| work.get());
        let failure = tab.image_discovery_debug_snapshot().unwrap();
        assert!(
            failure.contains("LimitExceeded { dimension: EntriesPerDeclaration, maximum: 1024 }")
        );
        assert!(failure.contains("rows=unavailable diagnostics=unavailable"));
        assert_eq!(
            super::super::load_observation::QUERY_WORK.with(|work| work.get()),
            before
        );
        assert_eq!(observation_state(&tab, IMAGE), state);
        assert!(commands.try_recv().is_err());
    }
}

use crate::page::image_discovery::selection::{
    CandidateDecision, CandidateFacts, DeferredSizes, DescriptorFact, EntrySyntax,
    FallbackDecision, FallbackInput, ImageSelectionBatch, ImageSelectionError, ImageSourceKind,
    MalformedReason, MediaEligibility, SelectedAddress, SelectionLimit, SelectionLimits,
    SourceOutcome, SourcePrecedence, SyntaxNotices,
};

fn selection(tab: &Tab) -> ImageSelectionBatch<'_> {
    tab.plan_image_fetches()
        .unwrap()
        .expect("committed document")
}

fn finish_ak3_fixture(tab: &mut Tab) {
    complete_document_body(tab);
    tab.on_core_event(CoreEvent::HtmlParseFinished {
        tab_id: tab.tab_id,
        request_id: tab.active_document_request_id().unwrap(),
        diagnostics: Some(finalized_parser_diagnostics()),
        decode_report: Some(html::internal::HtmlDecodeReport {
            eof_processed: true,
            replacements: Default::default(),
        }),
        result: Ok(HtmlParseCompletion {
            handle: tab.dom_handle.unwrap(),
            version: tab.dom_version,
            document_mode: tab.page.document_mode.unwrap(),
        }),
    })
    .unwrap();
}

fn drain_ak3_lifecycle_commands(commands: &Receiver<CoreCommand>) {
    for command in commands.try_iter() {
        assert!(
            !matches!(command, CoreCommand::FetchStream { .. }),
            "{command:?}"
        );
    }
}

fn render_ak3_fixture(tab: &mut Tab) {
    let context = egui::Context::default();
    context.begin_pass(egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(640.0, 480.0),
        )),
        ..Default::default()
    });
    assert_eq!(
        tab.ui_content(&context).unwrap(),
        super::super::PageFrameStatus::Rendered
    );
    assert!(!context.end_pass().platform_output.requested_discard());
    assert!(tab.page.retained_layout_artifact().is_some());
    assert!(tab.page.retained_paint_artifact().is_some());
}

#[test]
fn ak3_publication_committed_state_matrix() {
    for mask in 0..16 {
        let (mut tab, commands) = addressing_tab("<!doctype html><p>empty");
        if mask & 8 == 0 {
            tab.page.dom = None;
        }
        if mask & 4 == 0 {
            tab.dom_handle = None;
        }
        if mask & 2 == 0 {
            tab.page.document_mode = None;
        }
        if mask & 1 == 0 {
            tab.page.addresses = None;
        }
        match mask {
            0 | 1 => assert!(matches!(tab.plan_image_fetches(), Ok(None))),
            15 => {
                let batch = selection(&tab);
                assert_eq!(batch.jobs().len(), 0);
                assert_eq!(batch.selections().len(), 0);
                assert!(
                    tab.image_selection_debug_snapshot()
                        .unwrap()
                        .contains("rows=0/0 diagnostics=0/0")
                );
                drop(batch);
                tab.document_load = Default::default();
                assert!(matches!(
                    tab.plan_image_fetches(),
                    Err(ImageSelectionError::CommittedStateInconsistent)
                ));
                // AK2 admission keeps its existing narrower definition.
                assert!(
                    view(&tab)
                        .image_discovery(&ImageDiscoveryLimits::default())
                        .unwrap()
                        .is_some()
                );
            }
            _ => assert!(matches!(
                tab.plan_image_fetches(),
                Err(ImageSelectionError::CommittedStateInconsistent)
            )),
        }
        assert!(commands.try_recv().is_err());
    }
}

#[test]
fn ak3_publication_navigation_and_parser_lifecycle() {
    let (mut tab, commands) = addressing_tab(
        "<!doctype html><base id=b href='/old/'><img src=legacy srcset='responsive 1x'>",
    );
    let generation = tab.active_document_request_id().unwrap();
    requests(&commands);
    let stamp = selection(&tab).document().identity();
    assert_eq!(
        stamp,
        (
            tab.tab_id,
            generation,
            tab.dom_handle.unwrap(),
            tab.dom_version
        )
    );
    let assert_old = |tab: &Tab| {
        let batch = selection(tab);
        let job = batch.jobs().next().unwrap();
        assert_eq!(job.document().identity(), stamp);
        assert_eq!(
            job.address().url().as_str(),
            "https://example.test/old/responsive"
        );
    };
    assert_eq!(view(&tab).tree_scope(), ParsedTreeScope::Preview);
    assert_old(&tab);
    assert!(matches!(
        tab.navigate_to_new("https://USER:PASS@example.test/next".into()),
        Err(super::super::NavigationError::Request(
            net::RequestAdmissionError::UrlCredentialsUnsupported
        ))
    ));
    assert_old(&tab);
    assert!(commands.try_recv().is_err());
    publish_markup(
        &mut tab,
        generation - 1,
        "<!doctype html><img srcset='stale 1x'>",
    );
    assert_old(&tab);
    assert!(commands.try_recv().is_err());

    finish_ak3_fixture(&mut tab);
    assert_eq!(view(&tab).tree_scope(), ParsedTreeScope::Final);
    assert_old(&tab);
    drain_ak3_lifecycle_commands(&commands);
    tab.navigate_to_new("https://example.test/new/page".into())
        .unwrap();
    assert_old(&tab);
    let pending = pending_id(&tab);
    assert_eq!(
        requests(&commands),
        [(
            ResourceKind::Html,
            pending,
            "https://example.test/new/page".into()
        )]
    );
    let replacement = admit_pending(&mut tab);
    assert_eq!(replacement, pending);
    assert_ne!(replacement, generation);
    assert!(matches!(tab.plan_image_fetches(), Ok(None)));
    drain_ak3_lifecycle_commands(&commands);
    publish_markup(
        &mut tab,
        replacement,
        "<!doctype html><base id=b href='/fresh/'><img srcset='fresh 1x'>",
    );
    let next = selection(&tab);
    let job = next.jobs().next().unwrap();
    let next_stamp = job.document().identity();
    assert_eq!(next_stamp.1, replacement);
    assert_eq!(next_stamp.2, tab.dom_handle.unwrap());
    assert_eq!(
        job.address().url().as_str(),
        "https://example.test/fresh/fresh"
    );
    assert_eq!(
        requests(&commands),
        [(
            ResourceKind::Image,
            replacement,
            "https://example.test/fresh/fresh".into()
        )]
    );
    drop(next);

    let base = element_id(tab.page.dom.as_deref().unwrap(), "b");
    assert!(
        publish_addressing_patches(
            &mut tab,
            vec![
                attributes(base, &[("href", "/rejected/")]),
                DomPatch::AppendText {
                    key: PatchKey(99999),
                    text: "invalid".into()
                },
            ]
        )
        .is_err()
    );
    assert_eq!(view(&tab).tree_scope(), ParsedTreeScope::RetainedPreview);
    assert!(matches!(
        commands.try_recv().unwrap(),
        CoreCommand::CancelRequest { tab_id, request_id } if tab_id == tab.tab_id && request_id == replacement
    ));
    let retained = selection(&tab);
    let job = retained.jobs().next().unwrap();
    assert_eq!(job.document().identity(), next_stamp);
    assert_eq!(
        job.address().url().as_str(),
        "https://example.test/fresh/fresh"
    );
    assert!(commands.try_recv().is_err());
}

#[test]
fn ak3_publication_base_change_and_legacy_binding() {
    let (mut tab, commands) = addressing_tab(concat!(
        "<!doctype html><body id=body><img id=owner src=image.png srcset='responsive 1x'>",
        "<img src=' &#9;'><base id=b href='/old/'>",
    ));
    let old = "https://example.test/old/responsive";
    let initial = selection(&tab);
    let jobs: Vec<_> = initial.jobs().collect();
    let owner = jobs[0].owner();
    assert_eq!(jobs[1].source().kind(), ImageSourceKind::ImgSrc);
    assert_eq!(
        jobs[1].address().url().as_str(),
        "https://example.test/old/"
    );
    assert_eq!(
        requests(&commands),
        [(
            ResourceKind::Image,
            initial.document().identity().1,
            old.into()
        )]
    );
    let old_identity = initial.document().identity();
    drop(initial);
    let dom = tab.page.dom.as_deref().unwrap();
    let base = element_id(dom, "b");
    let parent = element_id(dom, "body");
    publish_addressing_patches(
        &mut tab,
        vec![attributes(base, &[("id", "b"), ("href", "/new/")])],
    )
    .unwrap();
    let rebound = selection(&tab);
    let job = rebound.jobs().next().unwrap();
    assert_eq!(job.owner(), owner);
    assert_eq!(
        job.address().url().as_str(),
        "https://example.test/new/responsive"
    );
    assert_eq!(job.document().identity().1, old_identity.1);
    assert!(job.document().identity().3 > old_identity.3);
    let stamp = job.document().identity();
    let document_url = rebound
        .document()
        .addresses()
        .document_url()
        .as_str()
        .to_owned();
    drop(rebound);
    assert!(selected(&tab, owner, "image.png").is_none());
    let operation = tab.image_bindings.rows[0].operation.unwrap();
    assert_eq!(
        tab.resources
            .load(operation)
            .unwrap()
            .request
            .as_ref()
            .unwrap()
            .original_url()
            .as_str(),
        old
    );
    assert!(
        tab.image_fetch_debug_snapshot()
            .unwrap()
            .contains("Whitespace")
    );
    assert!(commands.try_recv().is_err());

    let fragmentless = document_url
        .split_once('#')
        .map_or(document_url.as_str(), |(url, _)| url);
    tab.activate_link(&format!("{fragmentless}#next")).unwrap();
    let same_document = selection(&tab);
    assert_eq!(same_document.document().identity(), stamp);
    assert_eq!(
        same_document
            .document()
            .addresses()
            .document_url()
            .fragment(),
        Some("next")
    );
    let job = same_document.jobs().next().unwrap();
    assert_eq!(
        job.address().url().as_str(),
        "https://example.test/new/responsive"
    );
    assert_eq!(
        job.document().addresses().active_base_url().as_str(),
        "https://example.test/new/"
    );
    drop(same_document);
    tab.go_back().unwrap();
    assert_eq!(
        selection(&tab)
            .document()
            .addresses()
            .document_url()
            .as_str(),
        document_url
    );
    assert!(commands.try_recv().is_err());

    publish_addressing_patches(
        &mut tab,
        vec![DomPatch::RemoveNode {
            key: PatchKey::from_id(owner),
        }],
    )
    .unwrap();
    assert!(selection(&tab).jobs().all(|job| job.owner() != owner));
    assert!(selected(&tab, owner, "image.png").is_none());
    let key = PatchKey(2000);
    publish_addressing_patches(
        &mut tab,
        vec![
            DomPatch::CreateElement {
                key,
                name: html::internal::html_name("img"),
                attributes: vec![html::internal::unqualified_attribute("src", "image.png")],
            },
            DomPatch::AppendChild {
                parent: PatchKey::from_id(parent),
                child: key,
            },
        ],
    )
    .unwrap();
    let batch = selection(&tab);
    let new_owner = batch.jobs().last().unwrap();
    assert_ne!(new_owner.owner(), owner);
    assert_eq!(
        new_owner.address().url().as_str(),
        "https://example.test/new/image.png"
    );
    assert_eq!(
        requests(&commands),
        [(
            ResourceKind::Image,
            stamp.1,
            "https://example.test/new/image.png".into()
        )]
    );
}

#[test]
fn ak3_publication_repeated_selection_and_snapshot_are_pure() {
    const MARKUP: &str = "<!doctype html><style>p{color:red}</style><img id=a src=legacy srcset='responsive 1x'><img srcset='extra 2x'><p>frame</p>";
    const LEGACY: &str = "https://example.test/dir/legacy";
    let (mut tab, commands) = addressing_tab(MARKUP);
    let (mut control, control_commands) = addressing_tab(MARKUP);
    let generation = tab.active_document_request_id().unwrap();
    let issued = [
        (
            ResourceKind::Image,
            generation,
            "https://example.test/dir/responsive".to_owned(),
        ),
        (
            ResourceKind::Image,
            generation,
            "https://example.test/dir/extra".to_owned(),
        ),
    ];
    assert_eq!(requests(&commands), issued);
    assert_eq!(requests(&control_commands), issued);
    finish_ak3_fixture(&mut tab);
    finish_ak3_fixture(&mut control);
    drain_ak3_lifecycle_commands(&commands);
    drain_ak3_lifecycle_commands(&control_commands);
    render_ak3_fixture(&mut tab);
    render_ak3_fixture(&mut control);
    assert_eq!(
        tab.static_input_settlement().unwrap(),
        super::super::load_observation::StaticInputSettlement::SettledInputsOnly
    );
    let state = observation_state(&tab, LEGACY);
    let owner = element_id(tab.page.dom.as_deref().unwrap(), "a");
    let snapshot = tab.image_selection_debug_snapshot().unwrap();
    for _ in 0..3 {
        let before = super::super::load_observation::QUERY_WORK.with(|work| work.get());
        let batch = selection(&tab);
        let urls: Vec<_> = batch
            .jobs()
            .map(|job| job.address().url().as_str())
            .collect();
        assert_eq!(
            urls,
            [
                "https://example.test/dir/responsive",
                "https://example.test/dir/extra"
            ]
        );
        assert_eq!(batch.jobs().next().unwrap().owner(), owner);
        assert_eq!(tab.image_selection_debug_snapshot().unwrap(), snapshot);
        assert_eq!(
            super::super::load_observation::QUERY_WORK.with(|work| work.get()),
            before
        );
        assert_eq!(observation_state(&tab, LEGACY), state);
        assert!(selected(&tab, owner, "legacy").is_none());
        assert!(commands.try_recv().is_err());
    }
    let next = "https://example.test/next";
    tab.navigate_to_new(next.into()).unwrap();
    control.navigate_to_new(next.into()).unwrap();
    assert_eq!(pending_id(&tab), generation + 1);
    assert_eq!(requests(&commands), requests(&control_commands));

    let (mut typed, typed_commands) = addressing_tab(concat!(
        "<!doctype html><picture>",
        "<source id=rejected media='(unknown-feature)' type=image/png sizes srcset=', bad 2x 3x 4h, comma,, later 2x'>",
        "<img id=early srcset='early 1x'>",
        "<source id=winner sizes='100vw' srcset='chosen 2x, rejected%zz 3x, wide 4294967296w'>",
        "<source id=bypassed srcset='unreached%zz 1x'>",
        "<img id=late src='http://[' srcset='own%zz 1x'></picture>",
    ));
    let mut issued = requests(&typed_commands);
    finish_ak3_fixture(&mut typed);
    drain_ak3_lifecycle_commands(&typed_commands);
    render_ak3_fixture(&mut typed);
    issued.extend(requests(&typed_commands));
    let id = typed.active_document_request_id().unwrap();
    assert_eq!(
        issued,
        [
            (
                ResourceKind::Image,
                id,
                "https://example.test/dir/early".to_owned()
            ),
            (
                ResourceKind::Image,
                id,
                "https://example.test/dir/chosen".to_owned()
            )
        ]
    );
    let batch = selection(&typed);
    let doc = typed.page.dom.as_deref().unwrap();
    let mut owners = batch.selections();
    let early = owners.next().unwrap();
    let late = owners.next().unwrap();
    assert!(owners.next().is_none());
    assert_eq!(early.owner(), element_id(doc, "early"));
    assert_eq!(late.owner(), element_id(doc, "late"));
    assert_eq!(late.declaration().element(), late.owner());
    assert!(matches!(late.declaration().sizes(), DeferredSizes::Missing));
    assert_eq!(early.preceding_sources().len(), 1);
    let mut sources = late.preceding_sources();
    let rejected = sources.next().unwrap();
    let winner = sources.next().unwrap();
    let bypassed = sources.next().unwrap();
    assert!(sources.next().is_none());
    let early_source = early.preceding_sources().next().unwrap();
    assert_eq!(
        early_source.declaration.occurrence(),
        rejected.declaration.occurrence()
    );
    assert_eq!(early_source.precedence, SourcePrecedence::Rejected);
    assert_eq!(rejected.precedence, SourcePrecedence::Rejected);
    assert_eq!(rejected.declaration.element(), element_id(doc, "rejected"));
    assert_eq!(
        rejected.eligibility.media,
        Some(MediaEligibility::Evaluated(css::media::MediaEvaluation {
            result: css::media::MediaResult::Unknown,
            reason: Some(css::media::MediaReason::UnknownFeature),
        })),
    );
    assert!(matches!(
        rejected.eligibility.outcome,
        SourceOutcome::MediaDeferred
    ));
    assert_eq!(rejected.eligibility.mime, None);
    assert!(matches!(rejected.declaration.sizes(), DeferredSizes::Empty));

    let mut entries = rejected.declaration.entries();
    let separator = entries.next().unwrap();
    assert_eq!(separator.position, 0);
    assert!(matches!(separator.syntax, EntrySyntax::Separator));
    let malformed = entries.next().unwrap();
    assert_eq!(malformed.position, 1);
    assert_eq!(malformed.disposition, CandidateDecision::Malformed);
    assert!(matches!(
        malformed.syntax,
        EntrySyntax::Candidate {
            ordinal: 0,
            notices: SyntaxNotices {
                multiple_trailing_commas: false,
                future_compat_height_count: 1
            },
            outcome: CandidateFacts::Malformed(MalformedReason::ConflictingDescriptors),
        }
    ));
    let comma = entries.next().unwrap();
    assert_eq!(comma.position, 2);
    assert_eq!(comma.disposition, CandidateDecision::Unconsidered);
    assert!(matches!(
        comma.syntax,
        EntrySyntax::Candidate {
            ordinal: 1,
            notices: SyntaxNotices {
                multiple_trailing_commas: true,
                future_compat_height_count: 0
            },
            outcome: CandidateFacts::Parsed {
                descriptor: DescriptorFact::Omitted,
                ..
            },
        }
    ));

    assert_eq!(winner.declaration.element(), element_id(doc, "winner"));
    assert_eq!(winner.precedence, SourcePrecedence::Selected);
    assert!(matches!(
        winner.declaration.sizes(),
        DeferredSizes::Present("100vw")
    ));
    let mut entries = winner.declaration.entries();
    assert_eq!(
        entries.next().unwrap().disposition,
        CandidateDecision::Selected
    );
    let density_rejected = entries.next().unwrap();
    assert_eq!(
        density_rejected.disposition,
        CandidateDecision::DensityRejected
    );
    assert!(matches!(density_rejected.syntax, EntrySyntax::Candidate {
        ordinal: 1, outcome: CandidateFacts::Parsed {
            descriptor: DescriptorFact::Density(3.0),
            address: SelectedAddress::Resolved { address, retrieval: addressing::ResourceCapability::Supported, diagnostics },
        }, ..
    } if address.url().as_str() == "https://example.test/dir/rejected%zz"
        && diagnostics.contains(&addressing::UrlDiagnostic::InvalidPercentEncoding)));
    let width = entries.next().unwrap();
    assert_eq!(width.disposition, CandidateDecision::WidthOutOfRange);
    assert!(matches!(
        width.syntax,
        EntrySyntax::Candidate {
            ordinal: 2,
            outcome: CandidateFacts::Parsed {
                descriptor: DescriptorFact::WidthDeferred,
                address: SelectedAddress::Resolved { .. },
            },
            ..
        }
    ));

    assert_eq!(bypassed.precedence, SourcePrecedence::Bypassed);
    assert!(matches!(
        bypassed.eligibility.outcome,
        SourceOutcome::Unconsidered
    ));
    assert_eq!(bypassed.declaration.element(), element_id(doc, "bypassed"));
    assert!(matches!(
        bypassed.declaration.sizes(),
        DeferredSizes::Missing
    ));
    let skipped = bypassed.declaration.entries().next().unwrap();
    assert_eq!(skipped.disposition, CandidateDecision::Unconsidered);
    assert!(matches!(skipped.syntax, EntrySyntax::Candidate {
        ordinal: 0, outcome: CandidateFacts::Parsed {
            descriptor: DescriptorFact::Density(1.0),
            address: SelectedAddress::Resolved { address, diagnostics, .. },
        }, ..
    } if address.url().as_str() == "https://example.test/dir/unreached%zz"
        && diagnostics.contains(&addressing::UrlDiagnostic::InvalidPercentEncoding)));
    let fallback = late.fallback();
    assert_eq!(
        (fallback.input, fallback.disposition),
        (FallbackInput::Present, FallbackDecision::Unconsidered)
    );
    assert!(
        matches!(fallback.address, Some(SelectedAddress::Failed(failure))
        if failure.kind == addressing::UrlFailureKind::InvalidInput(addressing::UrlParseError::InvalidIpv6Address))
    );
    assert_eq!(
        late.declaration().entries().next().unwrap().disposition,
        CandidateDecision::Unconsidered
    );
    assert_eq!(batch.jobs().len(), 2);
    let job = batch.jobs().last().unwrap();
    assert_eq!(job.owner(), late.owner());
    assert_eq!(job.source().element(), winner.declaration.element());
    assert_eq!(job.source().candidate_ordinal(), Some(0));
    assert_eq!(job.density(), 2.0);
    assert_eq!(job.document().identity(), batch.document().identity());
    assert!(std::ptr::eq(
        job.document().addresses(),
        typed.page.addresses.as_ref().unwrap()
    ));
    assert_eq!(
        job.address().url().as_str(),
        "https://example.test/dir/chosen"
    );
    assert!(typed_commands.try_recv().is_err());
}

#[test]
fn ak3_publication_failure_preserves_settlement_and_render() {
    const IMAGE: &str = "https://example.test/dir/legacy";
    let (mut tab, commands) =
        addressing_tab("<!doctype html><img src=legacy srcset='responsive 1x'><p>frame");
    assert_eq!(requests(&commands).len(), 1);
    finish_ak3_fixture(&mut tab);
    drain_ak3_lifecycle_commands(&commands);
    render_ak3_fixture(&mut tab);
    let state = observation_state(&tab, IMAGE);
    let before = tab.image_selection_debug_snapshot().unwrap();
    for _ in 0..3 {
        assert!(matches!(
            tab.plan_image_fetches_with_limits(&SelectionLimits::without_owners()),
            Err(ImageSelectionError::LimitExceeded {
                dimension: SelectionLimit::Owners,
                maximum: 0
            })
        ));
        assert_eq!(tab.image_selection_debug_snapshot().unwrap(), before);
        assert_eq!(observation_state(&tab, IMAGE), state);
        assert!(commands.try_recv().is_err());
    }

    let list = "item, ".repeat(1_025);
    let (tab, commands) =
        addressing_tab(&format!("<!doctype html><img src=legacy srcset='{list}'>"));
    assert!(requests(&commands).is_empty());
    let state = observation_state(&tab, IMAGE);
    assert!(matches!(
        tab.plan_image_fetches(),
        Err(ImageSelectionError::Discovery(
            ImageDiscoveryError::LimitExceeded {
                dimension: Limit::EntriesPerDeclaration,
                maximum: 1024
            }
        ))
    ));
    assert!(
        tab.image_selection_debug_snapshot()
            .unwrap()
            .contains("semantic-complete=false")
    );
    assert_eq!(observation_state(&tab, IMAGE), state);
    assert!(commands.try_recv().is_err());
}
