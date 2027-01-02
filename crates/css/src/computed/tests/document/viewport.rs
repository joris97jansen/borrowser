use super::*;
use crate::compute_document_styles_incremental_suffix_from_rule_collection_with_limits as incremental;
use crate::{MediaEnvironment, MediaTarget, ResolvedDocumentStyle, RuleCollection};

fn screen(w: f32, h: f32) -> Option<MediaEnvironment> {
    MediaEnvironment::new(MediaTarget::Screen, Some((w, h)), Some(1.0), None)
}

fn resolve(dom: &Node, css: &str, facts: Option<MediaEnvironment>) -> ResolvedDocumentStyle {
    let limits = StyleResolutionLimits::default();
    let sheet = stylesheet(css);
    let inputs = if css.is_empty() {
        vec![]
    } else {
        vec![author_input(&sheet)]
    };
    let collection = RuleCollection::try_new_with_media(&inputs, &limits, facts).unwrap();
    crate::try_resolve_document_styles_from_rule_collection_with_limits(
        dom,
        matching_environment(),
        &collection,
        &limits,
    )
    .unwrap()
}

fn compute(dom: &Node, css: &str, facts: Option<MediaEnvironment>) -> ComputedDocumentStyle {
    compute_document_styles_from_resolved_styles(dom, &resolve(dom, css, facts)).unwrap()
}

fn px(value: f32) -> Option<LengthPercentage> {
    Some(LengthPercentage::Length(Length::Px(value)))
}

fn assert_same_document_and_observations(
    actual: &ComputedDocumentStyle,
    expected: &ComputedDocumentStyle,
) {
    assert_eq!(actual, expected);
    assert_eq!(
        actual.viewport_debug_snapshot().unwrap(),
        expected.viewport_debug_snapshot().unwrap()
    );
}

#[test]
fn document_equality_preserves_bindings_and_entries_independently_of_observations() {
    let dom = document_element("div", vec![], vec![]);
    let facts = screen(800., 600.);
    let css = "div{width:10vw}";
    let width = compute(&dom, css, facts);
    let maximum = compute(&dom, "div{width:10vmax}", facts);
    assert_eq!(width, maximum);
    assert_ne!(
        width.viewport_debug_snapshot().unwrap(),
        maximum.viewport_debug_snapshot().unwrap()
    );

    let taller = compute(&dom, css, screen(800., 700.));
    let conditional = compute(&dom, "@media screen {div{width:10vw}}", facts);
    for other in [taller, conditional] {
        assert_eq!(width.entries(), other.entries());
        assert_ne!(width, other);
    }
    let mut quirks = width.clone();
    quirks.matching_environment =
        crate::SelectorMatchingEnvironment::new(html::DocumentMode::Quirks);
    assert_ne!(width, quirks);
    assert_ne!(width, compute(&dom, "div{width:11vw}", facts));
}

#[test]
fn axes_are_physical_css_pixels_and_preserve_signed_extrema() {
    let dom = document_element("div", vec![], vec![]);
    let css = "div{width:10vw;height:10vh;min-width:10vmin;max-width:10vmax;margin-left:-2vmin;margin-right:-2vmax;outline:red 3vw solid}";
    for (w, h) in [
        (800., 600.),
        (600., 800.),
        (0., 300.),
        (639.875, 640.125),
        (640.125, 639.875),
    ] {
        let facts = screen(w, h);
        let doc = compute(&dom, css, facts);
        let style = doc.entries()[0].style();
        assert_eq!(style.width(), px(w / 10.));
        assert_eq!(style.height(), px(h / 10.));
        assert_eq!(style.min_width(), px(w.min(h) / 10.));
        assert_eq!(style.max_width(), px(w.max(h) / 10.));
        assert_eq!(style.box_metrics().margin_left, -w.min(h) / 50.);
        assert_eq!(style.box_metrics().margin_right, -w.max(h) / 50.);
        assert_eq!(style.outline().width, (f64::from(w) * 0.03) as f32);
        assert!(style.depends_on_viewport(PropertyId::OutlineWidth));
        assert!(!style.depends_on_viewport(PropertyId::OutlineColor));
        assert!(doc.matches_media(MediaEnvironment::new(
            MediaTarget::Screen,
            Some((w, h)),
            Some(3.),
            Some(8)
        )));
        assert_same_document_and_observations(&doc, &compute(&dom, css, facts));
        assert!(!doc.matches_media(screen(w, h + 1.)));
        let debug = doc.viewport_debug_snapshot().unwrap();
        assert!(
            debug.contains("property=width value=10.0vw")
                && debug.contains("dependent=true impact=")
        );
    }
}

