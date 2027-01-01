use super::{FormElement, FormElementKind as Kind, FormOwnership as Owner, discover_form_elements};
use crate::{Node, parse_document};

fn parse(markup: &str) -> Node {
    let mut document = parse_document(markup, Default::default()).unwrap().document;
    crate::traverse::assign_missing_ids_allow_collisions(&mut document);
    document
}

fn find(entries: &[(&Node, FormElement)], case: &str) -> FormElement {
    entries
        .iter()
        .find(|(node, _)| node.attr("data-case") == Some(case))
        .unwrap_or_else(|| panic!("missing form element {case}"))
        .1
}

#[test]
fn discovers_supported_and_unsupported_elements_in_tree_order() {
    use super::UnsupportedFormElement as Unsupported;

    let dom = parse(
        r#"<!doctype html><form id=f data-case=outer>
        <fieldset form=g><legend form=g><input data-case=legend-input></legend></fieldset>
        <label form=g><textarea></textarea></label><button></button>
        <select form=g><optgroup label=group><option>item</option></optgroup></select>
        <output form=g></output><object></object><img><keygen><progress></progress><meter></meter>
        </form><form id=g data-case=other></form><input data-case=standalone>"#,
    );
    let entries: Vec<_> = discover_form_elements(&dom).collect();
    let outer = find(&entries, "outer").node;
    let other = find(&entries, "other").node;
    assert_eq!(
        entries
            .iter()
            .map(|(node, entry)| {
                assert_eq!(node.id(), entry.node);
                (entry.kind, entry.ownership)
            })
            .collect::<Vec<_>>(),
        [
            (Kind::Form, Owner::NotApplicable),
            (Kind::Fieldset, Owner::Explicit(other)),
            (Kind::Legend, Owner::NotApplicable),
            (Kind::Input, Owner::Ancestor(outer)),
            (Kind::Label, Owner::NotApplicable),
            (Kind::Textarea, Owner::Ancestor(outer)),
            (Kind::Button, Owner::Ancestor(outer)),
            (Kind::Select, Owner::Explicit(other)),
            (Kind::Optgroup, Owner::NotApplicable),
            (Kind::Option, Owner::NotApplicable),
            (Kind::Output, Owner::Explicit(other)),
            (Kind::Unsupported(Unsupported::Object), Owner::Unsupported),
            (Kind::Unsupported(Unsupported::Img), Owner::Unsupported),
            (Kind::Unsupported(Unsupported::Keygen), Owner::Unsupported),
            (Kind::Unsupported(Unsupported::Progress), Owner::Unsupported),
            (Kind::Unsupported(Unsupported::Meter), Owner::Unsupported),
            (Kind::Form, Owner::NotApplicable),
            (Kind::Input, Owner::NoAncestor),
        ]
    );
}

#[test]
fn explicit_form_lookup_uses_the_first_exact_id_across_the_active_tree() {
    let dom = parse(
        r#"<!doctype html>
        <input data-case=before form=dup>
        <template><form id=dup></form><input form=dup></template>
        <form id=dup data-case=first></form>
        <form id=dup data-case=second>
          <input data-case=ancestor>
          <input data-case=explicit form=dup>
          <input data-case=case-sensitive form=DUP>
          <input data-case=space-sensitive form=" dup ">
          <input data-case=empty form>
          <input data-case=blocked form=blocked>
          <input data-case=foreign-blocker form=foreign>
        </form>
        <form id=""></form>
        <div id=blocked></div><form id=blocked></form>
        <svg><g id=foreign></g><form data-case=foreign-form></form><input data-case=foreign-input></input>
        <foreignObject><input data-case=integration form=dup></foreignObject></svg>
        <form id=foreign></form>"#,
    );
    let entries: Vec<_> = discover_form_elements(&dom).collect();
    let first = find(&entries, "first").node;
    let second = find(&entries, "second").node;
    for (case, expected) in [
        ("before", Owner::Explicit(first)),
        ("ancestor", Owner::Ancestor(second)),
        ("explicit", Owner::Explicit(first)),
        ("case-sensitive", Owner::MissingFormId),
        ("space-sensitive", Owner::MissingFormId),
        ("empty", Owner::EmptyFormId),
        ("blocked", Owner::NonFormIdTarget),
        ("foreign-blocker", Owner::NonFormIdTarget),
        ("integration", Owner::Explicit(first)),
    ] {
        assert_eq!(find(&entries, case).ownership, expected, "{case}");
    }
    assert_eq!(
        entries.len(),
        14,
        "foreign and template elements are inert here"
    );
}

