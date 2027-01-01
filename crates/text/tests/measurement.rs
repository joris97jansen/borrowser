use css::{
    ComputedStyle, ComputedValue, Length, PropertyId,
    values::{FontStyle, FontWeight, GenericFontFamily},
};
use text::fonts::{
    FontCatalog, FontFace, FontFaceData, FontFaceId, FontMetrics, GlyphCoverage, font_metrics,
    measure_shaping_run, measure_text, text_measurement_debug_snapshot,
};

use text::runs::{ShapingMode, TextRun};

const FONT: &[u8] = include_bytes!("fixtures/measurement.ttf");

fn test_face(id: u32, style: FontStyle, weight: f64) -> FontFace {
    FontFace {
        id: FontFaceId(id),
        family: "Test Metrics".to_owned(),
        style,
        weight: FontWeight::from_number(weight).unwrap(),
    }
}

fn catalog(faces: impl IntoIterator<Item = (FontFace, Option<FontFaceData>)>) -> FontCatalog {
    FontCatalog::with_face_data(
        faces,
        [(GenericFontFamily::SansSerif, "Test Metrics".into())],
    )
    .unwrap()
}

fn regular(data: Vec<u8>) -> FontCatalog {
    catalog([(
        test_face(1, FontStyle::Normal, 400.0),
        Some(FontFaceData::parse(data, 0).unwrap()),
    )])
}

fn size(px: f32) -> ComputedStyle {
    ComputedStyle::initial()
        .with_property(PropertyId::FontSize, ComputedValue::Length(Length::Px(px)))
        .unwrap()
}

fn table_entry(font: &[u8], tag: &[u8; 4]) -> usize {
    let count = u16::from_be_bytes(font[4..6].try_into().unwrap());
    (0..usize::from(count))
        .map(|index| 12 + index * 16)
        .find(|&offset| &font[offset..offset + 4] == tag)
        .unwrap()
}

fn remove_table(font: &mut [u8], tag: &[u8; 4]) {
    let entry = table_entry(font, tag);
    font[entry + 12..entry + 16].fill(0);
}

fn set_field(font: &mut [u8], tag: &[u8; 4], field_offset: usize, value: i16) {
    let entry = table_entry(font, tag);
    let offset = u32::from_be_bytes(font[entry + 8..entry + 12].try_into().unwrap()) as usize;
    font[offset + field_offset..offset + field_offset + 2].copy_from_slice(&value.to_be_bytes());
}

#[test]
fn extracts_metrics_and_scales_measurement_with_computed_font_size() {
    let fonts = regular(FONT.to_vec());
    let style = size(20.0);
    let run = measure_shaping_run(
        &fonts,
        TextRun {
            text: "AB",
            style: &style,
        }
        .shaping_run(),
    );
    assert_eq!(run.shaping, ShapingMode::ScalarMapping);
    assert_eq!(run.coverage, GlyphCoverage::Known { missing: 0 });
    assert_eq!(run.face_id, Some(FontFaceId(1)));
    assert_eq!(run.advance_width, 26.0);
    assert_eq!(
        run.metrics,
        FontMetrics {
            ascent: 15.0,
            descent: 4.0,
            line_gap: 7.0,
            em_size: 20.0,
            x_height: 10.4,
            cap_height: 14.4,
            underline_position: -2.2,
            underline_thickness: 1.2,
            underline_from_font: true,
        }
    );
    let smaller = measure_text(&fonts, &size(10.0), "AB");
    assert_eq!(smaller.advance_width, 13.0);
    assert_eq!(smaller.metrics, font_metrics(&fonts, &size(10.0)));
    assert_eq!(smaller.metrics.normal_line_height(), 13.0);
    assert_eq!(smaller.metrics.ascent * 2.0, run.metrics.ascent);
    assert_eq!(
        smaller.metrics.underline_thickness * 2.0,
        run.metrics.underline_thickness
    );
}

#[test]
fn font_selection_controls_the_advances_for_weight_and_style() {
    let mut bold = FONT.to_vec();
    let mut italic = FONT.to_vec();
    set_field(&mut bold, b"hmtx", 4, 800);
    set_field(&mut italic, b"hmtx", 4, 500);
    let fonts = catalog([
        (
            test_face(1, FontStyle::Normal, 400.0),
            Some(FontFaceData::parse(FONT.to_vec(), 0).unwrap()),
        ),
        (
            test_face(2, FontStyle::Normal, 700.0),
            Some(FontFaceData::parse(bold, 0).unwrap()),
        ),
        (
            test_face(3, FontStyle::Italic, 400.0),
            Some(FontFaceData::parse(italic, 0).unwrap()),
        ),
    ]);
    let normal = size(10.0);
    let bold = normal
        .with_property(
            PropertyId::FontWeight,
            ComputedValue::FontWeight(FontWeight::from_number(700.0).unwrap()),
        )
        .unwrap();
    let italic = normal
        .with_property(
            PropertyId::FontStyle,
            ComputedValue::FontStyle(FontStyle::Italic),
        )
        .unwrap();
    for (style, id, width) in [(&normal, 1, 6.0), (&bold, 2, 8.0), (&italic, 3, 5.0)] {
        let run = measure_text(&fonts, style, "A");
        assert_eq!(
            (run.face_id, run.advance_width),
            (Some(FontFaceId(id)), width)
        );
    }
}

