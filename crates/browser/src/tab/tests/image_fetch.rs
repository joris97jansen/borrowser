//! Intercept real publication commands. Only the in-memory AI backend runs here.
mod intrinsic;
mod layout;
mod media;
mod paint;

use super::support::*;
use crate::{
    ShellApp, Tab,
    rendering::RenderInvalidationEntryPoint,
    resources::{ImageState, acquisition::*},
    tab::image::bindings::{self, Unissued},
};
use addressing::{BrowserUrl, ResourceAddress, ResourceKind as Purpose};
use app_api::UiApp;
use bus::{CoreCommand, CoreEvent, HtmlParseCompletion, HtmlParseFailure};
use core_types::{ResourceKind as Route, StylesheetSlotId};
use html::{DomPatch, PatchKey};
use net::{
    BodyProgress, DeclaredContentLength, FetchRequest, HttpHeaders, HttpStatus, NetEvent,
    NetworkErrorKind as Error, NetworkResponseInfo, RedirectError, RequestMethod,
    ResourceLimitKind,
    fake::{FakeAcquisitionEvent, FakeNetworkBuilder, FakeResponse},
};
use std::{
    sync::{Arc, atomic::AtomicBool, mpsc},
    thread::{self, ThreadId},
    time::{Duration, Instant},
};
use tools::common::MAX_IMAGE_BYTES;

fn take(rx: &mpsc::Receiver<CoreCommand>) -> Vec<FetchRequest> {
    rx.try_iter()
        .map(|command| {
            let CoreCommand::FetchStream {
                request,
                tab_id: 1,
                kind: Route::Image,
                stylesheet_slot_id: None,
            } = command
            else {
                panic!("unexpected command {command:?}")
            };
            assert_eq!(request.address().kind(), Purpose::Image);
            assert_eq!(request.method(), RequestMethod::Get);
            assert_eq!(request.current_url(), request.original_url());
            *request
        })
        .collect()
}
pub(super) fn load(tab: &Tab, index: usize) -> &Acquisition {
    tab.resources
        .load(tab.image_bindings.rows[index].operation.unwrap())
        .unwrap()
}
fn fixture() -> (Tab, FetchRequest) {
    let (tab, rx) = addressing_tab("<!doctype html><img srcset='item#initial 1x'>");
    let mut requests = take(&rx);
    assert_eq!(requests.len(), 1);
    (tab, requests.pop().unwrap())
}
fn url(s: &str) -> BrowserUrl {
    BrowserUrl::parse(s).unwrap().url
}
fn headers(fields: &[(&str, &str)]) -> HttpHeaders {
    let mut h = HttpHeaders::new();
    for (name, value) in fields {
        h.append(name, value.as_bytes()).unwrap();
    }
    h
}
fn reply(target: &str, status: u16, fields: &[(&str, &str)], body: Vec<u8>) -> FakeResponse {
    FakeResponse::new(
        HttpStatus::try_from(status).unwrap(),
        headers(fields),
        body,
        Some(target.into()),
    )
}
fn forward(tab: &mut Tab, event: NetEvent) {
    let tab_id = tab.tab_id;
    let kind = Route::Image;
    let stylesheet_slot_id = None;
    let event = match event {
        NetEvent::Start {
            request_id,
            response,
        } => CoreEvent::NetworkStart {
            tab_id,
            request_id,
            kind,
            stylesheet_slot_id,
            response,
        },
        NetEvent::Chunk {
            request_id,
            url,
            chunk,
        } => CoreEvent::NetworkChunk {
            tab_id,
            request_id,
            kind,
            stylesheet_slot_id,
            url,
            bytes: chunk,
        },
        NetEvent::Done {
            request_id,
            response,
            body,
        } => CoreEvent::NetworkDone {
            tab_id,
            request_id,
            kind,
            stylesheet_slot_id,
            response,
            body,
        },
        NetEvent::Error {
            request_id,
            url,
            error_kind,
            response,
            body,
            error,
        } => CoreEvent::NetworkError {
            tab_id,
            request_id,
            kind,
            stylesheet_slot_id,
            url,
            error_kind,
            response,
            body,
            error,
        },
    };
    tab.on_core_event(event).unwrap();
}

fn acquire(tab: &mut Tab, request: FetchRequest, network: FakeNetworkBuilder) -> Vec<String> {
    let (tx, rx) = mpsc::channel();
    let (audit, entered) = mpsc::channel();
    network
        .build()
        .fetch_stream_observed(
            request,
            Route::Image,
            Arc::new(AtomicBool::new(false)),
            Arc::new(move |event| tx.send(event).unwrap()),
            Arc::new(move |event| {
                if let FakeAcquisitionEvent::Entered { request, route } = event {
                    assert_eq!(route, Route::Image);
                    audit
                        .send(request.current_url().as_str().to_owned())
                        .unwrap();
                }
            }),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut terminal = false;
    loop {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(e) => {
                assert!(!terminal);
                terminal = matches!(e, NetEvent::Done { .. } | NetEvent::Error { .. });
                forward(tab, e);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(e) => panic!("missing terminal {e:?}"),
        }
    }
    assert!(terminal);
    let mut targets = vec![];
    loop {
        match entered.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(t) => targets.push(t),
            Err(mpsc::RecvTimeoutError::Disconnected) => return targets,
            Err(e) => panic!("observer not retired {e:?}"),
        }
    }
}
fn single(tab: &mut Tab, request: FetchRequest, response: FakeResponse) {
    let mut network = FakeNetworkBuilder::new();
    network
        .register_response(request.original_url(), request.method(), response)
        .unwrap();
    let target = request.original_url().as_str().to_owned();
    assert_eq!(acquire(tab, request, network), [target]);
}
fn deliver(tab: &mut Tab, request: FetchRequest, status: u16, body: Vec<u8>) {
    let response = reply(request.original_url().as_str(), status, &[], body);
    single(tab, request, response);
}
fn meta(r: &FetchRequest) -> NetworkResponseInfo {
    reported_meta(r, r.original_url().as_str())
}
fn reported_meta(r: &FetchRequest, target: &str) -> NetworkResponseInfo {
    NetworkResponseInfo::http(
        r.address(),
        r.original_url().as_str().into(),
        Some(target.into()),
        HttpStatus::try_from(200).unwrap(),
        HttpHeaders::new(),
    )
    .unwrap()
}
fn start(tab: &mut Tab, r: &FetchRequest) {
    forward(
        tab,
        NetEvent::Start {
            request_id: r.request_id(),
            response: meta(r),
        },
    );
}
fn chunk(tab: &mut Tab, r: &FetchRequest, chunk: Vec<u8>) {
    forward(
        tab,
        NetEvent::Chunk {
            request_id: r.request_id(),
            url: r.original_url().as_str().into(),
            chunk,
        },
    );
}
fn fail(tab: &mut Tab, r: &FetchRequest, kind: Error) {
    forward(
        tab,
        NetEvent::Error {
            request_id: r.request_id(),
            url: r.original_url().as_str().into(),
            response: None,
            body: None,
            error_kind: kind,
            error: "PRIVATE".into(),
        },
    );
}

#[test]
fn ak4_selected_jobs() {
    let (tab, rx) = addressing_tab(
        "<!doctype html><base href='/f/'><picture><source srcset='chosen 2x'><img src=loser></picture><img srcset='only 1x'><img src=normal srcset='large 0x'><img src='  '>",
    );
    let requests = take(&rx);
    let batch = tab.plan_image_fetches().unwrap().unwrap();
    assert_eq!(batch.jobs().len(), 4);
    assert_eq!(requests.len(), 3);
    for ((r, job), name) in requests
        .iter()
        .zip(batch.jobs())
        .zip(["chosen", "only", "normal"])
    {
        assert_eq!(r.request_id(), job.document().identity().1);
        assert_eq!(r.original_url(), job.address().url());
        assert_eq!(
            r.original_url().as_str(),
            format!("https://example.test/f/{name}")
        );
        assert_eq!(r.initiator_url().unwrap().as_str(), ADDRESS_URL);
        assert!(
            r.requesting_origin()
                .unwrap()
                .is_same_origin(job.document().addresses().document_origin())
        );
    }
    assert_eq!(
        tab.image_bindings.rows[3].operation,
        Err(Unissued::Whitespace)
    );
}

#[test]
fn ak4_success_and_metadata() {
    let (mut tab, r) = fixture();
    let fields = [
        ("content-length", "3"),
        ("x-private", "one"),
        ("x-private", "two"),
    ];
    let original = r.original_url().clone();
    let target = "https://cdn.test/item";
    single(&mut tab, r, reply(target, 200, &fields, vec![0, 255, 1]));
    let snapshot = tab.image_fetch_debug_snapshot().unwrap();
    assert!(snapshot.contains("hops=Some(0)"));
    let result = load(&tab, 0);
    assert_eq!(result.phase, Phase::Acquired);
    assert_eq!(result.bytes().unwrap(), [0, 255, 1]);
    let response = result.selected.as_ref().unwrap();
    assert_eq!(response.original_url(), &original);
    assert_eq!(response.requested_url(), original.as_str());
    assert_eq!(response.reported_response_url(), Some(target));
    assert_eq!(
        response
            .response_url()
            .unwrap()
            .as_ref()
            .unwrap()
            .url
            .as_str(),
        target
    );
    assert_eq!(response.headers(), &headers(&fields));
    assert_eq!(
        response.declared_content_length(),
        DeclaredContentLength::Value(3)
    );
    assert_eq!(result.progress.unwrap().delivered_bytes(), 3);
    assert_eq!(
        tab.resources
            .attempts(tab.image_bindings.rows[0].operation.unwrap()),
        0
    );
}

#[test]
fn ak4_redirect_provenance() {
    let (mut tab, r) = fixture();
    let mut network = FakeNetworkBuilder::new();
    let mut targets = vec![r.original_url().as_str().to_owned()];
    let codes = [301, 302, 303, 307, 308];
    for (i, code) in codes.into_iter().enumerate() {
        let current = &targets[i];
        let reference = if i == 1 {
            "next2#".to_owned()
        } else {
            format!("next{}", i + 1)
        };
        network
            .register_response(
                &url(current),
                r.method(),
                reply(current, code, &[("location", &reference)], vec![99]),
            )
            .unwrap();
        let fragment = if i == 0 { "initial" } else { "" };
        targets.push(format!("https://example.test/dir/next{}#{fragment}", i + 1));
    }
    let last = targets.last().unwrap();
    network
        .register_response(&url(last), r.method(), reply(last, 500, &[], vec![3, 4]))
        .unwrap();
    assert_eq!(acquire(&mut tab, r, network), targets);
    let result = load(&tab, 0);
    let response = result.selected.as_ref().unwrap();
    assert_eq!(response.requested_url(), targets[0]);
    assert_eq!(response.reported_response_url(), Some(last.as_str()));
    assert_eq!(response.redirect_chain().len(), 5);
    for (i, hop) in response.redirect_chain().iter().enumerate() {
        assert_eq!(hop.status().code(), codes[i]);
        assert_eq!(hop.request_url().as_str(), targets[i]);
        assert_eq!(hop.target_url().as_str(), targets[i + 1]);
    }
    assert_eq!(result.bytes().unwrap(), [3, 4]);
}

fn omitted_redirect_history() {
    let (mut tab, r) = fixture();
    let mut network = FakeNetworkBuilder::new();
    let first = r.original_url().as_str().to_owned();
    let target = format!("https://cdn.test/PRIVATE{}#loop", "x".repeat(5120));
    // One long self-redirect stays within the header limit. Twenty entered
    // hops exceed Browser's response budget even with an empty body.
    for source in [&first, &target] {
        let response = reply(source, 302, &[("location", &target)], vec![]);
        network
            .register_response(&url(source), r.method(), response)
            .unwrap();
    }
    let entered = acquire(&mut tab, r, network);
    assert_eq!(entered.len(), 21);
    assert_eq!(entered[0], first);
    assert!(entered[1..].iter().all(|u| u == &target));
    let result = load(&tab, 0);
    let cause = Error::Redirect(RedirectError::LimitExceeded);
    assert_eq!(result.phase, Phase::Failed(Failure::Network(cause)));
    assert_eq!(result.transport_error, Some(cause));
    assert_eq!(result.omission, Some(Omission::MetadataLimit));
    assert!(result.response().is_none() && result.bytes().is_none());
    let snapshot = tab.image_fetch_debug_snapshot().unwrap();
    assert!(snapshot.contains("Redirect(LimitExceeded)"));
    assert!(snapshot.contains("hops=None"));
    assert!(snapshot.contains("omission=Some(MetadataLimit)"));
    assert!(!snapshot.contains("PRIVATE"));
    assert!(!snapshot.contains("cdn.test"));
}

