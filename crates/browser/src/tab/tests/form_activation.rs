use html::internal::Id;

use super::support::{addressing_tab, attributes, element_id, publish_addressing_patches};
use crate::form_controls::{ControlActivation as Activation, TextEditCommand};
use crate::tab::Tab;

fn node(tab: &Tab, id: &str) -> Id {
    element_id(tab.page.dom.as_deref().unwrap(), id)
}

fn activate(tab: &mut Tab, id: &str) -> Activation {
    let target = tab.control_activation_target(node(tab, id)).unwrap();
    tab.activate_control(target)
}

fn checked(tab: &Tab, id: &str) -> bool {
    tab.document_input.input_values.is_checked(node(tab, id))
}

fn selected(tab: &Tab, id: &str) -> bool {
    let prefix = format!("    node={} ", node(tab, id).0);
    tab.form_control_state_debug_snapshot(usize::MAX)
        .unwrap()
        .lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap()
        .ends_with(" selected=true")
}

#[test]
fn ar5_checkbox_toggle_respects_disabled_and_exposes_live_state() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><input id=c type=checkbox checked><input id=d type=checkbox disabled>",
    );
    let c = node(&tab, "c");
    assert_eq!(activate(&mut tab, "c"), Activation::StateChanged);
    assert!(!checked(&tab, "c"));
    assert_eq!(activate(&mut tab, "d"), Activation::NoChange);
    assert!(!checked(&tab, "d"));
    assert!(
        tab.form_control_state_debug_snapshot(1)
            .unwrap()
            .lines()
            .any(|line| line.ends_with("default_checked=true checked=false"))
    );

    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            c,
            &[
                ("id", "c"),
                ("type", "checkbox"),
                ("checked", ""),
                ("class", "x"),
            ],
        )],
    )
    .unwrap();
    assert!(!checked(&tab, "c"));
    assert_eq!(activate(&mut tab, "c"), Activation::StateChanged);
    assert!(checked(&tab, "c"));
}

#[test]
fn ar5_radio_activation_scopes_exact_names_and_form_owners() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><form id=f>
           <input id=first type=radio name=g checked disabled>
           <input id=distinct type=radio name=G checked>
         </form>
         <form><input id=other-form type=radio name=g checked></form>
         <input id=external form=f type=radio name=g>
         <input id=unowned type=radio name=g checked>
         <input id=unowned-peer type=radio name=g>
         <input id=unnamed type=radio name='' checked>
         <input id=no-name type=radio>",
    );
    assert_eq!(activate(&mut tab, "first"), Activation::NoChange);
    assert_eq!(activate(&mut tab, "external"), Activation::StateChanged);
    assert!(!checked(&tab, "first"));
    assert_eq!(activate(&mut tab, "first"), Activation::NoChange);
    assert_eq!(activate(&mut tab, "external"), Activation::NoChange);
    for id in ["distinct", "other-form", "unowned", "external"] {
        assert!(checked(&tab, id), "{id}");
    }
    assert_eq!(activate(&mut tab, "unowned-peer"), Activation::StateChanged);
    assert!(!checked(&tab, "unowned"));
    assert!(checked(&tab, "external"));
    assert_eq!(activate(&mut tab, "no-name"), Activation::StateChanged);
    assert!(checked(&tab, "unnamed"));
}

#[test]
fn ar5_radio_peer_keeps_live_checkedness_until_its_default_changes() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><input id=a type=radio name=g checked><input id=b type=radio name=g>",
    );
    let a = node(&tab, "a");
    let b = node(&tab, "b");
    assert_eq!(activate(&mut tab, "b"), Activation::StateChanged);
    assert!(!checked(&tab, "a"));
    assert!(
        !tab.document_input
            .input_values
            .inner()
            .is_checked_dirty(gfx::input::to_input_id(a))
    );

    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            b,
            &[("id", "b"), ("type", "radio"), ("name", "h")],
        )],
    )
    .unwrap();
    assert!(!checked(&tab, "a"));
    assert!(checked(&tab, "b"));

    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            a,
            &[("id", "a"), ("type", "radio"), ("name", "g")],
        )],
    )
    .unwrap();
    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            a,
            &[
                ("id", "a"),
                ("type", "radio"),
                ("name", "g"),
                ("checked", ""),
            ],
        )],
    )
    .unwrap();
    assert!(checked(&tab, "a"));
    assert!(checked(&tab, "b"));
}

