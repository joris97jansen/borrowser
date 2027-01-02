use super::*;
use crate::{
    ComputedStyleInvalidationImpact::{LayoutAffecting, NoVisualImpact, PaintOnly},
    SpecifiedValueParseErrorKind,
    values::visual::{
        CssImage, FilterFunction, GradientDirection, TransformFunction, VisualColor, VisualValue,
    },
};

fn show(style: &ComputedStyle, property: &str) -> String {
    style
        .get(PropertyId::from_name(property).unwrap())
        .value()
        .to_debug_label()
}

fn single_style(declarations: &str) -> ComputedStyle {
    let dom = document_element("div", vec![], vec![]);
    let css = stylesheet(&format!("div {{ {declarations} }}"));
    compute_document_styles(&dom, &[css]).unwrap().entries()[0]
        .style()
        .clone()
}

#[test]
fn ap2_background_layers_keep_independent_lists_and_normalize_positions() {
    let style = single_style(
        r#"
        background: padding-box repeating-linear-gradient(to top right, red 10% 12%, currentColor 50px)
            no-repeat right top / 25% auto content-box fixed,
            url("icons/p\61 nel.png") round center / cover border-box red;
        background-repeat: repeat-y;
    "#,
    );
    assert_eq!(style.background_color(), (255, 0, 0, 255));
    let Some(VisualValue::BackgroundImage(images)) =
        style.visual_value(PropertyId::BackgroundImage)
    else {
        panic!("expected computed image list");
    };
    let [CssImage::LinearGradient(gradient), CssImage::Url(url)] = images.as_slice() else {
        panic!("expected the authored gradient above the URL layer");
    };
    assert_eq!(url.text(), "icons/panel.png");
    assert!(url.stylesheet().is_some());
    assert!(gradient.repeating);
    assert_eq!(gradient.direction, GradientDirection::TopRight);
    assert_eq!(gradient.stops.len(), 3);
    assert_eq!(gradient.stops[0].color, VisualColor::Rgba((255, 0, 0, 255)));
    assert_eq!(gradient.stops[2].color, VisualColor::CurrentColor);
    assert_eq!(
        gradient.stops[2].position,
        Some(LengthPercentage::Length(Length::Px(50.0)))
    );
    for (property, computed) in [
        ("background-repeat", "no-repeat repeat"),
        ("background-position", "100% 0%, 50% 50%"),
        ("background-size", "25% auto, cover"),
        ("background-origin", "padding-box, border-box"),
        ("background-clip", "content-box, border-box"),
        ("background-attachment", "fixed, scroll"),
    ] {
        assert_eq!(show(&style, property), computed, "{property}");
    }
    let debug = show(&style, "background-image");
    assert!(debug.contains("url(<redacted>)"));
    assert!(!debug.contains("panel.png"));
}

#[test]
fn ap2_background_shorthand_resets_and_invalid_layers_are_atomic() {
    let style = single_style(
        r"
        background: url(icons/s\74 atus.svg) repeat-x top / 30px content-box fixed blue;
        background: red, url(top.png) !important;
        background: url(top.png) / cover red !important;
        background: url(top.png), !important;
        background: url(top.png) border-box content-box padding-box red !important;
        background: image-set(url(top.png) 1x) red !important;
    ",
    );
    assert_eq!(style.background_color(), (0, 0, 255, 255));
    let Some(VisualValue::BackgroundImage(image)) = style.visual_value(PropertyId::BackgroundImage)
    else {
        panic!("expected image list");
    };
    let [CssImage::Url(url)] = image.as_slice() else {
        panic!("expected URL");
    };
    assert_eq!(url.text(), "icons/status.svg");
    assert_eq!(show(&style, "background-size"), "30px auto");

    let reset = single_style(
        "background-image: url(test.png); background-clip: content-box; background-size: cover; background: green",
    );
    assert_eq!(reset.background_color(), (0, 128, 0, 255));
    for (name, value) in [
        ("background-image", "none"),
        ("background-clip", "border-box"),
        ("background-size", "auto auto"),
    ] {
        assert_eq!(show(&reset, name), value);
    }
}

