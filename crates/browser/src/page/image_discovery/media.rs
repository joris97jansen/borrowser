//! Static HTML media is a companion to image selection. Only a poster
//! produces a winner. Deferred references never become acquisition inputs.
use super::selection::{FallbackInput, MimeEligibility, mime_eligibility};
use super::*;
use addressing::UrlFailureKind;

const OWNERS: usize = 4096;
const RECORDS: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Owners,
    Records,
    Attachments,
    Allocation,
    Discovery(ImageDiscoveryError),
}

impl From<ImageDiscoveryError> for Refusal {
    fn from(error: ImageDiscoveryError) -> Self {
        Self::Discovery(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Video,
    Audio,
    Source,
    Track,
}

#[derive(Default)]
struct Descriptor<'a> {
    src: Option<&'a str>,
    mime: Option<&'a str>,
    media: Option<&'a str>,
    poster: Option<&'a str>,
    width: Option<&'a str>,
    height: Option<&'a str>,
}

struct PendingRow<'a> {
    element: &'a ElementNode,
    role: Role,
    parent: Option<usize>,
    before: usize,
    attrs: Descriptor<'a>,
}

impl PendingRow<'_> {
    fn scan(&mut self, c: &mut Collector<'_, '_>) -> Result<(), ImageDiscoveryError> {
        c.charge(Limit::Attributes, self.element.attributes().len())?;
        let a = &mut self.attrs;
        for attribute in self.element.attributes() {
            if attribute.name().namespace() != AttributeNamespace::None {
                continue;
            }
            let slot = match attribute.name().local_name() {
                "src" => &mut a.src,
                "type" if self.role == Role::Source => &mut a.mime,
                "media" if self.role == Role::Source => &mut a.media,
                "poster" if self.role == Role::Video => &mut a.poster,
                "width" if self.role == Role::Video => &mut a.width,
                "height" if self.role == Role::Video => &mut a.height,
                _ => continue,
            };
            slot.get_or_insert(attribute.value());
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Pending<'a> {
    rows: Vec<PendingRow<'a>>,
    owners: usize,
    failure: Option<Refusal>,
}

#[derive(Default)]
pub(crate) struct Inventory<'a> {
    pub(crate) videos: Vec<Video<'a>>,
    pub(crate) evidence: Evidence,
}

pub(crate) struct Video<'a> {
    pub(crate) owner: Id,
    pub(crate) occurrence: usize,
    pub(crate) before: usize,
    pub(crate) dimensions: (Option<&'a str>, Option<&'a str>),
    pub(super) poster: Option<(&'a str, ImageAddress)>,
}

#[derive(Default)]
pub(crate) struct Evidence {
    pub(crate) rows: Vec<Record>,
    pub(crate) failure: Option<Refusal>,
    pub(crate) deferred_failure: Option<Refusal>,
    pub(crate) diagnostics: Vec<UrlDiagnostic>,
}

pub(crate) struct Record {
    pub(crate) element: Id,
    pub(crate) role: Role,
    pub(crate) parent: Option<usize>,
    pub(crate) attachment: Option<usize>,
    pub(crate) poster: Option<Reference>,
    pub(crate) deferred: Option<Deferred>,
}

pub(crate) struct Deferred {
    pub(crate) reference: Reference,
    pub(crate) shadowed: bool,
    pub(crate) mime: MimeEligibility,
    pub(crate) media: FallbackInput,
}

pub(crate) struct Reference {
    pub(crate) input: FallbackInput,
    pub(crate) outcome: Option<Result<ResourceCapability, UrlFailureKind>>,
    pub(crate) diagnostics: Range<usize>,
}

fn presence(value: Option<&str>) -> FallbackInput {
    match value {
        None => FallbackInput::Missing,
        Some("") => FallbackInput::Empty,
        Some(s) if s.bytes().all(ascii_whitespace) => FallbackInput::AsciiWhitespace,
        Some(_) => FallbackInput::Present,
    }
}

fn reserve<T>(rows: &mut Vec<T>, count: usize) -> Result<(), Refusal> {
    rows.len()
        .checked_add(count)
        .and_then(|total| total.checked_mul(size_of::<T>()))
        .ok_or(Refusal::Allocation)?;
    rows.try_reserve_exact(count)
        .map_err(|_| Refusal::Allocation)
}

impl Evidence {
    fn reference(
        &mut self,
        value: Option<&str>,
        resolved: Option<&ImageAddress>,
    ) -> Result<Reference, Refusal> {
        let start = self.diagnostics.len();
        if let Some(address) = resolved {
            let notices = address.diagnostics();
            self.diagnostics
                .try_reserve(notices.len())
                .map_err(|_| Refusal::Allocation)?;
            self.diagnostics.extend_from_slice(notices);
        }
        Ok(Reference {
            input: presence(value),
            outcome: resolved.map(|address| match address {
                ImageAddress::Resolved { retrieval, .. } => Ok(*retrieval),
                ImageAddress::Failed(failure) => Err(failure.kind),
            }),
            diagnostics: start..self.diagnostics.len(),
        })
    }
}