#[test]
fn ak4_redirect_failures() {
    omitted_redirect_history();
    for (location, reason, count) in [
        ("duplicate", RedirectError::RepeatedLocation, 1),
        ("file:///x", RedirectError::UnsupportedScheme, 1),
        (
            "https://u:p@a.test",
            RedirectError::UrlCredentialsUnsupported,
            1,
        ),
        ("http://[", RedirectError::InvalidLocation, 1),
        ("", RedirectError::LimitExceeded, 21),
        ("other", RedirectError::LimitExceeded, 21),
    ] {
        let (mut tab, r) = fixture();
        let mut network = FakeNetworkBuilder::new();
        let key = r.original_url().as_str();
        let mut fields = vec![("location", location)];
        if location == "duplicate" {
            fields.push(("location", location));
        }
        if location == "other" {
            let other = "https://example.test/dir/other";
            network
                .register_response(
                    &url(other),
                    r.method(),
                    reply(other, 302, &[("location", key)], vec![]),
                )
                .unwrap();
        }
        network
            .register_response(
                r.original_url(),
                r.method(),
                reply(key, 302, &fields, vec![1]),
            )
            .unwrap();
        assert_eq!(acquire(&mut tab, r, network).len(), count);
        let result = load(&tab, 0);
        assert_eq!(
            result.phase,
            Phase::Failed(Failure::Network(Error::Redirect(reason)))
        );
        assert!(result.selected.is_none() && result.bytes().is_none());
        assert_eq!(
            result.context.as_ref().unwrap().redirect_chain().len(),
            count - 1
        );
        assert_eq!(result.observed, 0);
    }
    let (mut tab, r) = fixture();
    let mut network = FakeNetworkBuilder::new();
    let key = r.original_url().as_str().to_owned();
    let target = "https://cdn.test/missing";
    network
        .register_response(
            r.original_url(),
            r.method(),
            reply(&key, 307, &[("location", target)], vec![9]),
        )
        .unwrap();
    network
        .register_network_error(&url(target), r.method(), Error::DnsFailure)
        .unwrap();
    assert_eq!(acquire(&mut tab, r, network).len(), 2);
    let result = load(&tab, 0);
    assert_eq!(result.transport_error, Some(Error::DnsFailure));
    let context = result.context.as_ref().unwrap();
    assert_eq!(context.reported_response_url(), Some(key.as_str()));
    assert_eq!(context.redirect_chain().len(), 1);
    assert_eq!(result.response_role(), ResponseRole::RedirectContext);
    assert!(result.selected.is_none());
    assert_eq!(result.progress.unwrap().delivered_bytes(), 0);
    let (mut tab, r) = fixture();
    let mut network = FakeNetworkBuilder::new();
    for i in 0..=20 {
        let current = if i == 0 {
            key.clone()
        } else {
            format!("https://cdn.test/{i}")
        };
        let next = format!("https://cdn.test/{}", i + 1);
        let response = if i == 20 {
            reply(&current, 200, &[], vec![7])
        } else {
            reply(&current, 302, &[("location", &next)], vec![])
        };
        network
            .register_response(&url(&current), r.method(), response)
            .unwrap();
    }
    assert_eq!(acquire(&mut tab, r, network).len(), 21);
    assert_eq!(
        load(&tab, 0)
            .selected
            .as_ref()
            .unwrap()
            .redirect_chain()
            .len(),
        20
    );
}

#[test]
fn ak4_http_and_representation() {
    for (code, body, ok) in [
        (200, vec![1], true),
        (302, vec![1], true),
        (404, vec![2], true),
        (500, vec![3], true),
        (204, vec![], false),
        (205, vec![], false),
        (206, vec![4], false),
        (304, vec![], false),
        (200, vec![], false),
        (103, vec![], false),
    ] {
        let (mut tab, r) = fixture();
        deliver(&mut tab, r, code, body.clone());
        let result = load(&tab, 0);
        assert_eq!(result.phase == Phase::Acquired, ok, "{code}");
        assert_eq!(result.bytes(), ok.then_some(body.as_slice()));
        if code != 103 {
            assert_eq!(result.response().unwrap().status_code(), Some(code));
        }
        if code == 206 {
            assert_eq!(result.progress.unwrap().delivered_bytes(), 1);
        }
    }
    let (mut tab, r) = fixture();
    single(&mut tab, r, reply("http://[", 200, &[], vec![1]));
    assert!(load(&tab, 0).selected.is_none() && load(&tab, 0).context.is_some());
    assert_eq!(load(&tab, 0).response_role(), ResponseRole::InvalidContext);
    let (mut tab, r) = fixture();
    single(
        &mut tab,
        r,
        reply(
            "https://cdn.test/file",
            200,
            &[("content-encoding", "unsupported")],
            vec![8],
        ),
    );
    assert_eq!(
        load(&tab, 0).response_role(),
        ResponseRole::AdmissionContext
    );
    assert_eq!(
        load(&tab, 0).transport_error,
        Some(Error::UnsupportedEncoding)
    );
}

#[test]
fn ak4_declared_mime() {
    for (fields, expected) in [
        (vec![], Declaration::Missing),
        (vec![""], Declaration::Empty),
        (vec!["invalid"], Declaration::Unusable),
        (vec!["IMAGE/PNG; charset=x"], Declaration::Png),
        (vec!["text/plain", "image/jpeg"], Declaration::Jpeg),
        (vec!["text/html"], Declaration::Unsupported),
        (vec!["image/svg+xml"], Declaration::Unsupported),
    ] {
        let (mut tab, r) = fixture();
        let headers: Vec<_> = fields.iter().map(|v| ("content-type", *v)).collect();
        single(
            &mut tab,
            r,
            reply("https://cdn.test/img", 200, &headers, vec![255]),
        );
        let result = load(&tab, 0);
        assert_eq!(result.declaration(), Some(expected));
        assert_eq!(result.bytes().unwrap(), [255]);
        assert_eq!(
            result
                .selected
                .as_ref()
                .unwrap()
                .headers()
                .values("content-type")
                .count(),
            fields.len()
        );
    }
}

#[test]
fn ak4_network_failures() {
    for partial in [false, true] {
        let (mut tab, r) = fixture();
        let mut network = FakeNetworkBuilder::new();
        let expected = if partial {
            network
                .register_response(
                    r.original_url(),
                    r.method(),
                    reply(r.original_url().as_str(), 404, &[], vec![1, 2, 3])
                        .with_read_failure_after(2)
                        .unwrap(),
                )
                .unwrap();
            Error::Read
        } else {
            network
                .register_network_error(r.original_url(), r.method(), Error::Timeout)
                .unwrap();
            Error::Timeout
        };
        assert_eq!(acquire(&mut tab, r, network).len(), 1);
        let result = load(&tab, 0);
        assert_eq!(result.phase, Phase::Failed(Failure::Network(expected)));
        assert_eq!(result.selected.is_some(), partial);
        assert_eq!(result.observed, if partial { 2 } else { 0 });
        assert_eq!(result.partial.capacity(), 0);
        assert_eq!(
            result.progress.map(|p| p.delivered_bytes()),
            partial.then_some(2)
        );
        assert!(result.bytes().is_none());
    }
}

#[test]
fn ak4_schemes_and_admission() {
    let (tab, rx) = addressing_tab(
        "<!doctype html><img src='other:opaque'><img src='data:,a'><img src='ws://host/'><img src='http://['><img src=' '><img src='https://user:pass@example.test'><img src=loser srcset='file:///a 1x'>",
    );
    assert!(take(&rx).is_empty());
    for i in 0..3 {
        assert!(matches!(
            load(&tab, i).phase,
            Phase::Failed(Failure::Capability(_))
        ))
    }
    assert!(matches!(
        tab.image_bindings.rows[3].operation,
        Err(Unissued::Address(_))
    ));
    assert_eq!(
        tab.image_bindings.rows[4].operation,
        Err(Unissued::Whitespace)
    );
    assert_eq!(
        load(&tab, 5).phase,
        Phase::Failed(Failure::Admission(
            net::RequestAdmissionError::UrlCredentialsUnsupported
        ))
    );
    assert_eq!(
        tab.image_bindings.rows[6].operation,
        Err(Unissued::ResponsiveFile)
    );
    for (source, reason) in [
        (
            "data:,a",
            Failure::Capability(addressing::ResourceCapability::Deferred),
        ),
        (
            "https://user:pass@example.test/",
            Failure::Admission(net::RequestAdmissionError::UrlCredentialsUnsupported),
        ),
    ] {
        let (mut tab, rx) = addressing_tab(&format!(
            "<!doctype html><img src='{source}'><img src='{source}'><img id=late>"
        ));
        let first = tab.image_bindings.rows[0].owner;
        let operation = tab.image_bindings.rows[0].operation.unwrap();
        let check_pair = |tab: &Tab| {
            for row in &tab.image_bindings.rows[..2] {
                assert_eq!(row.operation, Ok(operation));
                assert_eq!(
                    crate::page::selected_image_source(&tab.page.image_sources, row.owner, source)
                        .as_deref(),
                    Some(source)
                );
            }
            assert_eq!(load(tab, 1).phase, Phase::Failed(reason));
            assert!(load(tab, 1).request.is_none());
            assert!(
                matches!(tab.resources.image_state_by_url(source), ImageState::Error { id, .. } if id == operation)
            );
            assert_eq!(tab.resources.flights(), 0);
            assert!(take(&rx).is_empty());
        };
        check_pair(&tab);
        // The second owner keeps the error when the first disappears. A
        // fresh owner must also match through the installed ledger.
        publish_addressing_patches(
            &mut tab,
            vec![DomPatch::RemoveNode {
                key: PatchKey::from_id(first),
            }],
        )
        .unwrap();
        assert!(!tab.page.image_sources.contains_key(&first));
        assert_eq!(load(&tab, 0).phase, Phase::Failed(reason));
        change(&mut tab, "late", &[("id", "late"), ("src", source)]);
        check_pair(&tab);
        change(&mut tab, "late", &[("id", "late")]);
        tab.activate_link("https://example.test/dir/page?q=1#later")
            .unwrap();
        change(&mut tab, "late", &[("id", "late"), ("src", source)]);
        assert_eq!(load(&tab, 0).phase, Phase::Failed(reason));
        let late = &tab.image_bindings.rows[1];
        assert_eq!(
            late.operation,
            Err(Unissued::Rejected(Failure::Incompatible))
        );
        assert!(
            crate::page::selected_image_source(&tab.page.image_sources, late.owner, source)
                .is_none()
        );
        assert!(take(&rx).is_empty());
    }
    // A fake backend also sees no speculative fallback on unsupported
    // responsive winners. Only the unrelated HTTP sibling may enter Fetch.
    let (mut tab, rx) = addressing_tab(
        "<!doctype html><img src=fallback srcset='other:opaque 1x'><img srcset='sibling 1x'>",
    );
    let requests = take(&rx);
    assert_eq!(requests.len(), 1);
    let sibling = "https://example.test/dir/sibling";
    assert_eq!(requests[0].original_url().as_str(), sibling);
    assert_eq!(
        tab.image_bindings.rows[0].operation,
        Err(Unissued::Capability(
            addressing::ResourceCapability::Unsupported
        ))
    );
    let mut network = FakeNetworkBuilder::new();
    network
        .register_response(
            &url(sibling),
            RequestMethod::Get,
            reply(sibling, 200, &[], vec![3]),
        )
        .unwrap();
    assert_eq!(acquire(&mut tab, requests[0].clone(), network), [sibling]);
    assert!(take(&rx).is_empty());

    let (mut tab, rx) = addressing_tab_with_url(
        "<!doctype html><img srcset='local.png 1x'>",
        "file:///dir/page",
    );
    let request = take(&rx).pop().unwrap();
    let origin = request.requesting_origin().unwrap();
    assert!(
        origin.is_opaque()
            && origin.is_same_origin(tab.page.addresses.as_ref().unwrap().document_origin())
    );
    assert!(!origin.is_same_origin(&url("file:///dir/page").url_origin()));
    let target = request.original_url().as_str();
    let response = NetworkResponseInfo::local_file(
        request.address(),
        target.into(),
        Some(target.into()),
        Some("image/png".into()),
    )
    .unwrap();
    forward(
        &mut tab,
        NetEvent::Start {
            request_id: request.request_id(),
            response: response.clone(),
        },
    );
    chunk(&mut tab, &request, vec![42]);
    forward(
        &mut tab,
        NetEvent::Done {
            request_id: request.request_id(),
            response,
            body: BodyProgress::try_new(Route::Image, 1).unwrap(),
        },
    );
    assert_eq!(load(&tab, 0).selected.as_ref().unwrap().status(), None);
    assert_eq!(load(&tab, 0).declaration(), Some(Declaration::Png));
    assert_eq!(load(&tab, 0).bytes().unwrap(), [42]);
}

