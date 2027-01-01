use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    fmt,
};

use super::{
    FormElement, FormElementKind, FormGrouping, IdTargets, TreeScope, form_element,
    grouping::GroupingBuilder, html_name, ordinary_tree, validation::Constraints,
};
use crate::{Node, types::Id};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    Text,
    Search,
    Tel,
    Url,
    Email,
    Password,
    Number,
    Checkbox,
    Radio,
    Hidden,
    Button(ButtonKind),
    /// A recognized HTML input state outside the supported subset.
    Unsupported,
}

impl InputKind {
    pub fn is_text_control(self) -> bool {
        matches!(
            self,
            Self::Text | Self::Search | Self::Tel | Self::Url | Self::Email | Self::Password
        )
    }

    pub fn from_type_attribute(value: Option<&str>) -> Self {
        const TYPES: &[(&str, InputKind)] = &[
            ("search", InputKind::Search),
            ("tel", InputKind::Tel),
            ("url", InputKind::Url),
            ("email", InputKind::Email),
            ("password", InputKind::Password),
            ("number", InputKind::Number),
            ("checkbox", InputKind::Checkbox),
            ("radio", InputKind::Radio),
            ("hidden", InputKind::Hidden),
            ("submit", InputKind::Button(ButtonKind::Submit)),
            ("reset", InputKind::Button(ButtonKind::Reset)),
            ("button", InputKind::Button(ButtonKind::Button)),
        ];
        const UNSUPPORTED: &[&str] = &[
            "date",
            "month",
            "week",
            "time",
            "datetime-local",
            "range",
            "color",
            "file",
            "image",
        ];
        let Some(value) = value else {
            return Self::Text;
        };
        if let Some((_, kind)) = TYPES
            .iter()
            .find(|(name, _)| value.eq_ignore_ascii_case(name))
        {
            return *kind;
        }
        if UNSUPPORTED
            .iter()
            .any(|name| value.eq_ignore_ascii_case(name))
        {
            return Self::Unsupported;
        }
        // Missing and invalid keywords, including padded keywords, use Text.
        Self::Text
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Submit,
    Reset,
    Button,
}

impl ButtonKind {
    /// Borrowser's default label for an input button with no authored value.
    pub fn default_input_label(self) -> &'static str {
        match self {
            Self::Submit => "Submit",
            Self::Reset => "Reset",
            Self::Button => "",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    Input(InputKind),
    Textarea,
    Button(ButtonKind),
    Select,
    Option,
}

#[derive(Clone, PartialEq)]
pub struct FormControl {
    pub node: Id,
    pub kind: ControlKind,
    pub name: Option<String>,
    pub fieldset: Option<Id>,
    /// Effective HTML disabledness. Options use their own option/optgroup rules.
    pub disabled: bool,
    pub readonly: bool,
    pub required: bool,
    pub has_placeholder: bool,
    pub in_datalist: bool,
    pub(super) constraints: Constraints,
    pub value: ControlValue,
}

#[derive(Clone, PartialEq, Eq)]
pub enum ControlValue {
    /// HTML value mode. The runtime keeps the separately sanitized live value.
    Editable {
        default: String,
        multiple: bool,
    },
    /// Attribute-reflected value or button value, with no separate dirty value.
    Default(String),
    /// Input default/on mode. The runtime keeps the live checkedness.
    DefaultOn {
        value: String,
        default_checked: bool,
    },
    /// The select's values are its associated options with live selectedness.
    Select {
        multiple: bool,
    },
    Option {
        select: Option<Id>,
        value: OptionValue,
        default_selected: bool,
        selected: bool,
        validation_placeholder: bool,
    },
    Unsupported,
}

#[derive(Clone, PartialEq, Eq)]
pub enum OptionValue {
    Attribute(String),
    DescendantText,
}

impl fmt::Debug for ControlValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Editable { multiple, .. } => formatter
                .debug_struct("Editable")
                .field("multiple", multiple)
                .finish_non_exhaustive(),
            Self::Default(_) => formatter.debug_struct("Default").finish_non_exhaustive(),
            Self::DefaultOn {
                default_checked, ..
            } => formatter
                .debug_struct("DefaultOn")
                .field("default_checked", default_checked)
                .finish_non_exhaustive(),
            Self::Select { multiple } => formatter
                .debug_struct("Select")
                .field("multiple", multiple)
                .finish(),
            Self::Option {
                select,
                value,
                default_selected,
                selected,
                ..
            } => formatter
                .debug_struct("Option")
                .field("select", select)
                .field("default_selected", default_selected)
                .field("selected", selected)
                .field(
                    "value_from_attribute",
                    &matches!(value, OptionValue::Attribute(_)),
                )
                .finish_non_exhaustive(),
            Self::Unsupported => formatter.write_str("Unsupported"),
        }
    }
}

