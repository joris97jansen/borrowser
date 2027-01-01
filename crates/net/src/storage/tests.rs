use super::*;
use crate::{FetchRequest, HttpHeaders, RequestMethod};
use addressing::{BrowserUrl, ResourceAddress, ResourceKind};
use std::collections::{HashMap, HashSet};
use std::time::UNIX_EPOCH;

fn url(input: &str) -> BrowserUrl {
    BrowserUrl::parse(input).unwrap().url
}

fn navigation(target: &str) -> FetchRequest {
    FetchRequest::try_new(
        1,
        ResourceAddress::new(url(target), ResourceKind::Document),
        RequestMethod::Get,
        HttpHeaders::new(),
        None,
        None,
    )
    .unwrap()
}

fn subresource(target: &str, top_level: Option<Origin>) -> FetchRequest {
    FetchRequest::try_new(
        1,
        ResourceAddress::new(url(target), ResourceKind::Image),
        RequestMethod::Get,
        HttpHeaders::new(),
        None,
        top_level,
    )
    .unwrap()
}

#[test]
fn storage_keys_use_normalized_origins_within_exact_top_level_partitions() {
    let session = StorageSession::new(StorageProfileId(1), StorageMode::Persistent);
    let navigation = navigation("https://SITE.test:443/page?private#fragment")
        .with_storage_context(session.capture(), StorageRequestContext::TopLevelNavigation);
    let top_level = url("https://site.test/").url_origin();
    let same = subresource("https://site.test/same.png", Some(top_level.clone()))
        .with_storage_context(session.capture(), StorageRequestContext::TopLevelDocument);
    let cross = subresource("https://site.test:444/cross.png", Some(top_level.clone()))
        .with_storage_context(session.capture(), StorageRequestContext::TopLevelDocument);
    let other_top_level = subresource(
        "https://site.test:444/cross.png",
        Some(url("https://sub.site.test/").url_origin()),
    )
    .with_storage_context(session.capture(), StorageRequestContext::TopLevelDocument);

    let partition = navigation.network_partition_key().unwrap();
    assert_eq!(partition.top_level_origin(), &top_level);
    assert_eq!(same.network_partition_key().as_ref(), Some(&partition));
    assert_eq!(cross.network_partition_key().as_ref(), Some(&partition));
    assert_ne!(other_top_level.network_partition_key(), Some(partition));

    let storage_key = navigation.storage_key().unwrap();
    assert_eq!(storage_key.origin(), &top_level);
    let entries = HashMap::from([(storage_key, "navigation")]);
    assert_eq!(
        entries.get(&same.storage_key().unwrap()),
        Some(&"navigation")
    );
    assert_eq!(
        cross.storage_key().unwrap().origin(),
        &url("https://site.test:444/").url_origin()
    );
    assert_eq!(entries.get(&cross.storage_key().unwrap()), None);
    assert_ne!(cross.storage_key(), other_top_level.storage_key());
    assert!(
        cross
            .storage_debug_snapshot()
            .contains("\nsame_origin_as_top_level=Some(false)\n")
    );
}

#[test]
fn missing_opaque_or_non_http_context_has_no_shared_partition() {
    let session = StorageSession::new(StorageProfileId(1), StorageMode::Persistent);
    let direct = navigation("https://site.test");
    let file = navigation("file:///tmp/document.html")
        .with_storage_context(session.capture(), StorageRequestContext::TopLevelNavigation);
    for request in [
        direct,
        file,
        subresource("https://site.test/image", None)
            .with_storage_context(session.capture(), StorageRequestContext::TopLevelDocument),
        subresource(
            "https://site.test/image",
            Some(url("file:///tmp/document.html").url_origin()),
        )
        .with_storage_context(session.capture(), StorageRequestContext::TopLevelDocument),
    ] {
        assert!(request.network_partition_key().is_none());
        assert!(request.storage_key().is_none());
    }
}