#[test]
fn availability_and_winner_binding_are_independent_for_sheet_and_inline() {
    let declarations =
        "width:7px;width:10vw!important;outline:blue solid 4px;outline:red 3vh solid";
    let cases = [
        (None, "viewport-unestablished"),
        (
            MediaEnvironment::new(MediaTarget::Screen, None, None, None),
            "viewport-screen-size-unavailable",
        ),
        (
            MediaEnvironment::new(MediaTarget::Print, None, None, None),
            "viewport-print-page-area-unavailable",
        ),
        (
            MediaEnvironment::new(MediaTarget::Print, Some((600., 800.)), None, None),
            "viewport-print-query-box-only",
        ),
        (screen(0., 0.), "screen"),
        (screen(800., 600.), "screen"),
    ];
    for inline in [false, true] {
        let attrs = if inline {
            vec![("style", Some(declarations))]
        } else {
            vec![]
        };
        let dom = materialize_element_ids(document_element(
            "div",
            attrs,
            vec![element("span", vec![], vec![])],
        ));
        let css = if inline {
            String::new()
        } else {
            format!("div{{{declarations}}}")
        };
        let sheet = stylesheet(&css);
        let inputs = if inline {
            vec![]
        } else {
            vec![author_input(&sheet)]
        };
        let limits = StyleResolutionLimits::default();
        for (old, reason) in cases {
            let resolved = resolve(&dom, &css, old);
            let doc = compute_document_styles_from_resolved_styles(&dom, &resolved).unwrap();
            let style = doc.entries()[0].style();
            let available = reason == "screen";
            assert_eq!(style.depends_on_viewport(PropertyId::Width), available);
            assert_eq!(
                style.width(),
                px(if !available {
                    7.
                } else if old == screen(0., 0.) {
                    0.
                } else {
                    80.
                })
            );
            assert_eq!(
                style.outline().width,
                if !available {
                    4.
                } else if old == screen(0., 0.) {
                    0.
                } else {
                    18.
                }
            );
            assert_eq!(
                style.outline().color,
                if available {
                    (255, 0, 0, 255)
                } else {
                    (0, 0, 255, 255)
                }
            );
            assert!(doc.viewport_debug_snapshot().unwrap().contains(reason));
            for (new, _) in cases {
                let current = RuleCollection::try_new_with_media(&inputs, &limits, new).unwrap();
                let fresh = resolve(&dom, &css, new);
                let computed = compute_document_styles_from_resolved_styles(&dom, &fresh).unwrap();
                assert_eq!(resolved.matches_media(new), old == new);
                assert_eq!(doc.matches_media(new), old == new);
                for (prior, styles) in [(&resolved, &computed), (&fresh, &doc), (&resolved, &doc)] {
                    let result = incremental(
                        &dom,
                        matching_environment(),
                        &current,
                        prior,
                        styles,
                        &[Id(2)],
                        &limits,
                    )
                    .unwrap();
                    assert_eq!(result.is_some(), old == new);
                    if let Some(result) = result {
                        assert_eq!(result.reused_prefix_len, 1);
                        assert_same_document_and_observations(&result.computed, &computed);
                    }
                }
            }
        }
    }
}