impl FormControl {
    /// Resolve an option value with its source node from the same committed tree.
    /// Descendant text is read on demand so nested options never duplicate it in retained state.
    pub fn option_value<'a>(&'a self, option: &Node) -> Option<Cow<'a, str>> {
        let ControlValue::Option { value, .. } = &self.value else {
            return None;
        };
        if option.id() != self.node || html_name(option) != Some("option") {
            return None;
        }
        Some(match value {
            OptionValue::Attribute(value) => Cow::Borrowed(value.as_str()),
            OptionValue::DescendantText => Cow::Owned(collapsed_descendant_text(option)),
        })
    }

    pub fn initial_editable_value(&self) -> Option<Cow<'_, str>> {
        let ControlValue::Editable { default, .. } = &self.value else {
            return None;
        };
        Some(self.sanitize_editable_value(default))
    }

    /// The HTML value-mode sanitization shared by initialization and assignment.
    pub fn sanitize_editable_value<'a>(&self, value: &'a str) -> Cow<'a, str> {
        match self.kind {
            ControlKind::Input(InputKind::Number) if !valid_number(value) => Cow::Borrowed(""),
            ControlKind::Input(InputKind::Number) => Cow::Borrowed(value),
            ControlKind::Input(InputKind::Email) if self.is_multiple_email() => {
                trim_email_list(value, value.len()).0
            }
            ControlKind::Input(InputKind::Url | InputKind::Email) => {
                match self.normalize_inserted_text(value) {
                    Cow::Borrowed(value) => Cow::Borrowed(trim_html_space(value)),
                    Cow::Owned(value) => Cow::Owned(trim_html_space(&value).to_owned()),
                }
            }
            _ => self.normalize_inserted_text(value),
        }
    }

    pub fn normalize_inserted_text<'a>(&self, value: &'a str) -> Cow<'a, str> {
        if self.kind == ControlKind::Textarea {
            normalize_textarea(value)
        } else {
            strip_newlines(value)
        }
    }

    fn is_multiple_email(&self) -> bool {
        self.kind == ControlKind::Input(InputKind::Email)
            && matches!(self.value, ControlValue::Editable { multiple: true, .. })
    }

    pub fn is_text_control(&self) -> bool {
        match self.kind {
            ControlKind::Textarea => true,
            ControlKind::Input(kind) => kind.is_text_control(),
            _ => false,
        }
    }

    pub fn trims_text_value(&self) -> bool {
        matches!(
            self.kind,
            ControlKind::Input(InputKind::Url | InputKind::Email)
        )
    }

    /// Apply URL or email whitespace trimming and map the caret through the removed bytes.
    /// The inserted fragment has already been normalized independently.
    pub fn trim_text_value<'a>(&self, value: &'a str, caret: usize) -> (Cow<'a, str>, usize) {
        if self.is_multiple_email() {
            return trim_email_list(value, caret);
        }
        let (trimmed, caret) = trim_with_caret(value, caret);
        (Cow::Borrowed(trimmed), caret)
    }
}

pub struct FormDiscovery {
    pub elements: Vec<FormElement>,
    pub controls: Vec<FormControl>,
    pub grouping: FormGrouping,
    pub optgroups: HashMap<Id, bool>,
    pub single_select_options: HashMap<Id, String>,
    pub single_select_defaults: HashMap<Id, Id>,
}