impl<'a> Pending<'a> {
    pub(super) fn observe(
        &mut self,
        element: &'a ElementNode,
        parent: Option<usize>,
        before: usize,
    ) -> Option<usize> {
        if self.failure.is_some() {
            return None;
        }
        let name = element.expanded_name();
        let role = if name.is(ElementNamespace::Html, "video") {
            Role::Video
        } else if name.is(ElementNamespace::Html, "audio") {
            Role::Audio
        } else if parent.is_some() && name.is(ElementNamespace::Html, "source") {
            Role::Source
        } else if parent.is_some() && name.is(ElementNamespace::Html, "track") {
            Role::Track
        } else {
            return None;
        };
        let owner = matches!(role, Role::Audio | Role::Video);
        let index = self.rows.len();
        if owner && self.owners == OWNERS {
            self.failure = Some(Refusal::Owners);
            return None;
        }
        if index == RECORDS {
            self.failure = Some(Refusal::Records);
            return None;
        }
        if index == self.rows.capacity()
            && reserve(&mut self.rows, index.max(4).min(RECORDS - index)).is_err()
        {
            self.failure = Some(Refusal::Allocation);
            return None;
        }
        self.owners += usize::from(owner);
        self.rows.push(PendingRow {
            element,
            role,
            parent: if owner { None } else { parent },
            before,
            attrs: Descriptor::default(),
        });
        owner.then_some(index)
    }

    pub(super) fn resolve(mut self, collector: &mut Collector<'a, '_>) -> Inventory<'a> {
        let mut result = Inventory::default();
        if let Err(failure) = self.prepare(collector, &mut result) {
            return Inventory {
                evidence: Evidence {
                    failure: Some(failure),
                    ..Default::default()
                },
                ..Default::default()
            };
        }
        // A deferred AH/attribute refusal cannot revoke an admitted poster.
        let evidence = &mut result.evidence;
        let poster_notices = evidence.diagnostics.len();
        if let Err(failure) = self.deferred(collector, evidence) {
            evidence.deferred_failure = Some(failure);
            evidence.diagnostics.truncate(poster_notices);
            for row in &mut evidence.rows {
                row.deferred = None;
            }
        }
        result
    }

    fn prepare(
        &mut self,
        c: &mut Collector<'a, '_>,
        out: &mut Inventory<'a>,
    ) -> Result<(), Refusal> {
        if let Some(reason) = self.failure {
            return Err(reason);
        }
        reserve(&mut out.evidence.rows, self.rows.len())?;
        reserve(
            &mut out.videos,
            self.rows
                .iter()
                .filter(|row| row.role == Role::Video)
                .count(),
        )?;
        for (occurrence, row) in self.rows.iter_mut().enumerate() {
            check_identity(row.element.id())?;
            let mut record = Record {
                element: row.element.id(),
                role: row.role,
                parent: row.parent,
                attachment: None,
                poster: None,
                deferred: None,
            };
            if row.role == Role::Video {
                row.scan(c)?;
                let a = &row.attrs;
                charge(c, [a.poster, a.width, a.height])?;
                let poster = a
                    .poster
                    .filter(|s| !s.is_empty())
                    .map(|s| c.resolve(s).map(|address| (s, address)))
                    .transpose()?;
                record.poster = Some(
                    out.evidence
                        .reference(a.poster, poster.as_ref().map(|(_, address)| address))?,
                );
                record.attachment = Some(
                    row.before
                        .checked_add(out.videos.len())
                        .ok_or(Refusal::Attachments)?,
                );
                out.videos.push(Video {
                    owner: row.element.id(),
                    occurrence,
                    before: row.before,
                    dimensions: (a.width, a.height),
                    poster,
                });
            }
            out.evidence.rows.push(record);
        }
        Ok(())
    }

    fn deferred(&mut self, c: &mut Collector<'a, '_>, out: &mut Evidence) -> Result<(), Refusal> {
        for row in &mut self.rows {
            if row.role != Role::Video {
                row.scan(c)?;
            }
        }
        for (index, row) in self.rows.iter().enumerate() {
            let a = &row.attrs;
            charge(c, [a.src, a.mime, a.media])?;
            let address = a
                .src
                .filter(|s| !s.is_empty())
                .map(|s| c.resolve_kind(s, ResourceKind::Media))
                .transpose()?;
            let reference = out.reference(a.src, address.as_ref())?;
            let mime = match mime_eligibility(&DeferredAttribute::new(a.mime)) {
                MimeEligibility::Png | MimeEligibility::Jpeg => MimeEligibility::Unsupported,
                other => other,
            };
            out.rows[index].deferred = Some(Deferred {
                reference,
                mime,
                media: presence(a.media),
                shadowed: row.role == Role::Source
                    && row.parent.is_some_and(|p| self.rows[p].attrs.src.is_some()),
            });
        }
        Ok(())
    }
}

