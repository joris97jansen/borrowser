//! Fetch-owned request admission, independent of I/O and Browser private state.
use addressing::{BrowserUrl, Origin, ResourceAddress, ResourceIdentityKey, ResourceKind};
use core_types::{RequestId, ResourceKind as ExecutionRoute};
use std::fmt;
use std::time::UNIX_EPOCH;

use crate::{
    HeaderError, HttpHeaders, NetworkPartitionKey, StorageContext, StorageKey,
    StorageRequestContext,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RequestMethod {
    Get,
}

impl TryFrom<&str> for RequestMethod {
    type Error = RequestAdmissionError;
    fn try_from(token: &str) -> Result<Self, Self::Error> {
        match token {
            "GET" => Ok(Self::Get),
            _ => Err(RequestAdmissionError::UnsupportedMethod),
        }
    }
}

/// HTTP cache policy for an admitted Fetch operation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CacheMode {
    #[default]
    Default,
    NoStore,
    Reload,
    NoCache,
    ForceCache,
}

impl CacheMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::NoStore => "no-store",
            Self::Reload => "reload",
            Self::NoCache => "no-cache",
            Self::ForceCache => "force-cache",
        }
    }
}

/// Fetch policy for sending cookies and accepting Set-Cookie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialsMode {
    Omit,
    SameOrigin,
    Include,
}

/// Follow within Fetch's bounded GET subset. No public policy override.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedirectPolicy {
    Follow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestAdmissionError {
    UnsupportedMethod,
    UnsupportedScheme,
    UrlCredentialsUnsupported,
    UnsupportedHeader,
    UnsupportedHeaderValue,
    RepeatedHeaderUnsupported,
    HeadersNotApplicable,
    Headers(HeaderError),
    IncompatibleExecutionRoute,
}

impl fmt::Display for RequestAdmissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fetch request rejected: {self:?}")
    }
}
impl std::error::Error for RequestAdmissionError {}

/// Immutable admitted request metadata. Producer purpose is not an execution
/// route. Browser command admission additionally validates route and attachment.
/// RequestId retains its existing navigation-generation meaning, not a globally
/// unique subresource identity. Missing source context is never inferred.
#[derive(Clone)]
pub struct FetchRequest {
    address: ResourceAddress,
    current_url: BrowserUrl,
    request_id: RequestId,
    method: RequestMethod,
    headers: HttpHeaders,
    initiator_url: Option<BrowserUrl>,
    requesting_origin: Option<Origin>,
    redirect_policy: RedirectPolicy,
    cache_mode: CacheMode,
    credentials_mode: CredentialsMode,
    storage: Option<(StorageContext, StorageRequestContext)>,
}

impl FetchRequest {
    pub fn try_new(
        request_id: RequestId,
        address: ResourceAddress,
        method: RequestMethod,
        mut headers: HttpHeaders,
        initiator_url: Option<BrowserUrl>,
        requesting_origin: Option<Origin>,
    ) -> Result<Self, RequestAdmissionError> {
        match address.url().scheme() {
            "http" | "https" => {
                if !address.url().username().is_empty() || address.url().password().is_some() {
                    return Err(RequestAdmissionError::UrlCredentialsUnsupported);
                }
                let mut accept = false;
                let mut language = false;
                for (name, value) in headers.iter() {
                    let seen = match name {
                        "accept" => &mut accept,
                        "accept-language" => &mut language,
                        _ => return Err(RequestAdmissionError::UnsupportedHeader),
                    };
                    if *seen {
                        return Err(RequestAdmissionError::RepeatedHeaderUnsupported);
                    }
                    *seen = true;
                    // ureq's request API uses strings and trims boundary OWS.
                    // Admit only values it can faithfully carry; preserve the
                    // broader byte representation for AI3, without conversion.
                    if !value.is_ascii()
                        || value.first().is_some_and(|b| matches!(b, b' ' | b'\t'))
                        || value.last().is_some_and(|b| matches!(b, b' ' | b'\t'))
                    {
                        return Err(RequestAdmissionError::UnsupportedHeaderValue);
                    }
                }
                if !accept {
                    headers
                        .append("accept", b"*/*")
                        .map_err(RequestAdmissionError::Headers)?;
                }
            }
            "file" if address.kind() == ResourceKind::FormAction => {
                return Err(RequestAdmissionError::UnsupportedScheme);
            }
            "file" => {
                if !headers.is_empty() {
                    return Err(RequestAdmissionError::HeadersNotApplicable);
                }
            }
            _ => return Err(RequestAdmissionError::UnsupportedScheme),
        }
        let credentials_mode = match address.kind() {
            ResourceKind::Document | ResourceKind::Hyperlink | ResourceKind::FormAction => {
                CredentialsMode::Include
            }
            _ => CredentialsMode::SameOrigin,
        };
        Ok(Self {
            current_url: address.url().clone(),
            address,
            request_id,
            method,
            headers,
            initiator_url,
            requesting_origin,
            redirect_policy: RedirectPolicy::Follow,
            cache_mode: CacheMode::Default,
            credentials_mode,
            storage: None,
        })
    }

