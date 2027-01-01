use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::{
    BodyProgress, HttpStatus, NetworkErrorKind, ResponseAdmissionError, body::ContentCoding,
};
use core_types::ResourceKind;

use crate::{
    FetchRequest, HttpClientPolicy, NetEvent, RequestAdmissionError,
    backend::{
        AcquiredHttpResponse, HttpAcquireError, HttpResponseBackend, UreqBackend, backend_failure,
    },
    file::fetch_file_url,
    http_cache::{
        CacheTimes, HttpCache, MAX_CACHE_BODY_BYTES,
        fetch_policy::{CacheExchange, CachePlan},
    },
    log::{
        cookie_debug_enabled, log_cache_decision, log_cookie_decision, log_network_error,
        log_redirect_decision, log_revalidation,
    },
    redirect::next_target,
    stream::{StreamFailure, http_body_reader, stream_reader, verify_empty_body},
};

pub fn fetch_stream(
    request: FetchRequest,
    kind: ResourceKind,
    cancel_token: Arc<AtomicBool>,
    callback: Arc<dyn Fn(NetEvent) + Send + Sync>,
) -> Result<(), RequestAdmissionError> {
    fetch_stream_with_policy(
        request,
        kind,
        HttpClientPolicy::default(),
        cancel_token,
        callback,
    )
}

/// Execute HTTP Fetch with opt-in revalidation against an explicitly supplied
/// cache. Automatic session cache population and replay are available through
/// `fetch_stream` with the request's issuance-bound storage context.
pub fn fetch_stream_revalidating(
    request: FetchRequest,
    kind: ResourceKind,
    cache: Arc<Mutex<HttpCache>>,
    cancel_token: Arc<AtomicBool>,
    callback: Arc<dyn Fn(NetEvent) + Send + Sync>,
) -> Result<(), RequestAdmissionError> {
    fetch_http(
        request,
        kind,
        UreqBackend::new(HttpClientPolicy::default()),
        cancel_token,
        callback,
        Some(cache),
    )
}

pub(crate) fn fetch_stream_with_policy(
    request: FetchRequest,
    kind: ResourceKind,
    policy: HttpClientPolicy,
    cancel_token: Arc<AtomicBool>,
    callback: Arc<dyn Fn(NetEvent) + Send + Sync>,
) -> Result<(), RequestAdmissionError> {
    if request.current_url().scheme() == "file" {
        request.validate_route(kind)?;
        let url = request.legacy_issued_url(kind)?;
        thread::spawn(move || {
            log_cache_decision(&request, kind, "bypass=non-http");
            if cancel_token.load(Ordering::Relaxed) {
                log_network_error(
                    request.request_id(),
                    kind,
                    "acquisition",
                    NetworkErrorKind::Cancelled,
                );
                callback(NetEvent::Error {
                    request_id: request.request_id(),
                    url,
                    error_kind: NetworkErrorKind::Cancelled,
                    response: None,
                    body: None,
                    error: "cancelled".into(),
                });
                return;
            }
            fetch_file_url(&request, &url, kind, &cancel_token, &callback);
        });
        return Ok(());
    }
    fetch_http_with_backend(
        request,
        kind,
        UreqBackend::new(policy),
        cancel_token,
        callback,
    )
}

pub(crate) fn fetch_http_with_backend<B: HttpResponseBackend>(
    request: FetchRequest,
    kind: ResourceKind,
    backend: B,
    cancel_token: Arc<AtomicBool>,
    callback: Arc<dyn Fn(NetEvent) + Send + Sync>,
) -> Result<(), RequestAdmissionError> {
    fetch_http(request, kind, backend, cancel_token, callback, None)
}

