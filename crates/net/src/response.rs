use std::{fmt, sync::Arc};

use addressing::{BrowserUrl, ResourceAddress, ResourceKind, UrlFailure, UrlParseOutcome};

use crate::{
    ContentType, DeclaredContentLength, HeaderError, HttpHeaders, InvalidContentType, RedirectHop,
    ResponseContentDisposition, ResponseContentType,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponseAdmissionError {
    InvalidStatus,
    InformationalResponseUnsupported,
    IncompatibleOriginalScheme,
    MissingResponseUrl,
    InvalidResponseUrl,
    UnsupportedResponseScheme,
    HeaderValuesUnavailable,
    Headers(HeaderError),
}

impl fmt::Display for ResponseAdmissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Response admission failed: {self:?}")
    }
}
impl std::error::Error for ResponseAdmissionError {}

/// Valid HTTP status, including unknown codes within a recognized class.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct HttpStatus(u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpStatusClass {
    Informational,
    Successful,
    Redirection,
    ClientError,
    ServerError,
}

impl TryFrom<u16> for HttpStatus {
    type Error = ResponseAdmissionError;
    fn try_from(code: u16) -> Result<Self, Self::Error> {
        if !(100..=599).contains(&code) {
            return Err(ResponseAdmissionError::InvalidStatus);
        }
        Ok(Self(code))
    }
}
impl HttpStatus {
    pub const fn class(self) -> HttpStatusClass {
        match self.0 / 100 {
            1 => HttpStatusClass::Informational,
            2 => HttpStatusClass::Successful,
            3 => HttpStatusClass::Redirection,
            4 => HttpStatusClass::ClientError,
            _ => HttpStatusClass::ServerError,
        }
    }
    pub const fn code(self) -> u16 {
        self.0
    }
    pub const fn is_informational(self) -> bool {
        self.0 < 200
    }
    pub const fn is_success(self) -> bool {
        self.0 >= 200 && self.0 < 300
    }
    pub const fn is_http_error(self) -> bool {
        self.0 >= 400
    }
    pub const fn is_redirection(self) -> bool {
        self.0 >= 300 && self.0 < 400
    }
    pub const fn is_redirect(self) -> bool {
        matches!(self.0, 301 | 302 | 303 | 307 | 308)
    }
    pub const fn has_null_body(self) -> bool {
        self.is_informational() || matches!(self.0, 204 | 205 | 304)
    }
}
impl fmt::Debug for HttpStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HttpStatus({})", self.0)
    }
}

/// Immutable acquired response facts. Construction does not imply body completion,
/// backend admission, or suitability for a resource consumer.
#[derive(Clone, PartialEq, Eq)]
pub struct NetworkResponseInfo {
    facts: Arc<ResponseFacts>,
}

// Start, completion, failure context and retained consumers share immutable
// facts. This also keeps the existing bus/platform event envelopes compact.
#[derive(Clone, PartialEq, Eq)]
struct ResponseFacts {
    original_url: BrowserUrl,
    resource_kind: ResourceKind,
    requested_url: String,
    reported_response_url: Option<String>,
    response_url: Option<Result<UrlParseOutcome, UrlFailure>>,
    status: Option<HttpStatus>,
    cache: CacheState,
    headers: HttpHeaders,
    local_content_type: Option<String>,
    content_type: ResponseContentType,
    content_disposition: ResponseContentDisposition,
    declared_content_length: DeclaredContentLength,
    redirect_chain: Vec<RedirectHop>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CacheState {
    Uncached,
    Local,
    Revalidated,
}

impl NetworkResponseInfo {
    pub fn http(
        original_address: &ResourceAddress,
        requested_url: String,
        reported_response_url: Option<String>,
        status: HttpStatus,
        headers: HttpHeaders,
    ) -> Result<Self, ResponseAdmissionError> {
        if !matches!(original_address.url().scheme(), "http" | "https") {
            return Err(ResponseAdmissionError::IncompatibleOriginalScheme);
        }
        if status.is_informational() {
            return Err(ResponseAdmissionError::InformationalResponseUnsupported);
        }
        Ok(Self::new(
            original_address,
            requested_url,
            reported_response_url,
            Some(status),
            headers,
            None,
        ))
    }

    pub fn local_file(
        original_address: &ResourceAddress,
        requested_url: String,
        reported_response_url: Option<String>,
        content_type: Option<String>,
    ) -> Result<Self, ResponseAdmissionError> {
        if original_address.url().scheme() != "file" {
            return Err(ResponseAdmissionError::IncompatibleOriginalScheme);
        }
        // Local MIME is a loader fact, never a fabricated HTTP header.
        if let Some(value) = &content_type {
            let mut bounded = HttpHeaders::new();
            bounded
                .append("content-type", value.as_bytes())
                .map_err(ResponseAdmissionError::Headers)?;
        }
        Ok(Self::new(
            original_address,
            requested_url,
            reported_response_url,
            None,
            HttpHeaders::new(),
            content_type,
        ))
    }

    fn new(
        original_address: &ResourceAddress,
        requested_url: String,
        reported_response_url: Option<String>,
        status: Option<HttpStatus>,
        headers: HttpHeaders,
        local_content_type: Option<String>,
    ) -> Self {
        let response_url = reported_response_url.as_deref().map(BrowserUrl::parse);
        let content_type = if status.is_some() {
            ResponseContentType::extract(&headers)
        } else {
            ResponseContentType::local(local_content_type.as_deref())
        };
        let content_disposition = ResponseContentDisposition::extract(&headers);
        let declared_content_length = DeclaredContentLength::extract(&headers);
        Self {
            facts: Arc::new(ResponseFacts {
                original_url: original_address.url().clone(),
                resource_kind: original_address.kind(),
                requested_url,
                reported_response_url,
                response_url,
                status,
                cache: CacheState::Uncached,
                headers,
                local_content_type,
                content_type,
                content_disposition,
                declared_content_length,
                redirect_chain: Vec::new(),
            }),
        }
    }