    pub fn with_cache_mode(mut self, mode: CacheMode) -> Self {
        self.cache_mode = mode;
        self
    }

    pub fn cache_mode(&self) -> CacheMode {
        self.cache_mode
    }

    pub fn with_credentials_mode(mut self, mode: CredentialsMode) -> Self {
        self.credentials_mode = mode;
        self
    }

    pub fn credentials_mode(&self) -> CredentialsMode {
        self.credentials_mode
    }

    /// Attach the Browser-selected namespace and top-level context at issuance.
    pub fn with_storage_context(
        mut self,
        storage: StorageContext,
        context: StorageRequestContext,
    ) -> Self {
        self.storage = Some((storage, context));
        self
    }

    pub fn storage_context(&self) -> Option<&StorageContext> {
        self.storage.as_ref().map(|(storage, _)| storage)
    }

    pub(crate) fn storage_request_context(&self) -> Option<StorageRequestContext> {
        self.storage.as_ref().map(|(_, context)| *context)
    }

    pub fn network_partition_key(&self) -> Option<NetworkPartitionKey> {
        let (storage, context) = self.storage.as_ref()?;
        if !matches!(self.current_url.scheme(), "http" | "https") {
            return None;
        }
        let top_level = match context {
            StorageRequestContext::TopLevelNavigation
            | StorageRequestContext::TopLevelHistoryNavigation => self.current_url.url_origin(),
            StorageRequestContext::TopLevelDocument => self.requesting_origin.as_ref()?.clone(),
        };
        NetworkPartitionKey::new(storage.boundary().clone(), top_level)
    }

    pub fn storage_key(&self) -> Option<StorageKey> {
        StorageKey::new(self.network_partition_key()?, self.current_url.url_origin())
    }

    /// Internal diagnostic. Origin Debug redacts host values and opaque identity.
    pub fn storage_debug_snapshot(&self) -> String {
        let Some((storage, context)) = &self.storage else {
            return "storage boundary=unavailable".into();
        };
        let boundary = storage.boundary();
        let clock = storage.clock_kind();
        let key = self.storage_key();
        let partition = key.as_ref().map(StorageKey::partition);
        let same_origin_as_top_level = key
            .as_ref()
            .map(|key| key.origin() == key.partition().top_level_origin());
        let (sign, offset) = match storage.now().duration_since(UNIX_EPOCH) {
            Ok(offset) => ("", offset),
            Err(error) => ("-", error.duration()),
        };
        format!(
            "storage boundary={boundary:?}\ncontext={context:?}\nnetwork_partition_key={partition:?}\nstorage_key={key:?}\nsame_origin_as_top_level={same_origin_as_top_level:?}\nclock={clock} unix_time={sign}{}.{:09}",
            offset.as_secs(),
            offset.subsec_nanos()
        )
    }

    pub fn address(&self) -> &ResourceAddress {
        &self.address
    }
    pub fn original_url(&self) -> &BrowserUrl {
        self.address.url()
    }
    /// Complete current admitted attempt target; original issuance stays intact.
    pub fn current_url(&self) -> &BrowserUrl {
        &self.current_url
    }
    pub fn request_id(&self) -> RequestId {
        self.request_id
    }
    pub fn method(&self) -> RequestMethod {
        self.method
    }
    pub fn headers(&self) -> &HttpHeaders {
        &self.headers
    }
    pub fn initiator_url(&self) -> Option<&BrowserUrl> {
        self.initiator_url.as_ref()
    }
    pub fn requesting_origin(&self) -> Option<&Origin> {
        self.requesting_origin.as_ref()
    }
    pub fn redirect_policy(&self) -> RedirectPolicy {
        self.redirect_policy
    }
    /// GET has no body; there is no body input or mutable body state in AI2.
    pub fn has_body(&self) -> bool {
        false
    }

