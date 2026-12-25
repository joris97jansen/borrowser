use super::*;
use crate::page::image_discovery::debug::{
    ImageDiscoverySnapshot, ImageDiscoverySnapshotError, selection_with_test_output_bytes,
};
use addressing::{BrowserUrl, UrlFailureKind, UrlParseError};
use html::Node;

const BASE: &str = "https://example.test/dir/page?q=1#old";

fn document(markup: &str) -> Node {
    let output =
        html::parse_document(format!("<!doctype html>{markup}"), Default::default()).unwrap();
    let mut store = crate::dom_store::DomStore::new();
    let handle = DomHandle(1);
    let version = DomVersion::INITIAL;
    store.create(handle).unwrap();
    store
        .apply(handle, version, version.next(), &output.patches)
        .unwrap();
    store.materialize_owned(handle).unwrap()
}

fn addresses() -> DocumentAddressState {
    DocumentAddressState::new(BrowserUrl::parse(BASE).unwrap().url).unwrap()
}

fn environment(width: f32, dpr: f32) -> RenderingEnvironment {
    use crate::rendering::environment::{CssViewportSize, DevicePixelRatio, RenderingTarget};
    RenderingEnvironment {
        viewport: CssViewportSize::new(width, 480.0).unwrap(),
        dpr: DevicePixelRatio::new(dpr).unwrap(),
        target: RenderingTarget::Screen,
        color_bits: None,
    }
}

fn select<'a>(
    dom: &'a Node,
    addresses: &'a DocumentAddressState,
    limits: &SelectionLimits,
) -> Result<ImageSelectionBatch<'a>, ImageSelectionError> {
    select_document(
        dom,
        ImageSelectionDocument {
            identity: (7, 42, DomHandle(1), DomVersion(2)),
            addresses,
            environment: Some(environment(640.0, 1.0)),
        },
        limits,
    )
}

fn batch<'a>(dom: &'a Node, addresses: &'a DocumentAddressState) -> ImageSelectionBatch<'a> {
    select(dom, addresses, &SelectionLimits::default()).unwrap()
}

fn winner<'a>(selection: ImageSelection<'a>) -> SelectedImage<'a> {
    let ImageSelectionOutcome::Selected(winner) = selection.outcome() else {
        panic!("no winner")
    };
    winner
}

fn url<'a>(selected: &SelectedImage<'a>) -> &'a str {
    let SelectedAddress::Resolved { address, .. } = selected.address() else {
        panic!("address failed")
    };
    address.url().as_str()
}

#[test]
fn ak3_selection_fallback_and_src_presence() {
    let dom = document("<img><img src=''><img src=' &#9;&#12;'><img src=normal>");
    let addresses = addresses();
    let batch = batch(&dom, &addresses);
    let mut owners = batch.selections();
    for (input, disposition) in [
        (FallbackInput::Missing, FallbackDecision::Missing),
        (FallbackInput::Empty, FallbackDecision::Empty),
    ] {
        let selection = owners.next().unwrap();
        assert_eq!(
            (selection.fallback().input, selection.fallback().disposition),
            (input, disposition)
        );
        assert!(matches!(
            selection.outcome(),
            ImageSelectionOutcome::NoSupportedCandidate
        ));
    }
    let blank = owners.next().unwrap();
    assert_eq!(blank.fallback().input, FallbackInput::AsciiWhitespace);
    assert_eq!(blank.fallback().disposition, FallbackDecision::Selected);
    assert_eq!(url(&winner(blank)), "https://example.test/dir/page?q=1");
    assert_eq!(
        url(&winner(owners.next().unwrap())),
        "https://example.test/dir/normal"
    );
    assert_eq!(batch.jobs().len(), 2);

    // A frozen base can be opaque even though the document URL is HTTPS.
    let mut opaque_base = addresses.clone();
    opaque_base
        .select(Some((html::PatchKey(2), "about:blank".into())))
        .unwrap();
    let selected = select(&dom, &opaque_base, &SelectionLimits::default()).unwrap();
    assert_eq!(
        selected.document().addresses().active_base_url().as_str(),
        "about:blank"
    );
    assert!(matches!(
        winner(selected.selections().nth(2).unwrap()).address(),
        SelectedAddress::Failed(error) if error.kind == UrlFailureKind::InvalidInput(UrlParseError::RelativeAgainstOpaqueBase)
    ));
    assert_eq!(selected.jobs().len(), 0);
}