#[test]
fn ak4_body_limits() {
    for extra in [0, 1] {
        let (mut tab, r) = fixture();
        deliver(&mut tab, r, 200, vec![13; MAX_IMAGE_BYTES + extra]);
        let result = load(&tab, 0);
        assert_eq!(result.observed, MAX_IMAGE_BYTES);
        assert_eq!(result.progress.unwrap().delivered_bytes(), MAX_IMAGE_BYTES);
        assert_eq!(result.partial.capacity(), 0);
        if extra == 0 {
            assert_eq!(result.bytes().unwrap().len(), MAX_IMAGE_BYTES);
            assert!(result.bytes().unwrap().iter().all(|b| *b == 13));
        } else {
            assert_eq!(
                result.transport_error,
                Some(Error::ResourceLimit(ResourceLimitKind::DecodedBody))
            );
            assert!(result.bytes().is_none());
        }
    }
    let (mut tab, r) = fixture();
    start(&mut tab, &r);
    chunk(&mut tab, &r, vec![1; MAX_IMAGE_BYTES + 1]);
    assert_eq!(load(&tab, 0).phase, Phase::Failed(Failure::BodyLimit));
    assert_eq!(load(&tab, 0).partial.capacity(), 0);
}

fn change(tab: &mut Tab, name: &str, attrs: &[(&str, &str)]) {
    let target = element_id(tab.page.dom.as_deref().unwrap(), name);
    publish_addressing_patches(tab, vec![attributes(target, attrs)]).unwrap();
}

fn queued_recovery(markup: &str) {
    let (mut tab, rx) = addressing_tab(markup);
    let issued = take(&rx);
    assert_eq!(issued.len(), TRANSFERS);
    let queued = tab.image_bindings.rows[4].operation.unwrap();
    assert_eq!(load(&tab, 4).phase, Phase::Queued);
    start(&mut tab, &issued[0]);
    chunk(&mut tab, &issued[0], vec![1, 2]);
    let invalid = "r, ".repeat(1025);
    change(&mut tab, "late", &[("id", "late"), ("srcset", &invalid)]);
    assert!(matches!(
        tab.image_bindings.failure,
        Some(bindings::InventoryError::Selection(_))
    ));
    assert!(tab.image_bindings.rows.is_empty() && tab.page.image_sources.is_empty());
    assert!(tab.resources.load(queued).is_none());
    assert_eq!(tab.resources.charged_bytes(), 0);
    assert_eq!(tab.resources.flights(), TRANSFERS);
    assert!(take(&rx).is_empty());

    change(&mut tab, "late", &[("id", "late")]);
    for row in &tab.image_bindings.rows[..4] {
        assert_eq!(row.operation, Err(Unissued::Rejected(Failure::Retired)));
    }
    assert_ne!(tab.image_bindings.rows[4].operation, Ok(queued));
    assert_eq!(load(&tab, 4).phase, Phase::Queued);
    assert!(take(&rx).is_empty());
    fail(&mut tab, &issued[0], Error::Backend);
    let recovered = take(&rx);
    assert_eq!(recovered.len(), 1);
    assert_eq!(
        recovered[0].original_url().as_str(),
        "https://example.test/dir/e"
    );
    assert_eq!(recovered[0].request_id(), issued[0].request_id());
    assert_eq!(tab.resources.flights(), TRANSFERS);
    for old in &issued {
        fail(&mut tab, old, Error::Cancelled);
    }
    assert_eq!(tab.resources.flights(), 1);
    assert_eq!(load(&tab, 4).phase, Phase::AwaitingStart);
    fail(&mut tab, &recovered[0], Error::Timeout);
    assert_eq!(tab.resources.flights(), 0);
    assert!(take(&rx).is_empty());
}

fn publication_boundaries() {
    use bindings::InventoryError::{Storage, Work};
    let prefix = "https://example.test/";
    let absolute = |len: usize| format!("{prefix}{}", "a".repeat(len - prefix.len()));

    // One staged GET followed by 4095 deferred owners. Each responsive
    // row stores its exact token and resolved URL, plus one shared base.
    let first = "https://example.test/x";
    let deferred = format!("data:,{}", "d".repeat(2047 - "data:,".len()));
    let storage_base = 12_242;
    assert_eq!(
        storage_base + 2 * (first.len() + 4095 * deferred.len()),
        bindings::STORAGE
    );
    for extra in [0, 1] {
        let base = absolute(storage_base + extra);
        let (mut tab, rx) = addressing_tab(&format!(
            "<!doctype html><base id=b href='{base}'><img srcset='{first} 1x'><picture><source srcset='{deferred} 1x'>{}</picture>",
            "<img>".repeat(4095)
        ));
        let issued = take(&rx);
        if extra == 0 {
            assert_eq!(tab.image_bindings.failure, None);
            assert_eq!(tab.image_bindings.rows.len(), 4096);
            assert_eq!(issued.len(), 1);
            assert_eq!(issued[0].original_url().as_str(), first);
            assert_eq!(
                tab.image_bindings.rows[4095].operation,
                Err(Unissued::Capability(
                    addressing::ResourceCapability::Deferred
                ))
            );
            start(&mut tab, &issued[0]);
            chunk(&mut tab, &issued[0], vec![42]);
            // Retaining the frozen base alongside a new one exceeds storage.
            change(&mut tab, "b", &[("id", "b"), ("href", "/other/")]);
            assert_eq!(tab.resources.charged_bytes(), 0);
            assert_eq!(tab.resources.flights(), 1);
            fail(&mut tab, &issued[0], Error::Cancelled);
        } else {
            assert!(issued.is_empty());
        }
        assert_eq!(tab.image_bindings.failure, Some(Storage));
        assert!(tab.image_bindings.rows.is_empty() && tab.page.image_sources.is_empty());
        assert_eq!(tab.resources.flights(), 0);
        assert!(take(&rx).is_empty());
    }

    // For an absolute HTTP winner of length U and initiator length I,
    // each row charges 3U for the attachment, 6U + 4I + 82 for request
    // copies, I + 32 for origin validation and 4U for index hashes.
    // Each subsequent row also budgets two probes of the shared key.
    let target = absolute(3000);
    let page = absolute(4084);
    let work_base = 8048;
    assert_eq!(
        work_base + 1024 * (15 * target.len() + 5 * page.len() + 114) - 2 * target.len(),
        bindings::WORK
    );
    for extra in [0, 1] {
        let base = absolute(work_base + extra);
        let (mut tab, rx) = addressing_tab_with_url(
            &format!(
                "<!doctype html><base id=b href='{base}'><picture><source srcset='{target} 1x'>{}</picture>",
                "<img>".repeat(1024)
            ),
            &page,
        );
        if extra == 1 {
            assert_eq!(tab.image_bindings.failure, Some(Work));
            assert!(tab.image_bindings.rows.is_empty());
            assert_eq!(tab.resources.flights(), 0);
            assert_eq!(tab.resources.charged_bytes(), 0);
            assert!(take(&rx).is_empty());
            change(
                &mut tab,
                "b",
                &[("id", "b"), ("href", &absolute(work_base))],
            );
        }
        assert_eq!(tab.image_bindings.failure, None);
        assert_eq!(tab.image_bindings.rows.len(), 1024);
        assert!(
            tab.image_bindings
                .rows
                .iter()
                .all(|row| row.operation == tab.image_bindings.rows[0].operation)
        );
        let issued = take(&rx);
        assert_eq!(issued.len(), 1);
        assert_eq!(issued[0].original_url().as_str(), target);
    }

    // A one-byte token expands to a shared 4000-byte URL. All attachments
    // fit, but the repeated probes and initiator comparisons do not.
    let directory = format!("{}/", absolute(3998));
    let (tab, rx) = addressing_tab_with_url(
        &format!(
            "<!doctype html><base href='{directory}'><picture><source srcset='w 1x'>{}</picture>",
            "<img>".repeat(4096)
        ),
        &absolute(8200),
    );
    assert_eq!(tab.image_bindings.failure, Some(Work));
    assert!(tab.image_bindings.rows.is_empty());
    assert!(take(&rx).is_empty());
}

fn replace_full_queue() {
    let markup = (0..OPERATIONS)
        .map(|i| format!("<img src='old{i}'>"))
        .collect::<String>();
    for keep_first_queued in [false, true] {
        let (mut tab, rx) = addressing_tab(&format!("<!doctype html>{markup}<img>"));
        let issued = take(&rx);
        assert_eq!(issued.len(), TRANSFERS);
        let rows = &tab.image_bindings.rows;
        let original: Vec<_> = rows[..OPERATIONS]
            .iter()
            .map(|row| row.operation.unwrap())
            .collect();
        let mut patches: Vec<_> = rows[..OPERATIONS]
            .iter()
            .enumerate()
            .skip(TRANSFERS)
            .map(|(i, row)| attributes(row.owner, &[("src", &format!("new{i}"))]))
            .collect();
        // A later owner can keep an earlier FIFO position even when all
        // original queued owners changed their winners in this publication.
        if keep_first_queued {
            patches.push(attributes(rows[OPERATIONS].owner, &[("src", "old4")]));
        }
        publish_addressing_patches(&mut tab, patches).unwrap();
        assert_eq!(tab.image_bindings.failure, None);
        assert!(take(&rx).is_empty());
        assert_eq!(tab.resources.flights(), TRANSFERS);
        let rows = &tab.image_bindings.rows;
        for (i, &id) in original.iter().enumerate() {
            if i < TRANSFERS {
                assert_eq!(rows[i].operation, Ok(id));
                assert_eq!(load(&tab, i).phase, Phase::AwaitingStart);
            } else if keep_first_queued && i == TRANSFERS {
                assert_eq!(rows[OPERATIONS].operation, Ok(id));
                assert_eq!(load(&tab, OPERATIONS).phase, Phase::Queued);
            } else {
                assert!(tab.resources.load(id).is_none());
            }
        }
        let end = OPERATIONS - usize::from(keep_first_queued);
        if keep_first_queued {
            assert_eq!(
                rows[end].operation,
                Err(Unissued::Rejected(Failure::OperationLimit))
            );
        }
        let mut expected = Vec::new();
        if keep_first_queued {
            expected.push("https://example.test/dir/old4".to_owned());
        }
        for i in TRANSFERS..end {
            let result = load(&tab, i);
            assert_eq!(result.phase, Phase::Queued);
            let url = format!("https://example.test/dir/new{i}");
            assert_eq!(
                result.request.as_ref().unwrap().original_url().as_str(),
                url
            );
            expected.push(url);
        }
        // Release credits in order and observe every replacement exactly once.
        let mut outstanding = std::collections::VecDeque::from(issued);
        for url in expected {
            fail(&mut tab, &outstanding.pop_front().unwrap(), Error::Backend);
            let mut next = take(&rx);
            assert_eq!(next.len(), 1);
            let request = next.pop().unwrap();
            assert_eq!(request.original_url().as_str(), url);
            outstanding.push_back(request);
        }
        for request in outstanding {
            fail(&mut tab, &request, Error::Backend);
        }
        assert_eq!(tab.resources.flights(), 0);
        assert!(take(&rx).is_empty());
    }
}

fn read_error_after_local_failure() {
    for reason in [Failure::Allocation, Failure::MetadataLimit] {
        let (mut tab, r) = fixture();
        let budget = load(&tab, 0).metadata;
        let target = if reason == Failure::Allocation {
            REFUSE_BODY.with(|flag| flag.set(true));
            r.original_url().as_str().to_owned()
        } else {
            format!("https://example.test/{}", "a".repeat(METADATA / 2))
        };
        let response = reply(&target, 200, &[], vec![1, 2, 3])
            .with_read_failure_after(2)
            .unwrap();
        single(&mut tab, r.clone(), response);
        let result = load(&tab, 0);
        assert_eq!(result.phase, Phase::Failed(reason));
        assert_eq!(result.transport_error, Some(Error::Read));
        assert_eq!(result.progress.unwrap().delivered_bytes(), 2);
        assert!(result.progress.unwrap().matches_route(Route::Image));
        assert!(result.bytes().is_none() && result.context.is_none());
        assert_eq!(result.partial.capacity(), 0);
        assert_eq!(tab.resources.charged_bytes(), 0);
        assert_eq!(tab.resources.flights(), 0);
        if reason == Failure::Allocation {
            assert_eq!(result.observed, 2);
            assert_eq!(result.selected.as_ref(), Some(&meta(&r)));
            assert!(result.omission.is_none());
        } else {
            assert_eq!(result.observed, 0);
            assert!(result.selected.is_none());
            assert_eq!(result.metadata, budget);
            assert_eq!(result.omission, Some(Omission::MetadataLimit));
        }
        let snapshot = tab.image_fetch_debug_snapshot().unwrap();
        fail(&mut tab, &r, Error::Cancelled);
        assert_eq!(tab.image_fetch_debug_snapshot().unwrap(), snapshot);
        assert_eq!(tab.resources.flights(), 0);
    }
}

