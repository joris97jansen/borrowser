use bus::{CoreEvent, HtmlParseCompletion};
use egui::{Context, Event, Key, Modifiers, RawInput};
use html::internal::Id;

use super::support::{
    addressing_tab, attributes, complete_css, complete_document_body, element_id,
    finalized_parser_diagnostics, no_quirks_patch_publication_from_output,
    publish_addressing_patches, response_facts,
};
use crate::rendering::{RenderInvalidationEntryPoint, RenderRebuildTrigger};
use crate::tab::{
    FocusDirection::{Backward, Forward},
    PageFrameStatus, Tab,
};

fn node(tab: &Tab, id: &str) -> Id {
    element_id(tab.page.dom.as_deref().unwrap(), id)
}

fn active(tab: &Tab) -> Option<Id> {
    tab.document_input.interaction.focused_node_id
}

fn direct(tab: &mut Tab, name: &str) -> bool {
    let target = tab.focus_target(node(tab, name)).unwrap().unwrap();
    tab.focus_element(target).unwrap()
}

fn press_tab(shift: bool) -> Event {
    Event::Key {
        key: Key::Tab,
        physical_key: Some(Key::Tab),
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            shift,
            ..Modifiers::NONE
        },
    }
}

fn frame(tab: &mut Tab, ctx: &Context, events: Vec<Event>) -> PageFrameStatus {
    let mut status = PageFrameStatus::NoDocument;
    let _ = ctx.run(
        RawInput {
            events,
            ..Default::default()
        },
        |ctx| status = tab.ui_content(ctx).unwrap(),
    );
    status
}

fn complete_parsing(tab: &mut Tab) {
    complete_document_body(tab);
    tab.on_core_event(CoreEvent::HtmlParseFinished {
        tab_id: tab.tab_id,
        request_id: tab.active_document_request_id().unwrap(),
        result: Ok(HtmlParseCompletion {
            handle: tab.dom_handle.unwrap(),
            version: tab.dom_version,
            document_mode: tab.page.document_mode.unwrap(),
        }),
        diagnostics: Some(finalized_parser_diagnostics()),
        decode_report: Some(html::internal::HtmlDecodeReport {
            eof_processed: true,
            replacements: Default::default(),
        }),
    })
    .unwrap();
}

#[test]
fn ar7_focus_positive_order_then_default_and_zero_with_tree_order_ties() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><input id=text><button id=second tabindex='2'>Two</button>
         <div id=first tabindex=' +1suffix'>One</div><div id=tie tabindex=2>Tie</div>
         <textarea id=readonly readonly></textarea><div id=zero tabindex=0>Zero</div>
         <input id=invalid tabindex='invalid'><a id=link href=''>Link</a>
         <input id=checkbox type=checkbox><input id=radio type=radio>
         <select id=select><option>Option</option></select><button id=button>Button</button>",
    );
    let order = [
        "first", "second", "tie", "text", "readonly", "zero", "invalid", "link", "checkbox",
        "radio", "select", "button",
    ];
    assert_eq!(active(&tab), None);
    for id in order {
        assert!(tab.move_focus(Forward).unwrap());
        assert_eq!(active(&tab), Some(node(&tab, id)));
    }
    assert!(tab.move_focus(Forward).unwrap());
    assert_eq!(active(&tab), Some(node(&tab, order[0])));
    for id in order.into_iter().rev() {
        assert!(tab.move_focus(Backward).unwrap());
        assert_eq!(active(&tab), Some(node(&tab, id)));
    }

    let snapshot = tab.focus_debug_snapshot(3).unwrap();
    assert!(snapshot.contains("reason=Some(Previous)"));
    assert!(snapshot.contains(&format!(
        "node={} tabindex=Some(2) tab_position=Some(1)",
        node(&tab, "second").0,
    )));
    assert!(snapshot.contains("tab_stops=12"));
    assert!(snapshot.contains("omitted="));
}

