use addressing::ResourceKind as Purpose;
use bus::{CoreCommand, CoreEvent};
use core_types::ResourceKind;
use html::internal::{FormDataLimit, FormEnctype, Id};

use super::support::{
    addressing_tab, addressing_tab_with_url, attributes, element_id, publish_addressing_patches,
};
use crate::{
    form_controls::{
        ControlActivation, FormSubmissionAttempt, FormSubmissionError, FormSubmissionHandoff,
        NativeFormRequest, TextEditCommand,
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
    assert!(snapshot.contains("cache_mode=default entries=12 action_diagnostics=0\n"));
    assert!(snapshot.contains(&format!(
        "    entry source={}\n    entry source={}\n    omitted=10\n",
        submission.entries[0].source.0,
        node(&tab, "text").0,
    )));
    for secret in ["old=gone", "token", "a b+c", "base.test", "search"] {
        assert!(!snapshot.contains(secret));
        assert!(!format!("{attempt:?}").contains(secret));
    }
    let request = take_form_fetch(&bus);
    assert_eq!(
        attempt.handoff,
        FormSubmissionHandoff::Queued(request.request_id())
    );
    assert_eq!(request.original_url(), submission.request.url());
    assert_eq!(request.cache_mode(), submission.request.cache_mode());
    assert_eq!(request.initiator_url(), Some(&submission.initiator_url));
    assert_eq!(
        request.requesting_origin(),
        Some(&submission.requesting_origin)
    );
    assert!(request.storage_key().is_some());
    assert!(bus.try_recv().is_err());
    assert!(tab.navigation_pending());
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
    assert!(snapshot.ends_with("    omitted=5\n    handoff=PostDeferred\n}"));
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
            "FormSubmission {{ form={} submitter={}\n    blocked=InvalidControls total=2\n    invalid control={}\n    omitted=1\n    handoff=PreparationRejected\n}}",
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
    let request = take_form_fetch(&bus);
    let next = take_form_fetch(&bus);
    assert_cancel(&bus, request.request_id());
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
    assert_eq!(super::support::pending_id(&tab), next.request_id());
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

    let mut previous = None;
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
        let request = take_form_fetch(&bus);
        if let Some(id) = previous.replace(request.request_id()) {
            assert_cancel(&bus, id);
        }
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
    take_form_fetch(&bus);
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
    let mut previous = None;
    for (id, value) in [("missing", "Submit"), ("empty", ""), ("button", "")] {
        let submission = submit(&mut tab, id).outcome.unwrap();
        assert_eq!(submission.entries.len(), 1);
        assert_eq!(submission.entries[0].value, value, "{id}");
        let query = format!("send={value}");
        assert_eq!(submission.request.url().query(), Some(query.as_str()));
        let request = take_form_fetch(&bus);
        if let Some(id) = previous.replace(request.request_id()) {
            assert_cancel(&bus, id);
        }
    }
    assert!(bus.try_recv().is_err());
}

fn take_form_fetch(bus: &std::sync::mpsc::Receiver<CoreCommand>) -> Box<net::FetchRequest> {
    let CoreCommand::FetchStream {
        request,
        tab_id: 1,
        kind: ResourceKind::Html,
        stylesheet_slot_id: None,
    } = bus.try_recv().unwrap()
    else {
        panic!("expected native form document request");
    };
    assert_eq!(request.address().kind(), Purpose::FormAction);
    assert_eq!(request.method(), net::RequestMethod::Get);
    assert_eq!(request.credentials_mode(), net::CredentialsMode::Include);
    assert!(request.headers().values("cookie").next().is_none());
    assert!(!request.has_body());
    request
}

fn assert_cancel(bus: &std::sync::mpsc::Receiver<CoreCommand>, id: core_types::RequestId) {
    assert!(matches!(
        bus.try_recv().unwrap(),
        CoreCommand::CancelRequest { tab_id: 1, request_id } if request_id == id
    ));
}

#[test]
fn ar11_same_url_submission_uses_aj_and_preserves_input_on_pending_network_failure() {
    let url = "https://example.test/form?q=edited";
    let (mut tab, bus) = addressing_tab_with_url(
        "<!doctype html><form><input id=entry name=q value=initial><button id=go>Go</button></form>",
        url,
    );
    let entry = node(&tab, "entry");
    let edit = tab.text_edit_target(entry).unwrap();
    tab.edit_text_control(edit, TextEditCommand::SetValue("edited"))
        .unwrap();
    let active = tab.active_document_request_id();
    let before = tab.page.retained_render_state_debug_snapshot();
    let history = tab.history.len();
    let attempt = submit(&mut tab, "go");
    let request = take_form_fetch(&bus);
    let id = request.request_id();
    assert_eq!(attempt.handoff, FormSubmissionHandoff::Queued(id));
    assert!(matches!(
        tab.navigation_attempt.as_ref().unwrap().history_target,
        crate::tab::state::HistoryTarget::Existing(index) if index == tab.history_index
    ));
    assert_eq!(request.original_url().as_str(), url);
    assert_eq!(
        request.transport_target().as_str(),
        "https://example.test/form?q=edited"
    );
    assert_eq!(tab.active_document_request_id(), active);
    assert_eq!(tab.page.document_url().unwrap().as_str(), url);
    assert_eq!(tab.history.len(), history);
    assert_eq!(tab.page.retained_render_state_debug_snapshot(), before);

    tab.on_core_event(CoreEvent::NetworkError {
        tab_id: 1,
        request_id: id,
        stylesheet_slot_id: None,
        kind: ResourceKind::Html,
        url: url.into(),
        error_kind: net::NetworkErrorKind::ConnectionFailure,
        error: "fixture connection failed".into(),
        response: None,
        body: None,
    })
    .unwrap();
    assert!(!tab.navigation_pending());
    assert_eq!(tab.active_document_request_id(), active);
    assert_eq!(tab.history.len(), history);
    assert_eq!(tab.document_input.input_values.get(entry), Some("edited"));
    assert_eq!(tab.page.retained_render_state_debug_snapshot(), before);
    let debug = format!("{tab:?}");
    assert!(
        debug.contains(
            "navigation_request: original=present purpose=FormAction method=Get route=Html"
        )
    );
    assert!(debug.contains("navigation: failed"));
    assert!(debug.contains("query: Some(\"<redacted>\")"));
    assert!(debug.contains("initiator=Some(BrowserUrl"));
    assert!(!debug.contains("q=edited"));
}

#[test]
fn ar11_fragment_submission_preserves_the_active_document_and_sends_no_fetch() {
    let (mut tab, bus) = addressing_tab_with_url(
        "<!doctype html><form action='#result'>
            <input id=entry name=q value=before><button id=go>Go</button></form>",
        "https://example.test/form?q=edited#previous",
    );
    let entry = node(&tab, "entry");
    let edit = tab.text_edit_target(entry).unwrap();
    tab.edit_text_control(edit, TextEditCommand::SetValue("edited"))
        .unwrap();
    let active = tab.active_document_request_id();
    let retained = tab.page.retained_render_state_debug_snapshot();
    let history = tab.history.len();
    let first = submit(&mut tab, "go");
    assert_eq!(first.handoff, FormSubmissionHandoff::SameDocument);
    assert_eq!(
        tab.page.document_url().unwrap().as_str(),
        "https://example.test/form?q=edited#result"
    );
    assert_eq!(tab.history.len(), history + 1);
    assert_eq!(
        submit(&mut tab, "go").handoff,
        FormSubmissionHandoff::SameDocument
    );
    assert_eq!(tab.history.len(), history + 1);
    assert_eq!(tab.active_document_request_id(), active);
    assert_eq!(tab.document_input.input_values.get(entry), Some("edited"));
    assert_eq!(tab.page.retained_render_state_debug_snapshot(), retained);
    assert!(bus.try_recv().is_err());
    assert!(!tab.navigation_pending());
}

#[test]
fn ar11_rejection_does_not_replace_an_existing_pending_navigation() {
    let (mut tab, bus) = addressing_tab(
        "<!doctype html><form><button id=go>Go</button>
         <button id=post formmethod=post>Post</button>
         <button id=other formtarget=_blank>Other</button></form>",
    );
    let active = tab.active_document_request_id();
    let history = tab.history.len();
    let first = submit(&mut tab, "go");
    let pending = take_form_fetch(&bus).request_id();
    assert_eq!(first.handoff, FormSubmissionHandoff::Queued(pending));

    assert_eq!(
        submit(&mut tab, "post").handoff,
        FormSubmissionHandoff::PostDeferred
    );
    let other = submit(&mut tab, "other");
    assert_eq!(other.outcome, Err(FormSubmissionError::UnsupportedTarget));
    assert_eq!(other.handoff, FormSubmissionHandoff::PreparationRejected);
    assert!(bus.try_recv().is_err());

    let (closed, commands) = std::sync::mpsc::channel();
    drop(commands);
    tab.set_bus_sender(closed);
    assert_eq!(
        submit(&mut tab, "go").handoff,
        FormSubmissionHandoff::NavigationRejected(crate::tab::NavigationError::DeliveryUnavailable,)
    );
    assert_eq!(super::support::pending_id(&tab), pending);
    assert_eq!(tab.active_document_request_id(), active);
    assert_eq!(tab.history.len(), history);
}

#[test]
#[cfg(feature = "conformance-observation")]
fn ar11_native_submit_pointer_activation_loads_the_get_response() {
    super::aj9_assembly::exercise_pointer_activated_form_submission();
}
