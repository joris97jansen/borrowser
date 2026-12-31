use css::{
    ComputedStyle, ParseOptions, SelectorMatchingEnvironment, compute_document_styles,
    parse_stylesheet_with_options,
    values::{FontFamily, FontStyle, FontWeight, GenericFontFamily},
};
use text::fonts::{
    DuplicateFontFaceId, FontCatalog, FontFace, FontFaceId, FontMatchSource, FontProvider,
    FontRequest, FontSelection, font_selection_debug_snapshot, select_font,
};

use FontStyle::{Italic, Normal, Oblique};
use GenericFontFamily::{Cursive, Fantasy, Monospace, SansSerif, Serif};

fn weight(number: f64) -> FontWeight {
    FontWeight::from_number(number).unwrap()
}

fn face(id: u32, name: &str, style: FontStyle, number: f64) -> FontFace {
    FontFace {
        id: FontFaceId(id),
        family: name.to_owned(),
        style,
        weight: weight(number),
    }
}

fn catalog(faces: Vec<FontFace>) -> FontCatalog {
    FontCatalog::new(
        faces,
        [
            (Serif, "Fixture Serif".into()),
            (SansSerif, "Fixture Sans".into()),
            (Monospace, "Fixture Mono".into()),
        ],
    )
    .unwrap()
}

fn request(families: &[FontFamily], style: FontStyle, number: f64) -> FontRequest<'_> {
    FontRequest {
        families,
        style,
        weight: weight(number),
    }
}

fn selected(selection: FontSelection<'_>) -> (u32, FontMatchSource) {
    match selection {
        FontSelection::Matched { face, source } => (face.id.0, source),
        FontSelection::Unavailable => panic!("expected an available face"),
    }
}

#[test]
fn computed_inherited_font_properties_select_a_static_face() {
    let parsed = html::parse_document(
        "<!doctype html><p><span>Sample</span></p>",
        html::HtmlParseOptions::default(),
    )
    .unwrap();
    let sheet = parse_stylesheet_with_options(
        r#"p { font-family: "FIXTURE Serif", monospace; font-style: oblique; font-weight: 612.5; }"#,
        &ParseOptions::stylesheet(),
    );
    let computed = compute_document_styles(
        &parsed.document,
        SelectorMatchingEnvironment::new(parsed.document_mode),
        &[sheet],
    )
    .unwrap();
    let span = computed
        .entries()
        .iter()
        .find(|entry| entry.element_name() == "span")
        .unwrap();
    let fonts = catalog(vec![
        face(2, "Fixture Serif", Oblique, 612.5),
        face(3, "Fixture Serif", Oblique, 700.0),
        face(4, "Fixture Serif", Normal, 612.5),
        face(5, "Fixture Mono", Oblique, 612.5),
    ]);

    let request = FontRequest::from(span.style());
    assert_eq!(
        request,
        FontRequest {
            families: &[
                FontFamily::Named("FIXTURE Serif".into()),
                FontFamily::Generic(Monospace),
            ],
            style: Oblique,
            weight: weight(612.5),
        }
    );
    assert_eq!(
        selected(select_font(request, &fonts)),
        (2, FontMatchSource::RequestedFamily(0))
    );
}

#[test]
fn ordered_generic_fallback_distinguishes_quoted_names_and_preserves_family_priority() {
    let fonts = catalog(vec![
        face(1, "Fixture Serif", Normal, 400.0),
        face(2, "Fixture Sans", Normal, 400.0),
        face(3, "Fixture Mono", Italic, 700.0),
    ]);

    for (generic, id) in [(Serif, 1), (SansSerif, 2), (Monospace, 3)] {
        let families = [
            FontFamily::Named(generic.as_css_keyword().into()),
            FontFamily::Generic(Cursive),
            FontFamily::Generic(Fantasy),
            FontFamily::Generic(generic),
            FontFamily::Named("Fixture Mono".into()),
        ];
        assert_eq!(
            selected(select_font(request(&families, Italic, 700.0), &fonts)),
            (id, FontMatchSource::RequestedFamily(3))
        );
    }

    let initial = ComputedStyle::initial();
    assert_eq!(
        selected(select_font(FontRequest::from(&initial), &fonts)),
        (2, FontMatchSource::RequestedFamily(0))
    );
}

#[test]
fn exhausted_families_use_configured_sans_or_report_unavailable() {
    let families = [
        FontFamily::Named("Missing".into()),
        FontFamily::Generic(Monospace),
    ];
    let request = request(&families, Italic, 650.0);
    let sans_faces = vec![
        face(1, "Fixture Sans", Normal, 400.0),
        face(2, "Fixture Sans", Italic, 700.0),
    ];

    assert_eq!(
        selected(select_font(request, &catalog(sans_faces.clone()))),
        (2, FontMatchSource::DefaultFamily)
    );

    let missing_default = catalog(vec![face(3, "Unrelated family", Italic, 650.0)]);
    let unmapped_default = FontCatalog::new(sans_faces, []).unwrap();
    for fonts in [missing_default, unmapped_default, FontCatalog::default()] {
        assert_eq!(select_font(request, &fonts), FontSelection::Unavailable);
    }
}