#[test]
fn ak3_selection_density_precedence_and_equal_ties() {
    let dom = document(concat!(
        "<img src=fallback srcset='plain, equal 1x'>",
        "<img src=fallback srcset='plain, high 2x'>",
        "<img src=fallback srcset='hi 2x'>",
        "<img srcset='hi 5x, nearer 1.5x, low .8x'>",
        "<img srcset='less .25x, first .75x, equal .75x, later .75x'>",
        "<img srcset='high 2x, equal 1x, other 1x, low .5x'>"
    ));
    let addresses = addresses();
    let batch = batch(&dom, &addresses);
    let expected = [
        ("plain", 1.0, FallbackDecision::SuppressedByExplicitOne),
        ("plain", 1.0, FallbackDecision::DuplicateDensity),
        ("fallback", 1.0, FallbackDecision::Selected),
        ("nearer", 1.5, FallbackDecision::Missing),
        ("first", 0.75, FallbackDecision::Missing),
        ("equal", 1.0, FallbackDecision::Missing),
    ];
    for (owner, (path, density, fallback)) in batch.selections().zip(expected) {
        assert_eq!(owner.fallback().disposition, fallback);
        let selected = winner(owner);
        assert!(url(&selected).ends_with(&format!("/{path}")));
        assert_eq!(selected.density(), density);
    }
    assert_eq!(batch.jobs().len(), expected.len());
    assert_eq!(
        batch
            .entries
            .iter()
            .filter(|&&e| e == CandidateDecision::DuplicateDensity)
            .count(),
        4
    );
}

#[test]
fn ak3_selection_zero_and_subnormal() {
    let dom = document(
        "<img srcset='first 0x, equal -0x'><img srcset='zero 0x, tiny 5e-324x, equal 5e-324x'>",
    );
    let addresses = addresses();
    let batch = batch(&dom, &addresses);
    let mut winners = batch.selections().map(winner);
    let zero = winners.next().unwrap();
    assert!(url(&zero).ends_with("/first"));
    assert_eq!(zero.density().to_bits(), 0);
    let tiny = winners.next().unwrap();
    assert!(url(&tiny).ends_with("/tiny"));
    assert_eq!(tiny.density().to_bits(), 1);
    assert_eq!(batch.jobs().len(), 2);
}

#[test]
fn ak3_selection_width_sizes_and_mixed_lists() {
    let dom = document(concat!(
        "<img src=width-fallback srcset='wide 100w' sizes='100vw'>",
        "<img src=mixed-fallback srcset='wide 100w, hi 2x' sizes>",
        "<img srcset='wide 100w, hi 2x' sizes='50vw'>",
        "<img srcset='wide 100w'>",
        "<picture><source srcset='wide 100w' sizes='100vw'><source srcset='usable 2x'><img src=own></picture>",
        "<picture><source srcset='wide 100w'><img src=own></picture>",
    ));
    let addresses = addresses();
    let batch = batch(&dom, &addresses);
    let urls: Vec<_> = batch.jobs().map(|job| job.address().url().path()).collect();
    assert_eq!(
        urls,
        [
            "/dir/wide",
            "/dir/hi",
            "/dir/hi",
            "/dir/wide",
            "/dir/wide",
            "/dir/wide"
        ]
    );
    assert_eq!(
        batch.selections().next().unwrap().fallback().disposition,
        FallbackDecision::SuppressedByWidth
    );
    assert_eq!(
        winner(batch.selections().last().unwrap()).density(),
        100.0 / 640.0
    );
    assert_ne!(
        batch.discovery.occurrences[0]
            .responsive()
            .sizes
            .authored()
            .presence(),
        "missing"
    );
}