#[test]
fn measures_whitespace_literally_and_empty_runs_keep_face_metrics() {
    let fonts = regular(FONT.to_vec());
    let style = size(10.0);
    let run = measure_text(&fonts, &style, "");
    assert_eq!(run.face_id, Some(FontFaceId(1)));
    assert_eq!(run.advance_width, 0.0);
    assert_eq!(run.metrics, font_metrics(&fonts, &style));
    assert_eq!(
        measure_text(&fonts, &style, "  A\u{a0} \t\r\n\u{c}").advance_width,
        15.0
    );
    assert_eq!(
        measure_text(&fonts, &style, "\t\r\n\u{c}").advance_width,
        0.0
    );
}

#[test]
fn reports_missing_glyphs_and_measures_them_using_notdef() {
    let fonts = regular(FONT.to_vec());
    // Coverage and shaping are independent. C is a simple scalar with no mapping.
    let missing = measure_text(&fonts, &size(10.0), "AC");
    assert_eq!(missing.shaping, ShapingMode::ScalarMapping);
    assert_eq!(missing.coverage, GlyphCoverage::Known { missing: 1 });
    assert_eq!(missing.advance_width, 10.5);
    assert_eq!(
        text_measurement_debug_snapshot(&fonts, &size(10.0), "A Ω\t"),
        concat!(
            "face=1 family=\"Test Metrics\" source=RequestedFamily(0) data=opentype\n",
            "metrics vertical=os/2 x-height=os/2 cap-height=os/2 underline=post\n",
            "css-px em=10.000 ascent=7.500 descent=2.000 line-gap=3.500 x-height=5.200 cap-height=7.200 underline-position=-1.100 underline-thickness=0.600\n",
            "run bytes=5 advance=12.500 mapped=2 missing=1 notdef=1 synthetic=0 controls=1 shaping=DeferredUnicode coverage=known\n",
        )
    );
}

#[test]
fn uses_metric_fallbacks_independently_when_tables_are_missing() {
    let mut data = FONT.to_vec();
    for tag in [b"OS/2", b"post", b"hmtx"] {
        remove_table(&mut data, tag);
    }
    let fonts = regular(data);
    let run = measure_text(&fonts, &size(10.0), "A Ω");
    let fallback = FontMetrics::fallback(10.0);
    assert_eq!(
        run.metrics,
        FontMetrics {
            ascent: 9.0,
            descent: 3.0,
            line_gap: 1.0,
            ..fallback
        }
    );
    assert_eq!(run.advance_width, 14.5);
    let snapshot = text_measurement_debug_snapshot(&fonts, &size(10.0), "A Ω");
    assert!(
        snapshot.contains("vertical=hhea x-height=fallback cap-height=fallback underline=fallback")
    );
    assert!(snapshot.contains("mapped=0 missing=1 notdef=0 synthetic=3 controls=0"));

    let mut data = FONT.to_vec();
    remove_table(&mut data, b"cmap");
    let fonts = regular(data);
    assert_eq!(measure_text(&fonts, &size(10.0), "AA").advance_width, 9.0);
    assert!(
        text_measurement_debug_snapshot(&fonts, &size(10.0), "AA").contains("missing=2 notdef=2")
    );
}

#[test]
fn uses_deterministic_metrics_for_unusable_data_and_missing_faces() {
    let mut data = FONT.to_vec();
    remove_table(&mut data, b"head");
    assert!(FontFaceData::parse(data, 0).is_err());
    let fallback = FontMetrics::fallback(10.0);

    let no_data = catalog([(test_face(7, FontStyle::Normal, 400.0), None)]);
    let empty = FontCatalog::default();
    for (fonts, expected_id) in [(&no_data, Some(FontFaceId(7))), (&empty, None)] {
        let run = measure_text(fonts, &size(10.0), "A A");
        assert_eq!(
            (run.face_id, run.advance_width, run.metrics),
            (expected_id, 14.5, fallback)
        );
        assert_eq!(run.coverage, GlyphCoverage::Unknown);
        let snapshot = text_measurement_debug_snapshot(fonts, &size(10.0), "A A");
        assert!(snapshot.contains("unavailable\nmetrics vertical=fallback"));
        assert!(snapshot.contains("mapped=0 missing=0 notdef=0 synthetic=3"));
    }

    let mut data = FONT.to_vec();
    remove_table(&mut data, b"OS/2");
    set_field(&mut data, b"hhea", 4, 0);
    let fonts = regular(data);
    let run = measure_text(&fonts, &size(10.0), "A");
    assert_eq!(run.advance_width, 6.0);
    assert_eq!(run.metrics.ascent, fallback.ascent);
    assert_eq!(run.metrics.descent, fallback.descent);
    assert_eq!(run.metrics.line_gap, fallback.line_gap);
    assert!(
        text_measurement_debug_snapshot(&fonts, &size(10.0), "A").contains("vertical=fallback")
    );
}