#[test]
fn style_is_matched_before_weight_and_substitutes_in_css_order() {
    let family = [FontFamily::Named("Fixture".into())];
    for (requested, fallback, lower_priority) in [
        (Normal, Oblique, Italic),
        (Italic, Oblique, Normal),
        (Oblique, Italic, Normal),
    ] {
        let fonts = catalog(vec![
            face(1, "Fixture", fallback, 300.0),
            face(2, "Fixture", lower_priority, 700.0),
        ]);
        assert_eq!(
            selected(select_font(request(&family, requested, 700.0), &fonts)),
            (1, FontMatchSource::RequestedFamily(0)),
            "fallback for {requested:?}"
        );
    }
    let fonts = catalog(vec![
        face(1, "Fixture", Italic, 300.0),
        face(2, "Fixture", Oblique, 700.0),
    ]);
    assert_eq!(
        selected(select_font(request(&family, Italic, 700.0), &fonts)),
        (1, FontMatchSource::RequestedFamily(0))
    );
}

#[test]
fn missing_weights_follow_css_search_bands_and_preserve_fractional_weights() {
    let family = [FontFamily::Named("Fixture".into())];
    let fonts = catalog(vec![
        face(1, "Fixture", Normal, 100.0),
        face(2, "Fixture", Normal, 350.0),
        face(3, "Fixture", Normal, 399.0),
        face(4, "Fixture", Normal, 460.5),
        face(5, "Fixture", Normal, 500.0),
        face(6, "Fixture", Normal, 502.0),
        face(7, "Fixture", Normal, 600.0),
        face(8, "Fixture", Normal, 900.0),
    ]);
    for (number, id) in [
        (1.0, 1),
        (320.0, 1),
        (399.5, 3),
        (400.0, 4),
        (460.5, 4),
        (460.75, 5),
        (500.0, 5),
        (500.5, 6),
        (503.0, 7),
        (650.0, 8),
        (1000.0, 8),
    ] {
        assert_eq!(
            selected(select_font(request(&family, Normal, number), &fonts)),
            (id, FontMatchSource::RequestedFamily(0)),
            "requested weight {number}"
        );
    }

    let lighter_before_above_500 = catalog(vec![
        face(1, "Fixture", Normal, 350.0),
        face(2, "Fixture", Normal, 502.0),
    ]);
    assert_eq!(
        selected(select_font(
            request(&family, Normal, 500.0),
            &lighter_before_above_500
        )),
        (1, FontMatchSource::RequestedFamily(0))
    );
}

#[test]
fn diagnostic_and_tie_break_are_stable_across_inventory_order() {
    struct FixtureProvider([FontFace; 3]);

    impl FontProvider for FixtureProvider {
        fn faces_for_family(&self, family: &str) -> &[FontFace] {
            match family {
                "Fixture Serif" => &self.0,
                "Later" => panic!("a later family should not be queried after a match"),
                _ => &[],
            }
        }

        fn generic_family(&self, generic: GenericFontFamily) -> Option<&str> {
            match generic {
                Serif => Some("Fixture Serif"),
                Monospace => Some("Fixture Mono"),
                _ => None,
            }
        }
    }

    let mut fonts = FixtureProvider([
        face(20, "Fixture Serif", Oblique, 500.0),
        face(10, "Fixture Serif", Oblique, 500.0),
        face(30, "Fixture Serif", Normal, 425.5),
    ]);
    let families = [
        FontFamily::Named("Missing\"Family\n".into()),
        FontFamily::Generic(Cursive),
        FontFamily::Generic(Monospace),
        FontFamily::Generic(Serif),
        FontFamily::Named("Later".into()),
    ];
    let request = request(&families, Italic, 425.5);
    let expected = concat!(
        r#"requested families: "Missing\"Family\n" cursive monospace serif "Later""#,
        "\n",
        "requested style=italic weight=425.5\n",
        r#"family[0] "Missing\"Family\n" candidates=0"#,
        "\n",
        "family[1] (unmapped) candidates=0\n",
        "family[2] \"Fixture Mono\" candidates=0\n",
        "family[3] \"Fixture Serif\" candidates=3\n",
        "  id=10 family=\"Fixture Serif\" style=oblique weight=500\n",
        "  id=20 family=\"Fixture Serif\" style=oblique weight=500\n",
        "  id=30 family=\"Fixture Serif\" style=normal weight=425.5\n",
        "selected id=10 family=\"Fixture Serif\" style=oblique weight=500\n",
        "fallback family=earlier-families-unavailable style=true weight=true\n",
    );

    for _ in 0..2 {
        assert_eq!(
            selected(select_font(request, &fonts)),
            (10, FontMatchSource::RequestedFamily(3))
        );
        assert_eq!(font_selection_debug_snapshot(request, &fonts), expected);
        fonts.0.reverse();
    }
}

#[test]
fn unavailable_diagnostic_identifies_exhausted_default() {
    let families = [FontFamily::Named("Missing".into())];
    assert_eq!(
        font_selection_debug_snapshot(request(&families, Normal, 400.0), &catalog(vec![])),
        concat!(
            "requested families: \"Missing\"\n",
            "requested style=normal weight=400\n",
            "family[0] \"Missing\" candidates=0\n",
            "default family \"Fixture Sans\" candidates=0\n",
            "selected none\n",
            "fallback family=no-available-face\n",
        )
    );
}

#[test]
fn duplicate_ids_are_rejected_across_families() {
    let result = FontCatalog::new(
        vec![
            face(1, "Fixture Sans", Normal, 400.0),
            face(1, "Fixture Serif", Italic, 700.0),
        ],
        [],
    );
    assert!(matches!(result, Err(DuplicateFontFaceId(FontFaceId(1)))));
}