/// Shared production HTTP lifecycle. The concrete acquisition implementation
/// is supplied by value, including when Fetch is validating a cache entry.
pub(crate) fn fetch_http<B: HttpResponseBackend>(
    request: FetchRequest,
    kind: ResourceKind,
    backend: B,
    cancel_token: Arc<AtomicBool>,
    callback: Arc<dyn Fn(NetEvent) + Send + Sync>,
    legacy_cache: Option<Arc<Mutex<HttpCache>>>,
) -> Result<(), RequestAdmissionError> {
    request.validate_route(kind)?;
    if !matches!(request.current_url().scheme(), "http" | "https") {
        return Err(RequestAdmissionError::UnsupportedScheme);
    }
    let url = request.legacy_issued_url(kind)?;
    let request_id = request.request_id();
    thread::spawn(move || {
        let mut request = request;
        let mut history = Vec::new();
        let mut retry: Option<Box<CacheExchange>> = None;
        let mut pending: Option<crate::RedirectHop> = None;
        let mut last_response: Option<crate::NetworkResponseInfo> = None;
        let zero = BodyProgress::try_new(kind, 0).expect("zero body progress");
        let (
            AcquiredHttpResponse {
                metadata: response_info,
                mut reader,
            },
            storage,
        ) = loop {
            // Includes the checkpoint after dropping an intermediate reader.
            // An admitted pending target is not yet acquisition history.
            if cancel_token.load(Ordering::Relaxed) {
                log_network_error(request_id, kind, "acquisition", NetworkErrorKind::Cancelled);
                callback(NetEvent::Error {
                    request_id,
                    url,
                    error_kind: NetworkErrorKind::Cancelled,
                    body: last_response.as_ref().map(|_| zero),
                    response: last_response,
                    error: "cancelled".into(),
                });
                return;
            }
            let plan = if let Some(exchange) = retry.take() {
                CachePlan::Network(Some(exchange))
            } else {
                CachePlan::prepare(
                    &request,
                    kind,
                    &url,
                    legacy_cache.as_ref(),
                    pending.is_some(),
                )
            };
            let (acquired, exchange, sent, times) = match plan {
                CachePlan::Replay(response) => (Ok(response), None, None, None),
                CachePlan::Network(mut exchange) => {
                    let validation = exchange.as_mut().and_then(|state| state.conditional.take());
                    let conditional = validation.is_some();
                    let sent = request.for_network_cache_mode(validation);
                    let request_time = exchange.as_ref().map(|state| state.clock().now());
                    let acquired = backend.acquire(sent.as_ref().unwrap_or(&request), kind);
                    let times = exchange.as_ref().map(|state| {
                        let received = state.clock().now();
                        CacheTimes {
                            stored_at: received,
                            response_time: Some(received),
                            request_time,
                        }
                    });
                    (acquired, exchange, sent.filter(|_| conditional), times)
                }
            };
            // Entered history records the admitted acquisition, including a
            // cache hit, before interpreting the result.
            if let Some(hop) = pending.take() {
                let status = hop.status();
                history.push(hop);
                log_redirect_decision(request_id, kind, history.len(), status, "entered");
            }
            let AcquiredHttpResponse { metadata, reader } = match acquired {
                Ok(acquired) => acquired,
                Err(failure) => {
                    let (error_kind, error) = match failure {
                        HttpAcquireError::Response(error) => {
                            (admission_kind(error), error.to_string())
                        }
                        HttpAcquireError::Backend(error) => {
                            let (kind, message) = backend_failure(&error);
                            (kind, message.into())
                        }
                        HttpAcquireError::Network { kind, error } => (kind, error),
                    };
                    log_network_error(request_id, kind, "acquisition", error_kind);
                    if exchange
                        .as_ref()
                        .is_some_and(|state| state.is_revalidating())
                    {
                        log_revalidation(
                            request_id,
                            kind,
                            format_args!("error={error_kind:?} update=none"),
                        );
                    }
                    callback(NetEvent::Error {
                        request_id,
                        url,
                        error_kind,
                        body: last_response.as_ref().map(|_| zero),
                        response: last_response
                            .map(|response| response.with_redirect_chain(&history)),
                        error,
                    });
                    return;
                }
            };
            let response_info = metadata.with_redirect_chain(&history);
            if let Err(error) = response_info.validate_backend_http() {
                log_network_error(request_id, kind, "admission", admission_kind(error));
                callback(NetEvent::Error {
                    request_id,
                    url,
                    error_kind: admission_kind(error),
                    response: Some(response_info),
                    body: None,
                    error: error.to_string(),
                });
                return;
            }
            if !response_info.was_cached() && !cancel_token.load(Ordering::Relaxed) {
                store_response_cookies(&request, kind, &response_info);
            }
            if let Some((active, times)) = exchange.as_ref().zip(times)
                && active.is_revalidating()
            {
                let status = response_info.status_code();
                log_revalidation(request_id, kind, format_args!("response status={status:?}"));
                if status == Some(304)
                    && let Some(sent) = sent
                {
                    drop(reader);
                    if cancel_token.load(Ordering::Relaxed) {
                        log_network_error(
                            request_id,
                            kind,
                            "revalidation",
                            NetworkErrorKind::Cancelled,
                        );
                        callback(NetEvent::Error {
                            request_id,
                            url,
                            error_kind: NetworkErrorKind::Cancelled,
                            response: Some(response_info),
                            body: Some(zero),
                            error: "cancelled".into(),
                        });
                        return;
                    }
                    match active.refresh(&request, kind, &sent, response_info, times) {
                        Ok(refreshed) => break (refreshed, None),
                        Err(reason) => {
                            log_revalidation(
                                request_id,
                                kind,
                                format_args!("retry=unconditional reason={reason}"),
                            );
                            retry = exchange.map(|exchange| {
                                exchange.for_unconditional_retry(&reason, legacy_cache.is_none())
                            });
                            continue;
                        }
                    }
                }
            }
            let candidate = response_info.status().is_some_and(HttpStatus::is_redirect)
                && response_info.headers().values("location").next().is_some();
            if candidate && cancel_token.load(Ordering::Relaxed) {
                drop(reader);
                log_network_error(request_id, kind, "redirect", NetworkErrorKind::Cancelled);
                callback(NetEvent::Error {
                    request_id,
                    url,
                    error_kind: NetworkErrorKind::Cancelled,
                    response: Some(response_info),
                    body: Some(zero),
                    error: "cancelled".into(),
                });
                return;
            }
            match next_target(&request, &response_info, history.len()) {
                Err(error) => {
                    drop(reader);
                    let error_kind = NetworkErrorKind::Redirect(error);
                    log_network_error(request_id, kind, "redirect", error_kind);
                    callback(NetEvent::Error {
                        request_id,
                        url,
                        error_kind,
                        response: Some(response_info),
                        body: Some(zero),
                        error: error.to_string(),
                    });
                    return;
                }
                Ok(Some((target, hop))) => {
                    let next = request
                        .for_redirect(target)
                        .expect("immutable admitted redirect target");
                    log_redirect_decision(request_id, kind, history.len(), hop.status(), "pending");
                    last_response = Some(response_info);
                    // No extra body-reader consumption or decoder construction.
                    // Head acquisition may already have buffered body bytes.
                    // Unfinished readers drop their connection, without draining.
                    drop(reader);
                    request = next;
                    pending = Some(hop);
                }
                Ok(None) => {
                    if let Some(status) = response_info.status().filter(|s| s.is_redirection()) {
                        log_redirect_decision(request_id, kind, history.len(), status, "selected");
                    }
                    let storage = exchange
                        .zip(times)
                        .filter(|_| response_info.status_code() == Some(200));
                    break (
                        AcquiredHttpResponse {
                            metadata: response_info,
                            reader,
                        },
                        storage,
                    );
                }
            }
        };

        let null_body = response_info
            .status()
            .is_some_and(HttpStatus::has_null_body);
        let coding = if null_body || response_info.was_cached() {
            // 204/304 are head-terminated; 205 verifies framed raw content.
            // Representation metadata never selects a decoder for these statuses.
            Ok(ContentCoding::Identity)
        } else {
            ContentCoding::admit(response_info.headers())
        };
        let coding = match coding {
            Ok(coding) => coding,
            Err(error_kind) => {
                log_network_error(request_id, kind, "admission", error_kind);
                callback(NetEvent::Error {
                    request_id,
                    url,
                    error_kind,
                    response: Some(response_info),
                    body: Some(BodyProgress::try_new(kind, 0).expect("zero body progress")),
                    error: if error_kind == NetworkErrorKind::MalformedResponse {
                        "malformed response content coding"
                    } else {
                        "unsupported response operation"
                    }
                    .into(),
                });
                return;
            }
        };

        callback(NetEvent::Start {
            request_id,
            response: response_info.clone(),
        });

        // 205 has no content but still owns its actual framing reader. 204/304
        // are head-terminated and must never drain a nonexistent message body.
        let mut captured_body = storage.as_ref().map(|_| Vec::new());
        let transfer = if cancel_token.load(Ordering::Relaxed) {
            // flate2 parses the first header during construction. Preserve the
            // existing cancellation checkpoint before that first source read.
            Err(StreamFailure {
                kind: NetworkErrorKind::Cancelled,
                body: BodyProgress::try_new(kind, 0).expect("zero body progress"),
                error: "cancelled".into(),
            })
        } else if response_info.status_code() == Some(205) {
            verify_empty_body(kind, &cancel_token, &mut reader)
        } else if response_info
            .status()
            .is_some_and(HttpStatus::has_null_body)
        {
            drop(reader);
            stream_reader(
                request_id,
                &url,
                kind,
                &cancel_token,
                &callback,
                &mut std::io::empty(),
            )
        } else {
            let mut reader = if response_info.was_cached() {
                reader
            } else {
                http_body_reader(reader, kind, coding)
            };
            let mut capture;
            let mut source: &mut dyn Read = if captured_body.is_some() {
                capture = CaptureBody {
                    reader,
                    bytes: &mut captured_body,
                };
                &mut capture
            } else {
                &mut reader
            };
            stream_reader(
                request_id,
                &url,
                kind,
                &cancel_token,
                &callback,
                &mut source,
            )
        };
        let body = match transfer {
            Ok(body) => body,
            Err(failure) => {
                log_network_error(request_id, kind, "body", failure.kind);
                callback(NetEvent::Error {
                    request_id,
                    url,
                    error_kind: failure.kind,
                    response: Some(response_info),
                    body: Some(failure.body),
                    error: failure.error,
                });
                return;
            }
        };
        let done = NetEvent::Done {
            request_id,
            response: response_info,
            body,
        };
        if let Some((exchange, times)) = storage
            && !cancel_token.load(Ordering::Relaxed)
        {
            exchange.complete(&request, kind, &done, captured_body.as_deref(), times);
        }
        callback(done);
    });
    Ok(())
}