#[test]
fn zero_advances_are_preserved_and_extreme_widths_are_bounded() {
    let mut data = FONT.to_vec();
    set_field(&mut data, b"hmtx", 8, -1); // The B advance is unsigned (65535).
    let fonts = regular(data);
    assert_eq!(measure_text(&fonts, &size(10.0), "ZZZ").advance_width, 0.0);
    assert_eq!(
        measure_text(&fonts, &size(1024.0), &"B".repeat(300)).advance_width,
        16_777_216.0
    );
}

#[test]
fn extreme_font_sizes_keep_metrics_and_normal_line_height_bounded() {
    let mut data = FONT.to_vec();
    set_field(&mut data, b"OS/2", 68, 2000);
    set_field(&mut data, b"OS/2", 70, -2000);
    set_field(&mut data, b"post", 8, -2000);
    let fonts = regular(data);
    let fallback = FontCatalog::default();
    let style = size(f32::MAX);
    let limit = 16_777_216.0;
    for provider in [&fonts, &fallback] {
        let run = measure_text(provider, &style, "A");
        assert_eq!(run.advance_width, limit);
        assert_eq!(run.metrics.em_size, f32::MAX);
        assert_eq!(run.metrics.normal_line_height(), limit);
        for value in [
            run.metrics.ascent,
            run.metrics.descent,
            run.metrics.line_gap,
            run.metrics.cap_height,
            run.metrics.x_height,
            run.metrics.underline_thickness,
            -run.metrics.underline_position,
        ] {
            assert!((0.0..=limit).contains(&value));
        }
    }
    let extracted = font_metrics(&fonts, &style);
    assert_eq!(extracted.ascent, limit);
    assert_eq!(extracted.descent, limit);
    assert_eq!(extracted.underline_position, -limit);
}

#[test]
fn am10_computed_font_selection_and_measurement_snapshot() {
    use std::fmt::Write as _;
    use text::fonts::{FontRequest, font_selection_debug_snapshot};

    let parsed = html::parse_document(
        include_bytes!("../../conformance/fixtures/typography/font-selection.html"),
        html::HtmlParseOptions::default(),
    )
    .unwrap();
    let styled = css::build_style_tree_with_stylesheets(
        &parsed.document,
        css::SelectorMatchingEnvironment::new(parsed.document_mode),
        &[],
    )
    .unwrap();
    let mut substitute = test_face(2, FontStyle::Oblique, 500.0);
    substitute.family = "Fixture Mono".into();
    let mut heavier = test_face(3, FontStyle::Normal, 700.0);
    heavier.family = "Fixture Mono".into();
    let fonts = FontCatalog::with_face_data(
        [
            (
                test_face(1, FontStyle::Normal, 400.0),
                Some(FontFaceData::parse(FONT.to_vec(), 0).unwrap()),
            ),
            (substitute, None),
            (heavier, None),
        ],
        [
            (GenericFontFamily::SansSerif, "Test Metrics".into()),
            (GenericFontFamily::Monospace, "Fixture Mono".into()),
        ],
    )
    .unwrap();
    fn find<'a, 'dom>(
        node: &'a css::StyledNode<'dom>,
        id: &str,
    ) -> Option<&'a css::StyledNode<'dom>> {
        if node.node.attr("id") == Some(id) {
            return Some(node);
        }
        node.children.iter().find_map(|child| find(child, id))
    }

    let mut snapshot = String::new();
    for id in ["named", "generic", "default"] {
        let node = find(&styled, id).expect("fixture text host");
        let [html::Node::Text { text, .. }] = node.node.children().unwrap() else {
            panic!("expected one text node for #{id}");
        };
        let style = &node.style;
        writeln!(snapshot, "#{id} {text:?}").unwrap();
        snapshot.push_str(&font_selection_debug_snapshot(
            FontRequest::from(style),
            &fonts,
        ));
        snapshot.push_str(&text_measurement_debug_snapshot(&fonts, style, text));
    }
    assert_eq!(
        snapshot,
        include_str!("../../conformance/fixtures/typography/font-selection.snap")
    );
}