fn option_display_label(node: &Node) -> String {
    const MAX_CAPTION_BYTES: usize = 1024;
    match node.attr("label").filter(|label| !label.is_empty()) {
        Some(label) => label[..label.floor_char_boundary(MAX_CAPTION_BYTES)].to_owned(),
        None => collapsed_text(node, MAX_CAPTION_BYTES),
    }
}

/// Form relationships, grouping and control defaults from the same committed-tree walk.
pub fn discover_forms_and_controls(root: &Node) -> FormDiscovery {
    let mut elements = Vec::new();
    let mut controls: Vec<FormControl> = Vec::new();
    let mut groups = GroupingBuilder::default();
    let mut optgroups = HashMap::new();
    let mut single_select_options = HashMap::new();
    let mut ids = IdTargets::new(root);
    let mut single_selections: HashMap<Id, usize> = HashMap::new();
    let mut seen_required_select_options = HashSet::new();
    for visit in ordinary_tree(root) {
        groups.observe(visit, &mut ids);
        if html_name(visit.node) == Some("optgroup") {
            optgroups.insert(
                visit.node.id(),
                visit.node.has_attr("disabled")
                    || visit
                        .scope
                        .options
                        .select
                        .is_some_and(|select| select.disabled),
            );
        }
        let Some(element) = form_element(visit, &mut ids) else {
            continue;
        };
        elements.push(element);
        let Some(mut control) = control_from_node(visit.node, element.kind, visit.scope) else {
            continue;
        };
        if let ControlValue::Option {
            selected,
            validation_placeholder,
            ..
        } = &mut control.value
            && let Some(select) = visit.scope.options.select
        {
            if select.required
                && select.display_size_is_one
                && seen_required_select_options.insert(select.id)
                && visit.scope.options.optgroup_disabled.is_none()
            {
                *validation_placeholder = visit.node.attr("value").map_or_else(
                    // Only the first non-space scalar matters when detecting empty option text.
                    || collapsed_text(visit.node, 4).is_empty(),
                    str::is_empty,
                );
            }
            if !select.multiple && select.display_size_is_one {
                single_select_options.insert(control.node, option_display_label(visit.node));
            }
            if !select.multiple
                && (*selected
                    || (select.display_size_is_one
                        && !control.disabled
                        && !single_selections.contains_key(&select.id)))
            {
                // An authored selection supersedes both implicit selection and earlier defaults.
                if let Some(previous) = single_selections.insert(select.id, controls.len())
                    && let ControlValue::Option { selected, .. } = &mut controls[previous].value
                {
                    *selected = false;
                }
                *selected = true;
            }
        }
        controls.push(control);
    }
    let single_select_defaults = single_selections
        .into_iter()
        .filter_map(|(select, position)| {
            let option = controls[position].node;
            single_select_options
                .contains_key(&option)
                .then_some((select, option))
        })
        .collect();
    FormDiscovery {
        elements,
        controls,
        grouping: groups.finish(),
        optgroups,
        single_select_options,
        single_select_defaults,
    }
}

