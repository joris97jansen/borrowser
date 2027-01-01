use html::internal::{FormDataLimit, FormEnctype, Id};

use super::support::{
    addressing_tab, addressing_tab_with_url, attributes, element_id, publish_addressing_patches,
};
use crate::{
    form_controls::{
        ControlActivation, FormSubmissionAttempt, FormSubmissionError, NativeFormRequest,
        TextEditCommand,
    },
    tab::Tab,
};

fn node(tab: &Tab, id: &str) -> Id {
    element_id(tab.page.dom.as_deref().unwrap(), id)
}

fn activate(tab: &mut Tab, id: &str) -> ControlActivation {
    let target = tab.control_activation_target(node(tab, id)).unwrap();
    tab.activate_control(target)
}

fn submit(tab: &mut Tab, id: &str) -> Box<FormSubmissionAttempt> {
    let ControlActivation::Submit(attempt) = activate(tab, id) else {
        panic!("expected submit activation for {id}");
    };
    assert_eq!(attempt.submitter, node(tab, id));
    attempt
}

#[test]
fn ar10_get_uses_live_successful_controls_in_document_order() {
    let (mut tab, bus) = addressing_tab_with_url(
        "<!doctype html><base href='https://base.test/path/'>
         <input form=f name=x value=first>
         <form id=f action='result?old=gone#fragment' enctype='multipart/form-data'>
           <input id=text name=x value=initial>
           <input name=x readonly value=readonly>
           <input value=unnamed><input name='' value=empty-name>
           <input name=disabled value=blocked disabled>
           <fieldset disabled><legend><input name=legend value=kept></legend>
             <input name=fieldset value=blocked>
           </fieldset>
           <datalist><input name=suggestion value=blocked></datalist>
           <input type=file name=file><input type=date name=date>
           <input id=check type=checkbox name=toggle>
           <input id=uncheck type=checkbox name=unchecked checked>
           <input type=radio name=radio value=before checked>
           <input id=radio type=radio name=radio value=after>
           <select name=select>
             <option selected>old</option><option id=choice label='other label'> new  text </option>
           </select>
           <select multiple name=multiple>
             <option value=first selected>caption</option>
             <option disabled selected>skip</option>
             <optgroup disabled><option selected>skip group</option></optgroup>
             <option value=last selected>caption</option>
           </select>
           <input type=hidden name=hidden value=token>
           <input form=other name=elsewhere value=blocked>
           <button name=go value=other>Other</button>
           <button id=go name=go value=search>Go</button>
         </form>
         <form id=other><input name=foreign value=blocked></form>
         <input form=f name=x value=last>",
        "https://document.test/original",
    );
    let edit = tab.text_edit_target(node(&tab, "text")).unwrap();
    assert_eq!(
        tab.edit_text_control(edit, TextEditCommand::SetValue("a b+c&é")),
        Ok(true)
    );
    for id in ["check", "uncheck", "radio", "choice"] {
        assert_eq!(activate(&mut tab, id), ControlActivation::StateChanged);
    }
    let attempt = submit(&mut tab, "go");
    assert_eq!(attempt.form, node(&tab, "f"));
    let submission = attempt.outcome.as_ref().unwrap();
    let entries: Vec<_> = submission
        .entries
        .iter()
        .map(|entry| (entry.name.as_str(), entry.value.as_str()))
        .collect();
    assert_eq!(
        entries,
        [
            ("x", "first"),
            ("x", "a b+c&é"),
            ("x", "readonly"),
            ("legend", "kept"),
            ("toggle", "on"),
            ("radio", "after"),
            ("select", "new text"),
            ("multiple", "first"),
            ("multiple", "last"),
            ("hidden", "token"),
            ("go", "search"),
            ("x", "last"),
        ],
    );
    assert!(matches!(submission.request, NativeFormRequest::Get { .. }));
    assert_eq!(submission.request.cache_mode(), net::CacheMode::Default);
    assert_eq!(
        submission.request.url().as_str(),
        "https://base.test/path/result?x=first&x=a+b%2Bc%26%C3%A9&x=readonly&legend=kept&toggle=on&radio=after&select=new+text&multiple=first&multiple=last&hidden=token&go=search&x=last#fragment",
    );
    assert_eq!(
        submission.initiator_url.as_str(),
        "https://document.test/original"
    );
    assert_eq!(
        submission.requesting_origin,
        submission.initiator_url.url_origin()
    );
    assert_eq!(submission.request.content_type(), None);
    assert_eq!(submission.entries[6].source, node(&tab, "choice"));
    let snapshot = attempt.debug_snapshot(2);
    assert_eq!(snapshot, submit(&mut tab, "go").debug_snapshot(2));
    assert!(snapshot.contains("cache_mode=default entries=12 action_diagnostics=0\n"));
    assert!(snapshot.ends_with(&format!(
        "    entry source={}\n    entry source={}\n    omitted=10\n}}",
        submission.entries[0].source.0,
        node(&tab, "text").0,
    )));
    for secret in ["old=gone", "token", "a b+c", "base.test", "search"] {
        assert!(!snapshot.contains(secret));
        assert!(!format!("{attempt:?}").contains(secret));
    }
    assert!(bus.try_recv().is_err());
    assert!(!tab.navigation_pending());
}