#[test]
fn ar7_focus_rejects_disabled_hidden_inert_and_unsupported_targets() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><style>.gone {display:none}</style>
         <fieldset id=group disabled tabindex=1><legend><input id=allowed></legend>
         <input id=inherited tabindex=2><legend><input id=second></legend></fieldset>
         <button id=disabled disabled tabindex=0>Disabled</button>
         <input type=hidden id=hidden tabindex=0><input type=file id=file tabindex=0>
         <div hidden><input id=hidden_child></div><div class=gone><input id=css_hidden></div>
         <div inert><input id=inert></div><svg><a tabindex='0' id=foreign>SVG</a></svg>
         <div id=invalid tabindex='2147483648'>Overflow</div><div id=blank tabindex=' +'>Blank</div>
         <a id=no_href>Anchor</a><template><input tabindex=1 autofocus></template>",
    );
    for name in [
        "group",
        "inherited",
        "second",
        "disabled",
        "hidden",
        "file",
        "hidden_child",
        "css_hidden",
        "inert",
        "foreign",
        "invalid",
        "blank",
        "no_href",
    ] {
        assert!(
            tab.focus_target(node(&tab, name)).unwrap().is_none(),
            "{name}"
        );
    }
    assert!(tab.move_focus(Backward).unwrap());
    assert_eq!(active(&tab), Some(node(&tab, "allowed")));
    assert!(!tab.move_focus(Forward).unwrap());
    let snapshot = tab.focus_debug_snapshot(30).unwrap();
    for reason in [
        "Disabled",
        "Hidden",
        "Inert",
        "Unsupported",
        "InvalidTabindex",
    ] {
        assert!(
            snapshot.contains(&format!("skipped={reason}")),
            "{snapshot}"
        );
    }
    assert!(snapshot.contains("tab_stops=1"));
    assert!(!snapshot.contains("css_hidden"));
}

#[test]
fn ar7_focus_negative_tabindex_is_direct_only_and_uses_tree_order_as_start() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><button id=first tabindex=1>One</button><input id=previous>
         <input id=negative tabindex=-2147483648><a id=next href=/next>Next</a>
         <button id=last tabindex=2>Two</button>",
    );
    assert!(direct(&mut tab, "negative"));
    assert!(!direct(&mut tab, "negative"));
    assert!(tab.move_focus(Forward).unwrap());
    assert_eq!(active(&tab), Some(node(&tab, "next")));
    assert!(direct(&mut tab, "negative"));
    assert!(tab.move_focus(Backward).unwrap());
    assert_eq!(active(&tab), Some(node(&tab, "previous")));
}

#[test]
fn ar7_focus_stale_targets_and_changes_to_eligibility() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><input id=field><div id=group><a id=link href=/next>Next</a></div>",
    );
    let field = node(&tab, "field");
    let group = node(&tab, "group");
    let retired = tab.focus_target(field).unwrap().unwrap();
    assert!(tab.focus_element(retired).unwrap());
    publish_addressing_patches(
        &mut tab,
        vec![attributes(field, &[("id", "field"), ("disabled", "")])],
    )
    .unwrap();
    assert!(!tab.focus_element(retired).unwrap());
    assert!(tab.focus_target(field).unwrap().is_none());
    assert_eq!(active(&tab), None);
    assert!(direct(&mut tab, "link"));
    publish_addressing_patches(
        &mut tab,
        vec![attributes(
            group,
            &[("id", "group"), ("style", "display:none")],
        )],
    )
    .unwrap();
    assert!(tab.focus_target(node(&tab, "link")).unwrap().is_none());
    assert_eq!(active(&tab), None);
    assert!(!tab.move_focus(Forward).unwrap());
    assert!(
        tab.focus_debug_snapshot(0)
            .unwrap()
            .contains("reason=Some(Ineligible)")
    );
}

#[test]
fn ar7_focus_autofocus_applies_once_after_parser_completion() {
    let (mut tab, _commands) = addressing_tab(
        "<!doctype html><input id=disabled autofocus disabled>
         <div style='display:none'><input autofocus></div>
         <input id=winner autofocus readonly tabindex=-1>
         <input id=later autofocus tabindex=1>",
    );
    let ctx = Context::default();
    frame(&mut tab, &ctx, vec![]);
    assert_eq!(active(&tab), None);
    complete_parsing(&mut tab);
    assert_eq!(
        frame(&mut tab, &ctx, vec![]),
        PageFrameStatus::FollowupRequired
    );
    assert_eq!(active(&tab), Some(node(&tab, "winner")));
    assert!(
        tab.focus_debug_snapshot(0)
            .unwrap()
            .contains("reason=Some(Autofocus)")
    );
    assert!(tab.move_focus(Forward).unwrap());
    frame(&mut tab, &ctx, vec![]);
    assert_eq!(active(&tab), Some(node(&tab, "later")));
}

#[test]
fn ar7_focus_autofocus_preserves_early_interaction() {
    let (mut tab, _commands) = addressing_tab("<!doctype html><input id=chosen><input autofocus>");
    assert!(direct(&mut tab, "chosen"));
    complete_parsing(&mut tab);
    frame(&mut tab, &Context::default(), vec![]);
    assert_eq!(active(&tab), Some(node(&tab, "chosen")));
}

