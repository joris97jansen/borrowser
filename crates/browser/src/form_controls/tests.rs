use super::*;
use gfx::input::InputValueStore;
use html::{Node, internal::Id};

fn elem(id: u32, name: &str, attributes: Vec<(&str, Option<&str>)>, children: Vec<Node>) -> Node {
    namespaced_elem(id, html::ElementNamespace::Html, name, attributes, children)
}

fn namespaced_elem(
    id: u32,
    namespace: html::ElementNamespace,
    name: &str,
    attributes: Vec<(&str, Option<&str>)>,
    children: Vec<Node>,
) -> Node {
    html::internal::node_element_from_parts(
        Id(id),
        html::internal::expanded_name(namespace, name),
        attributes
            .into_iter()
            .map(|(name, value)| {
                html::internal::unqualified_attribute(name, value.unwrap_or_default())
            })
            .collect(),
        Vec::new(),
        children,
    )
}

#[test]
fn foreign_input_and_textarea_lookalikes_do_not_seed_form_control_state() {
    let dom = doc(vec![
        namespaced_elem(
            1,
            html::ElementNamespace::Svg,
            "input",
            vec![("value", Some("foreign")), ("checked", None)],
            Vec::new(),
        ),
        namespaced_elem(
            2,
            html::ElementNamespace::MathMl,
            "textarea",
            Vec::new(),
            vec![text(3, "foreign")],
        ),
        input(4, "text", vec![("value", Some("html"))]),
    ]);
    let mut store = InputValueStore::new();
    let _ = seed_input_state_from_dom(&mut store, &dom);

    assert!(!store.has(Id(1)));
    assert!(!store.is_checked(Id(1)));
    assert!(!store.has(Id(2)));
    assert_eq!(store.get(Id(4)), Some("html"));
}

fn input<'a>(id: u32, ty: &'a str, extra_attrs: Vec<(&'a str, Option<&'a str>)>) -> Node {
    let mut attributes = vec![("type", Some(ty))];
    attributes.extend(extra_attrs);
    elem(id, "input", attributes, Vec::new())
}

fn doc(children: Vec<Node>) -> Node {
    Node::Document {
        id: Id(0),
        doctype: None,
        children,
    }
}

fn text(id: u32, text: &str) -> Node {
    Node::Text {
        id: Id(id),
        text: text.to_string(),
    }
}

fn find_element<'a>(node: &'a Node, name: &str) -> Option<&'a Node> {
    if node.element().is_some_and(|element| {
        element.namespace() == html::ElementNamespace::Html
            && element.name().eq_ignore_ascii_case(name)
    }) {
        return Some(node);
    }
    node.children()?
        .iter()
        .find_map(|child| find_element(child, name))
}

#[test]
fn parser_created_template_contents_do_not_initialize_form_controls() {
    let template = html::internal::template_element_from_parts(
        Id(1),
        html::internal::html_name("template"),
        Vec::new(),
        Vec::new(),
        Id(2),
        vec![input(3, "text", vec![("value", Some("inert"))])],
        Vec::new(),
    );
    let dom = doc(vec![template, input(4, "text", Vec::new())]);

    let mut store = InputValueStore::new();
    let _ = seed_input_state_from_dom(&mut store, &dom);

    assert!(!store.has(Id(3)));
    assert!(store.has(Id(4)));
}

#[test]
fn seeds_checkbox_checked_state() {
    let dom = doc(vec![elem(
        1,
        "div",
        Vec::new(),
        vec![
            input(2, "checkbox", vec![("checked", None)]),
            input(3, "checkbox", Vec::new()),
        ],
    )]);

    let mut store = InputValueStore::new();
    let _ = seed_input_state_from_dom(&mut store, &dom);

    assert!(store.is_checked(Id(2)));
    assert!(!store.is_checked(Id(3)));
}

#[test]
fn seeds_radio_groups_exclusive_within_same_parent() {
    let dom = doc(vec![elem(
        1,
        "div",
        Vec::new(),
        vec![
            input(2, "radio", vec![("name", Some("g")), ("checked", None)]),
            input(3, "radio", vec![("name", Some("g")), ("checked", None)]),
        ],
    )]);

    let mut store = InputValueStore::new();
    let _ = seed_input_state_from_dom(&mut store, &dom);

    assert!(!store.is_checked(Id(2)));
    assert!(store.is_checked(Id(3)));
}

