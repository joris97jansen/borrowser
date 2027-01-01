use super::{FormElement, FormElementKind as Kind, FormOwnership as Owner, discover_form_elements};
use crate::{Node, parse_document};

fn parse(markup: &str) -> Node {
    parse_document(markup, Default::default()).unwrap().document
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
