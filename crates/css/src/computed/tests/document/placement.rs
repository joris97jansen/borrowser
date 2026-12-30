use super::*;
use crate::{BreakBetween, BreakInside, Clear, Float};

fn px(value: f32) -> Option<LengthPercentage> {
    Some(LengthPercentage::Length(Length::Px(value)))
}

fn insets(style: &ComputedStyle) -> [Option<LengthPercentage>; 4] {
    [style.top(), style.right(), style.bottom(), style.left()]
}

#[test]
fn an2_insets_expand_in_physical_order_and_cascade_atomically() {
    let dom = document_element("div", vec![], vec![]);
    let cases = [
        ("inset: 1px", [px(1.); 4]),
        ("inset: 1px 2px", [px(1.), px(2.), px(1.), px(2.)]),
        ("inset: 1px 2px 3px", [px(1.), px(2.), px(3.), px(2.)]),
        (
            "inset: 1px /* sides */ auto 3px -4px",
            [px(1.), None, px(3.), px(-4.)],
        ),
        (
            "left: 9px; top: -25%; right: 0; bottom: auto; inset: 3px 4px bogus !important",
            [
                Percentage::from_percent(-25.).map(LengthPercentage::Percentage),
                px(0.),
                None,
                px(9.),
            ],
        ),
        (
            "inset: 4px; inset: 1px 2px 3px 4px 5px; inset: auto initial",
            [px(4.); 4],
        ),
        (
            "left: 6px; inset: 3px !important; top: 1px; bottom: -2px !important",
            [px(3.), px(3.), px(-2.), px(3.)],
        ),
        ("inset: 4px; inset: initial", [None; 4]),
    ];
    for (declarations, expected) in cases {
        let sheet = stylesheet(&format!("div {{ {declarations} }}"));
        let computed = compute_document_styles(&dom, &[sheet]).unwrap();
        assert_eq!(
            insets(computed.entries()[0].style()),
            expected,
            "{declarations}"
        );
    }
}

#[test]
fn an2_placement_values_obey_defaults_explicit_inheritance_and_float_computation() {
    let dom = document_element(
        "section",
        vec![],
        vec![
            element("span", vec![], vec![]),
            element("p", vec![], vec![]),
            element("div", vec![], vec![]),
            element("aside", vec![], vec![element("small", vec![], vec![])]),
            element("footer", vec![], vec![]),
        ],
    );
    let sheet = stylesheet(
        "section {
            position: relative; z-index: -2; inset: -5px; float: RIGHT; clear: both;
            break-before: recto; break-after: avoid-page; break-inside: avoid-column;
        }
        span { inset: inherit; float: inherit; clear: inherit; break-inside: inherit; }
        p { inset: unset; float: unset; break-before: unset; }
        div { float: left; position: absolute; }
        aside { position: fixed; float: inherit; }
        small { float: inherit; }
        footer { display: none; position: absolute; float: right; }",
    );
    let computed = compute_document_styles(&dom, &[sheet]).unwrap();
    let entries = computed.entries();
    let parent = entries[0].style();
    assert_eq!(parent.position(), Position::Relative);
    assert_eq!(parent.z_index(), ZIndex::Integer(-2));
    assert_eq!(parent.break_before(), BreakBetween::Recto);
    assert_eq!(parent.break_after(), BreakBetween::AvoidPage);
    let inherited = entries[1].style();
    assert_eq!(insets(inherited), [px(-5.); 4]);
    assert_eq!(inherited.float(), Float::Right);
    assert_eq!(inherited.clear(), Clear::Both);
    assert_eq!(inherited.break_inside(), BreakInside::AvoidColumn);
    assert_eq!(inherited.break_before(), BreakBetween::Auto);
    let defaulted = entries[2].style();
    assert_eq!(insets(defaulted), [None; 4]);
    assert_eq!(defaulted.position(), Position::Static);
    assert_eq!(defaulted.z_index(), ZIndex::Auto);
    assert_eq!(defaulted.float(), Float::None);
    assert_eq!(defaulted.clear(), Clear::None);
    assert_eq!(defaulted.break_before(), BreakBetween::Auto);
    assert_eq!(defaulted.break_after(), BreakBetween::Auto);
    assert_eq!(defaulted.break_inside(), BreakInside::Auto);
    for entry in &entries[3..6] {
        assert_eq!(entry.style().float(), Float::None);
    }
    assert_eq!(entries[6].style().float(), Float::Right);
}

#[test]
fn an2_break_aliases_and_invalid_values_use_canonical_cascade_winners() {
    let dom = document_element(
        "div",
        vec![("style", Some("page-break-after: LEFT !important;"))],
        vec![],
    );
    let sheet = stylesheet(
        "div {
            break-before: column; page-break-before: ALWAYS !important;
            break-before: verso; page-break-before: recto !important;
            break-after: recto !important; page-break-after: avoid;
            page-break-inside: avoid; page-break-inside: always !important;
            break-inside: page !important; break-inside: avoid-region !important;
            float: left; float: both !important; float: inline-end !important;
            clear: right; clear: auto !important; clear: inline-start !important;
            position: sticky; position: center !important;
            z-index: -1; z-index: 1.5 !important;
            top: -2px; top: 1 !important; top: 2em !important;
            inset-inline-start: 50px;
        }",
    );
    let computed = compute_document_styles(&dom, &[sheet]).unwrap();
    let style = computed.entries()[0].style();
    assert_eq!(style.break_before(), BreakBetween::Page);
    assert_eq!(style.break_after(), BreakBetween::Left);
    assert_eq!(style.break_inside(), BreakInside::Avoid);
    assert_eq!(style.float(), Float::Left);
    assert_eq!(style.clear(), Clear::Right);
    assert_eq!(style.position(), Position::Sticky);
    assert_eq!(style.z_index(), ZIndex::Integer(-1));
    assert_eq!(style.top(), px(-2.));
    assert_eq!(style.left(), None);
}