fn allocation_terminal_guards() {
    for (route, count, omission) in [
        (Route::Image, 3, None),
        (Route::Image, 2, Some(Omission::ConflictingProgress)),
        (Route::Css, 3, Some(Omission::ConflictingProgress)),
        (Route::Image, 3, Some(Omission::ConflictingResponse)),
    ] {
        let (mut tab, rx) = addressing_tab("<!doctype html><img src=item>");
        let r = take(&rx).pop().unwrap();
        start(&mut tab, &r);
        REFUSE_BODY.with(|flag| flag.set(true));
        chunk(&mut tab, &r, vec![1, 2]);
        tab.pending_render_work = Default::default();
        chunk(&mut tab, &r, vec![3]);
        let response = if omission == Some(Omission::ConflictingResponse) {
            reported_meta(&r, "https://example.test/conflicting")
        } else {
            meta(&r)
        };
        let body = BodyProgress::try_new(route, count).unwrap();
        forward(
            &mut tab,
            NetEvent::Error {
                request_id: r.request_id(),
                url: r.original_url().as_str().into(),
                error_kind: Error::Read,
                response: Some(response),
                body: Some(body),
                error: "PRIVATE".into(),
            },
        );
        let result = load(&tab, 0);
        assert_eq!(result.phase, Phase::Failed(Failure::Allocation));
        assert_eq!(result.selected.as_ref(), Some(&meta(&r)));
        assert_eq!(result.transport_error, Some(Error::Read));
        assert_eq!(result.observed, 2);
        assert_eq!(result.omission, omission);
        assert_eq!(result.progress, omission.is_none().then_some(body));
        assert!(tab.pending_render_work.is_empty());
        assert_eq!(tab.resources.flights(), 0);
        assert_eq!(tab.resources.charged_bytes(), 0);
        assert!(take(&rx).is_empty());
    }
}

fn metadata_terminal_guards() {
    let oversized = format!("https://example.test/{}", "a".repeat(METADATA / 2));
    for abort in [false, true] {
        let (mut tab, r) = fixture();
        let request_id = r.request_id();
        let response = reported_meta(&r, &oversized);
        forward(
            &mut tab,
            NetEvent::Start {
                request_id,
                response: response.clone(),
            },
        );
        chunk(&mut tab, &r, vec![1]);
        let snapshot = tab.image_fetch_debug_snapshot().unwrap();
        let terminal = |request_id, response| NetEvent::Error {
            request_id,
            url: r.original_url().as_str().into(),
            error_kind: Error::Read,
            response: Some(response),
            body: Some(BodyProgress::try_new(Route::Image, 1).unwrap()),
            error: "PRIVATE".into(),
        };
        forward(&mut tab, terminal(request_id - 1, response.clone()));
        assert_eq!(tab.resources.flights(), 1);
        assert_eq!(tab.image_fetch_debug_snapshot().unwrap(), snapshot);
        if abort {
            tab.on_core_event(CoreEvent::HtmlParseFinished {
                tab_id: tab.tab_id,
                request_id,
                result: Err(HtmlParseFailure::InputClosed),
                diagnostics: None,
                decode_report: None,
            })
            .unwrap();
        }
        tab.pending_render_work = Default::default();
        // A small replacement response contradicts the omitted Start.
        let first = if abort { response.clone() } else { meta(&r) };
        forward(&mut tab, terminal(request_id, first));
        assert_eq!(tab.resources.flights(), 0);
        forward(&mut tab, terminal(request_id, response));
        let result = load(&tab, 0);
        assert_eq!(result.phase, Phase::Failed(Failure::MetadataLimit));
        assert_eq!(result.omission, Some(Omission::MetadataLimit));
        assert_eq!(result.transport_error, (!abort).then_some(Error::Read));
        assert!(result.response().is_none() && result.progress.is_none());
        assert!(tab.pending_render_work.is_empty());
        if abort {
            assert_eq!(tab.image_fetch_debug_snapshot().unwrap(), snapshot);
        }
    }
}

#[test]
fn ak4_aggregate_limits() {
    read_error_after_local_failure();
    allocation_terminal_guards();
    metadata_terminal_guards();
    let markup = "<!doctype html><base id=b href='/dir/'><img src=a><img src=b><img src=c><img src=d><img id=q src=e><img id=late>";
    let (mut tab, rx) = addressing_tab(markup);
    let issued = take(&rx);
    assert_eq!(issued.len(), 4);
    assert_eq!(tab.resources.charged_bytes(), 4 * MAX_IMAGE_BYTES);
    let fifth = load(&tab, 4);
    assert_eq!(fifth.phase, Phase::Queued);
    let req = fifth.request.as_ref().unwrap().clone();
    assert_eq!(
        fifth.metadata,
        request_budget(
            req.original_url().as_str().len(),
            ADDRESS_URL.len(),
            false,
            true
        )
        .unwrap()
    );
    tab.activate_link("https://example.test/dir/page?q=1#later")
        .unwrap();
    tab.go_back().unwrap();
    tab.go_forward().unwrap();
    change(&mut tab, "b", &[("id", "b"), ("href", "/new/")]);
    change(&mut tab, "late", &[("id", "late"), ("src", "/dir/e")]);
    assert_eq!(
        tab.image_bindings.rows[5].operation,
        Err(Unissued::Rejected(Failure::Incompatible))
    );
    let late = element_id(tab.page.dom.as_deref().unwrap(), "late");
    assert!(crate::page::selected_image_source(&tab.page.image_sources, late, "/dir/e").is_none());
    for r in issued[1..].iter().rev() {
        fail(&mut tab, r, Error::Backend);
    }
    assert!(take(&rx).is_empty());
    fail(&mut tab, &issued[0], Error::Backend);
    let next = take(&rx);
    assert_eq!(next.len(), 1);
    let sent = &next[0];
    assert_eq!(sent.initiator_url().unwrap().as_str(), ADDRESS_URL);
    assert!(
        sent.requesting_origin()
            .unwrap()
            .is_same_origin(req.requesting_origin().unwrap())
    );
    assert_eq!(sent.request_id(), req.request_id());
    assert_eq!(sent.headers(), req.headers());
    assert_eq!(sent.redirect_policy(), req.redirect_policy());
    assert_eq!(sent.original_url().as_str(), "https://example.test/dir/e");
    fail(&mut tab, sent, Error::Backend);
    assert!(take(&rx).is_empty());
    let (mut tab, rx) = addressing_tab(markup);
    let issued = take(&rx);
    change(&mut tab, "q", &[("id", "q")]);
    fail(&mut tab, &issued[0], Error::Timeout);
    assert!(take(&rx).is_empty());

    // A reduced pool exercises the same full reservation and retained body
    // accounting without allocating four maximum-sized representations.
    for extra in [0, 1] {
        let (mut tab, rx) = addressing_tab("<!doctype html><img srcset='first 1x'><img id=second>");
        tab.resources.restrict_body_pool(MAX_IMAGE_BYTES + 3);
        change(
            &mut tab,
            "second",
            &[("id", "second"), ("srcset", "second 1x")],
        );
        let first = take(&rx);
        assert_eq!(first.len(), 1);
        assert_eq!(load(&tab, 1).phase, Phase::Queued);
        deliver(&mut tab, first[0].clone(), 200, vec![42; 3 + extra]);
        assert_eq!(take(&rx).len(), 1 - extra);
        assert_eq!(load(&tab, 0).bytes().unwrap().len(), 3 + extra);
        if extra == 0 {
            assert_eq!(load(&tab, 1).phase, Phase::AwaitingStart);
            assert_eq!(tab.resources.charged_bytes(), MAX_IMAGE_BYTES + 3);
        } else {
            assert_eq!(load(&tab, 1).phase, Phase::Failed(Failure::BodyPool));
            assert_eq!(tab.resources.charged_bytes(), 4);
        }
    }

    replace_full_queue();
    let many = (0..=OPERATIONS)
        .map(|i| format!("<img src='{i}'>"))
        .collect::<String>();
    let (tab, rx) = addressing_tab(&format!("<!doctype html>{many}"));
    assert_eq!(take(&rx).len(), 4);
    assert_eq!(load(&tab, 127).phase, Phase::Queued);
    assert_eq!(
        tab.image_bindings.rows[128].operation,
        Err(Unissued::Rejected(Failure::OperationLimit))
    );
    let prefix = "https://example.test/";
    let exact = format!("{prefix}{}", "a".repeat(URL_LIMIT - prefix.len()));
    let (tab, rx) = addressing_tab(&format!(
        "<!doctype html><img src='{exact}'><img src='{exact}'><img src='{exact}b'>"
    ));
    assert_eq!(take(&rx).len(), 1);
    assert_eq!(
        tab.image_bindings.rows[2].operation,
        Err(Unissued::Rejected(Failure::AddressLimit))
    );
    for extra in [0, 1] {
        let page = format!(
            "{prefix}{}",
            "p".repeat(CONTEXT_LIMIT + extra - prefix.len())
        );
        let (tab, rx) = addressing_tab_with_url(
            "<!doctype html><base href='https://example.test/'><img src=x>",
            &page,
        );
        assert_eq!(take(&rx).len(), 1 - extra);
        if extra == 1 {
            assert_eq!(
                tab.image_bindings.rows[0].operation,
                Err(Unissued::Rejected(Failure::AddressLimit))
            );
        }
    }
    let (mut tab, r) = fixture();
    start(&mut tab, &r);
    chunk(&mut tab, &r, vec![1]);
    REFUSE_BODY.with(|flag| flag.set(true));
    chunk(&mut tab, &r, vec![2; 128]);
    assert_eq!(load(&tab, 0).phase, Phase::Failed(Failure::Allocation));
    assert_eq!(load(&tab, 0).partial.capacity(), 0);
    assert_eq!(tab.resources.charged_bytes(), 0);
    assert_eq!(tab.resources.flights(), 1);
    fail(&mut tab, &r, Error::Cancelled);
    assert_eq!(tab.resources.flights(), 0);
    assert_eq!(load(&tab, 0).phase, Phase::Failed(Failure::Allocation));
    assert_eq!(load(&tab, 0).transport_error, Some(Error::Cancelled));
    assert!(load(&tab, 0).progress.is_none());

    // Probe real response retention with an oversized reported URL.
    let (mut tab, r) = fixture();
    single(
        &mut tab,
        r,
        reply(
            &format!("https://example.test/{}", "a".repeat(METADATA / 2)),
            200,
            &[],
            vec![9],
        ),
    );
    assert_eq!(load(&tab, 0).phase, Phase::Failed(Failure::MetadataLimit));
    assert_eq!(load(&tab, 0).omission, Some(Omission::MetadataLimit));
    assert!(load(&tab, 0).response().is_none());
    assert_eq!(load(&tab, 0).progress.unwrap().delivered_bytes(), 1);
    assert!(load(&tab, 0).transport_error.is_none());
    assert!(request_budget(usize::MAX, 0, true, true).is_none());
    assert_eq!(metadata_total(METADATA - 1, 1), Some(METADATA));
    assert_eq!(metadata_total(METADATA, 1), None);
    assert!(body_available(BODY_POOL - MAX_IMAGE_BYTES, BODY_POOL));
    assert!(!body_available(BODY_POOL - MAX_IMAGE_BYTES + 1, BODY_POOL));
    assert!(!body_available(usize::MAX, BODY_POOL));
    queued_recovery(markup);
    publication_boundaries();
    bindings::REFUSE_STAGING.with(|flag| flag.set(true));
    let (tab, rx) = addressing_tab(markup);
    bindings::REFUSE_STAGING.with(|flag| flag.set(false));
    assert_eq!(
        tab.image_bindings.failure,
        Some(bindings::InventoryError::Allocation)
    );
    assert!(take(&rx).is_empty() && tab.page.dom.is_some());
}

