use super::*;
use crate::cookies::selection::{CookieExclusion, CookieMatchDecision};

#[test]
fn selects_partition_domain_path_secure_and_expiration_before_sorting() {
    let source = url(HOST);
    let other_partition = url("https://other.example.net/");
    let session = session();
    let context = session.capture();
    receive(
        &context,
        &source,
        &source,
        &[
            b"older=1; Domain=example.com; Path=/",
            b"host=1; Path=/account",
            b"deep=1; Domain=example.com; Path=/account; Secure; HttpOnly",
            b"expired=1; Domain=example.com; Path=/; Max-Age=1",
            b"prefix=1; Domain=example.com; Path=/acc",
        ],
    );
    receive(
        &context,
        &other_partition,
        &source,
        &[b"isolated=1; Domain=example.com; Path=/"],
    );
    session.advance_clock(Duration::from_secs(1)).unwrap();
    receive(
        &context,
        &source,
        &source,
        &[
            b"zed=1; Domain=example.com; Path=/",
            b"alpha=1; Domain=example.com; Path=/",
            b"older=2; Domain=example.com; Path=/",
        ],
    );
    let now = session.advance_clock(Duration::from_secs(1)).unwrap();

    let target = url("https://assets.example.com/account/view");
    let mut decisions = Vec::new();
    let mut jar = context.cookie_jar().lock().unwrap();
    assert_eq!(
        jar.request_header(
            &key(&context, &source, &target),
            &target,
            SameSiteMode::SameSite,
            now,
            |decision| decisions.push(decision),
        )
        .as_deref(),
        Some(b"deep=1; older=2; alpha=1; zed=1".as_slice())
    );
    use CookieExclusion::{Domain, Expired, Partition, Path, Secure};
    use CookieMatchDecision::{Excluded, Included};
    assert_eq!(
        decisions,
        [
            Excluded(Domain),
            Excluded(Path),
            Excluded(Partition),
            Included,
            Included,
            Included,
            Included
        ]
    );
    assert_eq!(
        jar.cookies
            .iter()
            .find(|cookie| cookie.name == "host")
            .unwrap()
            .last_accessed_at,
        NOW
    );
    assert_eq!(
        jar.cookies
            .iter()
            .find(|cookie| cookie.name == "deep")
            .unwrap()
            .last_accessed_at,
        now
    );

    // Keep the partition constant so that the HTTP retrieval tests Secure,
    // independently of the current origin-derived partition eligibility.
    let target = url("http://shop.example.com/account");
    decisions.clear();
    assert_eq!(
        jar.request_header(
            &key(&context, &source, &target),
            &target,
            SameSiteMode::SameSite,
            now,
            |decision| decisions.push(decision),
        )
        .as_deref(),
        Some(b"host=1; older=2; alpha=1; zed=1".as_slice())
    );
    assert!(decisions.contains(&Excluded(Secure)));

    // Expiration exactly at retrieval time is excluded even when no storage
    // operation has swept the jar.
    drop(jar);
    receive(
        &context,
        &source,
        &source,
        &[b"expiring=1; Path=/account; Max-Age=1"],
    );
    session.advance_clock(Duration::from_secs(1)).unwrap();
    let mut jar = context.cookie_jar().lock().unwrap();
    decisions.clear();
    let _ = jar.request_header(
        &key(&context, &source, &source),
        &source,
        SameSiteMode::SameSite,
        context.now(),
        |decision| decisions.push(decision),
    );
    assert!(decisions.contains(&Excluded(Expired)));

    let lookalike = url("https://notexample.com/account/view");
    assert!(
        jar.request_header(
            &key(&context, &source, &lookalike),
            &lookalike,
            SameSiteMode::SameSite,
            now,
            |_| {},
        )
        .is_none()
    );
}

#[test]
fn bounds_the_cookie_field_at_whole_pairs_and_updates_only_sent_cookies() {
    let source = url(HOST);
    let session = session();
    let context = session.capture();
    let a = format!("a={}", "a".repeat(4094));
    let b = format!("b={}", "b".repeat(4092));
    receive(
        &context,
        &source,
        &source,
        &[a.as_bytes(), b.as_bytes(), b"c=3"],
    );
    let now = session.advance_clock(Duration::from_secs(1)).unwrap();
    let mut jar = context.cookie_jar().lock().unwrap();
    let mut decisions = Vec::new();
    let header = jar
        .request_header(
            &key(&context, &source, &source),
            &source,
            SameSiteMode::SameSite,
            now,
            |decision| decisions.push(decision),
        )
        .unwrap();
    assert_eq!(header.len(), crate::headers::MAX_VALUE_BYTES);
    assert_eq!(header, format!("{a}; {b}").as_bytes());
    assert_eq!(
        decisions,
        [
            CookieMatchDecision::Included,
            CookieMatchDecision::Included,
            CookieMatchDecision::Excluded(CookieExclusion::HeaderLimit)
        ]
    );
    assert_eq!(jar.cookies[0].last_accessed_at, now);
    assert_eq!(jar.cookies[1].last_accessed_at, now);
    assert_eq!(jar.cookies[2].last_accessed_at, NOW);
}