#[test]
fn ak3_selection_picture_prefix_and_eligibility() {
    let dom = document(concat!(
        "<picture><source src=ignored><img src=early>",
        "<source srcset='left .5x'><img src=own srcset='own1 1x'>",
        "<source srcset='later 1x'><img src=own2><source srcset='trailing 1x'></picture>",
        "<div><source srcset='outside 1x'><img src=outside-own></div>",
    ));
    let addresses = addresses();
    let batch = batch(&dom, &addresses);
    let mut owners = batch.selections();
    let early = owners.next().unwrap();
    assert_eq!(
        early
            .preceding_sources()
            .map(|source| source.declaration.occurrence())
            .collect::<Vec<_>>(),
        [0]
    );
    assert!(url(&winner(early)).ends_with("/early"));
    let first = owners.next().unwrap();
    let second = owners.next().unwrap();
    assert_eq!(
        first
            .preceding_sources()
            .map(|source| source.declaration.occurrence())
            .collect::<Vec<_>>(),
        [0, 2]
    );
    assert_eq!(
        second
            .preceding_sources()
            .map(|source| source.declaration.occurrence())
            .collect::<Vec<_>>(),
        [0, 2, 4]
    );
    assert_eq!(first.fallback().disposition, FallbackDecision::Unconsidered);
    let first = winner(first);
    let second = winner(second);
    assert_eq!(first.source(), second.source());
    assert_eq!(first.source().kind(), ImageSourceKind::PictureSource);
    assert!(url(&first).ends_with("/left"));
    assert_eq!(first.density(), 0.5);
    assert!(url(&winner(owners.next().unwrap())).ends_with("/outside-own"));
    assert!(matches!(
        batch.sources[0].outcome,
        SourceOutcome::NoSupportedCandidate
    ));
    assert!(matches!(
        batch.sources[4].outcome,
        SourceOutcome::Unconsidered
    ));
    assert_eq!(batch.counts.source_evaluations, 2);
    assert_eq!(batch.entries[1], CandidateDecision::Unconsidered);
}

#[test]
fn ak3_selection_mime_and_media_matrix() {
    use MediaEligibility as M;
    use MimeEligibility as T;
    let addresses = addresses();
    for (markup, expected, supported) in [
        ("", T::Missing, true),
        (" type=''", T::Empty, false),
        (" type=' &#9;'", T::Invalid, false),
        (" type='IMAGE/PNG'", T::Png, true),
        (" type=' &#9;image/JpEg &#10;'", T::Jpeg, true),
        (" type='image&#47;jpeg'", T::Jpeg, true),
        (" type='image /png'", T::Invalid, false),
        (" type='image/ png'", T::Invalid, false),
        (" type='&#12;image/png'", T::Invalid, false),
        (" type='image/png&#12;'", T::Invalid, false),
        (" type='image/png;'", T::ParametersDeferred, false),
        (" type='image/png ;foo=bar'", T::ParametersDeferred, false),
        (" type='image/gif'", T::Unsupported, false),
        (" type='x/x!#$%&#38;&#39;*+-.^`_|~'", T::Unsupported, false),
        (" type='image/pñg;arbitrary'", T::Invalid, false),
    ] {
        let dom = document(&format!(
            "<picture><source srcset='source 2x'{markup}><img src=own></picture>"
        ));
        let batch = batch(&dom, &addresses);
        assert_eq!(batch.sources[0].mime, Some(expected), "{markup}");
        assert_eq!(
            url(&winner(batch.selections().next().unwrap())).ends_with("/source"),
            supported,
            "{markup}"
        );
    }
    for (markup, expected, applicable) in [
        ("", M::Missing, true),
        (" media=''", M::Empty, true),
        (" media=' &#9;&#12;'", M::AsciiWhitespace, true),
        (
            " media=all",
            M::Evaluated(css::media::MediaEvaluation {
                result: MediaResult::True,
                reason: None,
            }),
            true,
        ),
        (
            " media='(min-width: 1px)'",
            M::Evaluated(css::media::MediaEvaluation {
                result: MediaResult::True,
                reason: None,
            }),
            true,
        ),
        (
            " media='not (unknown-feature)'",
            M::Evaluated(css::media::MediaEvaluation {
                result: MediaResult::Unknown,
                reason: Some(css::media::MediaReason::UnknownFeature),
            }),
            false,
        ),
    ] {
        let dom = document(&format!(
            "<picture><source srcset='source 2x'{markup}><img src=own></picture>"
        ));
        let batch = batch(&dom, &addresses);
        assert_eq!(batch.sources[0].media, Some(expected));
        assert_eq!(batch.sources[0].mime.is_some(), applicable);
        assert_eq!(
            url(&winner(batch.selections().next().unwrap())).ends_with("/source"),
            applicable
        );
    }
}