fn control_from_node(
    node: &Node,
    kind: FormElementKind,
    tree_scope: TreeScope,
) -> Option<FormControl> {
    let scope = tree_scope.options;
    let value = node.attr("value");
    let (kind, state) = match kind {
        FormElementKind::Input => {
            let kind = InputKind::from_type_attribute(node.attr("type"));
            let state = match kind {
                InputKind::Checkbox | InputKind::Radio => ControlValue::DefaultOn {
                    value: value.unwrap_or("on").to_owned(),
                    default_checked: node.has_attr("checked"),
                },
                InputKind::Button(_) | InputKind::Hidden => {
                    ControlValue::Default(value.unwrap_or_default().to_owned())
                }
                InputKind::Unsupported => ControlValue::Unsupported,
                _ => ControlValue::Editable {
                    default: value.unwrap_or_default().to_owned(),
                    multiple: kind == InputKind::Email && node.has_attr("multiple"),
                },
            };
            (ControlKind::Input(kind), state)
        }
        FormElementKind::Textarea => (
            ControlKind::Textarea,
            ControlValue::Editable {
                default: textarea_default(node),
                multiple: false,
            },
        ),
        FormElementKind::Button => {
            let kind = match InputKind::from_type_attribute(node.attr("type")) {
                _ if scope.select.is_some() => ButtonKind::Button,
                InputKind::Button(kind) => kind,
                _ if node.has_attr("command") || node.has_attr("commandfor") => ButtonKind::Button,
                _ => ButtonKind::Submit,
            };
            (
                ControlKind::Button(kind),
                ControlValue::Default(value.unwrap_or_default().to_owned()),
            )
        }
        FormElementKind::Select => (
            ControlKind::Select,
            ControlValue::Select {
                multiple: node.has_attr("multiple"),
            },
        ),
        FormElementKind::Option => {
            let default_selected = node.has_attr("selected");
            let value = value.map_or(OptionValue::DescendantText, |value| {
                OptionValue::Attribute(value.to_owned())
            });
            (
                ControlKind::Option,
                ControlValue::Option {
                    select: scope.select.map(|select| select.id),
                    value,
                    default_selected,
                    selected: default_selected,
                    validation_placeholder: false,
                },
            )
        }
        _ => return None,
    };
    Some(FormControl {
        node: node.id(),
        kind,
        name: if kind != ControlKind::Option {
            node.attr("name").map(str::to_owned)
        } else {
            None
        },
        fieldset: tree_scope.fieldset,
        disabled: node.has_attr("disabled")
            || if kind == ControlKind::Option {
                scope.optgroup_disabled.unwrap_or(false)
            } else {
                tree_scope.disabled_fieldset.is_some()
            },
        readonly: matches!(state, ControlValue::Editable { .. }) && node.has_attr("readonly"),
        required: matches!(
            state,
            ControlValue::Editable { .. }
                | ControlValue::DefaultOn { .. }
                | ControlValue::Select { .. }
        ) && node.has_attr("required"),
        has_placeholder: (kind == ControlKind::Textarea
            || matches!(kind, ControlKind::Input(input) if input.is_text_control()))
            && node.has_attr("placeholder"),
        in_datalist: tree_scope.in_datalist,
        constraints: Constraints::from_node(node, kind),
        value: state,
    })
}

#[derive(Clone, Copy, Default)]
pub(super) struct OptionScope {
    select: Option<SelectAncestor>,
    optgroup_disabled: Option<bool>,
}

#[derive(Clone, Copy)]
struct SelectAncestor {
    id: Id,
    multiple: bool,
    display_size_is_one: bool,
    required: bool,
    disabled: bool,
}

impl OptionScope {
    pub(super) fn for_children(self, node: &Node, in_disabled_fieldset: bool) -> Self {
        match html_name(node) {
            Some("select") => {
                let multiple = node.has_attr("multiple");
                Self {
                    select: Some(SelectAncestor {
                        id: node.id(),
                        multiple,
                        display_size_is_one: display_size_is_one(node.attr("size"), !multiple),
                        required: node.has_attr("required"),
                        disabled: node.has_attr("disabled") || in_disabled_fieldset,
                    }),
                    optgroup_disabled: None,
                }
            }
            Some("optgroup") => Self {
                select: self.select.filter(|_| self.optgroup_disabled.is_none()),
                optgroup_disabled: Some(node.has_attr("disabled")),
            },
            Some("datalist" | "hr" | "option") => Self::default(),
            Some("selectedcontent") => Self {
                select: None,
                ..self
            },
            _ => self,
        }
    }
}

pub fn is_single_line_select(node: &Node) -> bool {
    html_name(node) == Some("select")
        && !node.has_attr("multiple")
        && display_size_is_one(node.attr("size"), true)
}

fn display_size_is_one(size: Option<&str>, default_is_one: bool) -> bool {
    let size = size.unwrap_or_default().trim_start_matches(is_html_space);
    let negative = size.starts_with('-');
    let unsigned = size.strip_prefix(['+', '-']).unwrap_or(size);
    let mut digits = unsigned.bytes().take_while(u8::is_ascii_digit).peekable();
    if digits.peek().is_none() {
        return default_is_one;
    }
    let mut significant = digits.skip_while(|digit| *digit == b'0');
    match significant.next() {
        None => false, // Zero, including -0, is a successfully parsed size.
        Some(_) if negative => default_is_one,
        Some(b'1') => significant.next().is_none(),
        Some(_) => false,
    }
}