#[test]
fn ar7_focus_keyboard_routes_into_retained_paint_and_text_editing() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><input id=a value=A><input id=b value=B readonly>
         <input id=disabled disabled>",
    );
    let ctx = Context::default();
    assert_eq!(frame(&mut tab, &ctx, vec![]), PageFrameStatus::Rendered);
    assert_eq!(
        frame(&mut tab, &ctx, vec![press_tab(false)]),
        PageFrameStatus::FollowupRequired
    );
    assert_eq!(active(&tab), Some(node(&tab, "a")));
    assert!(tab.pending_render_work.requests().iter().any(|request| {
        request.entry_point() == RenderInvalidationEntryPoint::InputStateChanged
    }));

    assert_eq!(frame(&mut tab, &ctx, vec![]), PageFrameStatus::Rendered);
    let trace = tab.last_render_trace.as_ref().unwrap();
    assert_eq!(
        trace.paint.direct_triggers,
        vec![RenderRebuildTrigger::InputStateChanged]
    );
    assert!(trace.style.direct_triggers.is_empty());
    assert!(trace.layout.direct_triggers.is_empty());

    frame(&mut tab, &ctx, vec![Event::Text("x".into())]);
    assert_eq!(
        tab.document_input.input_values.get(node(&tab, "a")),
        Some("Ax")
    );
    frame(&mut tab, &ctx, vec![press_tab(false)]);
    assert_eq!(active(&tab), Some(node(&tab, "b")));
    frame(&mut tab, &ctx, vec![Event::Text("x".into())]);
    assert_eq!(
        tab.document_input.input_values.get(node(&tab, "b")),
        Some("B")
    );
    frame(&mut tab, &ctx, vec![press_tab(true)]);
    assert_eq!(active(&tab), Some(node(&tab, "a")));
}

#[test]
fn ar7_focus_keyboard_preserves_text_event_order_across_tab() {
    let (mut tab, _) = addressing_tab("<!doctype html><input id=a><input id=b>");
    let ctx = Context::default();
    frame(&mut tab, &ctx, vec![press_tab(false)]);
    frame(
        &mut tab,
        &ctx,
        vec![
            Event::Text("before".into()),
            press_tab(false),
            Event::Text("after".into()),
        ],
    );
    assert_eq!(
        tab.document_input.input_values.get(node(&tab, "a")),
        Some("before")
    );
    assert_eq!(
        tab.document_input.input_values.get(node(&tab, "b")),
        Some("after")
    );
    assert_eq!(active(&tab), Some(node(&tab, "b")));
}

#[test]
fn ar7_focus_autofocus_waits_for_stylesheets_before_choosing() {
    let (mut tab, commands) = addressing_tab(
        "<!doctype html><link rel=stylesheet href=/focus.css>
         <input id=first autofocus><input id=second autofocus>",
    );
    let (slot, url) = commands
        .try_iter()
        .find_map(|command| match command {
            bus::CoreCommand::FetchStream {
                stylesheet_slot_id: Some(slot),
                request,
                ..
            } => Some((slot, request.transport_target().as_str().to_owned())),
            _ => None,
        })
        .unwrap();
    complete_parsing(&mut tab);
    let ctx = Context::default();
    frame(&mut tab, &ctx, vec![]);
    assert_eq!(active(&tab), None);
    complete_css(&mut tab, slot, &url, "#first { display:none }");
    frame(&mut tab, &ctx, vec![]);
    assert_eq!(active(&tab), Some(node(&tab, "second")));
}

#[test]
fn ar7_focus_rechecks_eligibility_when_media_changes_computed_display() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><style>@media (max-width: 500px) {input {display:none}}</style>
         <input id=field><button id=fallback>Fallback</button>",
    );
    let ctx = Context::default();
    let resize = |tab: &mut Tab, width| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 600.0),
                )),
                ..Default::default()
            },
            |ctx| {
                tab.ui_content(ctx).unwrap();
            },
        );
    };
    resize(&mut tab, 800.0);
    assert!(direct(&mut tab, "field"));
    resize(&mut tab, 400.0);
    assert_eq!(active(&tab), None);
    assert!(tab.focus_target(node(&tab, "field")).unwrap().is_none());
    assert!(tab.move_focus(Forward).unwrap());
    assert_eq!(active(&tab), Some(node(&tab, "fallback")));
    resize(&mut tab, 800.0);
    assert!(tab.move_focus(Forward).unwrap());
    assert_eq!(active(&tab), Some(node(&tab, "field")));
}