#[test]
fn ak3_selection_malformed_recovery_and_no_candidate() {
    let dom = document(
        "<img srcset=', bad 2x 3x, valid 1.5x'><img src=fallback srcset='bad 0w'><img srcset='bad 2x 3x'>",
    );
    let addresses = addresses();
    let batch = batch(&dom, &addresses);
    assert_eq!(
        batch.entries,
        [
            CandidateDecision::Separator,
            CandidateDecision::Malformed,
            CandidateDecision::Selected,
            CandidateDecision::Malformed,
            CandidateDecision::Malformed
        ]
    );
    let mut owners = batch.selections();
    let first = winner(owners.next().unwrap());
    assert!(url(&first).ends_with("/valid"));
    assert_eq!(first.source().candidate_ordinal(), Some(1));
    assert!(url(&winner(owners.next().unwrap())).ends_with("/fallback"));
    assert!(matches!(
        owners.next().unwrap().outcome(),
        ImageSelectionOutcome::NoSupportedCandidate
    ));
}

#[test]
fn ak3_selection_winner_address_failure_and_capability() {
    let dom = document(concat!(
        "<picture><source srcset='https://[ .5x'><source srcset='later 1x'><img src=own></picture>",
        "<img src=own srcset='https://[ 1x, valid 2x'>",
        "<img src=own srcset='data:image/png;base64,abc 1x'>",
        "<img src=own srcset='ws://example.test/image 1x'>",
        "<img src=own srcset='ftp://example.test/image 1x'>",
        "<img src=own srcset='https://user:pass@example.test/image 1x'>",
    ));
    let addresses = addresses();
    let batch = batch(&dom, &addresses);
    let mut selected = batch.selections().map(winner);
    for expected in [ImageSourceKind::PictureSource, ImageSourceKind::ImgSrcset] {
        let winner = selected.next().unwrap();
        assert_eq!(winner.source().kind(), expected);
        assert!(matches!(winner.address(), SelectedAddress::Failed(failure)
            if failure.kind == UrlFailureKind::InvalidInput(UrlParseError::InvalidIpv6Address)));
    }
    for expected in [
        ResourceCapability::Deferred,
        ResourceCapability::Reserved,
        ResourceCapability::Unsupported,
    ] {
        assert!(
            matches!(selected.next().unwrap().address(), SelectedAddress::Resolved { retrieval, .. } if retrieval == expected)
        );
    }
    assert_eq!(batch.jobs().len(), 1);
    let job = batch.jobs().next().unwrap();
    assert_eq!(job.address().url().username(), "user");
    assert_eq!(job.address().url().password(), Some("pass"));
}

#[test]
fn ak3_selection_jobs_owner_order_provenance_and_keys() {
    let dom = document(concat!(
        "<img src='same#one'><img srcset='same#two 2x'>",
        "<picture><source width=20 srcset='same#two 2x'><img><img></picture>",
    ));
    let addresses = addresses();
    let batch = batch(&dom, &addresses);
    let owners: Vec<_> = batch
        .selections()
        .map(|selection| selection.owner())
        .collect();
    let jobs: Vec<_> = batch.jobs().collect();
    assert_eq!(
        jobs.iter().map(|job| job.owner()).collect::<Vec<_>>(),
        owners
    );
    assert!(owners.windows(2).all(|pair| pair[0] != pair[1]));
    for (job, (kind, density, fragment)) in jobs.iter().zip([
        (ImageSourceKind::ImgSrc, 1.0, "one"),
        (ImageSourceKind::ImgSrcset, 2.0, "two"),
        (ImageSourceKind::PictureSource, 2.0, "two"),
        (ImageSourceKind::PictureSource, 2.0, "two"),
    ]) {
        assert_eq!(
            job.document().identity(),
            (7, 42, DomHandle(1), DomVersion(2))
        );
        assert!(std::ptr::eq(job.document().addresses(), &addresses));
        assert_eq!(
            (
                job.source().kind(),
                job.density(),
                job.address().url().fragment()
            ),
            (kind, density, Some(fragment))
        );
        assert_eq!(
            job.address().retrieval_key().as_str(),
            "https://example.test/dir/same"
        );
        assert_eq!(
            job.source().candidate_ordinal(),
            (kind != ImageSourceKind::ImgSrc).then_some(0)
        );
    }
    assert_eq!(jobs[2].source(), jobs[3].source());
    assert_ne!(jobs[2].source().element(), jobs[2].owner());
    assert!(std::ptr::eq(jobs[2].address(), jobs[3].address()));
}