#[test]
fn ap2_borders_compute_side_widths_colors_and_elliptical_corners() {
    let style = single_style(
        "
        color: blue;
        border: thick solid red;
        border-width: thin 4px medium;
        border-color: green red;
        border-style: dotted solid solid double;
        border-right: solid;
        border-bottom: hidden 12px white;
        border-top: 20px red unset !important;
        border-radius: 2px 6px 10px / 10% 20%;
        border-top-right-radius: 18%;
        border-radius: 1px / / 2px !important;
        border-bottom-left-radius: -1px !important;
    ",
    );
    let borders = style.border_edges();
    assert_eq!(
        (
            borders.top.width,
            borders.right.width,
            borders.bottom.width,
            borders.left.width
        ),
        (1.0, 3.0, 0.0, 4.0)
    );
    assert_eq!(borders.top.style, crate::BorderStyle::Dotted);
    assert_eq!(borders.left.style, crate::BorderStyle::Double);
    assert_eq!(borders.right.color, (0, 0, 255, 255));
    assert_eq!(borders.top.color, (0, 128, 0, 255));
    assert_eq!(style.box_metrics().border_top, 1.0);
    assert_eq!(show(&style, "border-bottom-width"), "0px");
    for (name, value) in [
        ("border-top-left-radius", "2px 10%"),
        ("border-top-right-radius", "18% 18%"),
        ("border-bottom-right-radius", "10px 10%"),
        ("border-bottom-left-radius", "6px 20%"),
    ] {
        assert_eq!(show(&style, name), value);
    }
    let reset =
        single_style("border-width: 20px; border-style: dashed; border-color: green; border: red;");
    assert_eq!(reset.border_edges().top.style, crate::BorderStyle::None);
    assert_eq!(reset.border_edges().top.width, 0.0);
    assert_eq!(reset.border_edges().top.color, (255, 0, 0, 255));
}

#[test]
fn ap2_url_source_and_current_color_survive_css_wide_inheritance() {
    let dom = document_element(
        "main",
        vec![],
        vec![
            element("div", vec![], vec![]),
            element(
                "p",
                vec![("style", Some("background-image: url(panel.png)"))],
                vec![],
            ),
        ],
    );
    let css = stylesheet(
        "
        main { color: red; background: url(panel.png) currentcolor; border: solid;
               opacity: .3; box-shadow: 1px 2px; text-shadow: 1px 2px; }
        div { color: blue; background: inherit; border: inherit; }
    ",
    );
    let computed = compute_document_styles(&dom, &[css]).unwrap();
    let main = computed.entries()[0].style();
    let child = computed.entries()[1].style();
    let inline = computed.entries()[2].style();
    assert_eq!(child.background_color(), (0, 0, 255, 255));
    assert_eq!(child.border_edges().right.color, (0, 0, 255, 255));
    assert_eq!(child.border_edges().right.width, 3.0);
    assert_eq!(show(child, "opacity"), "1");
    assert_eq!(show(child, "box-shadow"), "none");
    assert_eq!(show(child, "text-shadow"), "1px 2px 0px currentcolor");
    let image = PropertyId::BackgroundImage;
    assert_eq!(main.visual_value(image), child.visual_value(image));
    assert_ne!(main.visual_value(image), inline.visual_value(image));
}

#[test]
fn ap2_effects_preserve_order_and_compute_ranges_and_defaults() {
    let style = single_style(
        "
        box-shadow: inset -1px 2px 3px -4px red, 0 2px;
        text-shadow: blue 1px 2px 4px;
        opacity: 230%;
        transform: translateX(25%) rotate(.5turn) scale(50%, 2) skewY(10deg);
        transform-origin: bottom left;
        filter: blur(2px) brightness(150%) grayscale(120%) opacity();
        filter: brightness(-.1) !important;
        transform: translate(1px 2px) !important;
        box-shadow: 0 red 0 !important;
        text-shadow: 1px 2px 3px 4px !important;
    ",
    );
    assert_eq!(show(&style, "opacity"), "1");
    assert_eq!(show(&single_style("opacity: -0.5"), "opacity"), "0");
    assert_eq!(
        show(&style, "box-shadow"),
        "-1px 2px 3px -4px rgba(255, 0, 0, 255) inset, 0px 2px 0px 0px currentcolor"
    );
    assert_eq!(
        show(&style, "text-shadow"),
        "1px 2px 4px rgba(0, 0, 255, 255)"
    );
    assert_eq!(show(&style, "transform-origin"), "0% 100%");
    let Some(VisualValue::Transform(Some(functions))) = style.visual_value(PropertyId::Transform)
    else {
        panic!("expected transform list");
    };
    let [
        TransformFunction::Translate(
            [
                Some(LengthPercentage::Percentage(x)),
                Some(LengthPercentage::Length(Length::Px(0.0))),
            ],
        ),
        TransformFunction::Rotate(angle),
        TransformFunction::Scale([sx, sy]),
        TransformFunction::Skew([_, skew_y]),
    ] = functions.as_ref()
    else {
        panic!("expected ordered 2D functions");
    };
    assert_eq!(x.percent(), 25.0);
    assert_eq!(
        [angle.get(), sx.get(), sy.get(), skew_y.get()],
        [180.0, 0.5, 2.0, 10.0]
    );
    let Some(VisualValue::Filter(Some(filters))) = style.visual_value(PropertyId::Filter) else {
        panic!("expected filter list");
    };
    let [
        FilterFunction::Blur(Some(Length::Px(2.0))),
        FilterFunction::Brightness(brightness),
        FilterFunction::Grayscale(grayscale),
        FilterFunction::Opacity(opacity),
    ] = filters.as_ref()
    else {
        panic!("expected ordered filters");
    };
    assert_eq!(
        [brightness.get(), grayscale.get(), opacity.get()],
        [1.5, 1.0, 1.0]
    );
}

