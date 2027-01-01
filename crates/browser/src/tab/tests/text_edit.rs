use super::support::{addressing_tab, attributes, element_id, publish_addressing_patches};
use crate::form_controls::{TextEditCommand as Edit, TextEditError};
use crate::tab::Tab;

#[test]
fn ar4_unicode_commands_keep_the_default_and_report_caret_and_dirtiness() {
    let (mut tab, _) = addressing_tab("<!doctype html><input id=x value='Aé'>");
    let id = element_id(tab.page.dom.as_deref().unwrap(), "x");
    let target = tab.text_edit_target(id).unwrap();

    // Byte 2 falls inside é. Snap backward and preserve the original HTML.
    assert_eq!(tab.edit_text_control(target, Edit::MoveCaret(2)), Ok(true));
    assert_eq!(tab.document_input.input_values.caret(id), Some(1));
    assert!(
        tab.form_control_state_debug_snapshot(1)
            .unwrap()
            .ends_with("dirty=false caret=1\n}")
    );

    assert_eq!(
        tab.edit_text_control(target, Edit::Insert("💡\r\n")),
        Ok(true)
    );
    assert_eq!(tab.document_input.input_values.get(id), Some("A💡é"));
    assert_eq!(tab.document_input.input_values.caret(id), Some(5));
    assert_eq!(tab.edit_text_control(target, Edit::Delete), Ok(true));
    assert_eq!(tab.edit_text_control(target, Edit::Backspace), Ok(true));
    assert_eq!(tab.document_input.input_values.get(id), Some("A"));
    assert_eq!(tab.edit_text_control(target, Edit::Backspace), Ok(true));
    let revision = tab.document_input.input_values.value_revision(id);
    assert_eq!(tab.edit_text_control(target, Edit::Backspace), Ok(false));
    assert_eq!(tab.edit_text_control(target, Edit::Delete), Ok(false));
    assert_eq!(
        tab.edit_text_control(target, Edit::Insert("\r\n")),
        Ok(false)
    );
    assert_eq!(tab.document_input.input_values.value_revision(id), revision);
    assert_eq!(
        tab.form_control_state_debug_snapshot(1).unwrap(),
        format!(
            "FormControlState {{ total=1\n    node={} kind=Input(Text) named=false disabled=false readonly=false required=false mode=value default=redacted current=empty dirty=true caret=0\n}}",
            id.0
        )
    );
}

#[test]
fn ar4_text_types_apply_html_sanitization_and_map_caret() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><input id=text><input id=search type=search>
         <input id=tel type=tel><input id=password type=password>
         <input id=url type=url><input id=email type=email>
         <input id=list type=email multiple><textarea id=area>\n\nfirst</textarea>
         <input id=number type=number>",
    );
    for (name, inserted, expected, caret) in [
        ("text", "é\r\n x ", "é x ", 5),
        ("search", "é\r\n x ", "é x ", 5),
        ("tel", "é\r\n x ", "é x ", 5),
        ("password", "é\r\n x ", "é x ", 5),
        ("url", " \té\r\n x ", "é x", 4),
        ("email", " \té\r\n x ", "é x", 4),
        ("list", "  a@b\r\n, \té@d ,  ", "a@b,é@d,", 9),
        ("area", "\r\nsecond\rthird", "\nfirst\nsecond\nthird", 19),
    ] {
        let id = element_id(tab.page.dom.as_deref().unwrap(), name);
        let target = tab.text_edit_target(id).unwrap();
        assert_eq!(
            tab.edit_text_control(target, Edit::Insert(inserted)),
            Ok(true),
            "{name}"
        );
        assert_eq!(
            tab.document_input.input_values.get(id),
            Some(expected),
            "{name}"
        );
        assert_eq!(
            tab.document_input.input_values.caret(id),
            Some(caret),
            "{name}"
        );
    }
    let id = element_id(tab.page.dom.as_deref().unwrap(), "list");
    let list = tab.text_edit_target(id).unwrap();
    tab.edit_text_control(list, Edit::MoveCaret(4)).unwrap();
    assert_eq!(tab.edit_text_control(list, Edit::Insert("  x ")), Ok(true));
    assert_eq!(tab.document_input.input_values.get(id), Some("a@b,x é@d,"));
    assert_eq!(tab.document_input.input_values.caret(id), Some(6));
    let revision = tab.document_input.input_values.value_revision(id);
    tab.edit_text_control(list, Edit::MoveCaret(0)).unwrap();
    assert_eq!(tab.edit_text_control(list, Edit::Insert(" ")), Ok(false));
    assert_eq!(tab.document_input.input_values.value_revision(id), revision);

    assert_eq!(
        tab.edit_text_control(list, Edit::SetValue(" a\nb@c , d@e ")),
        Ok(true)
    );
    assert_eq!(tab.document_input.input_values.get(id), Some("a\nb@c,d@e"));

    let number = element_id(tab.page.dom.as_deref().unwrap(), "number");
    assert!(tab.text_edit_target(number).is_none());
    let snapshot = tab.form_control_state_debug_snapshot(9).unwrap();
    assert!(snapshot.lines().any(|line| line.contains("Input(Password)")
        && line.ends_with("current=redacted dirty=true caret=redacted")));
    assert!(!snapshot.contains("é x"));
}