#[test]
fn print_query_box_changes_only_bind_media_evaluation() {
    let print = |width| MediaEnvironment::new(MediaTarget::Print, Some((width, 800.)), None, None);
    let limits = StyleResolutionLimits::default();
    let dom = materialize_element_ids(document_element(
        "div",
        vec![("style", Some("outline:solid 3vh"))],
        vec![element("span", vec![], vec![])],
    ));
    for (css, compatible) in [
        ("div{width:7px;width:10vw}", true),
        (
            "div{width:7px;width:10vw}@media print and (min-width:700px){div{width:12px}}",
            false,
        ),
    ] {
        let before = resolve(&dom, css, print(600.));
        let computed = compute_document_styles_from_resolved_styles(&dom, &before).unwrap();
        let after = compute(&dom, css, print(750.));
        assert_eq!(computed.entries()[0].style().width(), px(7.));
        assert_eq!(
            after.entries()[0].style().width(),
            px(if compatible { 7. } else { 12. })
        );
        for doc in [&computed, &after] {
            assert!(
                doc.viewport_debug_snapshot()
                    .unwrap()
                    .contains("viewport-print-query-box-only")
            );
            assert!(
                !doc.entries()[0]
                    .style()
                    .depends_on_viewport(PropertyId::OutlineWidth)
            );
        }
        assert_eq!(before.matches_media(print(750.)), compatible);
        assert_eq!(computed.matches_media(print(750.)), compatible);
        let sheet = stylesheet(css);
        let collection =
            RuleCollection::try_new_with_media(&[author_input(&sheet)], &limits, print(750.))
                .unwrap();
        let reused = incremental(
            &dom,
            matching_environment(),
            &collection,
            &before,
            &computed,
            &[Id(2)],
            &limits,
        )
        .unwrap();
        assert_eq!(reused.is_some(), compatible);
        if let Some(result) = reused {
            assert_eq!(result.reused_prefix_len, 1);
            assert_same_document_and_observations(&result.computed, &after);
        }
    }
}

#[test]
fn later_identity_mismatch_overrides_viewport_font_layout_impact() {
    use ComputedDocumentStyleInvalidationImpact::{LayoutAffecting, Unknown};

    let facts = screen(800., 600.);
    let tree = |child: &str| document_element("div", vec![], vec![element(child, vec![], vec![])]);
    let span = tree("span");
    let fixed = compute(&span, "div{font-size:16px}", facts);
    let css = "div{font-size:16px;font-size:2vw}";
    let same_shape = compute(&span, css, facts);
    let changed_shape = compute(&tree("em"), css, facts);

    let root = fixed.entries()[0].style();
    assert_eq!(root.font_size(), Length::Px(16.));
    assert!(!root.depends_on_viewport(PropertyId::FontSize));
    for (current, expected) in [(&same_shape, LayoutAffecting), (&changed_shape, Unknown)] {
        let current_root = current.entries()[0].style();
        assert_eq!(current_root.font_size(), root.font_size());
        assert!(current_root.depends_on_viewport(PropertyId::FontSize));
        assert_eq!(current.invalidation_impact_against(&fixed), expected);
        assert_eq!(fixed.invalidation_impact_against(current), expected);
    }
}

#[test]
fn provenance_tracks_effective_inherited_sources_and_equal_pixels() {
    use ComputedDocumentStyleInvalidationImpact::{LayoutAffecting, NoVisualImpact, PaintOnly};
    let dom = document_element(
        "div",
        vec![],
        vec![
            element("p", vec![], vec![]),
            element("span", vec![], vec![]),
            element("em", vec![], vec![]),
        ],
    );
    let facts = screen(800., 600.);
    let base =
        "p{width:inherit;font-size:unset} span{width:unset;font-size:initial} em{font-size:16px}";
    let run = |declarations: &str| compute(&dom, &format!("div{{{declarations}}}{base}"), facts);
    let doc = run("font-size:2vw;width:10vw");
    let fixed = run("font-size:16px;width:80px");
    assert_eq!(doc.invalidation_impact_against(&fixed), LayoutAffecting);
    assert_eq!(
        run("font-size:16px;width:10vw").invalidation_impact_against(&fixed),
        NoVisualImpact
    );
    assert_eq!(
        run("width:80px;outline:solid 1vw")
            .invalidation_impact_against(&run("width:80px;outline:solid 1px")),
        PaintOnly
    );
    for (i, e) in doc.entries().iter().enumerate() {
        assert_eq!(e.style().depends_on_viewport(PropertyId::FontSize), i < 2);
        assert_eq!(e.style().depends_on_viewport(PropertyId::Width), i < 2);
    }
    assert!(
        doc.viewport_debug_snapshot()
            .unwrap()
            .contains("inherited-from=")
    );
    let parent = doc.entries()[0].style();
    let child = compute_style(None, &[], Some(parent));
    assert!(child.depends_on_viewport(PropertyId::FontSize));
    let replacement = parent
        .with_property(PropertyId::Width, parent.get(PropertyId::Width).value())
        .unwrap();
    assert!(!replacement.depends_on_viewport(PropertyId::Width));
    assert!(replacement.depends_on_viewport(PropertyId::FontSize));
    for css in [
        "width:10vw;width:80px",
        "width:0vw;width:initial",
        "width:80px;width:5dvw",
        "font-size:inherit",
    ] {
        let fixed = run(css);
        assert!(fixed.matches_media(screen(400., 300.)));
        assert!(
            fixed
                .entries()
                .iter()
                .all(|e| !e.style().depends_on_viewport(PropertyId::Width))
        );
    }
    assert!(
        run("width:0vw").entries()[0]
            .style()
            .depends_on_viewport(PropertyId::Width)
    );
}

