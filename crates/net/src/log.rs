use crate::NetworkErrorKind;
use core_types::ResourceKind;
use std::{io::Write, sync::LazyLock};

static CACHE_DEBUG: LazyLock<bool> = LazyLock::new(|| {
    std::env::var_os("BORROWSER_HTTP_CACHE_DEBUG").is_some_and(|value| value == "1")
});

static COOKIE_DEBUG: LazyLock<bool> =
    LazyLock::new(|| std::env::var_os("BORROWSER_COOKIE_DEBUG").is_some_and(|value| value == "1"));

pub(crate) fn cookie_debug_enabled() -> bool {
    *COOKIE_DEBUG
}

pub(crate) fn log_cookie_decision(
    request_id: u64,
    kind: ResourceKind,
    decision: impl std::fmt::Display,
) {
    if !cookie_debug_enabled() {
        return;
    }
    let _ = writeln!(
        std::io::stderr().lock(),
        "[net][req={request_id}][{}][stage=cookies] {decision}",
        kind.as_str(),
    );
}

pub(crate) fn log_redirect_decision(
    request_id: u64,
    kind: ResourceKind,
    followed: usize,
    status: crate::HttpStatus,
    decision: &'static str,
) {
    let _ = writeln!(
        std::io::stderr().lock(),
        "{}",
        redirect_message(request_id, kind, followed, status, decision)
    );
}

fn redirect_message(
    request_id: u64,
    kind: ResourceKind,
    followed: usize,
    status: crate::HttpStatus,
    decision: &'static str,
) -> String {
    format!(
        "[net][req={request_id}][{}][stage=redirect][followed={followed}][status={}][decision={decision}]",
        kind.as_str(),
        status.code()
    )
}

pub(crate) fn log_cache_decision(
    request: &crate::FetchRequest,
    kind: ResourceKind,
    decision: impl std::fmt::Display,
) {
    if !*CACHE_DEBUG {
        return;
    }
    let _ = writeln!(
        std::io::stderr().lock(),
        "[net][req={}][{}][stage=http-cache][mode={}] {decision}",
        request.request_id(),
        kind.as_str(),
        request.cache_mode().as_str(),
    );
}

pub(crate) fn log_revalidation(
    request_id: u64,
    kind: ResourceKind,
    decision: impl std::fmt::Display,
) {
    if !*CACHE_DEBUG {
        return;
    }
    let _ = writeln!(
        std::io::stderr().lock(),
        "[net][req={request_id}][{}][stage=revalidation] {decision}",
        kind.as_str(),
    );
}

pub(crate) fn log_network_error(
    request_id: u64,
    kind: ResourceKind,
    stage: &'static str,
    category: NetworkErrorKind,
) {
    // Diagnostics are optional: an unavailable sink must not abort the worker
    // before its terminal network event is delivered.
    let _ = writeln!(
        std::io::stderr().lock(),
        "{}",
        network_error_message(request_id, kind, stage, category)
    );
}

fn network_error_message(
    request_id: u64,
    kind: ResourceKind,
    stage: &'static str,
    category: NetworkErrorKind,
) -> String {
    format!(
        "[net][req={request_id}][{}][{}][stage={stage}][category={category:?}]",
        kind.as_str(),
        kind.role_str(),
    )
}

#[cfg(test)]
mod redirect_tests {
    #[test]
    fn ai7_failure_diagnostic_has_literal_stage_and_category_fields() {
        assert_eq!(
            super::network_error_message(
                7,
                core_types::ResourceKind::Css,
                "body",
                crate::NetworkErrorKind::ResourceLimit(crate::ResourceLimitKind::EncodedBody)
            ),
            "[net][req=7][css][subresource][stage=body][category=ResourceLimit(EncodedBody)]"
        );
        assert_eq!(
            super::network_error_message(
                7,
                core_types::ResourceKind::Html,
                "acquisition",
                crate::NetworkErrorKind::Timeout
            ),
            "[net][req=7][html][top-level][stage=acquisition][category=Timeout]"
        );
    }
    #[test]
    fn ai6_redirect_diagnostic_has_fixed_structural_fields() {
        assert_eq!(
            super::redirect_message(
                7,
                core_types::ResourceKind::Html,
                2,
                crate::HttpStatus::try_from(302).unwrap(),
                "entered"
            ),
            "[net][req=7][html][stage=redirect][followed=2][status=302][decision=entered]"
        );
    }
}