#[test]
fn ar7_focus_lives_until_navigation_admits_a_replacement_document() {
    let source = "<!doctype html><input id=field>";
    let (mut tab, commands) = addressing_tab(source);
    let field = node(&tab, "field");
    let target = tab.focus_target(field).unwrap().unwrap();
    assert!(tab.focus_element(target).unwrap());
    let fragment = format!("{}#field", tab.url);
    tab.navigate_to_new(fragment).unwrap();
    assert_eq!(active(&tab), Some(field));

    let url = "https://example.test/replacement";
    tab.navigate_to_new(url.into()).unwrap();
    assert_eq!(active(&tab), Some(field));
    let request_id = commands
        .try_iter()
        .find_map(|command| match command {
            bus::CoreCommand::FetchStream {
                request,
                stylesheet_slot_id: None,
                ..
            } => Some(request.request_id()),
            _ => None,
        })
        .unwrap();
    let tab_id = tab.tab_id;
    tab.on_core_event(CoreEvent::NetworkStart {
        tab_id,
        request_id,
        stylesheet_slot_id: None,
        kind: core_types::ResourceKind::Html,
        response: response_facts(
            addressing::ResourceKind::Document,
            url.into(),
            url.into(),
            Some(200),
            Some("text/html".into()),
        ),
    })
    .unwrap();
    assert_eq!(active(&tab), None);
    assert!(tab.focus_debug_snapshot(0).is_none());
    tab.on_core_event(CoreEvent::DomPatchUpdate {
        tab_id,
        request_id,
        publication: no_quirks_patch_publication_from_output(
            html::parse_document(source, Default::default()).unwrap(),
        ),
    })
    .unwrap();
    assert_eq!(node(&tab, "field"), field);
    assert!(!tab.focus_element(target).unwrap());
    assert_eq!(active(&tab), None);
    assert!(direct(&mut tab, "field"));
}

#[test]
fn ar7_focus_page_keys_leave_other_egui_focus_owners_in_control() {
    let (mut tab, _) = addressing_tab("<!doctype html><input id=a><input id=b>");
    let ctx = Context::default();
    assert!(direct(&mut tab, "a"));
    let _ = ctx.run(
        RawInput {
            events: vec![press_tab(false), Event::Text("chrome".into())],
            ..Default::default()
        },
        |ctx| {
            egui::TopBottomPanel::top("chrome").show(ctx, |ui| {
                ui.text_edit_singleline(&mut String::new()).request_focus();
            });
            tab.ui_content(ctx).unwrap();
        },
    );
    assert_eq!(active(&tab), Some(node(&tab, "a")));
    assert_eq!(
        tab.document_input.input_values.get(node(&tab, "a")),
        Some("")
    );
}

#[test]
fn ar7_focus_first_page_tab_works_with_browser_chrome_present() {
    let (mut tab, _) = addressing_tab("<!doctype html><input id=a><input id=b>");
    let ctx = Context::default();
    let mut address = "https://example.test/".to_owned();
    let a = Some(node(&tab, "a"));
    let b = Some(node(&tab, "b"));
    let mut render = |events| {
        let _ = ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::TopBottomPanel::top("chrome").show(ctx, |ui| {
                    let _ = ui.button("Refresh");
                    ui.text_edit_singleline(&mut address);
                });
                tab.ui_content(ctx).unwrap();
            },
        );
        active(&tab)
    };
    assert_eq!(render(vec![]), None);
    assert_eq!(render(vec![press_tab(false)]), a);
    assert_eq!(render(vec![press_tab(true)]), b);
    assert_eq!(render(vec![press_tab(false)]), a);
}

#[test]
fn ar7_focus_respects_author_overrides_of_ua_display_defaults() {
    let (mut tab, _) = addressing_tab(
        "<!doctype html><head>
         <style>head, title, .shown {display:block}</style>
         <title id=title tabindex=0>Shown title</title></head>
         <body><div hidden><input id=still_hidden></div>
         <div hidden class=shown><input id=shown></div>
         <datalist id=datalist tabindex=0></datalist>
         <template class=shown><input tabindex=1 autofocus></template></body>",
    );
    for id in ["still_hidden", "datalist"] {
        assert!(tab.focus_target(node(&tab, id)).unwrap().is_none());
    }
    for id in ["title", "shown", "title"] {
        assert!(tab.move_focus(Forward).unwrap());
        assert_eq!(active(&tab), Some(node(&tab, id)));
    }
    assert!(
        tab.focus_debug_snapshot(10)
            .unwrap()
            .contains("tab_stops=2")
    );
}
