use super::*;
use addressing::{UrlFailureKind, UrlParseError};

const BASE: &str = "https://example.test/dir/page?q=1#initial";

fn url(value: &str) -> BrowserUrl {
    BrowserUrl::parse(value).unwrap().url
}

fn document(markup: &str) -> Node {
    let output =
        html::parse_document(format!("<!doctype html>{markup}"), Default::default()).unwrap();
    let mut store = crate::dom_store::DomStore::new();
    let handle = core_types::DomHandle(1);
    let version = core_types::DomVersion::INITIAL;
    store.create(handle).unwrap();
    store
        .apply(handle, version, version.next(), &output.patches)
        .unwrap();
    store.materialize_owned(handle).unwrap()
}

fn discover<'a>(document: &'a Node, base: &'a BrowserUrl) -> ImageDiscovery<'a> {
    discover_html_images(document, base, &ImageDiscoveryLimits::default()).unwrap()
}

fn owners<'a, 'dom>(inventory: &'a ImageDiscovery<'dom>) -> Vec<&'a ImageOwner<'dom>> {
    inventory
        .occurrences
        .iter()
        .filter_map(|record| match record {
            ImageOccurrence::Img(owner) => Some(owner),
            ImageOccurrence::PictureSource(_) => None,
        })
        .collect()
}

fn find_id<'dom>(node: &'dom Node, value: &str) -> Option<&'dom Node> {
    if node.attr("id") == Some(value) {
        return Some(node);
    }
    node.children()?
        .iter()
        .find_map(|child| find_id(child, value))
}

fn resolved(address: &ImageAddress) -> (&ResourceAddress, ResourceCapability) {
    let ImageAddress::Resolved {
        address, retrieval, ..
    } = address
    else {
        panic!("expected resolved image address");
    };
    assert_eq!(address.kind(), ResourceKind::Image);
    (address, *retrieval)
}

fn present<'a>(fallback: &'a ImgSrc<'_>) -> &'a ImageAddress {
    match fallback {
        ImgSrc::AsciiWhitespace(source) | ImgSrc::Present(source) => &source.address,
        _ => panic!("expected an addressing outcome"),
    }
}

fn candidates<'a, 'dom>(
    entries: &'a [SrcsetEntry<'dom>],
) -> Vec<(&'a CandidateInput<'dom>, &'a CandidateOutcome<'dom>)> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            SrcsetEntry::Candidate { input, outcome, .. } => Some((input, outcome)),
            SrcsetEntry::UnexpectedSeparator => None,
        })
        .collect()
}

