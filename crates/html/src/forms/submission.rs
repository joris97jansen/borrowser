use std::{borrow::Cow, collections::HashMap, fmt};

use super::{
    ButtonKind, ControlKind, ControlValue, FormControl, InputKind, html_name, ordinary_tree,
};
use crate::{Node, types::Id};

const UTF8_NAME: &str = "UTF-8";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormMethod {
    Get,
    Post,
    Dialog,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormEnctype {
    UrlEncoded,
    Multipart,
    PlainText,
}

pub struct FormSubmissionSettings<'a> {
    pub action: &'a str,
    pub method: FormMethod,
    pub enctype: FormEnctype,
    pub same_context: bool,
    pub skip_validation: bool,
}

impl<'a> FormSubmissionSettings<'a> {
    /// Read settings for an already qualified submitter and its form in the same tree.
    pub fn from_tree(root: &'a Node, form: Id, submitter: Id) -> Option<Self> {
        let mut form_node = None;
        let mut submitter_node = None;
        let mut base_target = None;
        for visit in ordinary_tree(root) {
            let node = visit.node;
            if node.id() == form {
                form_node = Some(node);
            } else if node.id() == submitter {
                submitter_node = Some(node);
            } else if base_target.is_none() && html_name(node) == Some("base") {
                base_target = node.attr("target");
            }
            if form_node.is_some() && submitter_node.is_some() && base_target.is_some() {
                break;
            }
        }
        let form = form_node?;
        let submitter = submitter_node?;
        let effective = |name, form_name| submitter.attr(name).or_else(|| form.attr(form_name));
        let method = effective("formmethod", "method").unwrap_or_default();
        let enctype = effective("formenctype", "enctype").unwrap_or_default();
        let target = effective("formtarget", "target")
            .or(base_target)
            .unwrap_or_default();
        Some(Self {
            action: effective("formaction", "action").unwrap_or_default(),
            method: if method.eq_ignore_ascii_case("post") {
                FormMethod::Post
            } else if method.eq_ignore_ascii_case("dialog") {
                FormMethod::Dialog
            } else {
                FormMethod::Get
            },
            enctype: if enctype.eq_ignore_ascii_case("multipart/form-data") {
                FormEnctype::Multipart
            } else if enctype.eq_ignore_ascii_case("text/plain") {
                FormEnctype::PlainText
            } else {
                FormEnctype::UrlEncoded
            },
            same_context: target.is_empty() || target.eq_ignore_ascii_case("_self"),
            skip_validation: form.has_attr("novalidate") || submitter.has_attr("formnovalidate"),
        })
    }
}

/// Current native facts supplied by the owner of the input store.
pub enum SubmissionValue<'a> {
    Editable(&'a str),
    Checked(bool),
    Selected(bool),
    Other,
}

pub struct SubmissionControl<'a> {
    pub control: &'a FormControl,
    pub owner: Option<Id>,
    pub live: SubmissionValue<'a>,
}

#[derive(PartialEq, Eq)]
pub struct FormDataEntry {
    /// The contributing control, or the option for a select entry.
    pub source: Id,
    pub name: String,
    pub value: String,
}

impl fmt::Debug for FormDataEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FormDataEntry")
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormDataLimit {
    Entries,
    TextBytes,
}

#[derive(Default)]
struct EntryBudget {
    entries: usize,
    bytes: usize,
}

impl EntryBudget {
    fn entry(
        &mut self,
        source: Id,
        name: &str,
        value: Cow<'_, str>,
    ) -> Result<FormDataEntry, FormDataLimit> {
        // A multi-select can repeat one authored name for every selected option.
        const MAX_ENTRIES: usize = 16_384;
        const MAX_TEXT_BYTES: usize = 1024 * 1024;
        if self.entries == MAX_ENTRIES {
            return Err(FormDataLimit::Entries);
        }
        let bytes = self
            .bytes
            .saturating_add(name.len())
            .saturating_add(value.len());
        if bytes > MAX_TEXT_BYTES {
            return Err(FormDataLimit::TextBytes);
        }
        self.entries += 1;
        self.bytes = bytes;
        Ok(FormDataEntry {
            source,
            name: name.to_owned(),
            value: value.into_owned(),
        })
    }
}

enum EntryGroup<'a> {
    Single(FormDataEntry),
    Select {
        name: &'a str,
        entries: Vec<FormDataEntry>,
    },
}

/// Construct the UTF-8 entry list for supported controls in committed tree order.
pub fn construct_form_data<'a>(
    root: &Node,
    form: Id,
    submitter: Id,
    mut lookup: impl FnMut(Id) -> Option<SubmissionControl<'a>>,
) -> Result<Vec<FormDataEntry>, FormDataLimit> {
    let mut budget = EntryBudget::default();
    let mut groups = Vec::new();
    let mut selects = HashMap::new();
    for visit in ordinary_tree(root) {
        let node = visit.node;
        let id = node.id();
        let Some(SubmissionControl {
            control,
            owner,
            live,
        }) = lookup(id)
        else {
            continue;
        };
        if control.disabled || control.in_datalist {
            continue;
        }
        if let (
            ControlValue::Option {
                select: Some(select),
                ..
            },
            SubmissionValue::Selected(true),
        ) = (&control.value, &live)
            && let Some(&group) = selects.get(select)
            && let EntryGroup::Select { name, entries } = &mut groups[group]
            && let Some(value) = control.option_value(node)
        {
            entries.push(budget.entry(id, name, value)?);
            continue;
        }
        let Some(name) = control.name.as_deref().filter(|name| !name.is_empty()) else {
            continue;
        };
        if owner != Some(form) {
            continue;
        }

        let value = match (control.kind, &control.value, live) {
            (_, ControlValue::Editable { .. }, SubmissionValue::Editable(value)) => value,
            (_, ControlValue::DefaultOn { value, .. }, SubmissionValue::Checked(true)) => value,
            (ControlKind::Input(InputKind::Hidden), ControlValue::Default(value), _) => {
                if name.eq_ignore_ascii_case("_charset_") {
                    UTF8_NAME
                } else {
                    value
                }
            }
            (
                ControlKind::Input(InputKind::Button(ButtonKind::Submit)),
                ControlValue::Default(_),
                _,
            ) if id == submitter => node
                .attr("value")
                .unwrap_or(ButtonKind::Submit.default_input_label()),
            (ControlKind::Button(ButtonKind::Submit), ControlValue::Default(value), _)
                if id == submitter =>
            {
                value
            }
            (_, ControlValue::Select { .. }, _) => {
                // All selected options contribute at the select's tree position.
                selects.insert(id, groups.len());
                groups.push(EntryGroup::Select {
                    name,
                    entries: Vec::new(),
                });
                continue;
            }
            _ => continue,
        };
        groups.push(EntryGroup::Single(budget.entry(
            id,
            name,
            Cow::Borrowed(value),
        )?));
    }
    let mut entries = Vec::with_capacity(budget.entries);
    for group in groups {
        match group {
            EntryGroup::Single(entry) => entries.push(entry),
            EntryGroup::Select {
                entries: options, ..
            } => entries.extend(options),
        }
    }
    Ok(entries)
}

/// HTML's name-value conversion normalizes newlines before URL encoding.
pub fn normalize_form_newlines(value: &str) -> Cow<'_, str> {
    if !value.contains(['\r', '\n']) {
        return Cow::Borrowed(value);
    }
    let mut result = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                chars.next_if_eq(&'\n');
                result.push_str("\r\n");
            }
            '\n' => result.push_str("\r\n"),
            _ => result.push(ch),
        }
    }
    Cow::Owned(result)
}