#[test]
fn ak4_attachment_lifetime() {
    let (mut tab, rx) = addressing_tab(
        "<!doctype html><base id=b href='/old/'><body id=p><img id=a src=old><img id=f src='http://['>",
    );
    let first = take(&rx).pop().unwrap();
    let owner = element_id(tab.page.dom.as_deref().unwrap(), "a");
    let parent = element_id(tab.page.dom.as_deref().unwrap(), "p");
    let failed = tab.image_bindings.rows[1].operation;
    assert!(matches!(failed, Err(Unissued::Address(_))));
    change(&mut tab, "b", &[("id", "b"), ("href", "/new/")]);
    publish_addressing_patches(
        &mut tab,
        vec![DomPatch::AppendChild {
            parent: PatchKey::from_id(parent),
            child: PatchKey::from_id(owner),
        }],
    )
    .unwrap();
    assert_eq!(tab.image_bindings.rows[0].operation, failed);
    assert_eq!(
        load(&tab, 1).request.as_ref().unwrap().original_url(),
        first.original_url()
    );
    assert!(take(&rx).is_empty());
    change(&mut tab, "a", &[("id", "a"), ("src", "changed")]);
    assert_eq!(
        take(&rx)[0].original_url().as_str(),
        "https://example.test/new/changed"
    );
    publish_addressing_patches(
        &mut tab,
        vec![DomPatch::RemoveNode {
            key: PatchKey::from_id(owner),
        }],
    )
    .unwrap();
    assert!(!tab.page.image_sources.contains_key(&owner));
    let key = PatchKey(7000);
    publish_addressing_patches(
        &mut tab,
        vec![
            DomPatch::CreateElement {
                key,
                name: html::internal::html_name("img"),
                attributes: vec![html::internal::unqualified_attribute("src", "old")],
            },
            DomPatch::AppendChild {
                parent: PatchKey::from_id(parent),
                child: key,
            },
        ],
    )
    .unwrap();
    assert_eq!(
        take(&rx)[0].original_url().as_str(),
        "https://example.test/new/old"
    );
    let epoch = tab.image_bindings.epoch;
    let replacement =
        html::parse_document("<!doctype html><img src='/old/old'>", Default::default()).unwrap();
    publish_addressing_patches(
        &mut tab,
        std::iter::once(DomPatch::Clear)
            .chain(
                replacement
                    .patches
                    .into_iter()
                    .filter(|p| !matches!(p, DomPatch::Clear)),
            )
            .collect(),
    )
    .unwrap();
    assert!(tab.image_bindings.epoch > epoch);
    assert!(tab.image_bindings.rows[0].operation.is_err());
    assert!(take(&rx).is_empty());
}

#[test]
fn ak4_shared_and_fragmented() {
    let (mut tab, rx) = addressing_tab(
        "<!doctype html><img id=a srcset='s#x 2x'><img srcset='s#x 1x'><img srcset='s#y 1x'><img id=late>",
    );
    let requests = take(&rx);
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0].transport_target(),
        requests[1].transport_target()
    );
    let rows = &tab.image_bindings.rows;
    assert_eq!(rows[0].operation, rows[1].operation);
    assert_ne!(rows[0].density, rows[1].density);
    assert_ne!(rows[0].operation, rows[2].operation);
    tab.activate_link("#later").unwrap();
    change(&mut tab, "late", &[("id", "late"), ("src", "s#x")]);
    assert_eq!(
        tab.image_bindings.rows[3].operation,
        Err(Unissued::Rejected(Failure::Incompatible))
    );
    change(&mut tab, "a", &[("id", "a")]);
    deliver(&mut tab, requests[0].clone(), 200, vec![1, 2]);
    assert_eq!(load(&tab, 1).bytes().unwrap(), [1, 2]);
    assert!(matches!(
        tab.resources
            .image_state_by_url(requests[0].original_url().as_str()),
        ImageState::Missing
    ));
    assert!(take(&rx).is_empty());
}

#[test]
fn ak4_delivery_and_reissue() {
    for missing in [true, false] {
        let (mut tab, _rx) = addressing_tab("<!doctype html><img id=a>");
        tab.cmd_tx = if missing {
            None
        } else {
            Some(mpsc::channel().0)
        };
        change(&mut tab, "a", &[("id", "a"), ("src", "item")]);
        assert_eq!(
            load(&tab, 0).phase,
            Phase::Failed(if missing {
                Failure::NoSender
            } else {
                Failure::Disconnected
            })
        );
        assert_eq!(tab.resources.flights(), 0);
    }
    let (mut tab, rx) = addressing_tab("<!doctype html><img id=a src=item>");
    let r = take(&rx).pop().unwrap();
    start(&mut tab, &r);
    chunk(&mut tab, &r, vec![1]);
    change(&mut tab, "a", &[("id", "a")]);
    assert_eq!(tab.resources.charged_bytes(), 0);
    change(&mut tab, "a", &[("id", "a"), ("src", "item")]);
    assert_eq!(
        tab.image_bindings.rows[0].operation,
        Err(Unissued::Rejected(Failure::Retired))
    );
    assert!(take(&rx).is_empty());
    tab.navigate_to_new(ADDRESS_URL.split('#').next().unwrap().into())
        .unwrap();
    let new_id = admit_pending(&mut tab);
    rx.try_iter().for_each(drop);
    let output = html::parse_document("<!doctype html><img src=item>", Default::default()).unwrap();
    tab.on_core_event(CoreEvent::DomPatchUpdate {
        tab_id: 1,
        request_id: new_id,
        publication: no_quirks_patch_publication_from_output(output),
    })
    .unwrap();
    let next = take(&rx);
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].original_url(), r.original_url());
    fail(&mut tab, &r, Error::Cancelled);
    assert_eq!(load(&tab, 0).phase, Phase::AwaitingStart);
    assert_eq!(tab.resources.flights(), 1);
}

#[test]
fn ak4_protocol_guards() {
    conflicting_rejected_progress();
    let (mut tab, r) = fixture();
    let id = r.request_id();
    for (tab_id, request_id, kind, stylesheet_slot_id) in [
        (2, id, Route::Image, None),
        (1, id - 1, Route::Image, None),
        (1, id, Route::Image, Some(StylesheetSlotId(2))),
        (1, id, Route::Css, None),
    ] {
        tab.on_core_event(CoreEvent::NetworkStart {
            tab_id,
            request_id,
            kind,
            stylesheet_slot_id,
            response: meta(&r),
        })
        .unwrap();
    }
    let original = r.original_url();
    let bad = |address: &ResourceAddress, key: &str| {
        NetworkResponseInfo::http(
            address,
            key.to_owned(),
            Some(original.as_str().into()),
            HttpStatus::try_from(200).unwrap(),
            HttpHeaders::new(),
        )
        .unwrap()
    };
    forward(
        &mut tab,
        NetEvent::Start {
            request_id: id,
            response: bad(r.address(), "https://wrong.test/"),
        },
    );
    assert_eq!(load(&tab, 0).phase, Phase::AwaitingStart);
    start(&mut tab, &r);
    forward(
        &mut tab,
        NetEvent::Start {
            request_id: id,
            response: bad(
                &ResourceAddress::new(original.clone(), Purpose::Document),
                original.as_str(),
            ),
        },
    );
    assert_eq!(load(&tab, 0).phase, Phase::Receiving);
    chunk(&mut tab, &r, vec![1]);
    forward(
        &mut tab,
        NetEvent::Done {
            request_id: id,
            response: meta(&r),
            body: BodyProgress::try_new(Route::Image, 0).unwrap(),
        },
    );
    assert_eq!(load(&tab, 0).omission, Some(Omission::ConflictingProgress));
    fail(&mut tab, &r, Error::Cancelled);
    assert_eq!(load(&tab, 0).phase, Phase::Failed(Failure::Completion));
    assert_eq!(tab.resources.flights(), 0);
    for address in [
        ResourceAddress::new(original.clone(), Purpose::Document),
        ResourceAddress::new(url("https://wrong.test/"), Purpose::Image),
    ] {
        let (mut tab, _) = fixture();
        forward(
            &mut tab,
            NetEvent::Start {
                request_id: id,
                response: bad(&address, original.as_str()),
            },
        );
        assert_eq!(load(&tab, 0).phase, Phase::Failed(Failure::Identity));
    }
    let (mut tab, r) = fixture();
    chunk(&mut tab, &r, vec![2]);
    assert_eq!(load(&tab, 0).phase, Phase::Failed(Failure::BeforeStart));
    let (mut tab, r) = fixture();
    start(&mut tab, &r);
    forward(
        &mut tab,
        NetEvent::Error {
            request_id: id,
            url: original.as_str().into(),
            error_kind: Error::Read,
            response: Some(bad(
                &ResourceAddress::new(original.clone(), Purpose::Document),
                original.as_str(),
            )),
            body: Some(BodyProgress::try_new(Route::Css, 0).unwrap()),
            error: "PRIVATE".into(),
        },
    );
    assert_eq!(load(&tab, 0).selected.as_ref(), Some(&meta(&r)));
    assert_eq!(load(&tab, 0).omission, Some(Omission::ConflictingResponse));
    assert!(load(&tab, 0).progress.is_none());
}

fn rejected_start(
    tab: &mut Tab,
    r: &FetchRequest,
    code: u16,
    reason: Failure,
) -> NetworkResponseInfo {
    let target = r.original_url().as_str();
    let reported = if reason == Failure::Provenance {
        "http://["
    } else {
        target
    };
    let response = NetworkResponseInfo::http(
        r.address(),
        target.into(),
        Some(reported.into()),
        HttpStatus::try_from(code).unwrap(),
        HttpHeaders::new(),
    )
    .unwrap();
    forward(
        tab,
        NetEvent::Start {
            request_id: r.request_id(),
            response: response.clone(),
        },
    );
    response
}

fn conflicting_rejected_progress() {
    // Even matching counts are invalid if a null-body response emitted data.
    for (code, reason, sent, claimed) in [
        (206, Failure::Partial, 0, 1),
        (206, Failure::Partial, 1, 0),
        (204, Failure::NullBody, 0, 1),
        (205, Failure::NullBody, 1, 1),
        (304, Failure::NullBody, 1, 0),
        (200, Failure::Provenance, 1, 2),
    ] {
        for error in [false, true] {
            let (mut tab, rx) = addressing_tab("<!doctype html><img src=item>");
            let r = take(&rx).pop().unwrap();
            let request_id = r.request_id();
            let response = rejected_start(&mut tab, &r, code, reason);
            assert_eq!(load(&tab, 0).phase, Phase::Failed(reason));
            tab.pending_render_work = Default::default();
            if sent != 0 {
                chunk(&mut tab, &r, vec![7; sent]);
            }
            let body = BodyProgress::try_new(Route::Image, claimed).unwrap();
            let event = if error {
                NetEvent::Error {
                    request_id,
                    url: r.original_url().as_str().into(),
                    error_kind: Error::Read,
                    response: Some(response.clone()),
                    body: Some(body),
                    error: "PRIVATE".into(),
                }
            } else {
                NetEvent::Done {
                    request_id,
                    response: response.clone(),
                    body,
                }
            };
            forward(&mut tab, event);
            assert_eq!(tab.resources.flights(), 0);
            fail(&mut tab, &r, Error::Cancelled);
            let result = load(&tab, 0);
            assert_eq!(result.phase, Phase::Failed(reason));
            assert_eq!(result.selected.as_ref(), Some(&response));
            assert_eq!(result.transport_error, error.then_some(Error::Read));
            assert_eq!(result.omission, Some(Omission::ConflictingProgress));
            assert!(result.progress.is_none() && result.bytes().is_none());
            assert_eq!(result.observed, 0);
            let id = tab.image_bindings.rows[0].operation.unwrap();
            assert_eq!(tab.resources.attempts(id), 0);
            assert_eq!(tab.resources.charged_bytes(), 0);
            assert!(tab.pending_render_work.is_empty());
            assert!(take(&rx).is_empty());
        }
    }
}