#[test]
fn ak2_discovery_picture_order_and_context() {
    let dom = document(concat!(
        "<picture id=outer><source id=a src=ignore srcset='a 2x'><img id=one src=one>",
        "<div><source id=nested-source srcset='wrong 2x'><img id=nested src=nested>",
        "<picture id=inner><source id=inner-source srcset='inside 2x'><img id=inner-img></picture></div>",
        "<source id=b srcset='b 2x'><img id=two src=two><source id=last srcset='after 2x'></picture>",
        "<picture><source srcset='no-img 2x'></picture><source srcset='orphan 2x'>",
        "<audio><source srcset='audio 2x'></audio><video><source srcset='video 2x'></video>",
        "<template><picture><source srcset='inert 2x'><img src=inert></picture></template>",
        "<svg><source id=foreign srcset='foreign 2x'/><image id=foreign-image href=wrong/>",
        "<foreignObject><picture><source id=integration-source srcset='visible 2x'>",
        "<img id=integration></picture></foreignObject></svg>",
    ));
    let base = url(BASE);
    let inventory = discover(&dom, &base);
    let expected = [
        "a",
        "one",
        "nested",
        "inner-source",
        "inner-img",
        "b",
        "two",
        "integration-source",
        "integration",
    ];
    let ids = expected.map(|id| find_id(&dom, id).unwrap().id());
    assert_eq!(
        inventory
            .occurrences
            .iter()
            .map(ImageOccurrence::element)
            .collect::<Vec<_>>(),
        ids
    );
    assert_eq!(inventory.counts[Limit::SourceAssociations as usize], 5);
    for (name, image, sources) in [
        ("one", "outer", &["a"][..]),
        ("inner-img", "inner", &["inner-source"][..]),
        ("two", "outer", &["a", "b"][..]),
    ] {
        let owner = owners(&inventory)
            .into_iter()
            .find(|owner| owner.element == find_id(&dom, name).unwrap().id())
            .unwrap();
        let picture = owner.picture.as_ref().unwrap();
        assert_eq!(picture.element, find_id(&dom, image).unwrap().id());
        let exact = inventory.checked_source_indices(picture).unwrap();
        assert_eq!(
            exact
                .iter()
                .map(|&index| inventory.occurrences[index].element())
                .collect::<Vec<_>>(),
            sources
                .iter()
                .map(|id| find_id(&dom, id).unwrap().id())
                .collect::<Vec<_>>()
        );
    }
    let outer = find_id(&dom, "outer").unwrap();
    assert_eq!(
        outer
            .children()
            .unwrap()
            .iter()
            .filter_map(|node| node.attr("id"))
            .collect::<Vec<_>>(),
        ["a", "one", "b", "two", "last"]
    );
    assert!(
        matches!(find_id(&dom, "foreign"), Some(Node::Element { element }) if element.namespace() == ElementNamespace::Svg)
    );
    assert!(
        matches!(find_id(&dom, "integration"), Some(Node::Element { element }) if element.namespace() == ElementNamespace::Html)
    );
    assert!(owners(&inventory)[1].picture.is_none());
    let first = debug::image_discovery_snapshot(Ok(Some(inventory))).unwrap();
    assert_eq!(
        debug::image_discovery_snapshot(Ok(Some(discover(&dom, &base)))).unwrap(),
        first
    );
}

#[test]
fn ak2_discovery_fallback_and_ah_outcomes() {
    let dom = document(concat!(
        "<img><img src><img src=' &#9;&#12;'><img src='simple.png'>",
        "<img src='../relative.png?x=1#z'><img src='https://other.test/x#fragment'>",
        "<img src='https://['><img src='bad%zz'>",
        "<img src='data:image/png;base64,abc'><img src='blob:https://example.test/x'>",
        "<img src='ws://example.test/x'><img src='custom:private'>",
    ));
    let base = url(BASE);
    let inventory = discover(&dom, &base);
    let records = owners(&inventory);
    assert!(matches!(records[0].fallback, ImgSrc::Missing));
    assert!(matches!(records[1].fallback, ImgSrc::Empty));
    assert!(
        matches!(&records[2].fallback, ImgSrc::AsciiWhitespace(source) if source.input == " \t\u{c}")
    );
    for (index, expected) in [
        (2, "https://example.test/dir/page?q=1"),
        (3, "https://example.test/dir/simple.png"),
        (4, "https://example.test/relative.png?x=1#z"),
        (5, "https://other.test/x#fragment"),
        (7, "https://example.test/dir/bad%zz"),
    ] {
        assert_eq!(
            resolved(present(&records[index].fallback)).0.url().as_str(),
            expected
        );
    }
    assert!(
        matches!(present(&records[6].fallback), ImageAddress::Failed(failure)
        if failure.kind == UrlFailureKind::InvalidInput(UrlParseError::InvalidIpv6Address)
        && failure.base.as_ref() == Some(&base))
    );
    assert_eq!(
        present(&records[7].fallback).diagnostics(),
        &[UrlDiagnostic::InvalidPercentEncoding]
    );
    for (index, capability) in [
        (8, ResourceCapability::Deferred),
        (9, ResourceCapability::Deferred),
        (10, ResourceCapability::Reserved),
        (11, ResourceCapability::Unsupported),
    ] {
        assert_eq!(resolved(present(&records[index].fallback)).1, capability);
    }
    let new_base = url("https://cdn.test/other/");
    let rebased = discover(&dom, &new_base);
    assert_eq!(
        resolved(present(&owners(&rebased)[3].fallback))
            .0
            .url()
            .as_str(),
        "https://cdn.test/other/simple.png"
    );
    let opaque = url("about:blank");
    let opaque_view = discover(&dom, &opaque);
    assert!(
        matches!(present(&owners(&opaque_view)[2].fallback), ImageAddress::Failed(failure)
        if failure.kind == UrlFailureKind::InvalidInput(UrlParseError::RelativeAgainstOpaqueBase))
    );
}

