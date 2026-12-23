//! Closed AK10 inventory shared with the catalogue compiler.
pub(crate) const IDS: &[&str] = &[
    "images/base-redirect",
    "images/corrupt",
    "images/fetch-failure",
    "images/jpeg-http-error",
    "images/media",
    "images/responsive",
    "images/simple-png",
    "images/unsupported",
];
pub(crate) const DECLARATION: usize = 16 * 1024;
pub(crate) const SNAPSHOT: usize = 64 * 1024;
pub(crate) const SECTIONS: &[&str] = &[
    "discovery",
    "selection",
    "fetch",
    "decoder",
    "decode",
    "intrinsic",
    "layout",
    "paint",
    "media",
    "posters",
];

use serde::Deserialize;

// Do not use an internally tagged enum here. Serde buffers its entire
// content before dispatch, including any oversized byte sequence.
fn bounded_sequence<'de, D, T, const MAX: usize>(d: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    use serde::de::{Error, SeqAccess, Visitor};
    struct Limited<T, const N: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const N: usize> Visitor<'de> for Limited<T, N> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "at most {N} image items")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let mut values = Vec::new();
            while values.len() < N {
                let Some(value) = seq.next_element()? else {
                    return Ok(values);
                };
                values.push(value);
            }
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(A::Error::custom("image collection limit"));
            }
            Ok(values)
        }
    }
    d.deserialize_seq(Limited::<T, MAX>(std::marker::PhantomData))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Images {
    pub(super) version: u8,
    pub(super) entry: String,
    pub(super) html: String,
    #[serde(deserialize_with = "bounded_sequence::<_, _, 8>")]
    pub(super) targets: Vec<String>,
    #[serde(deserialize_with = "image_routes")]
    pub(super) routes: Vec<ImageRoute>,
    pub(super) snapshot: String,
    pub(super) gate: bool,
}

// Presence matters even for fields that belong only to one response kind.
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}
fn image_routes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ImageRoute>, D::Error> {
    bounded_sequence::<_, _, { super::http::ROUTES - 1 }>(d)
}
fn image_bytes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
    bounded_sequence::<_, _, { super::http::BODY }>(d).map(Some)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RouteFields {
    kind: String,
    path: String,
    status: u16,
    #[serde(default, deserialize_with = "present")]
    mime: Option<String>,
    #[serde(default, deserialize_with = "image_bytes")]
    bytes: Option<Vec<u8>>,
    #[serde(default, deserialize_with = "present")]
    short: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    location: Option<String>,
}
impl TryFrom<RouteFields> for ImageRoute {
    type Error = &'static str;
    fn try_from(fields: RouteFields) -> Result<Self, Self::Error> {
        let RouteFields {
            kind,
            path,
            status,
            mime,
            bytes,
            short,
            location,
        } = fields;
        match (kind.as_str(), mime, bytes, short, location) {
            ("body", Some(mime), Some(bytes), Some(short), None) => Ok(Self::Body {
                path,
                status,
                mime,
                bytes,
                short,
            }),
            ("redirect", None, None, None, Some(location)) => Ok(Self::Redirect {
                path,
                status,
                location,
            }),
            _ => Err("invalid image response fields"),
        }
    }
}

#[derive(Deserialize)]
#[serde(try_from = "RouteFields")]
pub(super) enum ImageRoute {
    Body {
        path: String,
        status: u16,
        mime: String,
        bytes: Vec<u8>,
        short: bool,
    },
    Redirect {
        path: String,
        status: u16,
        location: String,
    },
}