#[test]
fn ar5_single_selection_respects_option_ownership_and_disabledness() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><select id=s>
           <option id=a>A</option><option id=b>B</option>
           <option id=d disabled>D</option>
           <optgroup disabled><option id=g>G</option></optgroup>
         </select>
         <select disabled><option id=sa>A</option><option id=sb>B</option></select>
         <select multiple><option id=ma selected>A</option><option id=mb>B</option></select>
         <datalist><option id=standalone></option></datalist>",
    );
    assert!(selected(&tab, "a"));
    assert_eq!(activate(&mut tab, "b"), Activation::StateChanged);
    assert_eq!(activate(&mut tab, "b"), Activation::NoChange);
    for id in ["s", "d", "g", "sb", "mb", "standalone"] {
        assert_eq!(activate(&mut tab, id), Activation::NoChange, "{id}");
    }
    assert!(!selected(&tab, "a"));
    assert!(selected(&tab, "b"));
    assert!(selected(&tab, "sa"));
    assert!(selected(&tab, "ma"));

    let b = node(&tab, "b");
    let target = tab.control_activation_target(b).unwrap();
    let stale = tab.control_activation_target(node(&tab, "a")).unwrap();
    publish_addressing_patches(
        &mut tab,
        vec![attributes(b, &[("id", "b"), ("class", "x")])],
    )
    .unwrap();
    assert_eq!(tab.activate_control(stale), Activation::NoChange);
    assert_eq!(tab.activate_control(target), Activation::NoChange);
    assert!(selected(&tab, "b"));
    let select = node(&tab, "s");
    publish_addressing_patches(
        &mut tab,
        vec![attributes(select, &[("id", "s"), ("multiple", "")])],
    )
    .unwrap();
    assert!(!selected(&tab, "b"));
}

#[test]
fn ar5_buttons_classify_owned_submitters_and_ignore_ineligible_targets() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><form id=f>
           <button id=default>Submit</button><button id=invalid type=whatever>Invalid</button>
           <button id=plain type=button>Plain</button><button id=disabled disabled>Disabled</button>
           <button id=command command=show-modal commandfor=modal>Command</button>
           <input id=image type=image><input id=wrong type=whatever>
           <select><button id=select-button type=submit>Picker</button><option>Choice</option></select>
         </form>
         <input id=submit type=SuBmiT form=f>
         <button id=orphan>Orphan</button><input id=reset-orphan type=reset>",
    );
    let form = node(&tab, "f");
    for id in ["default", "invalid", "submit"] {
        let submitter = node(&tab, id);
        assert_eq!(
            activate(&mut tab, id),
            Activation::Submit { form, submitter }
        );
    }
    for id in [
        "plain",
        "disabled",
        "image",
        "wrong",
        "orphan",
        "reset-orphan",
        "command",
        "select-button",
    ] {
        assert_eq!(activate(&mut tab, id), Activation::NoChange, "{id}");
    }
    assert!(!tab.navigation_pending());
}

#[test]
fn ar5_reset_restores_scoped_defaults_and_clears_dirty_flags() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><form id=f>
           <input id=text type=url value=' default '>
           <textarea id=area disabled>initial</textarea>
           <input id=earlier type=radio name=g checked>
           <input id=later type=radio name=g checked>
           <select id=s><option id=a>A</option><option id=b selected>B</option></select>
           <select id=implicit><option disabled><option id=auto>A</option><option id=pick>B</option></select>
           <button id=disabled-reset type=reset disabled>Disabled</button>
           <input id=unowned type=checkbox form=missing>
         </form>
         <input id=outside form=f type=checkbox checked>
         <input id=reset form=f type=reset>
         <form><input id=other type=checkbox></form>",
    );
    for id in ["text", "area"] {
        let target = tab.text_edit_target(node(&tab, id)).unwrap();
        assert_eq!(
            tab.edit_text_control(target, TextEditCommand::SetValue("edit")),
            Ok(true)
        );
    }
    for id in ["earlier", "a", "pick", "outside", "other", "unowned"] {
        assert_eq!(activate(&mut tab, id), Activation::StateChanged);
    }
    assert_eq!(activate(&mut tab, "disabled-reset"), Activation::NoChange);
    assert!(checked(&tab, "earlier"));
    assert!(selected(&tab, "a"));
    assert_eq!(activate(&mut tab, "reset"), Activation::StateChanged);
    let store = &tab.document_input.input_values;
    assert_eq!(store.get(node(&tab, "text")), Some("default"));
    assert_eq!(store.get(node(&tab, "area")), Some("initial"));
    assert!(
        !store
            .inner()
            .is_value_dirty(gfx::input::to_input_id(node(&tab, "text")))
    );
    assert!(
        !store
            .inner()
            .is_checked_dirty(gfx::input::to_input_id(node(&tab, "outside")))
    );
    assert!(!checked(&tab, "earlier"));
    for id in ["later", "outside", "other", "unowned"] {
        assert!(checked(&tab, id), "{id}");
    }
    assert!(selected(&tab, "b"));
    assert!(selected(&tab, "auto"));
    assert!(!selected(&tab, "pick"));
    assert_eq!(activate(&mut tab, "reset"), Activation::NoChange);

    let outside = node(&tab, "outside");
    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            outside,
            &[("id", "outside"), ("form", "f"), ("type", "checkbox")],
        )],
    )
    .unwrap();
    assert!(!checked(&tab, "outside"));
}