#[test]
fn ak2_discovery_srcset_tokenization_and_recovery() {
    let dom = document(concat!(
        "<img srcset=',, data:image/png;base64,AA 2x, ./q?a=b,c 1x,, ",
        "trailing,,, p bad(foo,bar), eof, nbsp&#160;3x, tab&#9;2x, ff&#12;3x, ",
        "vertical&#11;3x, tail bad(unclosed, gone 2x'>",
    ));
    let base = url(BASE);
    let inventory = discover(&dom, &base);
    let records = owners(&inventory);
    let entries = inventory.entries(&records[0].responsive);
    assert!(matches!(entries[0], SrcsetEntry::UnexpectedSeparator));
    assert!(matches!(entries[3], SrcsetEntry::UnexpectedSeparator));
    let candidates = candidates(entries);
    assert_eq!(
        candidates
            .iter()
            .map(|(input, _)| input.url_token)
            .collect::<Vec<_>>(),
        [
            "data:image/png;base64,AA",
            "./q?a=b,c",
            "trailing",
            "p",
            "eof",
            "nbsp\u{a0}3x",
            "tab",
            "ff",
            "vertical\u{b}3x",
            "tail",
        ]
    );
    assert!(candidates[2].0.notices.multiple_trailing_commas);
    assert!(matches!(
        candidates[3].1,
        CandidateOutcome::Malformed(CandidateSyntaxError::UnsupportedDescriptor)
    ));
    assert!(matches!(
        candidates[9].1,
        CandidateOutcome::Malformed(CandidateSyntaxError::InvalidDensitySyntax)
    ));
    for index in [2, 4, 5, 8] {
        assert!(matches!(
            candidates[index].1,
            CandidateOutcome::Parsed {
                descriptor: ImageDescriptor::Omitted,
                ..
            }
        ));
    }
    assert!(matches!(
        candidates[0].1,
        CandidateOutcome::Parsed {
            address: ImageAddress::Resolved {
                retrieval: ResourceCapability::Deferred,
                ..
            },
            ..
        }
    ));
    assert!(matches!(
        candidates[7].1,
        CandidateOutcome::Parsed {
            descriptor: ImageDescriptor::Density(3.0),
            ..
        }
    ));
    let mut trailing = SrcsetCursor::new("one, two 2x,");
    for _ in 0..2 {
        assert!(matches!(
            trailing.next_entry(),
            Some(ParsedSrcsetEntry::Candidate { .. })
        ));
    }
    assert!(trailing.next_entry().is_none());
    let mut separator = SrcsetCursor::new(", , \t");
    assert!(matches!(
        separator.next_entry(),
        Some(ParsedSrcsetEntry::UnexpectedSeparator)
    ));
    assert!(separator.next_entry().is_none());
    let mut before_comma = SrcsetCursor::new("one,two 1x  , three, four\r2x");
    for (url, density) in [("one,two", Some(1.0)), ("three", None), ("four", Some(2.0))] {
        let Some(ParsedSrcsetEntry::Candidate { input, descriptor }) = before_comma.next_entry()
        else {
            panic!("expected candidate {url}");
        };
        assert_eq!(input.url_token, url);
        match (density, descriptor.unwrap()) {
            (None, ImageDescriptor::Omitted) => {}
            (Some(expected), ImageDescriptor::Density(actual)) => assert_eq!(actual, expected),
            _ => panic!("unexpected descriptor for {url}"),
        }
    }
    assert!(before_comma.next_entry().is_none());
    let mut first_close = SrcsetCursor::new("a bad((,x), b 2x");
    assert!(matches!(
        first_close.next_entry(),
        Some(ParsedSrcsetEntry::Candidate {
            descriptor: Err(_),
            ..
        })
    ));
    assert!(
        matches!(first_close.next_entry(), Some(ParsedSrcsetEntry::Candidate { input, .. }) if input.url_token == "b")
    );
}