#[test]
fn redirect_uses_effective_target_with_captured_session_and_context() {
    let session = StorageSession::new(StorageProfileId(1), StorageMode::Persistent);
    let first = "https://first.test/";
    let final_url = url("https://final.test/");
    let context = session.capture();
    let navigation = navigation(first)
        .with_storage_context(context.clone(), StorageRequestContext::TopLevelNavigation);
    let subresource = subresource(first, Some(url(first).url_origin()))
        .with_storage_context(context.clone(), StorageRequestContext::TopLevelDocument);
    session.reset();

    let next_document = navigation.for_redirect(final_url.clone()).unwrap();
    let next_resource = subresource.for_redirect(final_url.clone()).unwrap();
    assert_eq!(
        next_document
            .network_partition_key()
            .unwrap()
            .top_level_origin(),
        &final_url.url_origin()
    );
    assert_eq!(
        next_resource.network_partition_key(),
        subresource.network_partition_key()
    );
    for next in [next_document, next_resource] {
        let key = next.storage_key().unwrap();
        assert_eq!(key.origin(), &final_url.url_origin());
        assert_eq!(key.partition().boundary(), context.boundary());
        assert_ne!(key.partition().boundary(), session.capture().boundary());
    }
}

#[test]
fn sessions_isolate_same_profile_modes_and_separate_profiles() {
    let persistent = StorageSession::new(StorageProfileId(7), StorageMode::Persistent);
    let private = StorageSession::new(StorageProfileId(7), StorageMode::Ephemeral);
    let key = |session: &StorageSession| {
        navigation("https://site.test/")
            .with_storage_context(session.capture(), StorageRequestContext::TopLevelNavigation)
            .storage_key()
            .unwrap()
    };
    assert_eq!(key(&persistent), key(&persistent.clone()));
    assert_eq!(
        key(&persistent).partition().boundary().mode(),
        StorageMode::Persistent
    );
    assert_eq!(
        key(&private).partition().boundary().mode(),
        StorageMode::Ephemeral
    );
    assert_eq!(
        key(&private).partition().boundary().profile(),
        StorageProfileId(7)
    );
    let another_private = StorageSession::new(StorageProfileId(7), StorageMode::Ephemeral);
    let other_profile = StorageSession::new(StorageProfileId(8), StorageMode::Persistent);
    assert_eq!(
        HashSet::from([
            key(&persistent),
            key(&private),
            key(&another_private),
            key(&other_profile)
        ])
        .len(),
        4
    );
    assert_eq!(
        persistent.advance_clock(Duration::ZERO),
        Err(ClockAdvanceError::SystemClock)
    );
}

#[test]
fn fixed_time_advances_without_rekeying_and_reset_retires_namespace() {
    let initial = UNIX_EPOCH - Duration::from_millis(250);
    let session =
        StorageSession::with_fixed_clock(StorageProfileId(7), StorageMode::Ephemeral, initial);
    let issued = || {
        navigation("https://private.test:8443/path?secret#fragment")
            .with_storage_context(session.capture(), StorageRequestContext::TopLevelNavigation)
    };
    let before = issued();
    let snapshot = before.storage_debug_snapshot();
    assert!(snapshot.starts_with(
        "storage boundary=StorageBoundary { profile: StorageProfileId(7), session: \"<opaque>\", mode: Ephemeral }\n"
    ));
    assert!(snapshot.contains("\nnetwork_partition_key=Some(NetworkPartitionKey"));
    assert!(snapshot.contains("\nstorage_key=Some(StorageKey"));
    assert!(snapshot.contains("\nsame_origin_as_top_level=Some(true)\n"));
    assert!(snapshot.ends_with("\nclock=fixed unix_time=-0.250000000"));
    for secret in ["private.test", "8443", "/path", "secret", "fragment"] {
        assert!(!snapshot.contains(secret));
    }
    assert_eq!(session.advance_clock(Duration::ZERO), Ok(initial));
    assert_eq!(before.storage_debug_snapshot(), snapshot);
    let elapsed = Duration::new(1, 200);
    let current = initial + elapsed;
    assert_eq!(session.advance_clock(elapsed), Ok(current));
    assert_eq!(before.storage_context().unwrap().now(), current);
    assert!(
        before
            .storage_debug_snapshot()
            .ends_with("\nclock=fixed unix_time=0.750000200")
    );
    assert_eq!(issued().storage_key(), before.storage_key());
    assert_eq!(
        session.advance_clock(Duration::MAX),
        Err(ClockAdvanceError::Overflow)
    );
    assert_eq!(before.storage_context().unwrap().now(), current);

    let previous_entries = HashMap::from([(before.storage_key().unwrap(), "previous")]);
    session.clone().reset();
    let after = issued();
    assert_eq!(after.storage_debug_snapshot(), snapshot);
    assert_eq!(previous_entries.get(&after.storage_key().unwrap()), None);
    assert_eq!(before.storage_context().unwrap().now(), current);
    assert_eq!(after.storage_context().unwrap().now(), initial);
}