#[test]
fn ak3_selection_shared_prefix_work_and_storage() {
    use std::fmt::Write;
    let ordinary = "x 2x, ".repeat(1_024);
    let long_url = format!("{} 1x", "z".repeat(11 * 1_024));
    let winner = format!("{}{}", "x 2x, ".repeat(500), long_url);
    let mut markup = String::from("<picture>");
    for _ in 0..15 {
        write!(markup, "<source type=image/gif srcset='{ordinary}'>").unwrap();
    }
    // Keep this declaration under AK2's per-attribute cap, and bring it to
    // 1,024 entries without enlarging the shared winner address.
    write!(markup, "<source srcset='{winner}, {}'>", "x, ".repeat(523)).unwrap();
    markup.push_str(&"<img>".repeat(4_096));
    markup.push_str("</picture>");
    let dom = document(&markup);
    let addresses = addresses();
    let batch = batch(&dom, &addresses);
    assert_eq!(
        batch.discovery.counts[Limit::SourceAssociations as usize],
        65_536
    );
    assert_eq!(batch.counts.source_evaluations, 16);
    assert_eq!(batch.counts.entry_visits, 16_384);
    assert_eq!(batch.counts.ranked, 16_384);
    assert_eq!(batch.counts.rank_visits, 1_024);
    assert_eq!(batch.counts.attribute_bytes, 15 * "image/gif".len());
    assert_eq!(batch.counts.fallback_inspections, 0);
    assert!(
        batch.sources[..15]
            .iter()
            .all(|source| matches!(source.outcome, SourceOutcome::MimeIneligible))
    );
    let mut jobs = batch.jobs();
    assert_eq!(jobs.len(), 4_096);
    let first = jobs.next().unwrap();
    assert!(first.address().url().as_str().len() > 11 * 1_024);
    assert!(jobs.all(|job| job.owner() != first.owner() && std::ptr::eq(job.address(), first.address())));
    assert_eq!(batch.entries.len(), 16_384);
    assert_eq!(batch.owners.len(), 4_096);
    assert_eq!(batch.sources.len(), 4_112);
}

#[test]
fn ak3_selection_limits_overflow_and_reservation_are_atomic() {
    let dom = document(
        "<picture><source media=' ' type=image/gif srcset='a 2x'><img src=b srcset='c 2x'></picture>",
    );
    let addresses = addresses();
    let batch_bytes = 2 * size_of::<SourceDecision>()
        + size_of::<OwnerDecision>()
        + 2 * size_of::<CandidateDecision>()
        + size_of::<usize>();
    let peak_bytes = batch_bytes + size_of::<PictureProgress>() + 2 * size_of::<Rank>();
    let exact = SelectionLimits {
        occurrences: 2,
        groups: 1,
        sources: 1,
        owners: 1,
        jobs: 1,
        entries: 2,
        fallbacks: 1,
        attribute_bytes: 10,
        declaration_ranks: 2,
        ranks: 3,
        batch_bytes,
        selection_bytes: peak_bytes,
        fail_reservation: None,
    };
    assert_eq!(select(&dom, &addresses, &exact).unwrap().jobs().len(), 1);
    use SelectionLimit as L;
    for (limits, dimension, maximum) in [
        (
            SelectionLimits {
                occurrences: 1,
                ..exact
            },
            L::Occurrences,
            1,
        ),
        (SelectionLimits { groups: 0, ..exact }, L::Groups, 0),
        (
            SelectionLimits {
                sources: 0,
                ..exact
            },
            L::SourceEvaluations,
            0,
        ),
        (SelectionLimits { owners: 0, ..exact }, L::Owners, 0),
        (SelectionLimits { jobs: 0, ..exact }, L::Jobs, 0),
        (
            SelectionLimits {
                entries: 1,
                ..exact
            },
            L::Entries,
            1,
        ),
        (
            SelectionLimits {
                fallbacks: 0,
                ..exact
            },
            L::Fallbacks,
            0,
        ),
        (
            SelectionLimits {
                attribute_bytes: 9,
                ..exact
            },
            L::AttributeBytes,
            9,
        ),
        (
            SelectionLimits {
                declaration_ranks: 1,
                ..exact
            },
            L::DeclarationRanks,
            1,
        ),
        (SelectionLimits { ranks: 2, ..exact }, L::AggregateRanks, 2),
        (
            SelectionLimits {
                batch_bytes: batch_bytes - 1,
                ..exact
            },
            L::BatchBytes,
            batch_bytes - 1,
        ),
        (
            SelectionLimits {
                selection_bytes: peak_bytes - 1,
                ..exact
            },
            L::SelectionBytes,
            peak_bytes - 1,
        ),
    ] {
        assert_eq!(
            select(&dom, &addresses, &limits).err(),
            Some(ImageSelectionError::LimitExceeded { dimension, maximum })
        );
    }
    let mut full = usize::MAX;
    assert_eq!(
        charge(L::AggregateRanks, full, &mut full, 1),
        Err(ImageSelectionError::ArithmeticOverflow(L::AggregateRanks))
    );
    assert_eq!(
        charge_payload::<Rank>(L::SelectionBytes, usize::MAX, &mut 0, usize::MAX),
        Err(ImageSelectionError::ArithmeticOverflow(L::SelectionBytes))
    );
    use SelectionStorage as S;
    for storage in [
        S::Sources,
        S::Owners,
        S::Entries,
        S::Jobs,
        S::Groups,
        S::Ranking,
    ] {
        let limits = SelectionLimits {
            fail_reservation: Some(storage),
            ..exact
        };
        assert_eq!(
            select(&dom, &addresses, &limits).err(),
            Some(ImageSelectionError::ReservationFailed { storage })
        );
    }
    let two_jobs = document("<img src=first><img src=second>");
    let limited = SelectionLimits {
        jobs: 1,
        ..SelectionLimits::default()
    };
    assert_eq!(
        select(&two_jobs, &addresses, &limited).err(),
        Some(ImageSelectionError::LimitExceeded {
            dimension: L::Jobs,
            maximum: 1
        }),
    );
    println!(
        "AK3 record sizes: source={} owner={} group={} entry={} job={} rank={}",
        size_of::<SourceDecision>(),
        size_of::<OwnerDecision>(),
        size_of::<Option<usize>>(),
        size_of::<CandidateDecision>(),
        size_of::<usize>(),
        size_of::<Rank>()
    );
}