#[test]
fn ak2_discovery_numeric_and_descriptor_matrix() {
    use CandidateSyntaxError::*;

    for (spelling, expected) in [
        (".5x", 0.5),
        ("1e+1x", 10.0),
        ("01.25E-1x", 0.125),
        ("1x", 1.0),
        ("0x", 0.0),
        ("-0x", 0.0),
        ("-1e-999x", 0.0),
        ("1e-999x", 0.0),
        ("5e-324x", f64::from_bits(1)),
        (
            "1.00000000000000011102230246251565404236316680908203125x",
            1.0,
        ),
    ] {
        let markup = format!("<img srcset='image {spelling}'>");
        let dom = document(&markup);
        let base = url(BASE);
        let view = discover(&dom, &base);
        let items = candidates(view.entries(&owners(&view)[0].responsive));
        assert!(
            matches!(items[0].1, CandidateOutcome::Parsed { descriptor: ImageDescriptor::Density(value), .. }
            if value.to_bits() == expected.to_bits()),
            "{spelling}"
        );
    }

    for (text, expected, markers) in [
        ("+1x", InvalidDensitySyntax, 0),
        ("1.x", InvalidDensitySyntax, 0),
        ("1e+x", InvalidDensitySyntax, 0),
        ("NaNx", InvalidDensitySyntax, 0),
        ("Infinityx", InvalidDensitySyntax, 0),
        ("1X", UnsupportedDescriptor, 0),
        ("-1x", NegativeDensity, 0),
        ("-5e-324x", NegativeDensity, 0),
        ("1e309x", DensityOutOfRange, 0),
        ("0w", InvalidWidth, 0),
        ("+2w", InvalidWidth, 0),
        ("3w 4w", ConflictingDescriptors, 0),
        ("2x 1x", ConflictingDescriptors, 0),
        ("4w 2x", ConflictingDescriptors, 0),
        ("2x 4w", ConflictingDescriptors, 0),
        ("2h", HeightWithoutWidth, 1),
        ("4w 0h", InvalidHeight, 1),
        ("+2h", InvalidHeight, 0),
        ("4w 2h 3h", ConflictingDescriptors, 2),
        ("2x 1h", ConflictingDescriptors, 1),
        ("1h 2x", ConflictingDescriptors, 1),
        ("wrong 1h 2h", UnsupportedDescriptor, 2),
    ] {
        let dom = document(&format!("<img srcset='bad {text}, ok 2x'>"));
        let base = url(BASE);
        let view = discover(&dom, &base);
        let items = candidates(view.entries(&owners(&view)[0].responsive));
        assert_eq!(items.len(), 2, "{text}");
        assert_eq!(
            items[0].0.notices.future_compat_height_count, markers,
            "{text}"
        );
        assert!(
            matches!(items[0].1, CandidateOutcome::Malformed(error) if *error == expected),
            "{text}"
        );
        assert!(
            matches!(
                items[1].1,
                CandidateOutcome::Parsed {
                    descriptor: ImageDescriptor::Density(2.0),
                    ..
                }
            ),
            "{text}"
        );
    }

    for (text, width, markers) in [
        ("0015w", "15", 0),
        ("0015w 2h", "15", 1),
        ("2h 0015w", "15", 1),
        (
            "000184467440737095516160123456789w",
            "184467440737095516160123456789",
            0,
        ),
    ] {
        let dom = document(&format!("<img srcset='image {text}'>"));
        let base = url(BASE);
        let view = discover(&dom, &base);
        let items = candidates(view.entries(&owners(&view)[0].responsive));
        assert!(
            matches!(items[0].1, CandidateOutcome::Parsed { descriptor: ImageDescriptor::WidthDeferred(value), .. }
            if value.digits() == width),
            "{text}"
        );
        assert_eq!(items[0].0.notices.future_compat_height_count, markers);
    }
}