#[test]
fn viewport_arithmetic_bounds_and_recovery() {
    let dom = document_element("div", vec![], vec![]);
    for (raw, expected, bounded) in [
        ("16777216", 16777216., false),
        ("16777217", 16777216., true),
        ("2e38", 16777216., true),
        ("1e-999", 0., false),
    ] {
        let doc = compute(
            &dom,
            &format!("div{{margin-left:-{raw}vw;width:{raw}vw}}"),
            screen(100., 50.),
        );
        let style = doc.entries()[0].style();
        assert_eq!(style.width(), px(expected));
        assert_eq!(style.box_metrics().margin_left, -expected);
        assert!(
            doc.viewport_debug_snapshot()
                .unwrap()
                .contains(&format!("bounded={bounded}"))
        );
    }
    for raw in ["1024", "1025", "2e38"] {
        let doc = compute(
            &dom,
            &format!("div{{font-size:{raw}vw}}"),
            screen(100., 100.),
        );
        assert_eq!(doc.entries()[0].style().font_size(), Length::Px(1024.));
    }
    for value in ["2e38vw", "1.7976931348623157e308vw"] {
        let css = format!("div{{width:7px;width:{value}}}");
        let err = compute_document_styles_from_resolved_styles(
            &dom,
            &resolve(&dom, &css, screen(300., 50.)),
        )
        .unwrap_err();
        assert!(
            matches!(err,ComputedStyleResolutionError::Normalization(e) if e.kind()==ComputedValueNormalizationErrorKind::LengthOutOfRange)
        );
        assert_eq!(
            compute(&dom, &css, screen(0., 50.)).entries()[0]
                .style()
                .width(),
            px(0.)
        );
    }
    let zero = compute(
        &dom,
        "div{padding-left:9px;padding-left:-1vw}",
        screen(0., 0.),
    );
    assert_eq!(zero.entries()[0].style().box_metrics().padding_left, 9.);
}

#[test]
fn viewport_observations_count_properties_across_prefix_and_row_limits() {
    let facts = screen(800., 600.);
    let limits = StyleResolutionLimits::default();
    let css = "span{width:1vw} em{width:2vw;height:3vh}";
    let sheet = stylesheet(css);
    let inputs = [author_input(&sheet)];
    let collection = RuleCollection::try_new_with_media(&inputs, &limits, facts).unwrap();
    for (spans, pair, count) in [
        (0, false, 0),
        (128, false, 128),
        (129, false, 129),
        (127, true, 129),
    ] {
        let mut children: Vec<_> = (0..spans)
            .map(|_| element("span", vec![], vec![]))
            .collect();
        if pair {
            children.push(element("em", vec![], vec![]));
        }
        // Recompute only the last, fixed sibling. All observations come from the prefix.
        children.push(element("i", vec![], vec![]));
        let dom = materialize_element_ids(document_element("div", vec![], children));
        let resolved = resolve(&dom, css, facts);
        let full =
            compute_document_styles_from_resolved_styles_with_reuse_stats(&dom, &resolved).unwrap();
        if spans > 1 {
            assert!(full.reuse_stats.hits > 0);
        }
        let snapshot = full.computed.viewport_debug_snapshot().unwrap();
        let retained = full.computed.clone();
        assert_eq!(retained, full.computed);
        assert_eq!(retained.viewport_debug_snapshot().unwrap(), snapshot);
        assert_eq!(
            full.computed.invalidation_impact_against(&retained),
            ComputedDocumentStyleInvalidationImpact::NoVisualImpact
        );
        assert!(snapshot.contains(&format!("count: {count} truncated: {}", count > 128)));
        assert_eq!(snapshot.matches("selector-id=").count(), count.min(128));
        if pair {
            // Height precedes width in registry order, regardless of authored order.
            assert!(
                snapshot
                    .lines()
                    .last()
                    .unwrap()
                    .contains("property=height value=3.0vh")
            );
            assert!(!snapshot.contains("value=2.0vw"));
        }
        let len = retained.entries().len();
        let next = incremental(
            &dom,
            matching_environment(),
            &collection,
            &resolved,
            &retained,
            &[Id(len as u32)],
            &limits,
        )
        .unwrap()
        .unwrap();
        assert_eq!(next.reused_prefix_len, len - 1);
        assert_eq!(next.computed.viewport_debug_snapshot().unwrap(), snapshot);
    }
}