#[test]
fn ar10_post_urlencoded_applies_submitter_overrides_and_utf8_newlines() {
    let (mut tab, bus) = addressing_tab_with_url(
        "<!doctype html><base href='/relative/' target='_blank'>
         <form id=f action='/ignored' method=GET enctype='text/plain' target='_blank' accept-charset='windows-1252 UTF-8'>
           <textarea name='note&#10;line'>a&#13;b&#13;&#10;c&#10;d</textarea>
           <input type=hidden name='_ChArSeT_' value=wrong>
           <input type=hidden name=endings value='a&#13;b&#13;&#10;c&#10;d'>
           <input name=q value='café ~*+'>
           <input id=save type=submit name=submit value=save formaction='write?keep=1#part'
                  formmethod=PoSt formenctype='application/x-www-form-urlencoded' formtarget='_SeLf'>
         </form>",
        "https://document.test/page?old=1#old",
    );
    let attempt = submit(&mut tab, "save");
    let submission = attempt.outcome.as_ref().unwrap();
    let NativeFormRequest::PostUrlEncoded { url, body } = &submission.request else {
        panic!("expected URL-encoded POST");
    };
    assert_eq!(
        url.as_str(),
        "https://document.test/relative/write?keep=1#part"
    );
    assert_eq!(
        submission.request.content_type(),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(
        body,
        "note%0D%0Aline=a%0D%0Ab%0D%0Ac%0D%0Ad&_ChArSeT_=UTF-8&endings=a%0D%0Ab%0D%0Ac%0D%0Ad&q=caf%C3%A9+%7E*%2B&submit=save"
    );
    assert_eq!(submission.entries[0].name, "note\nline");
    assert_eq!(submission.entries[0].value, "a\nb\nc\nd");
    let snapshot = attempt.debug_snapshot(0);
    assert_eq!(submission.request.cache_mode(), net::CacheMode::NoStore);
    assert!(snapshot.contains("request=PostUrlEncoded"));
    assert!(snapshot.contains("cache_mode=no-store"));
    assert!(snapshot.ends_with("    omitted=5\n}"));
    assert!(!snapshot.contains("caf"));
    assert!(!format!("{attempt:?}").contains("caf"));
    assert!(bus.try_recv().is_err());
}

#[test]
fn ar10_validation_blocks_before_addressing_and_respects_bypass() {
    let (mut tab, bus) = addressing_tab(
        "<!doctype html>
         <input id=external form=f required>
         <form id=f action='http://['>
           <input id=required name=q required>
           <button id=blocked>Go</button>
           <button id=bypass formaction=/bypassed formnovalidate>Go anyway</button>
         </form>
         <form id=other novalidate><input name=y required><button id=no-validate>Other</button></form>",
    );
    let blocked = submit(&mut tab, "blocked");
    let external = node(&tab, "external");
    let required = node(&tab, "required");
    assert_eq!(
        blocked.outcome,
        Err(FormSubmissionError::InvalidControls(vec![
            external, required
        ]))
    );
    assert_eq!(
        blocked.debug_snapshot(1),
        format!(
            "FormSubmission {{ form={} submitter={}\n    blocked=InvalidControls total=2\n    invalid control={}\n    omitted=1\n}}",
            node(&tab, "f").0,
            node(&tab, "blocked").0,
            external.0,
        ),
    );
    assert_eq!(
        submit(&mut tab, "bypass")
            .outcome
            .unwrap()
            .request
            .url()
            .query(),
        Some("q=")
    );
    assert_eq!(
        submit(&mut tab, "no-validate")
            .outcome
            .unwrap()
            .request
            .url()
            .query(),
        Some("y=")
    );
    for id in ["external", "required"] {
        let target = tab.text_edit_target(node(&tab, id)).unwrap();
        assert_eq!(
            tab.edit_text_control(target, TextEditCommand::SetValue("ok")),
            Ok(true)
        );
    }
    let invalid_action = submit(&mut tab, "blocked");
    assert!(matches!(
        invalid_action.outcome,
        Err(FormSubmissionError::InvalidAction(_)),
    ));
    assert!(
        invalid_action
            .debug_snapshot(1)
            .contains("blocked=InvalidAction(")
    );
    assert!(bus.try_recv().is_err());
    assert!(!tab.navigation_pending());
}

#[test]
fn ar10_action_defaults_and_unsupported_cases_are_distinct() {
    let (mut tab, bus) = addressing_tab_with_url(
        "<!doctype html><base href='https://base.test/path?base=1#base-fragment'>
         <form id=f>
           <button id=missing>Missing</button><button id=empty formaction=''>Empty</button>
           <button id=space formaction=' '>Whitespace</button>
           <button id=fragment formaction='#new'>Fragment</button>
           <button id=script formaction='javascript:void(0)'>Script</button>
           <button id=credentials formaction='https://user:pass@base.test'>Credentials</button>
           <button id=target formtarget='_blank'>Target</button>
           <button id=dialog formmethod=dialog>Dialog</button>
           <button id=multipart formmethod=post formenctype='multipart/form-data'>Multi</button>
           <button id=plain formmethod=post formenctype='text/plain'>Plain</button>
         </form>
         <form method=post enctype='multipart/form-data'>
           <button id=bad-method formmethod=' post '>GET default</button>
           <button id=bad-enctype formenctype=' text/plain '>POST default</button>
         </form>",
        "https://document.test/page?old=1#document-fragment",
    );

    for (id, expected) in [
        ("missing", "https://document.test/page?#document-fragment"),
        ("empty", "https://document.test/page?#document-fragment"),
        ("space", "https://base.test/path?"),
        ("fragment", "https://base.test/path?#new"),
        (
            "bad-method",
            "https://document.test/page?#document-fragment",
        ),
    ] {
        let outcome = submit(&mut tab, id).outcome.unwrap();
        assert!(outcome.entries.is_empty());
        assert_eq!(outcome.request.url().as_str(), expected, "{id}");
        assert_eq!(outcome.action_diagnostics.is_empty(), id != "space");
    }
    assert!(
        matches!(submit(&mut tab, "bad-enctype").outcome.unwrap().request,
        NativeFormRequest::PostUrlEncoded { body, .. } if body.is_empty())
    );
    for (id, error) in [
        ("script", FormSubmissionError::UnsupportedActionScheme),
        (
            "credentials",
            FormSubmissionError::ActionCredentialsUnsupported,
        ),
        ("target", FormSubmissionError::UnsupportedTarget),
        ("dialog", FormSubmissionError::UnsupportedMethod),
        (
            "multipart",
            FormSubmissionError::UnsupportedEncoding(FormEnctype::Multipart),
        ),
        (
            "plain",
            FormSubmissionError::UnsupportedEncoding(FormEnctype::PlainText),
        ),
    ] {
        assert_eq!(submit(&mut tab, id).outcome, Err(error), "{id}");
    }
    assert!(bus.try_recv().is_err());
}

#[test]
fn ar10_observes_committed_attributes_and_qualifies_the_effective_target() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><base target='_blank'><base target='_self'>
         <form id=f action='/before'><input name=q value=before><button id=go>Go</button></form>",
    );
    assert_eq!(
        submit(&mut tab, "go").outcome,
        Err(FormSubmissionError::UnsupportedTarget)
    );
    let stale = tab.control_activation_target(node(&tab, "go")).unwrap();
    let form = node(&tab, "f");
    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            form,
            &[("id", "f"), ("action", "/after"), ("target", "")],
        )],
    )
    .unwrap();
    assert_eq!(tab.activate_control(stale), ControlActivation::NoChange);
    let request = submit(&mut tab, "go").outcome.unwrap().request;
    assert_eq!(request.url().path(), "/after");
    assert_eq!(request.url().query(), Some("q=before"));
}

