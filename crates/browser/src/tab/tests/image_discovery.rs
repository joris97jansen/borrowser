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
        (ResourceKind::Image, generation, IMAGE.into()),
    ];
    assert_eq!(requests(&commands), expected);
    assert_eq!(requests(&control_commands), expected);
    let owner = element_id(tab.page.dom.as_deref().unwrap(), "owner");
    let binding = selected(&tab, owner, "base.png");
    assert_eq!(binding.as_deref(), Some(IMAGE));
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
        "<!doctype html><body id=body><img id=owner src=fallback.png srcset='responsive 2x'>",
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
        let mut issued = 0;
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
            let expected = "https://example.test/caf%C3%A9/a&b.png";
            for command in requests(&commands) {
                assert_eq!(command, (ResourceKind::Image, id, expected.into()));
                assert_eq!(
                    issued, 0,
                    "legacy binding issues at most one command across previews"
                );
                issued += 1;
            }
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
        assert_eq!(issued, 1);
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
    const MARKUP: &str = "<!doctype html><img id=owner src=normal.png srcset='responsive 2x'>";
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
    assert_eq!(
        requests(&commands),
        [(
            ResourceKind::Image,
            tab.active_document_request_id().unwrap(),
            IMAGE.into()
        )]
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