#[test]
fn observations_are_bounded_and_pass_local_reuse_keeps_parent_dependencies() {
    let children = (0..140).map(|_| element("span", vec![], vec![])).collect();
    let dom = document_element("div", vec![], children);
    let resolved = resolve(&dom, "div{font-size:2vw}", screen(800., 600.));
    let result =
        compute_document_styles_from_resolved_styles_with_reuse_stats(&dom, &resolved).unwrap();
    assert!(result.reuse_stats.hits > 0);
    let debug = result.computed.viewport_debug_snapshot().unwrap();
    assert_eq!(debug.matches("selector-id=").count(), 128);
    assert!(debug.contains("count: 141 truncated: true"));
    assert!(debug.len() <= 65536);
    assert_eq!(debug, result.computed.viewport_debug_snapshot().unwrap());
    let dom = document_element(
        "div",
        vec![],
        vec![
            element("p", vec![], vec![element("i", vec![], vec![])]),
            element("em", vec![], vec![element("i", vec![], vec![])]),
        ],
    );
    let result = compute(
        &dom,
        "p{font-size:2vw} em{font-size:16px}",
        screen(800., 600.),
    );
    assert!(
        result.entries()[2]
            .style()
            .depends_on_viewport(PropertyId::FontSize)
    );
    assert!(
        !result.entries()[4]
            .style()
            .depends_on_viewport(PropertyId::FontSize)
    );
}

#[test]
fn deferred_outline_and_inactive_groups_never_leak_partial_winners() {
    let dom = document_element("div", vec![], vec![]);
    for unit in [
        "svw", "svh", "svmin", "svmax", "lvw", "lvh", "lvmin", "lvmax", "dvw", "dvh", "dvmin",
        "dvmax",
    ] {
        let css = format!(
            "div{{outline:solid blue 7px;outline:red 1{unit} solid!important}} @media (min-width:700px){{div{{outline:solid 2vh}}}}"
        );
        let small = compute(&dom, &css, screen(640., 500.));
        let style = small.entries()[0].style();
        assert_eq!(style.outline().width, 7.);
        assert_eq!(style.outline().color, (0, 0, 255, 255));
        assert!(!style.depends_on_viewport(PropertyId::OutlineWidth));
        let large = compute(&dom, &css, screen(800., 500.));
        assert_eq!(large.entries()[0].style().outline().width, 10.);
    }
}