fn store_response_cookies(
    request: &FetchRequest,
    kind: ResourceKind,
    response: &crate::NetworkResponseInfo,
) {
    let mut fields = response.headers().values("set-cookie").peekable();
    if fields.peek().is_none() {
        return;
    }
    let log = |decision| log_cookie_decision(request.request_id(), kind, decision);
    let Some((storage, key)) = request.storage_context().zip(request.storage_key()) else {
        log("skipped=missing-storage-key");
        return;
    };
    // AT7 accepts navigations and same-origin document resources. The current
    // top-level origin is derived anew for each admitted navigation attempt.
    if key.origin() != key.partition().top_level_origin() {
        log("skipped=cross-origin");
        return;
    }
    let Some(Ok(source)) = response.response_url() else {
        return;
    };
    if source.url.retrieval_serialization() != request.current_url().retrieval_serialization() {
        log("skipped=response-url-mismatch");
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
        log_cookie_decision(request.request_id(), kind, format_args!("{decision:?}"));
    }
}

/// Observe decoded bytes without changing the normal stream or retaining a
/// representation that exceeds the cache's body budget.
struct CaptureBody<'a> {
    reader: Box<dyn Read>,
    bytes: &'a mut Option<Vec<u8>>,
}

impl Read for CaptureBody<'_> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let count = self.reader.read(output)?;
        if let Some(bytes) = self.bytes {
            if bytes.len() + count <= MAX_CACHE_BODY_BYTES {
                bytes.extend_from_slice(&output[..count]);
            } else {
                *self.bytes = None;
            }
        }
        Ok(count)
    }
}

fn admission_kind(error: ResponseAdmissionError) -> NetworkErrorKind {
    match error {
        ResponseAdmissionError::InformationalResponseUnsupported
        | ResponseAdmissionError::HeaderValuesUnavailable
        | ResponseAdmissionError::UnsupportedResponseScheme => {
            NetworkErrorKind::UnsupportedResponse
        }
        ResponseAdmissionError::Headers(
            crate::HeaderError::TooManyFields
            | crate::HeaderError::NameTooLong
            | crate::HeaderError::ValueTooLong
            | crate::HeaderError::ListTooLarge,
        ) => NetworkErrorKind::ResourceLimit(crate::ResourceLimitKind::ResponseHead),
        _ => NetworkErrorKind::MalformedResponse,
    }
}