#[test]
fn ak3_selection_debug_redaction_and_omission() {
    let sensitive = "<img alt=SECRET-ALT srcset='https://USER:PASS@example.test/SECRET-PATH?SECRET-QUERY#SECRET-FRAG 1x'>";
    let markup = sensitive.repeat(40);
    let dom = document(&markup);
    let addresses = addresses();
    let result = select(&dom, &addresses, &SelectionLimits::default()).map(Some);
    let batch = result.as_ref().unwrap().as_ref().unwrap();
    assert_eq!(batch.jobs().len(), 40);
    let snapshot = ImageDiscoverySnapshot::new()
        .unwrap()
        .finish_selection(&result)
        .unwrap();
    assert_eq!(
        snapshot,
        ImageDiscoverySnapshot::new()
            .unwrap()
            .finish_selection(&result)
            .unwrap()
    );
    assert!(snapshot.contains("semantic-complete=true formatting-complete=false"));
    assert!(snapshot.contains("rows=64/80 diagnostics=32/40"));
    assert!(snapshot.contains("unissued-jobs=40"));
    assert!(snapshot.len() <= 16 * 1024);
    for sensitive in ["SECRET-", "USER", "PASS", "example.test"] {
        assert!(!snapshot.contains(sensitive));
    }
    let failed = select(&dom, &addresses, &SelectionLimits::without_owners()).map(Some);
    let snapshot = ImageDiscoverySnapshot::new()
        .unwrap()
        .finish_selection(&failed)
        .unwrap();
    assert!(matches!(
        failed,
        Err(ImageSelectionError::LimitExceeded {
            dimension: SelectionLimit::Owners,
            ..
        })
    ));
    assert!(snapshot.contains("semantic-complete=false"));
    assert!(snapshot.contains("rows=unavailable diagnostics=unavailable"));
    let small = document(concat!(
        "<picture><source media='(unknown-feature)' srcset='skip 2x'>",
        "<source srcset='https://USER:PASS@example.test/SECRET-PATH 1x, bad 2x 3x, wide 4294967296w'>",
        "<source srcset='later 1x'><img src='http://['></picture>",
    ));
    let complete = select(&small, &addresses, &SelectionLimits::default()).map(Some);
    let snapshot = ImageDiscoverySnapshot::new()
        .unwrap()
        .finish_selection(&complete)
        .unwrap();
    assert!(snapshot.contains("semantic-complete=true formatting-complete=true"));
    let mut previous = 0;
    for row in [
        "outcome=media-deferred",
        "decision=Unconsidered",
        "outcome=eligible",
        "decision=Selected",
        "ah=EmbeddedCredentials",
        "decision=Malformed",
        "decision=WidthOutOfRange",
        "outcome=unconsidered-after-earlier-source",
        "source-prefix=3 src=Present/Unconsidered/failed/",
    ] {
        let next = snapshot[previous..].find(row).expect(row);
        previous += next + row.len();
    }
    assert!(!snapshot.contains("SECRET-"));
    assert_eq!(
        selection_with_test_output_bytes(&complete, 1),
        Err(ImageDiscoverySnapshotError::OutputLimit),
    );
}