#[test]
fn ak2_discovery_candidate_order_and_identity() {
    let dom = document(
        "<img src='fallback' srcset='dup#1, dup#1 1x, dup#2 1x, https://[ 3x, x 100w, same nope, dup#2 1x'><img srcset='dup#1'>",
    );
    let base = url(BASE);
    let view = discover(&dom, &base);
    let records = owners(&view);
    let entries = view.entries(&records[0].responsive);
    let images = candidates(entries);
    let address = |index: usize| match images[index].1 {
        CandidateOutcome::Parsed { address, .. } => address,
        _ => panic!("expected syntactically valid candidate"),
    };
    assert!(matches!(
        images[0].1,
        CandidateOutcome::Parsed {
            descriptor: ImageDescriptor::Omitted,
            ..
        }
    ));
    assert!(matches!(
        images[1].1,
        CandidateOutcome::Parsed {
            descriptor: ImageDescriptor::Density(1.0),
            ..
        }
    ));
    assert_eq!(
        resolved(address(0)).0.url().as_str(),
        resolved(address(1)).0.url().as_str()
    );
    assert_ne!(
        resolved(address(0)).0.url().as_str(),
        resolved(address(2)).0.url().as_str()
    );
    assert_eq!(
        resolved(address(0)).0.retrieval_key(),
        resolved(address(2)).0.retrieval_key()
    );
    assert!(
        matches!(address(3), ImageAddress::Failed(failure) if failure.kind == UrlFailureKind::InvalidInput(UrlParseError::InvalidIpv6Address))
    );
    assert!(matches!(
        images[4].1,
        CandidateOutcome::Parsed {
            descriptor: ImageDescriptor::WidthDeferred(_),
            ..
        }
    ));
    assert!(matches!(images[5].1, CandidateOutcome::Malformed(_)));
    assert_eq!(
        resolved(address(6)).0.url().as_str(),
        resolved(address(2)).0.url().as_str()
    );
    assert_eq!(
        entries
            .iter()
            .map(|entry| match entry {
                SrcsetEntry::Candidate { ordinal, .. } => *ordinal,
                _ => usize::MAX,
            })
            .collect::<Vec<_>>(),
        [0, 1, 2, 3, 4, 5, 6]
    );
    assert_ne!(records[0].element, records[1].element);
    assert_eq!(
        resolved(present(&records[0].fallback)).0.url().as_str(),
        "https://example.test/dir/fallback"
    );
}

