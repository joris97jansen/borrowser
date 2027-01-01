use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use bus::CoreEvent;
use core_types::ResourceKind;

use super::super::load_observation::StaticInputSettlement;
use super::aj9_assembly::{Loopback, Workers};

#[test]
fn at6_document_stylesheet_and_image_share_the_session_cache() {
    fn cacheable(content_type: &str, body: &[u8]) -> Vec<u8> {
        let mut wire = format!(
            "HTTP/1.1 200 OK\r\nCache-Control: max-age=3600\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        wire.extend_from_slice(body);
        wire
    }

    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(1, 1)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let routes = BTreeMap::from([
        (
            "/doc".into(),
            cacheable(
                "text/html",
                b"<!doctype html><link rel=stylesheet href='/style.css'><p id=target>cached</p><img src='/image.png'>",
            ),
        ),
        ("/style.css".into(), cacheable("text/css", b"p { color: red }")),
        ("/image.png".into(), cacheable("image/png", &png.into_inner())),
    ]);
    let deadline = Instant::now() + Duration::from_secs(20);
    let server = Loopback::new(routes, None, false, deadline);
    let url = server.url("/doc");
    let mut workers = Workers::new(server, "/doc");

    // Normal navigation, a new document using the HTTP cache, then toolbar
    // refresh. Each new document must issue its own CSS and image operations.
    let mut previous_generation = None;
    for document_cached in [false, true, false] {
        let subresources_cached = previous_generation.is_some();
        let mut completed = Vec::new();
        loop {
            workers.route();
            let tab = workers.tab.as_ref().unwrap();
            if completed.len() == 3
                && tab.static_input_settlement().unwrap()
                    == StaticInputSettlement::SettledInputsOnly
            {
                tab.validate_static_stylesheets().unwrap();
                assert!(
                    tab.page
                        .stylesheet_lifecycle_slots()
                        .next()
                        .unwrap()
                        .has_loaded_parse()
                );
                assert_eq!(
                    super::image_fetch::load(tab, 0)
                        .response()
                        .unwrap()
                        .was_cached(),
                    subresources_cached,
                );
                let generation = tab.active_document_request_id();
                assert_ne!(generation, previous_generation);
                previous_generation = generation;
                break;
            }
            let event = workers
                .events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("document, stylesheet and image should settle");
            match &event {
                CoreEvent::NetworkDone {
                    kind,
                    response,
                    body,
                    ..
                } => {
                    assert_eq!(
                        response.was_cached(),
                        if *kind == ResourceKind::Html {
                            document_cached
                        } else {
                            subresources_cached
                        },
                        "{kind:?}",
                    );
                    assert!(body.delivered_bytes() > 0);
                    completed.push(kind.as_str());
                }
                CoreEvent::NetworkError { error, .. } => {
                    panic!("unexpected fetch failure: {error}")
                }
                _ => {}
            }
            workers.tab.as_mut().unwrap().on_core_event(event).unwrap();
        }
        completed.sort_unstable();
        assert_eq!(completed, ["css", "html", "image"]);
        let tab = workers.tab.as_mut().unwrap();
        if !subresources_cached {
            tab.navigate_to_new(url.clone()).unwrap();
        } else if document_cached {
            tab.refresh().unwrap();
        }
    }

    let mut paths = workers.cleanup(deadline).unwrap();
    paths.sort_unstable();
    assert_eq!(paths, ["/doc", "/doc", "/image.png", "/style.css"]);
}