#[test]
fn aq7_shared_source_sizes_and_dpr_are_owner_relative() {
    let dom = document(concat!(
        "<picture><source srcset='small 400w, big 800w'>",
        "<img sizes='320px'><img sizes='600px'></picture>",
        "<picture><source srcset='small 400w, big 800w' sizes>",
        "<img sizes='320px'></picture>",
        "<img srcset='one 1x, two 2x, tie 2x'>",
    ));
    let addresses = addresses();
    for (dpr, names) in [
        (1.0, ["small", "big", "big", "one"]),
        (1.5, ["big", "big", "big", "two"]),
        (2.0, ["big", "big", "big", "two"]),
        (3.0, ["big", "big", "big", "two"]),
    ] {
        let batch = select_document(
            &dom,
            ImageSelectionDocument {
                identity: (7, 42, DomHandle(1), DomVersion(2)),
                addresses: &addresses,
                environment: Some(environment(800.0, dpr)),
            },
            &SelectionLimits::default(),
        )
        .unwrap();
        for (row, name) in batch.selections().zip(names) {
            assert_eq!(url(&winner(row)).rsplit('/').next(), Some(name));
        }
        let first = batch
            .selections()
            .next()
            .unwrap()
            .preceding_sources()
            .next()
            .unwrap();
        assert_eq!(
            first
                .declaration
                .entries()
                .filter(|entry| entry.disposition == CandidateDecision::Selected)
                .count(),
            1
        );
    }
}

#[test]
fn aq7_picture_media_recovers_a_matching_list_member_with_redacted_diagnostics() {
    let dom = document(concat!(
        "<picture><source media='(max-width: 20px)' srcset=small>",
        "<source media='screen and, (min-width: 640px)' srcset=wide>",
        "<source srcset=other><img src=fallback></picture>",
    ));
    let addresses = addresses();
    let batch = batch(&dom, &addresses);
    let owner = batch.selections().next().unwrap();
    assert!(url(&winner(owner)).ends_with("/wide"));
    assert!(matches!(
        batch.sources[0].outcome,
        SourceOutcome::MediaIneligible
    ));
    assert_eq!(batch.sources[1].media_diagnostics, 1);
    assert!(matches!(
        batch.sources[2].outcome,
        SourceOutcome::Unconsidered
    ));
}

#[test]
fn aq7_oversized_widths_do_not_read_sizes_or_displace_supported_winners() {
    let over_limit = format!("{}width: 1px{} 2px", "(".repeat(160), ")".repeat(160));
    let mut budget = MEDIA_WORK;
    assert_eq!(
        css::media::evaluate_source_size(&over_limit, None, &mut budget),
        Err(MediaEvaluationError::Incomplete)
    );
    let dom = document(&format!(
        concat!(
            "<img src=own srcset='oversized 4294967296w' sizes='{limit}'>",
            "<img src=loser srcset='density 1x, oversized 4294967296w' sizes='{limit}'>",
            "<picture><source srcset='oversized 4294967296w' sizes='{limit}'>",
            "<source srcset='later 1x'><img src=another-loser></picture>",
        ),
        limit = over_limit,
    ));
    let addresses = addresses();
    for facts in [None, Some(environment(640.0, 1.0))] {
        let batch = select_document(
            &dom,
            ImageSelectionDocument {
                identity: (7, 42, DomHandle(1), DomVersion(2)),
                addresses: &addresses,
                environment: facts,
            },
            &SelectionLimits::default(),
        )
        .unwrap();
        assert_eq!(batch.jobs().len(), 3);
        for (owner, selected) in batch.selections().zip(["own", "density", "later"]) {
            assert!(!owner.environment_sensitive());
            assert_eq!(url(&winner(owner)).rsplit('/').next(), Some(selected));
        }
        assert!(batch.sizes.iter().all(Option::is_none));
        for (occurrence, ordinal) in [(0, 0), (1, 1), (2, 0)] {
            let candidate = batch
                .declaration(occurrence)
                .unwrap()
                .entries()
                .nth(ordinal)
                .unwrap();
            assert_eq!(candidate.disposition, CandidateDecision::WidthOutOfRange);
        }
    }
}