#[test]
fn ar10_rejects_repeated_select_names_past_the_text_budget() {
    let name = "x".repeat(16 * 1024);
    let options = "<option value='' selected>item</option>".repeat(64);
    let (mut tab, bus) = addressing_tab(&format!(
        "<!doctype html><form><select name={name} multiple>{options}
         </select><button id=go>Go</button><button id=extra name=x>Extra</button></form>",
    ));
    let entries = submit(&mut tab, "go").outcome.unwrap().entries;
    assert_eq!(entries.len(), 64);
    assert_eq!(entries[0].name.len(), name.len());
    assert_eq!(
        submit(&mut tab, "extra").outcome,
        Err(FormSubmissionError::DataLimit(FormDataLimit::TextBytes)),
    );
    assert!(bus.try_recv().is_err());
}

#[test]
fn ar10_submit_input_falls_back_to_its_default_label_only_for_missing_value() {
    let (mut tab, bus) = addressing_tab(
        "<!doctype html><form>
           <input id=missing type=submit name=send>
           <input id=empty type=submit name=send value=''>
           <button id=button name=send>Visible label</button>
         </form>",
    );
    for (id, value) in [("missing", "Submit"), ("empty", ""), ("button", "")] {
        let submission = submit(&mut tab, id).outcome.unwrap();
        assert_eq!(submission.entries.len(), 1);
        assert_eq!(submission.entries[0].value, value, "{id}");
        let query = format!("send={value}");
        assert_eq!(submission.request.url().query(), Some(query.as_str()));
    }
    assert!(bus.try_recv().is_err());
}