#[test]
fn ak2_discovery_authored_metadata_and_deferrals() {
    let dom = document(concat!(
        "<picture><source id=absent><source id=empty srcset sizes media type width height>",
        "<source id=present srcset='candidate 2x' sizes='70vw' media='(width>40px)' type='not/a-supported-type' width=10 height=20>",
        "<img id=owner src=fallback srcset='own 1x' sizes=40vw width=21 height=22 alt='author text'></picture>",
        "<img id=img-empty srcset sizes width height alt><img id=img-absent><img id=separator srcset=', , '>",
    ));
    let base = url(BASE);
    let view = discover(&dom, &base);
    let [
        ImageOccurrence::PictureSource(absent),
        ImageOccurrence::PictureSource(empty),
        ImageOccurrence::PictureSource(present),
        ImageOccurrence::Img(img),
        ImageOccurrence::Img(img_empty),
        ImageOccurrence::Img(img_absent),
        ImageOccurrence::Img(separator),
    ] = view.occurrences.as_slice()
    else {
        panic!("ordered picture and image records");
    };
    assert!(matches!(absent.responsive.srcset, Authored::Missing));
    assert!(matches!(
        absent.responsive.sizes,
        DeferredAttribute::Missing
    ));
    assert!(matches!(absent.responsive.width, Authored::Missing));
    assert!(matches!(absent.responsive.height, Authored::Missing));
    assert!(matches!(absent.media, DeferredAttribute::Missing));
    assert!(matches!(absent.mime_type, DeferredAttribute::Missing));
    assert!(matches!(empty.responsive.srcset, Authored::Empty));
    assert!(matches!(
        empty.responsive.sizes,
        DeferredAttribute::DeferredEmpty
    ));
    assert!(matches!(empty.responsive.width, Authored::Empty));
    assert!(matches!(empty.responsive.height, Authored::Empty));
    assert!(matches!(empty.media, DeferredAttribute::DeferredEmpty));
    assert!(matches!(empty.mime_type, DeferredAttribute::DeferredEmpty));
    assert!(matches!(
        present.responsive.sizes,
        DeferredAttribute::DeferredPresent("70vw")
    ));
    assert!(matches!(
        present.media,
        DeferredAttribute::DeferredPresent("(width>40px)")
    ));
    assert!(matches!(
        present.mime_type,
        DeferredAttribute::DeferredPresent("not/a-supported-type")
    ));
    assert!(matches!(present.responsive.width, Authored::Present("10")));
    assert!(matches!(present.responsive.height, Authored::Present("20")));
    assert!(matches!(
        img.responsive.sizes,
        DeferredAttribute::DeferredPresent("40vw")
    ));
    assert!(matches!(img.responsive.width, Authored::Present("21")));
    assert!(matches!(img.responsive.height, Authored::Present("22")));
    assert!(matches!(img.alt, Authored::Present("author text")));
    assert!(matches!(img.fallback, ImgSrc::Present(_)));
    assert!(matches!(img_empty.alt, Authored::Empty));
    assert!(matches!(
        img_empty.responsive.sizes,
        DeferredAttribute::DeferredEmpty
    ));
    assert!(matches!(img_empty.responsive.width, Authored::Empty));
    assert!(matches!(img_empty.responsive.height, Authored::Empty));
    assert!(matches!(img_absent.alt, Authored::Missing));
    assert!(matches!(
        img_absent.responsive.sizes,
        DeferredAttribute::Missing
    ));
    assert!(matches!(img_absent.responsive.width, Authored::Missing));
    assert!(matches!(img_absent.responsive.height, Authored::Missing));
    assert!(matches!(
        view.entries(&separator.responsive),
        [SrcsetEntry::UnexpectedSeparator]
    ));
}