#[test]
fn seeds_radio_groups_exclusive_across_sibling_containers() {
    let dom = doc(vec![
        elem(
            1,
            "div",
            Vec::new(),
            vec![input(
                2,
                "radio",
                vec![("name", Some("g")), ("checked", None)],
            )],
        ),
        elem(
            3,
            "div",
            Vec::new(),
            vec![input(
                4,
                "radio",
                vec![("name", Some("g")), ("checked", None)],
            )],
        ),
    ]);

    let mut store = InputValueStore::new();
    let index = seed_input_state_from_dom(&mut store, &dom);

    // Same name, same document scope: last checked wins.
    assert!(!store.is_checked(Id(2)));
    assert!(store.is_checked(Id(4)));

    // Clicking one must uncheck the other, even across sibling containers.
    assert!(index.click_radio(&mut store, Id(2)));
    assert!(store.is_checked(Id(2)));
    assert!(!store.is_checked(Id(4)));
}

#[test]
fn seeds_radio_groups_are_scoped_per_form() {
    let dom = doc(vec![
        elem(
            1,
            "form",
            Vec::new(),
            vec![input(
                2,
                "radio",
                vec![("name", Some("g")), ("checked", None)],
            )],
        ),
        elem(
            3,
            "form",
            Vec::new(),
            vec![input(
                4,
                "radio",
                vec![("name", Some("g")), ("checked", None)],
            )],
        ),
    ]);

    let mut store = InputValueStore::new();
    let index = seed_input_state_from_dom(&mut store, &dom);

    // Same name but different forms: both can be checked.
    assert!(store.is_checked(Id(2)));
    assert!(store.is_checked(Id(4)));

    // Clicking one form's radio must not affect the other form.
    assert!(!index.click_radio(&mut store, Id(2))); // already checked
    assert!(store.is_checked(Id(2)));
    assert!(store.is_checked(Id(4)));
}

#[test]
fn radios_outside_form_do_not_conflict_with_radios_inside_form() {
    let dom = doc(vec![
        // outside form
        input(1, "radio", vec![("name", Some("g")), ("checked", None)]),
        // inside form
        elem(
            2,
            "form",
            Vec::new(),
            vec![
                input(3, "radio", vec![("name", Some("g"))]),
                input(4, "radio", vec![("name", Some("g")), ("checked", None)]),
            ],
        ),
    ]);

    let mut store = InputValueStore::new();
    let index = seed_input_state_from_dom(&mut store, &dom);

    // Outside-form checked stays checked; inside-form checked stays checked.
    assert!(store.is_checked(Id(1)));
    assert!(store.is_checked(Id(4)));
    assert!(!store.is_checked(Id(3)));

    // Clicking inside form shouldn't affect outside.
    assert!(index.click_radio(&mut store, Id(3)));
    assert!(store.is_checked(Id(1)));
    assert!(store.is_checked(Id(3)));
    assert!(!store.is_checked(Id(4)));
}

#[test]
fn stored_radio_selection_overrides_html_defaults() {
    let dom = doc(vec![elem(
        1,
        "div",
        Vec::new(),
        vec![
            input(2, "radio", vec![("name", Some("g")), ("checked", None)]),
            input(3, "radio", vec![("name", Some("g"))]),
        ],
    )]);

    let mut store = InputValueStore::new();
    store.ensure_initial_checked(Id(3), true);

    let _ = seed_input_state_from_dom(&mut store, &dom);

    assert!(!store.is_checked(Id(2)));
    assert!(store.is_checked(Id(3)));
}

#[test]
fn stored_duplicate_checked_radios_keep_first_in_dom_order() {
    let dom = doc(vec![elem(
        1,
        "div",
        Vec::new(),
        vec![
            input(2, "radio", vec![("name", Some("g"))]),
            input(3, "radio", vec![("name", Some("g"))]),
        ],
    )]);

    let mut store = InputValueStore::new();
    store.ensure_initial_checked(Id(2), true);
    store.ensure_initial_checked(Id(3), true);

    let _ = seed_input_state_from_dom(&mut store, &dom);

    assert!(store.is_checked(Id(2)));
    assert!(!store.is_checked(Id(3)));
}

#[test]
fn click_radio_unchecks_siblings_in_same_parent_group() {
    let dom = doc(vec![elem(
        1,
        "div",
        Vec::new(),
        vec![
            input(2, "radio", vec![("name", Some("g"))]),
            input(3, "radio", vec![("name", Some("g"))]),
        ],
    )]);

    let mut store = InputValueStore::new();
    let index = seed_input_state_from_dom(&mut store, &dom);

    assert!(index.click_radio(&mut store, Id(2)));
    assert!(store.is_checked(Id(2)));
    assert!(!store.is_checked(Id(3)));

    assert!(index.click_radio(&mut store, Id(3)));
    assert!(!store.is_checked(Id(2)));
    assert!(store.is_checked(Id(3)));
}