#[test]
fn suffix_replacement_reuses_only_compatible_seeds_and_releases_last_dependency() {
    let facts = screen(800., 600.);
    let limits = StyleResolutionLimits::default();
    let collection = RuleCollection::try_new_with_media(&[], &limits, facts).unwrap();
    let tree = |first: &str, last: &str| {
        materialize_element_ids(document_element(
            "div",
            vec![],
            vec![
                element("span", vec![("style", Some(first))], vec![]),
                element("span", vec![("style", Some(last))], vec![]),
            ],
        ))
    };
    let before = tree("width:10vw", "width:20vh");
    let resolved = resolve(&before, "", facts);
    let doc = compute_document_styles_from_resolved_styles(&before, &resolved).unwrap();
    let after = tree("width:10vw", "width:10vw");
    let result = incremental(
        &after,
        matching_environment(),
        &collection,
        &resolved,
        &doc,
        &[Id(3)],
        &limits,
    )
    .unwrap()
    .unwrap();
    assert_eq!(result.reused_prefix_len, 2);
    assert_same_document_and_observations(&result.computed, &compute(&after, "", facts));
    let changed = tree("width:80px", "width:80px");
    let execution = crate::cascade::StyleResolutionExecution::try_new(
        &changed,
        matching_environment(),
        &collection,
        &limits,
    )
    .unwrap();
    let updated = execution
        .resolve_document_styles_incremental_suffix(&result.resolved, &[Id(2)])
        .unwrap()
        .unwrap();
    assert_eq!(updated.stats.reused_prefix_len, 1);
    assert!(updated.resolved.matches_media(None));
    assert!(
        incremental(
            &changed,
            matching_environment(),
            &collection,
            &result.resolved,
            &result.computed,
            &[Id(2)],
            &limits
        )
        .unwrap()
        .is_none()
    );
    let fixed = compute_document_styles_from_resolved_styles(&changed, &updated.resolved).unwrap();
    assert_same_document_and_observations(&fixed, &compute(&changed, "", facts));
    assert!(fixed.matches_media(screen(100., 100.)));
    assert!(
        fixed
            .viewport_debug_snapshot()
            .unwrap()
            .contains("count: 0")
    );
}

#[test]
fn seeded_inheritance_and_image_hint_bypass_keep_the_pass_basis() {
    struct Hints;
    impl crate::cascade::ImageDimensionProvider for Hints {
        fn dimensions(&self, _: Id) -> crate::cascade::ImageDimensions {
            crate::cascade::ImageDimensions {
                width: Some(50),
                height: Some(80),
            }
        }
    }
    let facts = screen(800., 600.);
    let limits = StyleResolutionLimits::default();
    let dom = materialize_element_ids(document_element(
        "div",
        vec![("style", Some("font-size:2vw"))],
        vec![
            element("span", vec![], vec![]),
            element("span", vec![], vec![]),
            element("img", vec![("style", Some("width:20vh"))], vec![]),
        ],
    ));
    let collection = RuleCollection::try_new_with_media(&[], &limits, facts).unwrap();
    let execution = crate::cascade::StyleResolutionExecution::try_new(
        &dom,
        matching_environment(),
        &collection,
        &limits,
    )
    .unwrap()
    .with_image_hints(&Hints);
    let resolved = execution.resolve_document_styles().unwrap();
    let computed = compute_document_styles_from_resolved_styles(&dom, &resolved).unwrap();
    let image = computed.entries()[3].style();
    assert_eq!(image.width(), px(120.));
    assert_eq!(image.height(), px(80.));
    assert_eq!(image.image_hint_axes(), [false, true]);
    assert!(image.depends_on_viewport(PropertyId::Width));
    assert!(!image.depends_on_viewport(PropertyId::Height));
    let plan = attribute_invalidation_plan(vec![Id(3)]);
    let result =
        crate::try_compute_document_styles_for_invalidation_plan_from_execution_with_limits(
            &plan,
            &execution,
            Some((&resolved, &computed)),
        )
        .unwrap();
    let StylePlanExecution::IncrementalComputed(result) = result else {
        panic!("expected suffix")
    };
    assert_eq!(result.reused_prefix_len, 2);
    assert_eq!(result.reuse_stats.hits, 1);
    assert_eq!(result.reuse_stats.misses, 1);
    assert_same_document_and_observations(&result.computed, &computed);
}

#[test]
fn an2_viewport_insets_update_and_fall_back_as_one_declaration() {
    let dom = document_element("div", vec![], vec![]);
    let css = "div { inset: -3px; inset: -10vw 25% 5vh auto !important; }";
    let unavailable = compute(&dom, css, None);
    let style = unavailable.entries()[0].style();
    assert_eq!(
        [style.top(), style.right(), style.bottom(), style.left()],
        [px(-3.); 4]
    );

    for (width, height) in [(800., 600.), (640., 400.)] {
        let doc = compute(&dom, css, screen(width, height));
        let style = doc.entries()[0].style();
        assert_eq!(style.top(), px(-width / 10.));
        assert_eq!(
            style.right(),
            Percentage::from_percent(25.).map(LengthPercentage::Percentage)
        );
        assert_eq!(style.bottom(), px(height / 20.));
        assert_eq!(style.left(), None);
        assert!(style.depends_on_viewport(PropertyId::Top));
        assert!(style.depends_on_viewport(PropertyId::Bottom));
        assert!(!style.depends_on_viewport(PropertyId::Right));
    }
}