    pub fn transport_target(&self) -> ResourceIdentityKey {
        self.current_url.retrieval_key()
    }

    /// Fetch adds validators only to the selected HTTP attempt. Public request
    /// admission remains limited to producer-supplied negotiation fields.
    pub(crate) fn for_revalidation(
        &self,
        etag: Option<&[u8]>,
        modified: Option<&[u8]>,
    ) -> Result<Option<Self>, HeaderError> {
        if etag.is_none() && modified.is_none() {
            return Ok(None);
        }
        let mut request = self.clone();
        for (name, value) in [("if-none-match", etag), ("if-modified-since", modified)] {
            if let Some(value) = value {
                request.headers.append(name, value)?;
            }
        }
        Ok(Some(request))
    }

    /// Only Fetch can attach the jar's bounded cookie string to the wire request.
    pub(crate) fn for_cookie_header(&self, value: &[u8]) -> Self {
        let mut request = self.clone();
        request
            .headers
            .append("cookie", value)
            .expect("bounded jar-generated header");
        request
    }

    /// Apply Fetch-owned wire policy to an attempt, after local cache lookup.
    /// The original request retains its admitted negotiation fields.
    pub(crate) fn for_network_cache_mode(&self, attempt: Option<Self>) -> Option<Self> {
        let control: &[u8] = match self.cache_mode {
            CacheMode::NoCache => b"max-age=0",
            CacheMode::NoStore | CacheMode::Reload => b"no-cache",
            CacheMode::Default | CacheMode::ForceCache => return attempt,
        };
        let mut request = attempt.unwrap_or_else(|| self.clone());
        if matches!(self.cache_mode, CacheMode::NoStore | CacheMode::Reload) {
            request
                .headers
                .append("pragma", b"no-cache")
                .expect("bounded Fetch-generated header");
        }
        request
            .headers
            .append("cache-control", control)
            .expect("bounded Fetch-generated header");
        Some(request)
    }

    /// Derive the next HTTP attempt without changing original correlation or
    /// restoring metadata from an earlier hop. Callers cannot mutate requests.
    pub(crate) fn for_redirect(&self, target: BrowserUrl) -> Result<Self, RequestAdmissionError> {
        if !matches!(target.scheme(), "http" | "https") {
            return Err(RequestAdmissionError::UnsupportedScheme);
        }
        if !target.username().is_empty() || target.password().is_some() {
            return Err(RequestAdmissionError::UrlCredentialsUnsupported);
        }
        Ok(Self {
            current_url: target,
            ..self.clone()
        })
    }

    /// Existing execution/limit routes, not a general Fetch destination model.
    pub fn validate_route(&self, route: ExecutionRoute) -> Result<(), RequestAdmissionError> {
        match (self.address.kind(), route) {
            (
                ResourceKind::Document | ResourceKind::Hyperlink | ResourceKind::FormAction,
                ExecutionRoute::Html,
            )
            | (ResourceKind::Stylesheet, ExecutionRoute::Css)
            | (ResourceKind::Image, ExecutionRoute::Image) => Ok(()),
            _ => Err(RequestAdmissionError::IncompatibleExecutionRoute),
        }
    }

    /// Original event-correlation projection, independent of current targeting.
    /// Keep CSS's exact fragmentless issued
    /// provenance and complete document/image lookup strings unchanged.
    pub fn legacy_issued_url(
        &self,
        route: ExecutionRoute,
    ) -> Result<String, RequestAdmissionError> {
        self.validate_route(route)?;
        Ok(match route {
            ExecutionRoute::Css => self.address.retrieval_key().as_str().to_owned(),
            ExecutionRoute::Html | ExecutionRoute::Image => self.original_url().as_str().to_owned(),
        })
    }
}

impl fmt::Debug for FetchRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FetchRequest")
            .field("request_id", &self.request_id)
            .field("address", &"<redacted>")
            .field("purpose", &self.address.kind())
            .field("current_url", &"<redacted>")
            .field("method", &self.method)
            .field("headers", &self.headers)
            .field(
                "initiator_url",
                &self.initiator_url.as_ref().map(|_| "<redacted>"),
            )
            .field("requesting_origin", &self.requesting_origin)
            .field("redirect_policy", &self.redirect_policy)
            .field("cache_mode", &self.cache_mode.as_str())
            .field("credentials_mode", &self.credentials_mode)
            .field("body", &"absent")
            .finish()
    }
}