fn rejected_preview_terminals() {
    let cases = [
        (206, Failure::Partial),
        (204, Failure::NullBody),
        (200, Failure::Provenance),
        (200, Failure::Allocation),
    ];
    for (abort, cancel) in [(true, false), (true, true), (false, false), (false, true)] {
        let markup = "<!doctype html><img src=a><img src=b><img src=c><img src=d>";
        let (mut tab, rx) = addressing_tab(markup);
        let issued = take(&rx);
        assert_eq!(issued.len(), cases.len());
        let generation = issued[0].request_id();
        let mut responses = Vec::new();
        for (i, &(code, reason)) in cases.iter().enumerate() {
            let r = &issued[i];
            let response = rejected_start(&mut tab, r, code, reason);
            if reason == Failure::Allocation {
                REFUSE_BODY.with(|flag| flag.set(true));
            }
            if matches!(reason, Failure::Partial | Failure::Allocation) {
                chunk(&mut tab, r, vec![7]);
            }
            assert_eq!(load(&tab, i).phase, Phase::Failed(reason));
            responses.push(response);
        }
        let snapshot = tab.image_fetch_debug_snapshot().unwrap();
        assert_eq!(tab.resources.flights(), cases.len());
        if abort {
            tab.on_core_event(CoreEvent::HtmlParseFinished {
                diagnostics: None,
                decode_report: None,
                tab_id: 1,
                request_id: generation,
                result: Err(HtmlParseFailure::InputClosed),
            })
            .unwrap();
            assert!(
                matches!(rx.try_recv(), Ok(CoreCommand::CancelRequest { tab_id: 1, request_id }) if request_id == generation)
            );
            assert_eq!(tab.image_fetch_debug_snapshot().unwrap(), snapshot);
        }
        // Clear earlier invalidations so coalescing cannot hide a new one.
        tab.pending_render_work = Default::default();
        for (retired, i) in [2, 0, 3, 1].into_iter().enumerate() {
            let delivered = usize::from(i == 0 || i == 3);
            let body = BodyProgress::try_new(Route::Image, delivered).unwrap();
            let event = if cancel {
                NetEvent::Error {
                    request_id: generation,
                    url: issued[i].original_url().as_str().into(),
                    error_kind: Error::Cancelled,
                    response: Some(responses[i].clone()),
                    body: Some(body),
                    error: "cancelled".into(),
                }
            } else {
                NetEvent::Done {
                    request_id: generation,
                    response: responses[i].clone(),
                    body,
                }
            };
            forward(&mut tab, event);
            assert_eq!(tab.resources.flights(), cases.len() - retired - 1);
            fail(&mut tab, &issued[i], Error::Backend);
            assert_eq!(tab.resources.flights(), cases.len() - retired - 1);
            let result = load(&tab, i);
            assert_eq!(result.phase, Phase::Failed(cases[i].1));
            assert_eq!(result.selected.as_ref(), Some(&responses[i]));
            assert_eq!(result.progress, (!abort).then_some(body));
            assert_eq!(
                result.transport_error,
                (!abort && cancel).then_some(Error::Cancelled)
            );
            assert!(result.omission.is_none());
            if abort {
                assert_eq!(tab.image_fetch_debug_snapshot().unwrap(), snapshot);
            }
            assert!(tab.pending_render_work.is_empty());
            assert!(take(&rx).is_empty());
        }
    }
}

#[test]
fn ak4_retirement_and_stale_events() {
    rejected_preview_terminals();
    for receiving in [false, true] {
        let (mut tab, r) = fixture();
        if receiving {
            start(&mut tab, &r);
            chunk(&mut tab, &r, vec![4]);
        }
        fail(&mut tab, &r, Error::Cancelled);
        assert_eq!(load(&tab, 0).phase, Phase::Cancelled);
        assert_eq!(tab.resources.charged_bytes(), 0);
        assert_eq!(load(&tab, 0).partial.capacity(), 0);
    }
    let (mut tab, rx) = addressing_tab(concat!(
        "<!doctype html><base href='https://example.test/dir/page?q=1#frozen'>",
        "<img srcset='done 1x'><img src=a><img id=owner src=b><img src=c><img src=d><img src=e>"
    ));
    let mut issued = take(&rx);
    assert_eq!(issued.len(), 4);
    deliver(&mut tab, issued[0].clone(), 200, vec![7]);
    issued.extend(take(&rx));
    assert_eq!(issued.len(), 5);
    start(&mut tab, &issued[1]);
    chunk(&mut tab, &issued[1], vec![8, 9]);
    assert!(load(&tab, 1).partial.capacity() >= 2);
    assert_eq!(load(&tab, 5).phase, Phase::Queued);
    let stamp = (tab.dom_handle, tab.dom_version);
    let base = tab.page.active_base_url().unwrap().clone();
    let owner = element_id(tab.page.dom.as_deref().unwrap(), "owner");
    let binding =
        |t: &Tab| crate::page::selected_image_source(&t.page.image_sources, owner, "b").unwrap();
    let frozen = binding(&tab);
    let generation = issued[0].request_id();
    tab.on_core_event(CoreEvent::HtmlParseFinished {
        diagnostics: None,
        decode_report: None,
        tab_id: 1,
        request_id: generation,
        result: Err(HtmlParseFailure::InputClosed),
    })
    .unwrap();
    assert!(
        matches!(rx.try_recv(), Ok(CoreCommand::CancelRequest { tab_id: 1, request_id }) if request_id == generation)
    );
    assert!(rx.try_recv().is_err());
    assert_eq!(tab.resources.flights(), 4);
    for index in 1..6 {
        assert_eq!(
            load(&tab, index).phase,
            Phase::Failed(Failure::DocumentAborted)
        );
        assert_eq!(load(&tab, index).partial.capacity(), 0);
    }
    assert_eq!(load(&tab, 1).observed, 2);
    assert!(load(&tab, 1).selected.is_some());
    assert_eq!(tab.resources.charged_bytes(), 1);
    let frozen_result = tab.image_fetch_debug_snapshot().unwrap();
    let pending_work = tab.pending_render_work.clone();
    for (i, r) in issued[1..].iter().enumerate() {
        start(&mut tab, r);
        chunk(&mut tab, r, vec![8]);
        if i % 2 == 0 {
            fail(&mut tab, r, Error::Cancelled)
        } else {
            forward(
                &mut tab,
                NetEvent::Done {
                    request_id: generation,
                    response: meta(r),
                    body: BodyProgress::try_new(Route::Image, 1).unwrap(),
                },
            );
        }
        fail(&mut tab, r, Error::Backend);
        assert_eq!(tab.resources.flights(), 3 - i);
    }
    assert_eq!(tab.pending_render_work, pending_work);
    tab.activate_link("#after").unwrap();
    tab.go_back().unwrap();
    tab.go_forward().unwrap();
    assert_eq!(tab.page.document_url().unwrap().fragment(), Some("after"));
    assert_eq!(tab.plan_image_fetches().unwrap().unwrap().jobs().len(), 6);
    assert_eq!(stamp, (tab.dom_handle, tab.dom_version));
    assert_eq!(tab.page.active_base_url(), Some(&base));
    assert_eq!(binding(&tab), frozen);
    assert_eq!(tab.image_fetch_debug_snapshot().unwrap(), frozen_result);
    assert_eq!(load(&tab, 0).bytes().unwrap(), [7]);
    assert!(rx.try_recv().is_err());
    tab.navigate_to_new("https://example.test/other".into())
        .unwrap();
    assert_eq!(binding(&tab), frozen);
    admit_pending(&mut tab);
    assert!(tab.image_bindings.rows.is_empty());
    assert_eq!(tab.resources.charged_bytes(), 0);
    let (mut tab, r) = fixture();
    start(&mut tab, &r);
    chunk(&mut tab, &r, vec![1]);
    tab.retire_and_cancel_requests();
    assert!(tab.image_bindings.rows.is_empty());
    assert_eq!(tab.resources.charged_bytes(), 0);
    fail(&mut tab, &r, Error::Cancelled);
    assert_eq!(tab.resources.flights(), 0);
}

fn finish_document(tab: &mut Tab) {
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
    assert_eq!(
        tab.static_input_settlement().unwrap(),
        super::super::load_observation::StaticInputSettlement::SettledInputsOnly
    );
}

pub(super) fn finish_and_render(tab: &mut Tab) {
    finish_document(tab);
    let ctx = egui::Context::default();
    render_accepted_frame(tab, &ctx);
    #[cfg(feature = "conformance-observation")]
    assert_observed_assembly(tab, &ctx);
}

fn frame_input() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(640., 480.),
        )),
        ..Default::default()
    }
}

fn render_accepted_frame(tab: &mut Tab, ctx: &egui::Context) {
    ctx.begin_pass(frame_input());
    assert_eq!(
        tab.ui_content(ctx).unwrap(),
        super::super::PageFrameStatus::Rendered
    );
    assert!(!ctx.end_pass().platform_output.requested_discard());
    assert!(
        tab.page.retained_layout_artifact().is_some()
            && tab.page.retained_paint_artifact().is_some()
    );
}

#[cfg(feature = "conformance-observation")]
fn assert_observed_assembly(tab: &mut Tab, ctx: &egui::Context) {
    assert!(
        tab.render_observed_frame(ctx, frame_input())
            .unwrap()
            .assembly()
            .is_ok()
    );
}

#[test]
fn ak4_failure_keeps_assembly() {
    let (mut tab, rx) = addressing_tab(
        "<!doctype html><p style='color:red'>frame</p><img srcset='bad 1x'><img srcset='ok 1x'><img srcset='pending 1x'>",
    );
    let requests = take(&rx);
    assert_eq!(requests.len(), 3);
    let mut network = FakeNetworkBuilder::new();
    network
        .register_network_error(
            requests[0].original_url(),
            RequestMethod::Get,
            Error::DnsFailure,
        )
        .unwrap();
    assert_eq!(acquire(&mut tab, requests[0].clone(), network).len(), 1);
    deliver(&mut tab, requests[1].clone(), 200, vec![1, 0, 2]);
    finish_and_render(&mut tab);
    assert_eq!(
        load(&tab, 0).phase,
        Phase::Failed(Failure::Network(Error::DnsFailure))
    );
    assert_eq!(load(&tab, 1).bytes().unwrap(), [1, 0, 2]);
    assert_eq!(load(&tab, 2).phase, Phase::AwaitingStart);
    assert!(rx.try_iter().all(|c| !matches!(
        c,
        CoreCommand::CancelRequest { .. } | CoreCommand::FetchStream { .. }
    )));
}

enum WorkerWake {
    Immediate(ThreadId, mpsc::Sender<()>),
    Delayed,
    Resumed,
}

struct WakeRecorder {
    ui: ThreadId,
    events: mpsc::Sender<WorkerWake>,
}

const WAKE_TIMEOUT: Duration = Duration::from_secs(10);

impl app_api::Repaint for WakeRecorder {
    fn request_now(&self) {
        let caller = thread::current().id();
        if caller == self.ui {
            return;
        }
        // Hold the worker inside the callback through the frame. A wake sent
        // before publication must not race the UI and accidentally pass.
        let (resume, wait) = mpsc::channel();
        let wake = WorkerWake::Immediate(caller, resume);
        if self.events.send(wake).is_ok() && wait.recv_timeout(WAKE_TIMEOUT).is_ok() {
            let _ = self.events.send(WorkerWake::Resumed);
        }
    }

    fn request_after(&self, _: Duration) {
        if thread::current().id() != self.ui {
            let _ = self.events.send(WorkerWake::Delayed);
        }
    }
}

fn publish_initial_image(tab: &mut Tab, commands: &mpsc::Receiver<CoreCommand>) -> FetchRequest {
    let markup = "<!doctype html><img id=a src=old>";
    let request_id = admit_document(tab, ADDRESS_URL);
    tab.on_core_event(CoreEvent::NetworkChunk {
        tab_id: tab.tab_id,
        request_id,
        stylesheet_slot_id: None,
        kind: Route::Html,
        url: ADDRESS_URL.into(),
        bytes: markup.as_bytes().to_vec(),
    })
    .unwrap();
    let CoreCommand::ParseHtmlChunk {
        tab_id: 1,
        request_id: parser,
        bytes,
    } = commands.try_recv().unwrap()
    else {
        panic!("expected HTML input");
    };
    assert_eq!(parser, request_id);
    assert_eq!(bytes, markup.as_bytes());
    let output = html::parse_document(markup, html::HtmlParseOptions::default()).unwrap();
    tab.on_core_event(CoreEvent::DomPatchUpdate {
        tab_id: tab.tab_id,
        request_id,
        publication: no_quirks_patch_publication_from_output(output),
    })
    .unwrap();
    let mut requests = take(commands);
    assert_eq!(requests.len(), 1);
    requests.pop().unwrap()
}