#[test]
fn am2_line_height_keeps_direct_and_font_size_viewport_dependencies() {
    use crate::values::LineHeight;

    let dom = document_element(
        "main",
        vec![],
        vec![
            element("span", vec![], vec![]),
            element("em", vec![], vec![]),
        ],
    );
    let css = "main { font-size: 4vw; line-height: 150% }                span { font-size: 12px }                em { line-height: 5vh }";
    for (width, height) in [(500., 600.), (1000., 800.)] {
        let doc = compute(&dom, css, screen(width, height));
        let inherited_px = width * 0.06;
        for (index, pixels) in [(0, inherited_px), (1, inherited_px), (2, height * 0.05)] {
            let style = doc.entries()[index].style();
            assert!(style.depends_on_viewport(PropertyId::LineHeight));
            assert_eq!(style.line_height(), LineHeight::Length(Length::Px(pixels)));
        }
        let snapshot = doc.viewport_debug_snapshot().unwrap();
        assert!(snapshot.contains("property=line-height source=element-font-size"));
        assert!(snapshot.contains("property=line-height inherited-from="));
        assert!(snapshot.contains("property=line-height value=5.0vh"));
    }

    let unavailable = compute(&dom, "main { line-height: 20px; line-height: 2vh }", None);
    assert_eq!(
        unavailable.entries()[0].style().line_height(),
        LineHeight::Length(Length::Px(20.))
    );
}

#[test]
fn ao2_composite_viewport_dependencies_survive_inheritance_and_resize() {
    let dom = document_element("div", vec![], vec![element("span", vec![], vec![])]);
    let css = "div {
        grid-template-columns: 7px; grid-template-columns: repeat(2, minmax(10vw, 1fr) 5vh);
        border-spacing: 3px 10vh;
    } span { grid-template-columns: inherit; }";
    let first = compute(&dom, css, screen(500., 600.));
    let resized = compute(&dom, css, screen(800., 400.));
    for doc in [&first, &resized] {
        for entry in doc.entries() {
            assert!(
                entry
                    .style()
                    .depends_on_viewport(PropertyId::GridTemplateColumns)
            );
            assert!(entry.style().depends_on_viewport(PropertyId::BorderSpacing));
        }
        let debug = doc.viewport_debug_snapshot().unwrap();
        assert!(debug.contains("property=grid-template-columns value=10.0vw"));
        assert!(debug.contains("property=grid-template-columns inherited-from="));
    }
    assert_eq!(
        resized.invalidation_impact_against(&first),
        ComputedDocumentStyleInvalidationImpact::LayoutAffecting
    );
    let unavailable = compute(&dom, css, None);
    assert_eq!(
        unavailable.entries()[1]
            .style()
            .get(PropertyId::GridTemplateColumns)
            .value()
            .to_debug_label(),
        "7px"
    );
}

#[test]
fn ap2_visual_viewport_lengths_use_current_basis_and_preserve_fallbacks() {
    let dom = document_element("div", vec![], vec![]);
    let css = "div { background-size: 4px; background: left top / 10vw 25% red;
                     border: solid; border-width: 1e100px !important; box-shadow: 1vw 2px 3px; }";
    let changed = compute(&dom, css, screen(500.0, 400.0));
    let previous = compute(&dom, css, screen(800.0, 400.0));
    let fallback = compute(&dom, css, None);
    let size = |document: &ComputedDocumentStyle| {
        document.entries()[0]
            .style()
            .get(PropertyId::BackgroundSize)
            .value()
            .to_debug_label()
    };
    assert_eq!(size(&previous), "80px 25%");
    assert_eq!(size(&changed), "50px 25%");
    assert_eq!(size(&fallback), "4px auto");
    assert_eq!(
        fallback.entries()[0].style().background_color(),
        (0, 0, 0, 0)
    );
    assert_eq!(changed.entries()[0].style().border_edges().top.width, 3.0);
    assert!(
        changed
            .viewport_debug_snapshot()
            .unwrap()
            .contains("property=background-size")
    );
    assert!(
        changed
            .viewport_debug_snapshot()
            .unwrap()
            .contains("property=box-shadow")
    );
}