#[test]
fn ap2_unsupported_image_functions_and_malformed_visual_values_are_rejected() {
    use SpecifiedValueParseErrorKind::*;
    for (name, value, kind) in [
        (
            "background-image",
            "radial-gradient(red, blue)",
            UnsupportedFunction,
        ),
        (
            "background-image",
            "cross-fade(url(a), url(b))",
            UnsupportedFunction,
        ),
        ("background-image", "url('a', 'b')", UnsupportedUrl),
        (
            "background-image",
            "linear-gradient(10deg top, red, blue)",
            UnsupportedKeyword,
        ),
        (
            "background-image",
            "linear-gradient(red 0% 100%)",
            UnexpectedComponentCount,
        ),
        ("background-image", "none,", UnexpectedComponentCount),
        ("background-repeat", "repeat-x round", UnsupportedKeyword),
        ("background-position", "left right", UnsupportedKeyword),
        ("background-size", "4px -1%", NegativeLengthNotAllowed),
        ("border-top-width", "-1px", NegativeLengthNotAllowed),
        ("border-top-left-radius", "-1%", NegativeLengthNotAllowed),
        ("box-shadow", "0 1px -1px", NegativeLengthNotAllowed),
        ("filter", "blur(-1px)", NegativeLengthNotAllowed),
    ] {
        let css = stylesheet(&format!("div{{{name}:{value}}}"));
        let crate::Rule::Style(rule) = &css.stylesheet.rules[0] else {
            panic!("expected one style rule");
        };
        let declaration = &rule.declarations.declarations[0];
        let error = crate::parse_specified_declaration_value(
            PropertyId::from_name(name).unwrap(),
            &declaration.value,
        )
        .unwrap_err();
        assert_eq!(error.kind(), kind, "{name}: {value}");
    }
}

#[test]
fn ap2_css_impact_distinguishes_paint_clips_and_layout_overflow() {
    let initial = single_style("");
    for (authored, expected) in [
        ("background-image: linear-gradient(blue, red)", PaintOnly),
        ("background-clip: content-box", PaintOnly),
        ("border-radius: 2px", PaintOnly),
        ("opacity: .5", PaintOnly),
        ("box-shadow: 1px 2px", PaintOnly),
        ("transform-origin: right bottom", PaintOnly),
        ("transform: translate(1px, 2%)", LayoutAffecting),
        ("filter: blur(2px)", LayoutAffecting),
        ("overflow: hidden", LayoutAffecting),
        ("border: thin solid", LayoutAffecting),
        ("border-width: thick", NoVisualImpact),
        (
            "opacity: 120%; background-position: left top",
            NoVisualImpact,
        ),
    ] {
        assert_eq!(
            single_style(authored).invalidation_impact_against(&initial),
            expected,
            "{authored}"
        );
    }
    let radius = PropertyId::BorderTopLeftRadius
        .metadata()
        .invalidation_impact;
    assert!(radius.affects_paint_clip() && !radius.affects_overflow_clip());
    let opacity = PropertyId::Opacity.metadata().invalidation_impact;
    assert!(
        opacity.affects_paint_order()
            && opacity.affects_visual_effect()
            && opacity.affects_future_compositor()
    );
    let transform = PropertyId::Transform.metadata().invalidation_impact;
    assert!(
        transform.affects_overflow_clip()
            && transform.affects_visual_effect()
            && transform.affects_paint_order()
    );
}
