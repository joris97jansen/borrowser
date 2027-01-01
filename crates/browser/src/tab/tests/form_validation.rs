use html::internal::Id;

use super::support::{addressing_tab, attributes, element_id, publish_addressing_patches};
use crate::{
    form_controls::{ControlActivation, TextEditCommand},
    tab::Tab,
};

fn node(tab: &Tab, id: &str) -> Id {
    element_id(tab.page.dom.as_deref().unwrap(), id)
}

fn assert_validity(tab: &Tab, cases: &[(&str, &str)]) {
    let snapshot = tab.form_validity_debug_snapshot(usize::MAX).unwrap();
    for &(id, expected) in cases {
        let row = format!("    node={} {expected}", node(tab, id).0);
        assert!(
            snapshot.lines().any(|line| line == row),
            "{id}: expected {row}\n{snapshot}"
        );
    }
}

#[test]
fn ar9_validity_classifies_supported_controls_and_redacts_values() {
    assert!(Tab::new(1).form_validity_debug_snapshot(5).is_none());
    let (tab, _) = addressing_tab(
        "<!doctype html><form id=f>
         <input id=empty required><input id=filled required value=private-value>
         <input id=email type=email value='private@-example.org'>
         <input id=list type=email multiple value=' a!b@example, x.y@a-b.test '>
         <input id=empty-token type=email multiple value='valid@example,'>
         <input id=url type=url value='../private'>
         <input id=url-error type=url value='https:example.org'>
         <input id=absolute type=url value='mailto:someone@example.org'>
         <input id=low type=number min=' +.5e1 suffix' value=4.5>
         <input id=high type=number max=1e+ value=2>
         <input id=boundary type=number min=1e1 max=10 value=10>
         <input id=range type=number min=5 max=2 value=3>
         <input id=bad-bound type=number min=NaN max=1e999 value=12>
         <input id=bad-number type=number required value=abc>
         <input id=optional-email type=email>
         <input id=readonly type=url required readonly>
         <input id=readonly-check type=checkbox required readonly>
         <input id=disabled required disabled>
         <datalist><input id=suggestion required></datalist>
         <input id=hidden type=hidden required>
         <input id=date type=date required>
         <button id=submit>Submit</button><button id=reset type=reset>Reset</button>
         </form>",
    );
    assert_validity(
        &tab,
        &[
            ("f", "form_valid=false invalid_controls=9"),
            ("empty", "control=Candidate([ValueMissing])"),
            ("filled", "control=Candidate([])"),
            ("email", "control=Candidate([TypeMismatch])"),
            ("list", "control=Candidate([])"),
            ("empty-token", "control=Candidate([TypeMismatch])"),
            ("url", "control=Candidate([TypeMismatch])"),
            ("url-error", "control=Candidate([TypeMismatch])"),
            ("absolute", "control=Candidate([])"),
            ("low", "control=Candidate([RangeUnderflow])"),
            ("high", "control=Candidate([RangeOverflow])"),
            ("boundary", "control=Candidate([])"),
            (
                "range",
                "control=Candidate([RangeUnderflow, RangeOverflow])",
            ),
            ("bad-bound", "control=Candidate([])"),
            ("bad-number", "control=Candidate([ValueMissing])"),
            ("optional-email", "control=Candidate([])"),
            ("readonly", "control=Excluded(ReadOnly)"),
            ("readonly-check", "control=Excluded(ReadOnly)"),
            ("disabled", "control=Excluded(Disabled)"),
            ("suggestion", "control=Excluded(Datalist)"),
            ("hidden", "control=Excluded(BarredType)"),
            ("date", "control=Excluded(UnsupportedType)"),
            ("submit", "control=Candidate([])"),
            ("reset", "control=Excluded(BarredType)"),
        ],
    );
    let snapshot = tab.form_validity_debug_snapshot(usize::MAX).unwrap();
    assert_eq!(
        tab.form_validity_debug_snapshot(usize::MAX).as_deref(),
        Some(snapshot.as_str())
    );
    assert_eq!(
        tab.form_validity_debug_snapshot(1).unwrap(),
        format!(
            "FormValidity {{ total=24\n    node={} form_valid=false invalid_controls=9\n    omitted=23\n}}",
            node(&tab, "f").0
        ),
    );
    assert!(!snapshot.contains("private"));
}