#[test]
fn uses_recovered_tree_for_ignored_nested_forms_and_table_forms() {
    let dom = parse(
        r#"<!doctype html>
        <form data-case=outer><form id=ignored><input data-case=inside></form>
        <input data-case=after><input data-case=missing form=ignored>
        <table><form id=table-owner data-case=table-form><tr><td>
        <input data-case=pointer-only><input data-case=explicit form=table-owner>
        </table>"#,
    );
    let entries: Vec<_> = discover_form_elements(&dom).collect();
    assert_eq!(entries.len(), 7);
    let outer = find(&entries, "outer").node;
    let table_form = find(&entries, "table-form").node;
    for (case, expected) in [
        ("inside", Owner::Ancestor(outer)),
        ("after", Owner::NoAncestor),
        ("missing", Owner::MissingFormId),
        ("pointer-only", Owner::NoAncestor),
        ("explicit", Owner::Explicit(table_form)),
    ] {
        assert_eq!(find(&entries, case).ownership, expected, "{case}");
    }
}

#[test]
fn uses_the_nearest_ancestor_when_parser_recovery_leaves_nested_forms() {
    let dom = parse(
        r#"<!doctype html><form data-case=outer><table><tr><td></form>
        <form data-case=inner><input data-case=control></form></table>"#,
    );
    let entries: Vec<_> = discover_form_elements(&dom).collect();
    assert_eq!(entries.len(), 3);
    assert_eq!(
        find(&entries, "control").ownership,
        Owner::Ancestor(find(&entries, "inner").node)
    );
}

#[test]
fn ar6_labels_use_first_ordinary_tree_matches_and_keep_caption_sources() {
    use super::{FormGroup, LabelAssociation as Association, discover_forms_and_controls};

    let dom = parse(
        r#"<!doctype html>
        <label data-case=explicit for=forward> A <b>caption</b><script>hidden</script> </label>
        <label data-case=implicit><input type=HIDDEN><span><input data-case=first></span><input></label>
        <label data-case=unsupported><meter data-case=meter></meter><input></label>
        <label data-case=blocked for=duplicate><input></label>
        <label data-case=hidden-target for=hidden><input></label>
        <label data-case=missing for=Forward><input></label>
        <label data-case=empty for=""><input></label>
        <label data-case=none><template><input></template></label>
        <template><div id=forward></div></template>
        <input id=forward data-case=forward>
        <svg><g id=duplicate></g></svg><input id=duplicate>
        <input id=hidden type=hidden>"#,
    );
    let elements: Vec<_> = discover_form_elements(&dom).collect();
    let discovery = discover_forms_and_controls(&dom);
    let expected = [
        (
            "explicit",
            Association::Explicit(find(&elements, "forward").node),
        ),
        (
            "implicit",
            Association::Implicit(find(&elements, "first").node),
        ),
        (
            "unsupported",
            Association::Implicit(find(&elements, "meter").node),
        ),
        ("blocked", Association::NonLabelableTarget),
        ("hidden-target", Association::NonLabelableTarget),
        ("missing", Association::MissingFor),
        ("empty", Association::EmptyFor),
        ("none", Association::NoLabelableDescendant),
    ];
    assert_eq!(discovery.grouping.entries.len(), expected.len());
    for (entry, (case, expected)) in discovery.grouping.entries.iter().zip(expected) {
        let FormGroup::Label(label) = *entry else {
            panic!("expected label")
        };
        assert_eq!(label.node, find(&elements, case).node);
        assert_eq!(label.association, expected, "{case}");
        if case == "explicit" {
            let source = crate::traverse::find_node_by_id(&dom, label.node).unwrap();
            assert_eq!(label.text(source).as_deref(), Some("A caption"));
            assert!(label.text(&dom).is_none());
        }
    }
}