fn charge(c: &mut Collector<'_, '_>, values: [Option<&str>; 3]) -> Result<(), ImageDiscoveryError> {
    for value in values.into_iter().flatten() {
        c.limits.admit(Limit::AttributeBytes, 0, value.len())?;
        c.charge(Limit::TotalAttributeBytes, value.len())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use html::internal::{html_name, node_element_from_parts, unqualified_attribute};
    fn doc(children: Vec<Node>) -> Node {
        Node::Document {
            id: Id(1),
            doctype: None,
            children,
        }
    }
    fn node(index: usize, name: &str, attrs: &[(&str, &str)], children: Vec<Node>) -> Node {
        node_element_from_parts(
            Id(u32::try_from(index + 2).unwrap()),
            html_name(name),
            attrs
                .iter()
                .map(|(k, v)| unqualified_attribute(k, *v))
                .collect(),
            vec![],
            children,
        )
    }
    #[test]
    fn ak9_media_owner_and_record_caps_reject_incomplete_inventories() {
        let base = BrowserUrl::parse("https://example.test/").unwrap().url;
        let limits = ImageDiscoveryLimits::default();
        for over in [0, 1] {
            let owners = doc((0..OWNERS + over)
                .map(|i| node(i, "audio", &[], vec![]))
                .collect());
            let inventory = discover_html_images(&owners, &base, &limits).unwrap().media;
            assert_eq!(
                inventory.evidence.failure,
                (over == 1).then_some(Refusal::Owners)
            );
            assert_eq!(
                inventory.evidence.rows.len(),
                if over == 0 { OWNERS } else { 0 }
            );
            let children = (1..RECORDS + over)
                .map(|i| node(i, "source", &[("src", "a")], vec![]))
                .collect();
            let records = doc(vec![node(0, "video", &[("poster", "p")], children)]);
            let inventory = discover_html_images(&records, &base, &limits)
                .unwrap()
                .media;
            assert_eq!(
                inventory.evidence.failure,
                (over == 1).then_some(Refusal::Records)
            );
            assert_eq!(
                inventory.evidence.rows.len(),
                if over == 0 { RECORDS } else { 0 }
            );
            assert_eq!(inventory.videos.len(), 1 - over);
        }
    }

    #[test]
    fn ak9_media_uses_only_remaining_image_budgets_and_isolates_deferred_refusal() {
        use Limit::*;
        let base = BrowserUrl::parse("https://example.test/").unwrap().url;
        let token = " p ";
        let result = base.resolve(token).unwrap();
        let image = || node(0, "img", &[("src", "i")], vec![]);
        let mixed = doc(vec![
            image(),
            node(
                1,
                "video",
                &[("poster", token)],
                vec![node(2, "track", &[("src", "q")], vec![])],
            ),
        ]);
        // All ordinary children count toward traversal, even non-image nodes.
        let ordinary = doc(vec![
            image(),
            node(1, "div", &[], vec![node(2, "span", &[], vec![])]),
        ]);
        let counts = discover_html_images(&ordinary, &base, &Default::default())
            .unwrap()
            .counts;
        assert_eq!(counts[Nodes as usize], 4);
        let pair = base.as_str().len() + token.len();
        let size = result.url.as_str().len();
        for (limit, exact) in [
            (Attributes, 3),
            (AttributeBytes, token.len()),
            (TotalAttributeBytes, 1 + token.len() + 1),
            (AhInputBytes, pair),
            (TotalAhInputBytes, pair + 2 * (base.as_str().len() + 1)),
            (TotalAhResultBytes, 3 * size),
            (AhDiagnostics, result.diagnostics.len()),
        ] {
            let mut limits = ImageDiscoveryLimits::default();
            limits.0[limit as usize] = exact;
            let good = discover_html_images(&mixed, &base, &limits).unwrap();
            assert_eq!(good.counts, counts);
            assert_eq!(good.media.evidence.failure, None);
            assert_eq!(good.media.evidence.deferred_failure, None);
            assert_eq!(good.media.videos.len(), 1);
            limits.0[limit as usize] = exact - 1;
            let refused = discover_html_images(&mixed, &base, &limits).unwrap();
            assert_eq!(refused.counts, counts);
            let e = &refused.media.evidence;
            let deferred = matches!(
                limit,
                Attributes | TotalAttributeBytes | TotalAhInputBytes | TotalAhResultBytes
            );
            assert_eq!(e.deferred_failure.is_some(), deferred, "{limit:?}");
            assert_eq!(e.failure.is_some(), !deferred, "{limit:?}");
            assert_eq!(refused.media.videos.len(), usize::from(deferred));
        }
        let opaque = BrowserUrl::parse("custom:opaque").unwrap().url;
        let dom = doc(vec![node(3, "video", &[("poster", "relative")], vec![])]);
        let inventory = discover_html_images(&dom, &opaque, &Default::default()).unwrap();
        assert!(
            matches!(&inventory.media.videos[0].poster, Some((_, ImageAddress::Failed(f))) if f.base.as_ref() == Some(&opaque))
        );
    }
}