#[test]
fn ar9_length_constraints_follow_actual_user_edits_and_reset() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><form id=f>
         <input id=short type=email minlength=4 value='x'>
         <textarea id=long maxlength=2>é</textarea>
         <input id=restored minlength=3 value=x>
         <button id=reset type=reset>Reset</button></form>",
    );
    assert_validity(
        &tab,
        &[
            ("f", "form_valid=false invalid_controls=1"),
            ("short", "control=Candidate([TypeMismatch])"),
            ("long", "control=Candidate([])"),
            ("restored", "control=Candidate([])"),
        ],
    );
    let target = |tab: &Tab, id| tab.text_edit_target(node(tab, id)).unwrap();
    assert_eq!(
        tab.edit_text_control(target(&tab, "short"), TextEditCommand::Insert("y")),
        Ok(true)
    );
    assert_eq!(
        tab.edit_text_control(target(&tab, "long"), TextEditCommand::Insert("🦀")),
        Ok(true)
    );
    assert_eq!(
        tab.edit_text_control(target(&tab, "restored"), TextEditCommand::Insert("y")),
        Ok(true)
    );
    assert_eq!(
        tab.edit_text_control(target(&tab, "restored"), TextEditCommand::Backspace),
        Ok(true)
    );
    assert_validity(
        &tab,
        &[
            ("short", "control=Candidate([TypeMismatch, TooShort])"),
            ("long", "control=Candidate([TooLong])"),
            ("restored", "control=Candidate([TooShort])"),
        ],
    );
    assert_eq!(
        tab.edit_text_control(target(&tab, "short"), TextEditCommand::SetValue("a@b")),
        Ok(true)
    );
    assert_eq!(
        tab.edit_text_control(target(&tab, "long"), TextEditCommand::Backspace),
        Ok(true)
    );
    assert_validity(
        &tab,
        &[
            ("short", "control=Candidate([])"),
            ("long", "control=Candidate([])"),
        ],
    );
    let reset = tab.control_activation_target(node(&tab, "reset")).unwrap();
    assert_eq!(tab.activate_control(reset), ControlActivation::StateChanged);
    assert_validity(
        &tab,
        &[
            ("short", "control=Candidate([TypeMismatch])"),
            ("restored", "control=Candidate([])"),
        ],
    );
}

#[test]
fn ar9_grouped_validity_uses_live_checkedness_selectedness_and_form_ownership() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><form id=holder><fieldset id=outer><fieldset id=inner>
         <input id=external form=owner required>
         </fieldset></fieldset></form>
         <form id=owner>
           <input id=radio-required type=radio name=g required disabled>
           <input id=radio type=radio name=g>
           <input id=checked-required type=radio name=h required>
           <input type=radio name=h checked disabled>
           <input id=nameless type=radio required><input type=radio checked>
           <input id=checkbox type=checkbox required>
           <select id=select required><option>  </option><option id=choice value=''>Choice</option></select>
           <select id=grouped required><optgroup><option value=''>Choice</option></optgroup></select>
           <select id=multi required multiple><option value='' selected>Choice</option></select>
           <select id=multi-size-one required multiple size=1><option value='' selected>Pick one</option></select>
           <select id=multiple-none required multiple><option>Choice</option></select>
           <select id=disabled-option required><option selected disabled value=x>Choice</option></select>
           <fieldset id=off disabled><input required></fieldset>
         </form>
         <input type=radio name=g checked>
         <form id=empty></form>",
    );
    assert_validity(
        &tab,
        &[
            ("holder", "form_valid=true invalid_controls=0"),
            ("outer", "fieldset_valid=false"),
            ("inner", "fieldset_valid=false"),
            ("owner", "form_valid=false invalid_controls=7"),
            ("empty", "form_valid=true invalid_controls=0"),
            ("radio-required", "control=Excluded(Disabled)"),
            ("radio", "control=Candidate([ValueMissing])"),
            ("checked-required", "control=Candidate([])"),
            ("nameless", "control=Candidate([ValueMissing])"),
            ("checkbox", "control=Candidate([ValueMissing])"),
            ("select", "control=Candidate([ValueMissing])"),
            ("grouped", "control=Candidate([])"),
            ("multi", "control=Candidate([])"),
            ("multi-size-one", "control=Candidate([ValueMissing])"),
            ("multiple-none", "control=Candidate([ValueMissing])"),
            ("disabled-option", "control=Candidate([])"),
            ("off", "fieldset_valid=true"),
        ],
    );
    for id in ["radio", "checkbox", "choice"] {
        let target = tab.control_activation_target(node(&tab, id)).unwrap();
        assert_eq!(
            tab.activate_control(target),
            ControlActivation::StateChanged
        );
    }
    assert_validity(
        &tab,
        &[
            ("owner", "form_valid=false invalid_controls=4"),
            ("radio", "control=Candidate([])"),
            ("checkbox", "control=Candidate([])"),
            ("select", "control=Candidate([])"),
        ],
    );

    let external = node(&tab, "external");
    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            external,
            &[("id", "external"), ("form", "empty"), ("required", "")],
        )],
    )
    .unwrap();
    assert_validity(
        &tab,
        &[
            ("holder", "form_valid=true invalid_controls=0"),
            ("owner", "form_valid=false invalid_controls=3"),
            ("empty", "form_valid=false invalid_controls=1"),
            ("outer", "fieldset_valid=false"),
        ],
    );
}