#[test]
fn ar6_fieldset_scope_tracks_only_direct_first_legends_and_each_disabled_ancestor() {
    use super::{FormGroup, discover_forms_and_controls};

    let dom = parse(
        r#"<!doctype html><form data-case=form id=f></form>
        <fieldset data-case=outer disabled>
          <div><legend data-case=wrapped-legend><input data-case=wrapped></legend></div>
          <legend data-case=caption>
            <input data-case=allowed form=f>
            <input data-case=own-disabled disabled>
            <fieldset data-case=inner disabled>
              <legend data-case=inner-caption><input data-case=also-allowed></legend>
              <input data-case=inner-disabled>
            </fieldset>
          </legend>
          <legend data-case=later><input data-case=second-legend-disabled></legend>
          <fieldset data-case=under-outer>
            <legend><input data-case=still-disabled form=f></legend>
            <select data-case=select><option data-case=option>Default</option></select>
          </fieldset>
        </fieldset><input data-case=outside form=f>"#,
    );
    let elements: Vec<_> = discover_form_elements(&dom).collect();
    let id = |case| find(&elements, case).node;
    let discovery = discover_forms_and_controls(&dom);
    for (case, fieldset, disabled) in [
        ("wrapped", Some(id("outer")), true),
        ("allowed", Some(id("outer")), false),
        ("own-disabled", Some(id("outer")), true),
        ("also-allowed", Some(id("inner")), false),
        ("inner-disabled", Some(id("inner")), true),
        ("second-legend-disabled", Some(id("outer")), true),
        ("still-disabled", Some(id("under-outer")), true),
        ("select", Some(id("under-outer")), true),
        ("option", Some(id("under-outer")), false),
        ("outside", None, false),
    ] {
        let control = discovery
            .controls
            .iter()
            .find(|control| control.node == id(case))
            .unwrap();
        assert_eq!(
            (control.fieldset, control.disabled),
            (fieldset, disabled),
            "{case}"
        );
    }
    let option = discovery
        .controls
        .iter()
        .find(|control| control.node == id("option"))
        .unwrap();
    assert!(matches!(
        option.value,
        super::ControlValue::Option { selected: true, .. }
    ));
    assert_eq!(
        find(&elements, "still-disabled").ownership,
        Owner::Explicit(id("form"))
    );
    let entries = &discovery.grouping.entries;
    assert_eq!(
        entries[0],
        FormGroup::Fieldset {
            node: id("outer"),
            parent_fieldset: None,
            first_legend: Some(id("caption")),
            disabled_attribute: true,
            disabled_by_fieldset: None,
        }
    );
    assert_eq!(
        entries[1],
        FormGroup::Legend {
            node: id("wrapped-legend"),
            fieldset: None
        }
    );
    assert_eq!(
        entries[2],
        FormGroup::Legend {
            node: id("caption"),
            fieldset: Some(id("outer"))
        }
    );
    assert_eq!(
        entries[3],
        FormGroup::Fieldset {
            node: id("inner"),
            parent_fieldset: Some(id("outer")),
            first_legend: Some(id("inner-caption")),
            disabled_attribute: true,
            disabled_by_fieldset: None,
        }
    );
    assert_eq!(
        entries[5],
        FormGroup::Legend {
            node: id("later"),
            fieldset: Some(id("outer"))
        }
    );
    assert!(matches!(entries[6], FormGroup::Fieldset {
        node, parent_fieldset: Some(parent), disabled_by_fieldset: Some(disabler),
        disabled_attribute: false, ..
    } if node == id("under-outer") && parent == id("outer") && disabler == parent));
}