#[test]
fn radio_group_name_matching_is_case_sensitive() {
    let dom = doc(vec![elem(
        1,
        "div",
        Vec::new(),
        vec![
            input(2, "radio", vec![("name", Some("group")), ("checked", None)]),
            input(3, "radio", vec![("name", Some("Group")), ("checked", None)]),
        ],
    )]);

    let mut store = InputValueStore::new();
    let index = seed_input_state_from_dom(&mut store, &dom);

    // Different-cased names are different groups, so both can be checked.
    assert!(store.is_checked(Id(2)));
    assert!(store.is_checked(Id(3)));

    // Clicking one group must not affect the other.
    let _ = index.click_radio(&mut store, Id(2));
    assert!(store.is_checked(Id(2)));
    assert!(store.is_checked(Id(3)));
}

#[test]
fn click_radio_without_name_does_not_uncheck_others() {
    let dom = doc(vec![elem(
        1,
        "div",
        Vec::new(),
        vec![input(2, "radio", Vec::new()), input(3, "radio", Vec::new())],
    )]);

    let mut store = InputValueStore::new();
    let index = seed_input_state_from_dom(&mut store, &dom);

    assert!(index.click_radio(&mut store, Id(2)));
    assert!(store.is_checked(Id(2)));
    assert!(!store.is_checked(Id(3)));

    assert!(index.click_radio(&mut store, Id(3)));
    assert!(store.is_checked(Id(2)));
    assert!(store.is_checked(Id(3)));
}

#[test]
fn moving_radio_between_groups_removes_stale_membership() {
    let dom = |name| {
        doc(vec![
            elem(
                1,
                "input",
                vec![
                    ("type", Some("radio")),
                    ("name", Some(name)),
                    ("checked", None),
                ],
                vec![],
            ),
            elem(
                2,
                "input",
                vec![("type", Some("radio")), ("name", Some("g1"))],
                vec![],
            ),
        ])
    };
    let mut store = InputValueStore::new();
    let index = seed_input_state_from_dom(&mut store, &dom("g1"));
    let (index, _) = reconcile_input_state_from_dom(&mut store, &dom("g2"), Some(&index), |_| {});
    assert!(index.click_radio(&mut store, Id(2)));
    assert!(store.is_checked(Id(2)));
    assert!(store.is_checked(Id(1)));
}

#[test]
fn seeds_manually_constructed_textarea_initial_value_preserves_leading_newline() {
    let dom = doc(vec![elem(
        1,
        "textarea",
        Vec::new(),
        vec![text(2, "\nabc")],
    )]);

    let mut store = InputValueStore::new();
    let _ = seed_input_state_from_dom(&mut store, &dom);

    assert_eq!(store.get(Id(1)), Some("\nabc"));
}

#[test]
fn seeds_textarea_initial_value_normalizes_crlf_and_cr_to_lf() {
    let dom = doc(vec![elem(
        1,
        "textarea",
        Vec::new(),
        vec![text(2, "a\r\nb\rc")],
    )]);

    let mut store = InputValueStore::new();
    let _ = seed_input_state_from_dom(&mut store, &dom);

    assert_eq!(store.get(Id(1)), Some("a\nb\nc"));
}

#[test]
fn seeds_parser_created_textarea_without_double_initial_lf_suppression() {
    let parsed = html::parse_document(
        "<!doctype html><textarea>\n\nvalue</textarea>",
        html::HtmlParseOptions::default(),
    )
    .expect("parser-created textarea DOM");

    let mut store = InputValueStore::new();
    let _ = seed_input_state_from_dom(&mut store, &parsed.document);

    let textarea_id = find_element(&parsed.document, "textarea")
        .expect("parsed textarea node")
        .id();

    assert_eq!(
        store.get(textarea_id),
        Some("\nvalue"),
        "parser removes one source LF; runtime must not remove a second"
    );
}

