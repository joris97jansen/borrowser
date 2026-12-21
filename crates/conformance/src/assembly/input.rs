//! Embedded, finite HTTP inputs shared by catalogue generation and execution.
pub(crate) const DECLARATION: usize = 8 * 1024;
pub(crate) const BODY: usize = 4 * 1024;
pub(crate) const BODY_TOTAL: usize = 12 * 1024;
pub(crate) const EXPECTATION: usize = 32 * 1024;
pub(crate) const SNAPSHOT: usize = 16 * 1024;
pub(crate) const ROUTES: usize = 4;
pub(crate) const IDS: &[&str] = &[
    "assembly/base-url",
    "assembly/external-stylesheet",
    "assembly/failed-stylesheet",
    "assembly/inert-script",
    "assembly/inline-stylesheet",
    "assembly/invalid-css",
    "assembly/malformed-html",
    "assembly/mixed-stylesheets",
    "assembly/multiple-external-stylesheets",
    "assembly/redirected-document",
    "assembly/redirected-stylesheet",
    "assembly/simple-document",
    "assembly/unsupported-import",
    "assembly/unsupported-media",
];

#[derive(Clone, Copy, Debug, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Purpose {
    Html,
    Css,
    Image,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Embedded<T> {
    pub source: &'static str,
    pub sha256: &'static str,
    pub content: T,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AssemblyInput {
    pub entry: &'static str,
    pub routes: &'static [Route],
    pub opposed_completion: Option<(&'static str, &'static str)>,
    pub declaration: Embedded<&'static str>,
    pub snapshot: Embedded<&'static str>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Route {
    pub path: &'static str,
    pub reply: Reply,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum CssStatus {
    Ok,
    NotFound,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum RedirectStatus {
    Found,
    TemporaryRedirect,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Reply {
    Image {
        status: u16,
        mime: &'static str,
        bytes: &'static [u8],
        short: bool,
    },
    Html(Embedded<&'static [u8]>),
    Css {
        status: CssStatus,
        body: Embedded<&'static [u8]>,
    },
    Redirect {
        purpose: Purpose,
        status: RedirectStatus,
        location: &'static str,
    },
}

impl Reply {
    pub fn purpose(self) -> Purpose {
        match self {
            Self::Image { .. } => Purpose::Image,
            Self::Html(_) => Purpose::Html,
            Self::Css { .. } => Purpose::Css,
            Self::Redirect { purpose, .. } => purpose,
        }
    }

    pub fn status(self) -> u16 {
        match self {
            Self::Image { status, .. } => status,
            Self::Html(_)
            | Self::Css {
                status: CssStatus::Ok,
                ..
            } => 200,
            Self::Css {
                status: CssStatus::NotFound,
                ..
            } => 404,
            Self::Redirect {
                status: RedirectStatus::Found,
                ..
            } => 302,
            Self::Redirect {
                status: RedirectStatus::TemporaryRedirect,
                ..
            } => 307,
        }
    }

    pub fn body(self) -> Option<Embedded<&'static [u8]>> {
        match self {
            Self::Html(body) | Self::Css { body, .. } => Some(body),
            Self::Image { .. } | Self::Redirect { .. } => None,
        }
    }
}

fn token(value: &str) -> bool {
    !value.is_empty()
        && !matches!(value, "." | "..")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

pub(crate) fn fragment(value: &str) -> bool {
    value.len() <= 128 && token(value)
}

pub(crate) fn wire_path(value: &str) -> bool {
    value.len() <= 128
        && value
            .strip_prefix('/')
            .is_some_and(|p| p.split('/').all(token))
}

/// These paths are emitted verbatim as one header value. The closed alphabet
/// excludes control bytes, whitespace, authority and scheme syntax.
pub(crate) fn location(value: &str) -> bool {
    let (path, suffix) = value
        .split_once('#')
        .map_or((value, None), |(p, f)| (p, Some(f)));
    value.len() <= 128
        && path.strip_prefix('/').unwrap_or(path).split('/').all(token)
        && suffix.is_none_or(fragment)
}

pub(crate) fn schedules(id: &str) -> bool {
    matches!(
        id,
        "assembly/multiple-external-stylesheets" | "assembly/mixed-stylesheets"
    )
}

pub(crate) fn valid_source(id: &str, path: &str) -> bool {
    path.strip_prefix("fixtures/")
        .and_then(|path| path.strip_prefix(id))
        .and_then(|path| path.strip_prefix('/'))
        .is_some_and(token)
}