#[test]
fn ar4_inert_user_commands_and_internal_assignment_have_distinct_effects() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><input disabled id=x value=initial>
         <textarea readonly id=y>initial</textarea><input id=z>",
    );
    let dom = tab.page.dom.as_deref().unwrap();
    let x = element_id(dom, "x");
    let y = element_id(dom, "y");
    let z = element_id(dom, "z");
    for (id, rejection) in [(x, TextEditError::Disabled), (y, TextEditError::ReadOnly)] {
        let target = tab.text_edit_target(id).unwrap();
        for edit in [Edit::Insert("!"), Edit::Backspace, Edit::Delete] {
            assert_eq!(tab.edit_text_control(target, edit), Err(rejection));
        }
        let revision = tab.document_input.input_values.value_revision(id);
        assert_eq!(tab.document_input.input_values.get(id), Some("initial"));
        assert_eq!(
            tab.edit_text_control(target, Edit::SetValue("initial")),
            Ok(false)
        );
        assert_eq!(tab.document_input.input_values.value_revision(id), revision);
        assert!(
            tab.document_input
                .input_values
                .inner()
                .is_value_dirty(gfx::input::to_input_id(id))
        );
        assert_eq!(
            tab.edit_text_control(target, Edit::SetValue("N\r\nE")),
            Ok(true)
        );
    }
    assert_eq!(tab.document_input.input_values.get(x), Some("NE"));
    assert_eq!(tab.document_input.input_values.get(y), Some("N\nE"));

    let empty = tab.text_edit_target(z).unwrap();
    assert_eq!(tab.edit_text_control(empty, Edit::Insert("")), Ok(false));
    assert_eq!(tab.edit_text_control(empty, Edit::Backspace), Ok(false));
    assert_eq!(
        tab.edit_text_control(empty, Edit::SetValue(&"a".repeat(1024 * 1024 + 1))),
        Err(TextEditError::LimitExceeded)
    );
    assert_eq!(tab.document_input.input_values.get(z), Some(""));
    assert!(
        !tab.document_input
            .input_values
            .inner()
            .is_value_dirty(gfx::input::to_input_id(z))
    );
}

#[test]
fn ar4_command_targets_expire_on_publication_and_dirty_values_survive() {
    let (mut tab, _) = addressing_tab("<!doctype html><input id=x value=initial>");
    let id = element_id(tab.page.dom.as_deref().unwrap(), "x");
    let target = tab.text_edit_target(id).unwrap();
    assert_eq!(
        tab.edit_text_control(target, Edit::SetValue("changed")),
        Ok(true)
    );

    publish_addressing_patches(
        &mut tab,
        vec![attributes(id, &[("id", "x"), ("value", "new-default")])],
    )
    .unwrap();
    assert_eq!(
        tab.edit_text_control(target, Edit::Insert("bad")),
        Err(TextEditError::StaleTarget)
    );
    assert_eq!(tab.document_input.input_values.get(id), Some("changed"));
    let current = tab.text_edit_target(id).unwrap();
    assert_eq!(tab.edit_text_control(current, Edit::Insert("!")), Ok(true));
    assert_eq!(tab.document_input.input_values.get(id), Some("changed!"));

    let mut empty_tab = Tab::new(tab.tab_id + 1);
    assert_eq!(
        empty_tab.edit_text_control(current, Edit::SetValue("bad")),
        Err(TextEditError::StaleTarget)
    );
}