#[test]
fn initializes_typed_control_values_from_parsed_markup() {
    use html::internal::{ButtonKind, ControlKind, ControlValue, InputKind};

    let mut parsed = html::parse_document(
        "<!doctype html>
        <input NAME='query' value=' a&#13;&#10;β ' disabled='false' readonly required>
        <textarea value=ignored>\n\nfirst
second</textarea>
        <input type=checkbox checked='false'>
        <input type=radio name=g checked value=''>
        <input type=radio name=g checked value=B>
        <input type=hidden value='hidden&#13;value' readonly required>
        <input type=SuBmiT value=Send><input type=reset><input type=button>
        <button value=chosen>Different label</button><button type=reset><button type=button>
        <input type=' radio ' value=' x&#10;y '><input type=unknown value=fallback>
        <input type=FILE value='private filename'>",
        html::HtmlParseOptions::default(),
    )
    .unwrap();
    html::internal::assign_missing_full_model_ids_for_test(&mut parsed.document);
    let mut store = InputValueStore::new();
    let index = seed_input_state_from_dom(&mut store, &parsed.document);
    let controls = index.controls.as_slice();
    assert_eq!(controls.len(), 15);
    let text = &controls[0];
    assert_eq!(text.kind, ControlKind::Input(InputKind::Text));
    assert_eq!(text.name.as_deref(), Some("query"));
    assert!(text.disabled && text.readonly && text.required);
    assert_eq!(
        text.value,
        ControlValue::Editable {
            default: " a\r\nβ ".into(),
            multiple: false
        }
    );
    assert_eq!(store.get(text.node), Some(" aβ "));
    assert_eq!(controls[1].kind, ControlKind::Textarea);
    assert_eq!(
        controls[1].value,
        ControlValue::Editable {
            default: "\nfirst\nsecond".into(),
            multiple: false
        }
    );
    assert_eq!(store.get(controls[1].node), Some("\nfirst\nsecond"));

    for (control, kind, value, checked) in [
        (&controls[2], InputKind::Checkbox, "on", true),
        (&controls[3], InputKind::Radio, "", false),
        (&controls[4], InputKind::Radio, "B", true),
    ] {
        assert_eq!(control.kind, ControlKind::Input(kind));
        assert_eq!(
            control.value,
            ControlValue::DefaultOn {
                value: value.into(),
                default_checked: true
            }
        );
        assert_eq!(store.is_checked(control.node), checked);
    }

    assert_eq!(controls[5].kind, ControlKind::Input(InputKind::Hidden));
    assert_eq!(
        controls[5].value,
        ControlValue::Default("hidden\rvalue".into())
    );
    assert!(!controls[5].readonly && !controls[5].required && !store.has(controls[5].node));
    for (index, kind, value) in [
        (
            6,
            ControlKind::Input(InputKind::Button(ButtonKind::Submit)),
            "Send",
        ),
        (
            7,
            ControlKind::Input(InputKind::Button(ButtonKind::Reset)),
            "",
        ),
        (
            8,
            ControlKind::Input(InputKind::Button(ButtonKind::Button)),
            "",
        ),
        (9, ControlKind::Button(ButtonKind::Submit), "chosen"),
        (10, ControlKind::Button(ButtonKind::Reset), ""),
        (11, ControlKind::Button(ButtonKind::Button), ""),
    ] {
        assert_eq!(controls[index].kind, kind);
        assert_eq!(controls[index].value, ControlValue::Default(value.into()));
    }
    assert_eq!(controls[12].kind, ControlKind::Input(InputKind::Text));
    assert_eq!(store.get(controls[12].node), Some(" xy "));
    assert_eq!(controls[13].kind, ControlKind::Input(InputKind::Text));
    assert_eq!(store.get(controls[13].node), Some("fallback"));
    assert_eq!(
        controls[14].kind,
        ControlKind::Input(InputKind::Unsupported)
    );
    assert_eq!(controls[14].value, ControlValue::Unsupported);
    assert!(!store.has(controls[14].node));
}

#[test]
fn sanitizes_each_supported_editable_input_type() {
    let cases = [
        ("text", " a\r\nb ", " ab "),
        ("search", " a\nb ", " ab "),
        ("tel", " +31\r\n1 ", " +311 "),
        ("password", " a\nb ", " ab "),
        ("url", "\t custom:example\n \x0c", "custom:example"),
        (
            "email",
            "\t person@ex\rample.test\x0c",
            "person@example.test",
        ),
        ("email", "\u{a0}invalid\u{a0}", "\u{a0}invalid\u{a0}"),
        ("number", "-.50E+02", "-.50E+02"),
        ("number", "1.0e-3", "1.0e-3"),
    ];
    for (kind, raw, expected) in cases {
        let dom = doc(vec![input(1, kind, vec![("value", Some(raw))])]);
        let mut store = InputValueStore::new();
        seed_input_state_from_dom(&mut store, &dom);
        assert_eq!(store.get(Id(1)), Some(expected), "{kind}");
    }
    for raw in [
        "1.", "+1", "12 cats", "NaN", "Infinity", " 1", "1e", "1e+-1", "１２", "1\n",
    ] {
        let dom = doc(vec![input(1, "number", vec![("value", Some(raw))])]);
        let mut store = InputValueStore::new();
        seed_input_state_from_dom(&mut store, &dom);
        assert_eq!(store.get(Id(1)), Some(""), "{raw:?}");
    }
    let dom = doc(vec![input(
        1,
        "email",
        vec![("multiple", None), ("value", Some(" a@b\t, ,\r\nc@d "))],
    )]);
    let mut store = InputValueStore::new();
    seed_input_state_from_dom(&mut store, &dom);
    assert_eq!(store.get(Id(1)), Some("a@b,,c@d"));
}

