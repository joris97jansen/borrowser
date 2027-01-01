use addressing::{BrowserUrl, Origin, ResourceKind as Purpose, UrlHost};
use core_types::ResourceKind;

use crate::{
    CredentialsMode, FetchRequest, NetworkResponseInfo, RedirectHop, RequestMethod, StorageContext,
    StorageKey, StorageRequestContext,
    cookies::SameSiteMode,
    log::{cookie_debug_enabled, log_cookie_decision},
};

fn scope(request: &FetchRequest) -> Result<(&StorageContext, StorageKey), &'static str> {
    let mode = request.credentials_mode();
    if mode == CredentialsMode::Omit {
        return Err("credentials-omit");
    }
    let (storage, key) = request
        .storage_context()
        .zip(request.storage_key())
        .ok_or("missing-storage-key")?;
    if mode == CredentialsMode::SameOrigin && request.requesting_origin() != Some(key.origin()) {
        return Err("credentials-origin-mismatch");
    }
    Ok((storage, key))
}

pub(super) fn with_cookie_header(
    request: &FetchRequest,
    kind: ResourceKind,
    history: &[RedirectHop],
) -> Option<FetchRequest> {
    let (storage, key) = match scope(request) {
        Ok(scope) => scope,
        Err(reason) => {
            log_cookie_decision(
                request.request_id(),
                kind,
                format_args!("attach=skipped reason={reason}"),
            );
            return None;
        }
    };
    let same_site = same_site_mode(request, history);
    let mut decisions = cookie_debug_enabled().then(Vec::new);
    let header = {
        let mut jar = storage.cookie_jar().lock().expect("cookie jar lock");
        jar.request_header(
            &key,
            request.current_url(),
            same_site,
            storage.now(),
            |decision| {
                if let Some(decisions) = &mut decisions {
                    decisions.push(decision);
                }
            },
        )
    };
    for decision in decisions.into_iter().flatten() {
        log_cookie_decision(
            request.request_id(),
            kind,
            format_args!("attach={decision:?}"),
        );
    }
    header.map(|value| request.for_cookie_header(&value))
}

fn same_site_mode(request: &FetchRequest, history: &[RedirectHop]) -> SameSiteMode {
    let context = request.storage_request_context();
    let address_bar_origin;
    let source = if matches!(context, Some(StorageRequestContext::TopLevelNavigation))
        && request.address().kind() == Purpose::Document
        && request.requesting_origin().is_none()
        && request.initiator_url().is_none()
    {
        // A browser-initiated load has no client. Its initial URL is also the
        // reference for identifying subsequent cross-site redirect hops.
        address_bar_origin = request.original_url().url_origin();
        Some(&address_bar_origin)
    } else {
        request.requesting_origin()
    };
    if source.is_some_and(|origin| {
        same_site(origin, request.current_url())
            && same_site(origin, request.original_url())
            && history
                .iter()
                .all(|hop| same_site(origin, hop.target_url()))
    }) {
        SameSiteMode::SameSite
    } else if request.method() == RequestMethod::Get
        && matches!(
            context,
            Some(
                StorageRequestContext::TopLevelNavigation
                    | StorageRequestContext::TopLevelHistoryNavigation
            )
        )
        && matches!(
            request.address().kind(),
            Purpose::Document | Purpose::Hyperlink | Purpose::FormAction
        )
    {
        SameSiteMode::CrossSiteTopLevelGet
    } else {
        SameSiteMode::CrossSite
    }
}

fn same_site(source: &Origin, target: &BrowserUrl) -> bool {
    if source.scheme() != Some(target.scheme()) {
        return false;
    }
    let (Some(source), Some(target)) = (source.host(), target.host()) else {
        return false;
    };
    if source == target {
        return true;
    }
    match (source, target) {
        (UrlHost::Domain(source), UrlHost::Domain(target)) => psl::domain(source.as_bytes())
            .is_some_and(|source| {
                // Compare exact domains: PSL's Domain equality ignores the root dot.
                psl::domain(target.as_bytes())
                    .is_some_and(|target| source.as_bytes() == target.as_bytes())
            }),
        _ => false,
    }
}

pub(super) fn store_response_cookies(
    request: &FetchRequest,
    kind: ResourceKind,
    response: &NetworkResponseInfo,
) {
    let mut fields = response.headers().values("set-cookie").peekable();
    if fields.peek().is_none() {
        return;
    }
    let log = |decision| log_cookie_decision(request.request_id(), kind, decision);
    let (storage, key) = match scope(request) {
        Ok(scope) => scope,
        Err(reason) => {
            log_cookie_decision(
                request.request_id(),
                kind,
                format_args!("store=skipped reason={reason}"),
            );
            return;
        }
    };
    // Keep AT7 response admission scoped to navigations and same-origin
    // document resources, even when Include permits outbound cookies.
    if key.origin() != key.partition().top_level_origin() {
        log("store=skipped reason=cross-origin-response");
        return;
    }
    let Some(Ok(source)) = response.response_url() else {
        return;
    };
    if source.url.retrieval_serialization() != request.current_url().retrieval_serialization() {
        log("store=skipped reason=response-url-mismatch");
        return;
    }
    let mut decisions = cookie_debug_enabled().then(Vec::new);
    {
        let mut jar = storage.cookie_jar().lock().expect("cookie jar lock");
        jar.store_response(&key, &source.url, storage.now(), fields, |decision| {
            if let Some(decisions) = &mut decisions {
                decisions.push(decision);
            }
        });
    }
    for decision in decisions.into_iter().flatten() {
        log_cookie_decision(
            request.request_id(),
            kind,
            format_args!("store={decision:?}"),
        );
    }
}