#[test]
fn ak2_discovery_limit_boundaries_and_failures() {
    use Limit::*;

    const LIST: &str = ", a 001w 2h, b 0h, c%zz 2x";
    const BAD: &str = "https://[";
    let mut dom = document(&format!(
        "<picture><source srcset='{LIST}'><img src=' &#9;'><img src='{BAD}'></picture>"
    ));
    let base = url(BASE);
    let inputs = ["a", "c%zz", " \t", BAD];
    let (result_bytes, ah_diags): (Vec<_>, Vec<_>) = inputs
        .iter()
        .map(|input| match base.resolve(input) {
            Ok(resolved) => (resolved.url.as_str().len(), resolved.diagnostics.len()),
            Err(failure) => (
                failure.base.unwrap().as_str().len(),
                failure.diagnostics.len(),
            ),
        })
        .unzip();
    let cases = [
        (Nodes, 9),
        (Depth, 4),
        (PictureChildren, 3),
        (Attributes, 3),
        (AttributeBytes, LIST.len()),
        (TotalAttributeBytes, LIST.len() + 2 + BAD.len()),
        (ParserBytes, LIST.len()),
        (ImageOwners, 2),
        (PictureSources, 1),
        (SourceAssociations, 2),
        (EntriesPerDeclaration, 4),
        (Entries, 4),
        (SyntaxDiagnostics, 4),
        (AhInputBytes, base.as_str().len() + BAD.len()),
        (
            TotalAhInputBytes,
            inputs
                .iter()
                .map(|input| input.len() + base.as_str().len())
                .sum(),
        ),
        (AhResultBytes, *result_bytes.iter().max().unwrap()),
        (TotalAhResultBytes, result_bytes.iter().sum()),
        (AhDiagnostics, ah_diags.iter().sum()),
    ];
    assert_eq!(cases.len(), LIMIT_COUNT);
    for (dimension, exact) in cases {
        let mut limits = ImageDiscoveryLimits::default();
        limits.0[dimension as usize] = exact;
        assert!(
            discover_html_images(&dom, &base, &limits).is_ok(),
            "{dimension:?}={exact}"
        );
        let maximum = exact - 1;
        limits.0[dimension as usize] = maximum;
        assert!(
            matches!(discover_html_images(&dom, &base, &limits),
            Err(ImageDiscoveryError::LimitExceeded { dimension: actual, maximum: cap }) if actual == dimension && cap == maximum),
            "{dimension:?}={maximum}"
        );
    }
    let limits = ImageDiscoveryLimits::default();
    assert_eq!(
        limits.admit(Nodes, usize::MAX, 1),
        Err(ImageDiscoveryError::ArithmeticOverflow(Nodes))
    );
    assert_eq!(
        reserve_one::<usize>(&mut Vec::new(), 0, Storage::Frames),
        Err(ImageDiscoveryError::ReservationFailed(Storage::Frames))
    );
    let mut collector = Collector {
        active_base: &base,
        limits: &limits,
        inventory: ImageDiscovery::new(),
    };
    for kind in [
        UrlFailureKind::CapacityExceeded,
        UrlFailureKind::BackendFailure,
    ] {
        let failure = UrlFailure {
            kind,
            diagnostics: vec![UrlDiagnostic::Backslash, UrlDiagnostic::Backslash],
            base: Some(base.clone()),
        };
        let observed = collector.retain_address(Err(failure.clone())).unwrap();
        assert!(matches!(observed, ImageAddress::Failed(actual) if actual == failure));
    }
    assert_eq!(collector.inventory.counts[AhDiagnostics as usize], 4);
    assert_eq!(
        collector.inventory.counts[TotalAhResultBytes as usize],
        base.as_str().len() * 2
    );
    dom.set_id(Id::INVALID);
    assert!(matches!(
        discover_html_images(&dom, &base, &limits),
        Err(ImageDiscoveryError::IdentityInconsistent)
    ));
}