    pub fn original_url(&self) -> &BrowserUrl {
        &self.facts.original_url
    }
    /// Actual original request purpose, never the runtime route or declared MIME.
    pub fn resource_kind(&self) -> ResourceKind {
        self.facts.resource_kind
    }
    pub fn content_type(&self) -> &ResponseContentType {
        &self.facts.content_type
    }
    /// Declared disposition type only; never a download or applicability decision.
    pub fn content_disposition(&self) -> ResponseContentDisposition {
        self.facts.content_disposition
    }
    pub fn declared_content_length(&self) -> DeclaredContentLength {
        self.facts.declared_content_length
    }
    /// Entered redirect acquisitions, not evidence of HTTP transmission. Empty
    /// on supplied/local metadata unless the production Fetch loop followed hops.
    pub fn redirect_chain(&self) -> &[RedirectHop] {
        &self.facts.redirect_chain
    }

    pub(crate) fn with_redirect_chain(mut self, hops: &[RedirectHop]) -> Self {
        // Copy-on-write: another observer may retain the acquired snapshot.
        // Selected Start/terminal events reuse the resulting immutable snapshot.
        Arc::make_mut(&mut self.facts).redirect_chain = hops.to_vec();
        self
    }
    pub fn requested_url(&self) -> &str {
        &self.facts.requested_url
    }
    pub fn reported_response_url(&self) -> Option<&str> {
        self.facts.reported_response_url.as_deref()
    }
    /// Acquired response provenance, final for a selected Start/Done response.
    /// Before selection, contextual Error may retain a redirect source response;
    /// this never invents a response URL for an unacquired destination.
    pub fn response_url(&self) -> Option<&Result<UrlParseOutcome, UrlFailure>> {
        self.facts.response_url.as_ref()
    }
    pub fn status(&self) -> Option<HttpStatus> {
        self.facts.status
    }
    pub fn status_code(&self) -> Option<u16> {
        self.facts.status.map(HttpStatus::code)
    }
    /// This effective representation was supplied by the cache after an HTTP 304.
    pub fn was_revalidated(&self) -> bool {
        self.facts.cache == CacheState::Revalidated
    }

    /// The effective response body was supplied by the HTTP cache.
    pub fn was_cached(&self) -> bool {
        self.facts.cache != CacheState::Uncached
    }

    pub(crate) fn with_local_cache(mut self) -> Self {
        Arc::make_mut(&mut self.facts).cache = CacheState::Local;
        self
    }

    pub(crate) fn with_revalidated_representation(
        mut self,
        status: HttpStatus,
        headers: HttpHeaders,
    ) -> Self {
        debug_assert_eq!(self.status_code(), Some(304));
        let facts = Arc::make_mut(&mut self.facts);
        facts.status = Some(status);
        facts.cache = CacheState::Revalidated;
        facts.content_type = ResponseContentType::extract(&headers);
        facts.content_disposition = ResponseContentDisposition::extract(&headers);
        facts.declared_content_length = DeclaredContentLength::extract(&headers);
        facts.headers = headers;
        self
    }

    /// Effective response fields. After validation these include stored
    /// representation fields and the merged 304 metadata.
    pub fn headers(&self) -> &HttpHeaders {
        &self.facts.headers
    }
    /// Per-field inspection only. Loader selection uses `content_type()`.
    pub fn declared_content_types(
        &self,
    ) -> impl Iterator<Item = Result<ContentType, InvalidContentType>> + '_ {
        self.facts
            .headers
            .values("content-type")
            .map(ContentType::parse)
    }
    pub(crate) fn validate_backend_http(&self) -> Result<(), ResponseAdmissionError> {
        match self.response_url() {
            None => Err(ResponseAdmissionError::MissingResponseUrl),
            Some(Err(_)) => Err(ResponseAdmissionError::InvalidResponseUrl),
            Some(Ok(parsed)) if !matches!(parsed.url.scheme(), "http" | "https") => {
                Err(ResponseAdmissionError::UnsupportedResponseScheme)
            }
            Some(Ok(_)) => Ok(()),
        }
    }
}

impl fmt::Debug for NetworkResponseInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let provenance = match self.response_url() {
            None => "missing",
            Some(Err(_)) => "invalid",
            Some(Ok(_)) => "parsed",
        };
        f.debug_struct("NetworkResponseInfo")
            .field("original_url", &"<redacted>")
            .field("requested_url", &"<redacted>")
            .field("response_url", &provenance)
            .field("status", &self.facts.status)
            .field("cache", &self.facts.cache)
            .field("headers", &self.facts.headers)
            .field("redirect_chain", &self.facts.redirect_chain)
            .field(
                "local_content_type_present",
                &self.facts.local_content_type.is_some(),
            )
            .field("resource_kind", &self.facts.resource_kind)
            .field("content_type", &self.facts.content_type)
            .field("content_disposition", &self.facts.content_disposition)
            .field(
                "declared_content_length",
                &self.facts.declared_content_length,
            )
            .field("status_class", &self.status().map(HttpStatus::class))
            .finish()
    }
}