fn textarea_default(node: &Node) -> String {
    node.children()
        .unwrap_or_default()
        .iter()
        .filter_map(|child| match child {
            Node::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

pub(super) fn collapsed_descendant_text(node: &Node) -> String {
    collapsed_text(node, usize::MAX)
}

fn collapsed_text(node: &Node, max_bytes: usize) -> String {
    let mut result = String::new();
    let mut pending_space = false;
    let mut pending = vec![node.children().unwrap_or_default().iter()];
    while let Some(children) = pending.last_mut() {
        match children.next() {
            Some(Node::Text { text, .. }) => {
                for ch in text.chars() {
                    if is_html_space(ch) {
                        pending_space = !result.is_empty();
                    } else {
                        if ch.len_utf8() + usize::from(pending_space) > max_bytes - result.len() {
                            return result;
                        }
                        if pending_space {
                            result.push(' ');
                            pending_space = false;
                        }
                        result.push(ch);
                    }
                }
            }
            Some(child)
                if !(child.element().is_some_and(|element| {
                    element.name() == "script"
                        && matches!(
                            element.namespace(),
                            crate::ElementNamespace::Html | crate::ElementNamespace::Svg
                        )
                })) =>
            {
                if let Some(children) = child.children() {
                    pending.push(children.iter());
                }
            }
            Some(_) => {}
            None => {
                pending.pop();
            }
        }
    }
    result
}

pub(super) fn is_html_space(ch: char) -> bool {
    matches!(ch, '\t' | '\n' | '\x0c' | '\r' | ' ')
}

fn trim_html_space(value: &str) -> &str {
    value.trim_matches(is_html_space)
}

fn trim_with_caret(value: &str, caret: usize) -> (&str, usize) {
    let leading_trimmed = value.trim_start_matches(is_html_space);
    let trimmed = leading_trimmed.trim_end_matches(is_html_space);
    let leading = value.len() - leading_trimmed.len();
    (trimmed, caret.saturating_sub(leading).min(trimmed.len()))
}

fn trim_email_list(value: &str, caret: usize) -> (Cow<'_, str>, usize) {
    if value
        .split(',')
        .all(|token| trim_html_space(token) == token)
    {
        return (Cow::Borrowed(value), caret);
    }
    let mut trimmed = String::with_capacity(value.len());
    let mut offset = 0;
    let mut mapped = 0;
    for (index, token) in value.split(',').enumerate() {
        if index != 0 {
            trimmed.push(',');
            offset += 1;
            mapped += usize::from(offset <= caret);
        }
        let (part, caret_in_part) = trim_with_caret(token, caret.saturating_sub(offset));
        mapped += caret_in_part;
        trimmed.push_str(part);
        offset += token.len();
    }
    (Cow::Owned(trimmed), mapped)
}

fn strip_newlines(value: &str) -> Cow<'_, str> {
    if value.contains(['\n', '\r']) {
        Cow::Owned(value.replace(['\n', '\r'], ""))
    } else {
        Cow::Borrowed(value)
    }
}

fn normalize_textarea(value: &str) -> Cow<'_, str> {
    if value.contains('\r') {
        Cow::Owned(value.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(value)
    }
}

fn valid_number(value: &str) -> bool {
    let value = value.strip_prefix('-').unwrap_or(value);
    let mantissa = match value.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => {
            let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
            if !ascii_digits(exponent) {
                return false;
            }
            mantissa
        }
        None => value,
    };
    match mantissa.split_once('.') {
        Some((integer, fraction)) => {
            (integer.is_empty() || ascii_digits(integer)) && ascii_digits(fraction)
        }
        None => ascii_digits(mantissa),
    }
}

fn ascii_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|byte| byte.is_ascii_digit())
}