#[test]
fn ak2_discovery_debug_privacy_and_omissions() {
    const MARKUP: &str = concat!(
        "<img src='https://PRIVATE_USER:PRIVATE_PASSWORD@private.test/PRIVATE_PATH?PRIVATE_QUERY#PRIVATE_FRAGMENT'>",
        "<picture><source media='PRIVATE_MEDIA' type='PRIVATE_MIME' sizes='PRIVATE_SIZES' width=137",
        " srcset=', PRIVATE_CANDIDATE 2h 010w, PRIVATE_BAD bad, http:/[PRIVATE_INVALID 2x'>",
        "<img src=' &#9;' sizes='PRIVATE_IMGSIZES' alt='PRIVATE_ALT' srcset='private%zz 2x'></picture>",
    );
    let dom = document(&format!("<template><i></i></template>{MARKUP}"));
    let base = url(BASE);
    let snapshot = debug::image_discovery_snapshot(Ok(Some(discover(&dom, &base)))).unwrap();
    assert!(!snapshot.to_ascii_uppercase().contains("PRIVATE"));
    assert!(!snapshot.contains("private.test"));
    assert!(!snapshot.contains("137"));
    assert!(snapshot.contains(
        "img[0] picture=None source-prefix=0 src=present/resolved/Image/Supported srcset=missing"
    ));
    assert!(snapshot.contains("source[1]"));
    assert!(snapshot.contains("source-prefix=1 src=ascii-whitespace/resolved/Image/Supported"));
    assert!(snapshot.contains("width-deferred"));
    assert!(snapshot.contains("failed/InvalidInput(InvalidIpv6Address)"));
    assert!(snapshot.contains("candidate[2] ah=ExpectedAuthoritySlashes"));
    assert!(snapshot.contains("ah=InvalidPercentEncoding"));
    assert!(snapshot.contains("rows=7/7"));
    let inventory = Ok(Some(discover(&dom, &base)));
    let counts = inventory.as_ref().unwrap().as_ref().unwrap().counts;
    assert!(snapshot.contains(&format!(
        "diagnostics={0}/{0} syntax-total={1} ah-total={2}",
        counts[Limit::SyntaxDiagnostics as usize] + counts[Limit::AhDiagnostics as usize],
        counts[Limit::SyntaxDiagnostics as usize],
        counts[Limit::AhDiagnostics as usize]
    )));
    for (bytes, row_bytes, rows, diagnostics, flag) in [
        (1200, 1024, 64, 32, "Some(Bytes)"),
        (16384, 19, 64, 32, "Some(RowScratch)"),
        (16384, 1024, 2, 32, "Some(RowCount)"),
        (16384, 1024, 64, 1, "diagnostic-limit=true"),
    ] {
        let limited =
            debug::with_test_limits(&inventory, bytes, row_bytes, rows, diagnostics).unwrap();
        assert!(limited.len() <= bytes);
        assert!(limited.contains("semantic-complete=true formatting-complete=false"));
        assert!(limited.contains(flag));
        assert!(limited.ends_with("}\n"));
        assert!(!limited.to_ascii_uppercase().contains("PRIVATE"));
        if flag == "Some(RowScratch)" {
            assert!(limited.contains("rows=0/7"));
            assert!(!limited.contains("img[0]"));
        }
    }
    assert_eq!(
        debug::with_test_limits(&inventory, usize::MAX, 1024, 64, 32),
        Err(debug::ImageDiscoverySnapshotError::OutputAllocation)
    );
    let other_dom = document(&format!("<template><i></i><b></b></template>{MARKUP}"));
    let other = discover(&other_dom, &base);
    for (original, shifted) in inventory
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap()
        .occurrences
        .iter()
        .zip(&other.occurrences)
    {
        assert_ne!(original.element(), shifted.element());
    }
    assert_eq!(
        debug::image_discovery_snapshot(Ok(Some(other))).unwrap(),
        snapshot
    );
    let empty = document("<p>none");
    assert!(
        debug::image_discovery_snapshot(Ok(Some(discover(&empty, &base))))
            .unwrap()
            .contains("rows=0/0 diagnostics=0/0")
    );
    assert!(
        debug::image_discovery_snapshot(Ok(None))
            .unwrap()
            .contains("availability=no-committed-document")
    );
    let failure =
        debug::image_discovery_snapshot(Err(ImageDiscoveryError::CommittedStateInconsistent))
            .unwrap();
    assert!(failure.contains("semantic-complete=false"));
    assert!(failure.contains("rows=unavailable diagnostics=unavailable"));

    for (with_diagnostics, without_diagnostics, counts) in [
        (32, 32, "rows=64/64 diagnostics=32/32"),
        (33, 31, "rows=64/64 diagnostics=32/33"),
        (32, 33, "rows=64/65 diagnostics=32/32"),
    ] {
        let markup =
            "<img src='bad%zz'>".repeat(with_diagnostics) + &"<img>".repeat(without_diagnostics);
        let dom = document(&markup);
        let output = debug::image_discovery_snapshot(Ok(Some(discover(&dom, &base)))).unwrap();
        assert!(output.contains(counts));
        assert_eq!(
            output.contains("formatting-complete=true"),
            with_diagnostics == 32 && without_diagnostics == 32
        );
    }
    println!("{snapshot}");
}