#[test]
fn aq7_only_reached_eligible_picture_sizes_can_refuse_selection() {
    let over_limit = format!("{}width: 1px{} 2px", "(".repeat(160), ")".repeat(160));
    let mut budget = MEDIA_WORK;
    assert_eq!(
        css::media::evaluate_source_size(&over_limit, None, &mut budget),
        Err(MediaEvaluationError::Incomplete)
    );
    let addresses = addresses();
    let dom = document(&format!(
        concat!(
            "<picture><source media=print sizes='{limit}' srcset='wrong 2w'>",
            "<source type=image/gif sizes='{limit}' srcset='unsupported 2w'>",
            "<img src=fallback></picture>",
        ),
        limit = over_limit,
    ));
    let gated = batch(&dom, &addresses);
    assert!(url(&winner(gated.selections().next().unwrap())).ends_with("/fallback"));
    assert!(gated.sizes[0].is_none() && gated.sizes[1].is_none());

    let dom = document(&format!(
        concat!(
            "<picture><source srcset='first 2w'>",
            "<source sizes='{limit}' srcset='suffix 2w'>",
            "<img sizes=2px><img></picture>",
        ),
        limit = over_limit,
    ));
    let select_at = |width| {
        select_document(
            &dom,
            ImageSelectionDocument {
                identity: (7, 42, DomHandle(1), DomVersion(2)),
                addresses: &addresses,
                environment: Some(environment(width, 1.0)),
            },
            &SelectionLimits::default(),
        )
    };
    let wide = select_at(640.0).unwrap();
    assert_eq!(wide.counts.source_evaluations, 1);
    assert!(matches!(
        wide.sources[1].outcome,
        SourceOutcome::Unconsidered
    ));
    assert!(
        wide.selections()
            .all(|owner| url(&winner(owner)).ends_with("/first"))
    );
    // With no positive default source size, the second owner reaches the
    // suffix. Its parsing refusal must still abort the complete inventory.
    assert!(matches!(
        select_at(0.0),
        Err(ImageSelectionError::Media(MediaEvaluationError::Incomplete))
    ));
}

#[test]
fn aq7_picture_suffix_is_shared_by_only_the_owners_that_reach_it() {
    let addresses = addresses();
    let dom = document(concat!(
        "<picture><source srcset='inherited 2w'>",
        "<source srcset='suffix 3x'><img><img sizes=2px><img></picture>",
    ));
    let batch = select_document(
        &dom,
        ImageSelectionDocument {
            identity: (7, 42, DomHandle(1), DomVersion(2)),
            addresses: &addresses,
            environment: Some(environment(0.0, 1.0)),
        },
        &SelectionLimits::default(),
    )
    .unwrap();
    assert_eq!(batch.counts.source_evaluations, 2);
    for (owner, selected) in batch.selections().zip(["suffix", "inherited", "suffix"]) {
        assert_eq!(url(&winner(owner)).rsplit('/').next(), Some(selected));
    }
}

#[test]
fn aq7_fractional_viewport_size_keeps_exact_width_density_threshold() {
    let addresses = addresses();
    let dom = document("<img srcset='exact 9w, larger 18w' sizes='0.9vw'>");
    let batch = select_document(
        &dom,
        ImageSelectionDocument {
            identity: (7, 42, DomHandle(1), DomVersion(2)),
            addresses: &addresses,
            environment: Some(environment(1_000.0, 1.0)),
        },
        &SelectionLimits::default(),
    )
    .unwrap();
    let selected = winner(batch.selections().next().unwrap());
    assert!(url(&selected).ends_with("/exact"));
    assert_eq!(selected.density(), 1.0);
}