fn initial_tab_decoder_wake(png: &[u8]) {
    let mut shell = ShellApp::new();
    let (events, wakes) = mpsc::channel();
    shell.set_repaint_handle(Arc::new(WakeRecorder {
        ui: thread::current().id(),
        events,
    }));
    let (tx, commands) = mpsc::channel();
    shell.set_bus_sender(tx);
    let tab = shell.active_tab_for_test();
    assert_eq!(BODY_POOL, 96 * 1024 * 1024);
    tab.resources.restrict_body_pool(MAX_IMAGE_BYTES);
    let first = publish_initial_image(tab, &commands);
    let generation = first.request_id();
    let old_url = first.original_url().as_str().to_owned();
    let old = tab.image_bindings.rows[0].operation.unwrap();
    let (ready, decoded) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    tab.resources.gate_first_decode(old, ready, gate);
    deliver(tab, first, 200, png.to_vec());
    let worker = decoded.recv_timeout(WAKE_TIMEOUT).unwrap();
    assert_eq!(load(tab, 0).phase, Phase::Acquired);
    assert_eq!(load(tab, 0).bytes().unwrap(), png);
    assert_eq!(tab.resources.attempts(old), 1);
    let state = tab.resources.image_state(old);
    assert!(matches!(state, ImageState::Decoding { .. }));

    // Replace the only owner in the same publication that queues the new
    // winner. Only the retired decoder lease now prevents a full reservation.
    change(tab, "a", &[("id", "a"), ("srcset", "next#queued 1x")]);
    let next = tab.image_bindings.rows[0].operation.unwrap();
    assert_ne!(old, next);
    assert_eq!(
        tab.resources.load(old).unwrap().phase,
        Phase::Failed(Failure::Retired)
    );
    let blocked = |tab: &Tab| {
        assert_eq!(tab.resources.flights(), 0);
        let charged = tab.resources.charged_bytes();
        assert_eq!(charged, png.len());
        assert!(!body_available(charged, MAX_IMAGE_BYTES));
        assert_eq!(load(tab, 0).phase, Phase::Queued);
        assert!(commands.try_recv().is_err());
    };
    blocked(tab);
    let frozen = load(tab, 0).request.as_ref().unwrap().clone();
    assert_eq!(
        frozen.original_url().as_str(),
        "https://example.test/dir/next#queued"
    );
    assert_eq!(frozen.initiator_url().unwrap().as_str(), ADDRESS_URL);
    assert_eq!(frozen.request_id(), generation);
    finish_document(tab);
    assert!(matches!(
        commands.try_recv().unwrap(),
        CoreCommand::ParseHtmlDone { tab_id: 1, request_id } if request_id == generation
    ));

    let ctx = egui::Context::default();
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800., 600.),
        )),
        ..Default::default()
    };
    let setup = ctx.run(input(), |ctx| shell.ui(ctx));
    assert!(!setup.platform_output.requested_discard());
    let tab = shell.active_tab_for_test();
    assert!(tab.pending_render_work.is_empty());
    assert!(tab.last_render_trace.is_some());
    blocked(tab);
    assert!(wakes.try_recv().is_err());

    release.send(()).unwrap();
    let wake = wakes.recv_timeout(WAKE_TIMEOUT).expect("decoder repaint");
    let WorkerWake::Immediate(caller, resume) = wake else {
        panic!("expected immediate decoder repaint");
    };
    assert_eq!(caller, worker);
    blocked(tab);
    ctx.begin_pass(input());
    shell.ui(&ctx);
    assert!(!ctx.end_pass().platform_output.requested_discard());
    resume.send(()).unwrap();
    let reply = wakes.recv_timeout(WAKE_TIMEOUT).unwrap();
    assert!(matches!(reply, WorkerWake::Resumed));

    let tab = shell.active_tab_for_test();
    let trace = tab.last_render_trace.as_ref().unwrap();
    assert!(
        !trace
            .triggered_entry_points
            .contains(&RenderInvalidationEntryPoint::ResourceStateChanged)
    );
    assert!(tab.pending_render_work.is_empty());
    assert!(matches!(
        tab.resources.image_state(old),
        ImageState::Missing
    ));
    assert_eq!(tab.resources.image_intrinsic_size_px(&old_url), None);
    assert_eq!(load(tab, 0).phase, Phase::AwaitingStart);
    assert_eq!(tab.resources.flights(), 1);
    assert_eq!(tab.resources.charged_bytes(), MAX_IMAGE_BYTES);
    let mut issued = take(&commands);
    assert_eq!(issued.len(), 1);
    let sent = issued.pop().unwrap();
    assert_eq!(sent.request_id(), generation);
    assert_eq!(sent.original_url(), frozen.original_url());
    assert_eq!(sent.initiator_url(), frozen.initiator_url());
    assert!(
        sent.requesting_origin()
            .unwrap()
            .is_same_origin(frozen.requesting_origin().unwrap())
    );
    assert_eq!(sent.headers(), frozen.headers());
    assert_eq!(sent.redirect_policy(), frozen.redirect_policy());
    assert_eq!(tab.resources.attempts(next), 0);
    deliver(tab, sent, 200, vec![1, 2, 3]);
    assert_eq!(load(tab, 0).phase, Phase::Acquired);
    assert_eq!(load(tab, 0).bytes().unwrap(), [1, 2, 3]);
    assert_eq!(tab.resources.attempts(next), 1);
    assert_eq!(tab.resources.flights(), 0);
    assert_eq!(tab.resources.charged_bytes(), 3);
    assert!(take(&commands).is_empty());

    let wake = wakes
        .recv_timeout(WAKE_TIMEOUT)
        .expect("replacement decoder repaint");
    let WorkerWake::Immediate(caller, resume) = wake else {
        panic!("expected immediate replacement decoder repaint");
    };
    assert_eq!(caller, worker);
    tab.retire_and_cancel_requests();
    assert_eq!(tab.resources.charged_bytes(), 3);
    resume.send(()).unwrap();
    assert!(matches!(
        wakes.recv_timeout(WAKE_TIMEOUT).unwrap(),
        WorkerWake::Resumed
    ));
    assert!(!tab.resources.pump(&ctx));
    assert_eq!(tab.resources.charged_bytes(), 0);
}

#[test]
fn ak4_decoder_independence() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(1, 1)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png = png.into_inner();
    initial_tab_decoder_wake(&png);
    let ctx = egui::Context::default();
    let detach = |tab: &mut Tab| change(tab, "a", &[("id", "a")]);
    let rejoin = |tab: &mut Tab| change(tab, "a", &[("id", "a"), ("src", "s")]);
    let markup = "<!doctype html><img srcset='s 1x'><img id=a src=s>";
    for (discards, status) in [(0, 200), (1, 404), (2, 500)] {
        let (mut tab, rx) = addressing_tab(markup);
        let requests = take(&rx);
        assert_eq!(requests.len(), 1);
        let id = tab.image_bindings.rows[0].operation.unwrap();
        deliver(&mut tab, requests[0].clone(), status, png.clone());
        let sealed = load(&tab, 0).bytes().unwrap().as_ptr();
        assert_eq!(tab.resources.charged_bytes(), png.len());
        detach(&mut tab);
        tab.resources.hold_completion(false, false);
        if discards > 0 {
            assert!(!tab.resources.pump(&ctx));
            assert!(matches!(tab.resources.image_state(id), ImageState::Missing));
        }
        rejoin(&mut tab);
        assert_eq!(tab.image_bindings.rows[1].operation, Ok(id));
        if discards > 0 {
            tab.resources.hold_completion(false, true);
        }
        if discards == 2 {
            detach(&mut tab);
            assert!(!tab.resources.pump(&ctx));
            rejoin(&mut tab);
            assert!(matches!(
                tab.resources.image_state(id),
                ImageState::Error { .. }
            ));
        } else {
            assert!(tab.resources.pump(&ctx));
            assert!(matches!(
                tab.resources.image_state(id),
                ImageState::Ready(_)
            ));
            detach(&mut tab);
            assert!(matches!(tab.resources.image_state(id), ImageState::Missing));
            rejoin(&mut tab);
            assert!(matches!(
                tab.resources.image_state(id),
                ImageState::Ready(_)
            ));
        }
        assert!(!tab.resources.pump(&ctx));
        assert_eq!(
            tab.resources.attempts(id),
            if discards == 0 { 1 } else { 2 }
        );
        assert_eq!(load(&tab, 0).bytes().unwrap().as_ptr(), sealed);
        assert_eq!(tab.resources.charged_bytes(), png.len());
        assert!(take(&rx).is_empty());
    }
    for (status, invalid_size) in [(200, false), (404, false), (500, false), (200, true)] {
        let (mut tab, rx) = addressing_tab(markup);
        let id = tab.image_bindings.rows[0].operation.unwrap();
        let body = if invalid_size {
            png.clone()
        } else {
            vec![1, 2, 3]
        };
        deliver(&mut tab, take(&rx).pop().unwrap(), status, body.clone());
        detach(&mut tab);
        tab.resources.hold_completion(invalid_size, false);
        assert!(!tab.resources.pump(&ctx));
        rejoin(&mut tab);
        assert_eq!(load(&tab, 0).bytes().unwrap(), body);
        assert!(matches!(
            tab.resources.image_state(id),
            ImageState::Error { .. }
        ));
        assert_eq!(tab.resources.attempts(id), 1);
        assert!(take(&rx).is_empty());
    }
    let (mut tab, rx) = addressing_tab(markup);
    deliver(&mut tab, take(&rx).pop().unwrap(), 200, png.clone());
    tab.resources.hold_completion(false, false);
    tab.navigate_to_new("https://example.test/other".into())
        .unwrap();
    admit_pending(&mut tab);
    assert_eq!(tab.resources.charged_bytes(), png.len());
    assert!(!tab.resources.pump(&ctx));
    assert_eq!(tab.resources.charged_bytes(), 0);
}

#[test]
fn ak4_observation_and_redaction() {
    let mut results = Vec::new();
    for reverse in [false, true] {
        let (mut tab, rx) = addressing_tab(
            "<!doctype html><img srcset='PRIVATE-a 1x'><img srcset='PRIVATE-b 1x'><img src='https://PRIVATE:secret@example.test/'>",
        );
        let requests = take(&rx);
        assert_eq!(requests.len(), 2);
        for index in if reverse { [1, 0] } else { [0, 1] } {
            if index == 0 {
                single(
                    &mut tab,
                    requests[0].clone(),
                    reply(
                        "https://PRIVATE.test/final",
                        404,
                        &[("x-private", "PRIVATE")],
                        b"PRIVATE".to_vec(),
                    ),
                );
            } else {
                fail(&mut tab, &requests[1], Error::Timeout)
            }
        }
        let settlement = tab.static_input_settlement().unwrap();
        let before = tab.image_fetch_debug_snapshot().unwrap();
        assert!(
            before.contains("Acquired") && before.contains("Timeout") && before.contains("404")
        );
        for sentinel in [
            "PRIVATE",
            "private.test",
            "secret",
            "example.test",
            "ImageId",
            "DomHandle",
        ] {
            assert!(!before.contains(sentinel));
        }
        assert!(tab.plan_image_fetches().unwrap().is_some());
        assert_eq!(tab.image_fetch_debug_snapshot().unwrap(), before);
        assert_eq!(tab.static_input_settlement().unwrap(), settlement);
        assert!(take(&rx).is_empty());
        results.push(before);
    }
    assert_eq!(results[0], results[1]);
    let (tab, rx) = addressing_tab(&format!(
        "<!doctype html>{}",
        "<img srcset='PRIVATE 1x'>".repeat(90)
    ));
    assert_eq!(take(&rx).len(), 1);
    let snapshot = tab.image_fetch_debug_snapshot().unwrap();
    assert!(
        snapshot.len() <= 16 * 1024
            && snapshot.contains("owners=90 omitted=")
            && !snapshot.contains("PRIVATE")
    );
    assert!(snapshot.lines().filter(|l| l.starts_with("owner=")).count() <= 64);
}