#[test]
fn initializes_select_options_in_tree_order() {
    use html::internal::{ControlValue, OptionValue, discover_form_elements};

    let mut parsed = html::parse_document(
        "<!doctype html>
        <select required disabled><optgroup disabled><option>Disabled group</optgroup>
        <option disabled>Disabled option<option label=ignored>  First\n enabled </select>
        <select><option selected value=''>Explicit empty<option disabled selected value=last>Last</select>
        <select multiple><option selected>A<option>B<option selected>C</select>
        <select size='+0002x'><option>Listbox</select>
        <select size='0001'><option>Dropdown</select>
        <datalist><option selected>Outside</datalist>
        <select size=0><option>Zero</select>
        <select size=-0><option>Negative zero</select>
        <select size=invalid><option>Invalid size</select>",
        html::HtmlParseOptions::default(),
    ).unwrap();
    html::internal::assign_missing_full_model_ids_for_test(&mut parsed.document);
    let mut store = InputValueStore::new();
    let index = seed_input_state_from_dom(&mut store, &parsed.document);
    let controls = index.controls.as_slice();
    let nodes: std::collections::HashMap<_, _> = discover_form_elements(&parsed.document)
        .map(|(node, element)| (element.node, node))
        .collect();
    assert_eq!(controls.len(), 22);
    assert!(controls[0].required && controls[0].disabled);
    assert_eq!(controls[0].value, ControlValue::Select { multiple: false });
    assert_eq!(controls[7].value, ControlValue::Select { multiple: true });
    for (index, owner, value, default_selected, selected, disabled) in [
        (1, Some(0), "Disabled group", false, false, true),
        (2, Some(0), "Disabled option", false, false, true),
        (3, Some(0), "First enabled", false, true, false),
        (5, Some(4), "", true, false, false),
        (6, Some(4), "last", true, true, true),
        (8, Some(7), "A", true, true, false),
        (9, Some(7), "B", false, false, false),
        (10, Some(7), "C", true, true, false),
        (12, Some(11), "Listbox", false, false, false),
        (14, Some(13), "Dropdown", false, true, false),
        (15, None, "Outside", true, true, false),
        (17, Some(16), "Zero", false, false, false),
        (19, Some(18), "Negative zero", false, false, false),
        (21, Some(20), "Invalid size", false, true, false),
    ] {
        assert_eq!(
            controls[index].value,
            ControlValue::Option {
                select: owner.map(|owner| controls[owner].node),
                value: if matches!(index, 5 | 6) {
                    OptionValue::Attribute(value.into())
                } else {
                    OptionValue::DescendantText
                },
                default_selected,
                selected,
                validation_placeholder: false,
            }
        );
        let control = &controls[index];
        assert_eq!(
            control.option_value(nodes[&control.node]).as_deref(),
            Some(value)
        );
        assert_eq!(control.disabled, disabled);
    }
}

#[test]
fn nested_option_fallback_values_use_the_committed_descendant_text_on_demand() {
    use html::internal::{ControlValue, OptionValue, discover_form_elements};

    let mut parsed = html::parse_document(
        "<!doctype html><option> outer <div><option> inner<script>ignored</script><div><option> shared\n text ",
        html::HtmlParseOptions::default(),
    ).unwrap();
    html::internal::assign_missing_full_model_ids_for_test(&mut parsed.document);
    let mut store = InputValueStore::new();
    let index = seed_input_state_from_dom(&mut store, &parsed.document);
    assert_eq!(index.controls.len(), 3);
    let option_nodes = discover_form_elements(&parsed.document).map(|(node, _)| node);
    for ((control, node), expected) in index.controls.iter().zip(option_nodes).zip([
        "outer inner shared text",
        "inner shared text",
        "shared text",
    ]) {
        assert!(matches!(
            control.value,
            ControlValue::Option {
                value: OptionValue::DescendantText,
                ..
            }
        ));
        assert_eq!(control.option_value(node).as_deref(), Some(expected));
    }
}