fn ak5_fixture_png(width: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(width, 1)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

#[test]
fn ak5_queued_decode_uses_replacement_handle_at_post_pump_admission() {
    let (mut tab, commands) = addressing_tab("<!doctype html><img src=a><img src=b>");
    let requests = take(&commands);
    let first = tab.image_bindings.rows[0].operation.unwrap();
    let second = tab.image_bindings.rows[1].operation.unwrap();
    let recorder = || {
        let (events, wakes) = mpsc::channel();
        let handle = Arc::new(WakeRecorder {
            ui: thread::current().id(),
            events,
        });
        (handle, wakes)
    };
    let (a, old) = recorder();
    let (b, current) = recorder();
    tab.set_repaint_handle(a);
    let (ready, decoded) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    tab.resources.gate_first_decode(first, ready, gate);
    deliver(&mut tab, requests[0].clone(), 200, ak5_fixture_png(1));
    let worker = decoded.recv_timeout(WAKE_TIMEOUT).unwrap();
    deliver(&mut tab, requests[1].clone(), 200, ak5_fixture_png(2));
    finish_document(&mut tab);
    assert_eq!(load(&tab, 1).phase, Phase::Acquired);
    assert_eq!(tab.resources.attempts(second), 0);
    tab.set_repaint_handle(b);
    let ctx = egui::Context::default();
    release.send(()).unwrap();

    // The first wake is still A's. Its frame admits the waiting job with B.
    // Keep each callback blocked until the corresponding result is consumed.
    for (wakes, id) in [(&old, first), (&current, second)] {
        let WorkerWake::Immediate(caller, resume) = wakes.recv_timeout(WAKE_TIMEOUT).unwrap()
        else {
            panic!("expected immediate decoder wake");
        };
        assert_eq!(caller, worker);
        render_accepted_frame(&mut tab, &ctx);
        assert!(matches!(
            tab.resources.image_state(id),
            ImageState::Ready(_)
        ));
        assert_eq!(tab.resources.attempts(second), 1);
        resume.send(()).unwrap();
        assert!(matches!(
            wakes.recv_timeout(WAKE_TIMEOUT),
            Ok(WorkerWake::Resumed)
        ));
    }
    assert!(old.try_recv().is_err() && current.try_recv().is_err());
}

#[test]
fn ak5_ordered_retention_with_reversed_arrivals_and_shared_owners() {
    let mut snapshots = Vec::new();
    for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2]] {
        let (mut tab, rx) =
            addressing_tab("<!doctype html><img src=a><img src=b><img src=c><img src=a>");
        let requests = take(&rx);
        assert_eq!(requests.len(), 3);
        tab.resources.restrict_retained(8);
        let id = |i: usize| tab.image_bindings.rows[i].operation.unwrap();
        let ids = [id(0), id(1), id(2)];
        assert_eq!(id(3), ids[0]);
        for i in order {
            deliver(
                &mut tab,
                requests[i].clone(),
                200,
                ak5_fixture_png(if i == 1 { 2 } else { 1 }),
            );
        }
        let ctx = egui::Context::default();
        for (i, &id) in ids.iter().enumerate() {
            assert_eq!(tab.resources.attempts(id), 1);
            tab.resources.hold_completion(false, false);
            for &later in &ids[i + 1..] {
                assert_eq!(tab.resources.attempts(later), 0);
                assert!(matches!(
                    tab.resources.image_state(later),
                    ImageState::Decoding { .. }
                ));
            }
            assert!(tab.resources.pump(&ctx));
            tab.dispatch_images();
            assert_eq!(
                matches!(tab.resources.image_state(id), ImageState::Ready(_)),
                i != 1
            );
        }
        assert_eq!(tab.resources.retained_bytes(), 8);
        let snapshot = tab.image_decode_debug_snapshot().unwrap();
        assert!(snapshot.contains("result=retained-limit"));
        assert!(snapshot.contains("owner=3 operation=0"));
        snapshots.push(snapshot);
        assert!(take(&rx).is_empty());
        tab.retire_and_cancel_requests();
        assert_eq!(tab.resources.retained_bytes(), 0);
    }
    assert!(snapshots.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn ak5_hidden_ready_remains_charged_and_new_entitlement_reuses_bytes() {
    let (mut tab, rx) =
        addressing_tab("<!doctype html><img srcset='r 1x'><img srcset='s 1x'><img id=a src=s>");
    let requests = take(&rx);
    assert_eq!(requests.len(), 2);
    tab.resources.restrict_retained(4);
    let r = tab.image_bindings.rows[0].operation.unwrap();
    let s = tab.image_bindings.rows[1].operation.unwrap();
    for request in requests {
        deliver(&mut tab, request, 200, ak5_fixture_png(1));
    }
    let ctx = egui::Context::default();
    tab.resources.hold_completion(false, false);
    assert!(tab.resources.pump(&ctx));
    assert_eq!(tab.resources.attempts(r), 0);
    assert!(matches!(tab.resources.image_state(s), ImageState::Ready(_)));
    change(&mut tab, "a", &[("id", "a"), ("src", "r")]);
    assert!(matches!(tab.resources.image_state(s), ImageState::Missing));
    assert_eq!(tab.resources.retained_bytes(), 4);
    tab.resources.hold_completion(false, false);
    assert!(tab.resources.pump(&ctx));
    assert!(matches!(
        tab.resources.image_state(r),
        ImageState::Error { .. }
    ));
    change(&mut tab, "a", &[("id", "a"), ("src", "s")]);
    assert!(matches!(tab.resources.image_state(s), ImageState::Ready(_)));
    assert_eq!(tab.resources.attempts(s), 1);
    assert!(take(&rx).is_empty());
}

#[test]
fn ak5_selected_response_and_passive_redacted_outcomes() {
    for (mime, success) in [
        ("image/jpeg", true),
        ("text/plain", true),
        ("IMAGE/PNG; charset=UTF-8", true),
        ("application/xml", false),
        ("text/xml", false),
        ("image/svg+xml", false),
        ("application/private+xml", false),
    ] {
        let (mut tab, rx) = addressing_tab("<!doctype html><img src=PRIVATE><img src=PRIVATE>");
        let request = take(&rx).pop().unwrap();
        let response = reply(
            request.original_url().as_str(),
            404,
            &[("Content-Type", mime), ("x-private", "PRIVATE")],
            ak5_fixture_png(2),
        );
        single(&mut tab, request, response);
        let fetch = tab.image_fetch_debug_snapshot().unwrap();
        let pending = tab.pending_render_work.clone();
        let settlement = tab.static_input_settlement().unwrap();
        tab.resources.hold_completion(false, false);
        let before = tab.image_decode_debug_snapshot().unwrap();
        assert!(before.contains("result=running"));
        assert_eq!(before, tab.image_decode_debug_snapshot().unwrap());
        assert_eq!(tab.pending_render_work, pending);
        assert_eq!(tab.static_input_settlement().unwrap(), settlement);
        assert!(tab.resources.pump(&egui::Context::default()));
        let snapshot = tab.image_decode_debug_snapshot().unwrap();
        assert_eq!(snapshot.contains("result=ready size=2x1"), success);
        assert_eq!(snapshot.contains("reason=UnsupportedFormat"), !success);
        assert_eq!(snapshot.contains("declared=Xml"), !success);
        assert_eq!(
            snapshot.contains("mismatch=Some(true)"),
            !mime.starts_with("IMAGE/PNG")
        );
        assert!(
            snapshot.contains("signature=Some(Png)") && snapshot.contains("owner=1 operation=0")
        );
        assert_eq!(fetch, tab.image_fetch_debug_snapshot().unwrap());
        assert_eq!(load(&tab, 0).phase, Phase::Acquired);
        assert_eq!(load(&tab, 0).response().unwrap().status_code(), Some(404));
        for sentinel in [
            "PRIVATE",
            "private",
            "example.test",
            "ImageId",
            "TextureId",
            "ThreadId",
            mime,
        ] {
            assert!(!snapshot.contains(sentinel));
        }
        assert!(take(&rx).is_empty());
    }
    let (tab, rx) = addressing_tab(&format!(
        "<!doctype html>{}",
        "<img src=PRIVATE>".repeat(90)
    ));
    assert_eq!(take(&rx).len(), 1);
    let snapshot = tab.image_decode_debug_snapshot().unwrap();
    assert!(
        snapshot.len() <= 16 * 1024
            && snapshot.contains("owners=90 omitted=26")
            && !snapshot.contains("PRIVATE")
    );
}

#[test]
fn ak5_rejection_unblocks_waiter_and_keeps_assembly_independent() {
    for status in [200, 206] {
        let (mut tab, rx) =
            addressing_tab("<!doctype html><img src=first><img src=second><img src=third>");
        let requests = take(&rx);
        tab.resources.restrict_retained(4);
        let first = tab.image_bindings.rows[0].operation.unwrap();
        let second = tab.image_bindings.rows[1].operation.unwrap();
        deliver(&mut tab, requests[1].clone(), 500, b"PRIVATE".to_vec());
        assert_eq!(tab.resources.attempts(second), 0);
        deliver(
            &mut tab,
            requests[0].clone(),
            status,
            if status == 200 {
                vec![]
            } else {
                ak5_fixture_png(1)
            },
        );
        assert_eq!(tab.resources.attempts(first), 0);
        assert!(matches!(
            load(&tab, 0).phase,
            Phase::Failed(Failure::Empty | Failure::Partial)
        ));
        assert_eq!(tab.resources.attempts(second), 1);
        deliver(&mut tab, requests[2].clone(), 500, ak5_fixture_png(1));
        tab.resources.hold_completion(false, false);
        // Consume publication and acquisition invalidations in a setup
        // frame. Its pump admits the third image only after the second fails.
        finish_document(&mut tab);
        let ctx = egui::Context::default();
        render_accepted_frame(&mut tab, &ctx);
        assert!(matches!(
            tab.resources.image_state(second),
            ImageState::Error { .. }
        ));
        tab.resources.hold_completion(false, false);
        assert!(tab.pending_render_work.is_empty());
        let unrelated = crate::rendering::render_intrinsic_invalidation_request(
            crate::rendering::IntrinsicRenderInvalidationSource::InputStateChanged,
        );
        assert!(tab.request_render_work(unrelated));
        assert_eq!(tab.pending_render_work.requests(), &[unrelated]);
        let pending = tab.pending_render_work.clone();
        let snapshot = tab.image_decode_debug_snapshot().unwrap();
        assert!(snapshot.contains("reason=UnsupportedFormat") && !snapshot.contains("PRIVATE"));
        assert_eq!(pending, tab.pending_render_work);
        render_accepted_frame(&mut tab, &ctx);
        let triggers = &tab
            .last_render_trace
            .as_ref()
            .unwrap()
            .triggered_entry_points;
        assert!(triggers.contains(&RenderInvalidationEntryPoint::ResourceStateChanged));
        assert!(triggers.contains(&RenderInvalidationEntryPoint::InputStateChanged));
        assert!(tab.pending_render_work.is_empty());
        // Observation performs another render and replaces last_render_trace.
        #[cfg(feature = "conformance-observation")]
        assert_observed_assembly(&mut tab, &ctx);
        assert_eq!(
            tab.resources
                .image_intrinsic_size_px(requests[2].original_url().as_str()),
            Some((1, 1))
        );
        assert_eq!(tab.resources.retained_bytes(), 4);
        assert!(
            rx.try_iter()
                .all(|c| !matches!(c, CoreCommand::FetchStream { .. }))
        );
    }
}

#[test]
fn ak5_post_idat_unknown_critical_fails_without_exposing_name() {
    let (mut tab, rx) = addressing_tab("<!doctype html><img src=PRIVATE>");
    let mut png = ak5_fixture_png(1);
    png.splice(
        png.len() - 12..png.len() - 12,
        *b"\0\0\0\0PRIV\x26\xc2\x2a\xed",
    );
    deliver(&mut tab, take(&rx).pop().unwrap(), 200, png);
    tab.resources.hold_completion(false, false);
    assert!(tab.resources.pump(&egui::Context::default()));
    let snapshot = tab.image_decode_debug_snapshot().unwrap();
    assert!(snapshot.contains("UnknownCriticalChunk") && !snapshot.contains("PRIV"));
    assert_eq!(tab.resources.retained_bytes(), 0);
}

#[test]
fn ak5_jpeg_worker_and_dimension_limit_preserve_response_facts() {
    let (mut tab, rx) = addressing_tab("<!doctype html><img src=one.png><img src=two.jpg>");
    let requests = take(&rx);
    let mut jpeg = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(7, 3)
        .write_to(&mut jpeg, image::ImageFormat::Jpeg)
        .unwrap();
    let mut oversized = ak5_fixture_png(1);
    oversized[16..20].copy_from_slice(&8193u32.to_be_bytes());
    for (i, body) in [jpeg.into_inner(), oversized].into_iter().enumerate() {
        let request = &requests[i];
        single(
            &mut tab,
            request.clone(),
            reply(
                request.original_url().as_str(),
                500,
                &[(
                    "content-type",
                    if i == 0 { "image/png" } else { "image/jpeg" },
                )],
                body,
            ),
        );
    }
    let before = tab.image_fetch_debug_snapshot().unwrap();
    let ctx = egui::Context::default();
    for _ in 0..2 {
        tab.resources.hold_completion(false, false);
        assert!(tab.resources.pump(&ctx));
        tab.dispatch_images();
    }
    assert_eq!(tab.image_fetch_debug_snapshot().unwrap(), before);
    assert_eq!(
        tab.resources
            .image_intrinsic_size_px(requests[0].original_url().as_str()),
        Some((7, 3))
    );
    assert_eq!(
        tab.resources
            .image_intrinsic_size_px(requests[1].original_url().as_str()),
        None
    );
    let snapshot = tab.image_decode_debug_snapshot().unwrap();
    assert!(
        snapshot.contains("selected=Some(Jpeg)") && snapshot.contains("reason=Limit(Dimensions)")
    );
    assert_eq!(snapshot.matches("mismatch=Some(true)").count(), 2);
    assert!(take(&rx).is_empty());
}
