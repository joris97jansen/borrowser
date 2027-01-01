use std::collections::HashMap;

use crate::{ElementNamespace, Node, types::Id};

mod controls;
mod grouping;
mod submission;
mod validation;
use controls::OptionScope;
pub use controls::{
    ButtonKind, ControlKind, ControlValue, FormControl, FormDiscovery, InputKind, OptionValue,
    discover_forms_and_controls, is_single_line_select,
};
use grouping::pointer_label;
pub use grouping::{FormGroup, FormGrouping, FormLabel, LabelAssociation};
pub use submission::{
    FormDataEntry, FormDataLimit, FormEnctype, FormMethod, FormSubmissionSettings,
    SubmissionControl, SubmissionValue, construct_form_data, normalize_form_newlines,
};
pub use validation::{
    ControlValidity, ValidationExclusion, ValidityFailure, ValidityFailures, ValidityInput,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormElementKind {
    Form,
    Input,
    Button,
    Select,
    Option,
    Optgroup,
    Textarea,
    Label,
    Fieldset,
    Legend,
    Output,
    Unsupported(UnsupportedFormElement),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnsupportedFormElement {
    Object,
    Img,
    Keygen,
    Progress,
    Meter,
}

impl FormElementKind {
    fn from_html_name(name: &str) -> Option<Self> {
        Some(match name {
            "form" => Self::Form,
            "input" => Self::Input,
            "button" => Self::Button,
            "select" => Self::Select,
            "option" => Self::Option,
            "optgroup" => Self::Optgroup,
            "textarea" => Self::Textarea,
            "label" => Self::Label,
            "fieldset" => Self::Fieldset,
            "legend" => Self::Legend,
            "output" => Self::Output,
            "object" => Self::Unsupported(UnsupportedFormElement::Object),
            "img" => Self::Unsupported(UnsupportedFormElement::Img),
            "keygen" => Self::Unsupported(UnsupportedFormElement::Keygen),
            "progress" => Self::Unsupported(UnsupportedFormElement::Progress),
            "meter" => Self::Unsupported(UnsupportedFormElement::Meter),
            _ => return None,
        })
    }

    fn is_supported_listed(self) -> bool {
        matches!(
            self,
            Self::Input
                | Self::Button
                | Self::Select
                | Self::Textarea
                | Self::Fieldset
                | Self::Output
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormOwnership {
    Ancestor(Id),
    Explicit(Id),
    NoAncestor,
    EmptyFormId,
    MissingFormId,
    NonFormIdTarget,
    NotApplicable,
    Unsupported,
}

impl FormOwnership {
    pub fn owner(self) -> Option<Id> {
        match self {
            Self::Ancestor(id) | Self::Explicit(id) => Some(id),
            _ => None,
        }
    }
}

/// A form-related element and its direct ownership in one materialized DOM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormElement {
    pub node: Id,
    pub kind: FormElementKind,
    pub ownership: FormOwnership,
}

/// Visits active form-related elements in tree order. The root is the complete
/// ordinary tree used for ID lookup. Parser-only associations that are absent
/// from the materialized tree cannot be recovered here.
pub fn discover_form_elements(root: &Node) -> impl Iterator<Item = (&Node, FormElement)> {
    let mut ids = IdTargets::new(root);
    ordinary_tree(root).filter_map(move |visit| Some((visit.node, form_element(visit, &mut ids)?)))
}

fn form_element<'a>(visit: Visit<'a>, ids: &mut IdTargets<'a>) -> Option<FormElement> {
    let Visit { node, scope, .. } = visit;
    let kind = FormElementKind::from_html_name(html_name(node)?)?;
    let ownership = if kind.is_supported_listed() {
        match node.attr("form") {
            None => scope
                .form
                .map_or(FormOwnership::NoAncestor, FormOwnership::Ancestor),
            Some("") => FormOwnership::EmptyFormId,
            Some(id) => match ids.get(id) {
                Some(target) => html_form_id(target)
                    .map_or(FormOwnership::NonFormIdTarget, FormOwnership::Explicit),
                None => FormOwnership::MissingFormId,
            },
        }
    } else if matches!(kind, FormElementKind::Unsupported(_)) {
        FormOwnership::Unsupported
    } else {
        FormOwnership::NotApplicable
    };
    Some(FormElement {
        node: node.id(),
        kind,
        ownership,
    })
}

struct IdTargets<'a> {
    root: &'a Node,
    first_by_id: Option<HashMap<&'a str, &'a Node>>,
}

impl<'a> IdTargets<'a> {
    fn new(root: &'a Node) -> Self {
        Self {
            root,
            first_by_id: None,
        }
    }

    fn get(&mut self, id: &str) -> Option<&'a Node> {
        let targets = self.first_by_id.get_or_insert_with(|| {
            let mut targets = HashMap::new();
            for Visit { node, .. } in ordinary_tree(self.root) {
                if let Some(id) = node.attr("id").filter(|id| !id.is_empty()) {
                    // Foreign and non-target elements can block later duplicate IDs.
                    targets.entry(id).or_insert(node);
                }
            }
            targets
        });
        targets.get(id).copied()
    }
}

fn html_name(node: &Node) -> Option<&str> {
    let element = node.element()?;
    (element.namespace() == ElementNamespace::Html).then(|| element.name())
}

fn html_form_id(node: &Node) -> Option<Id> {
    (html_name(node) == Some("form")).then(|| node.id())
}

#[derive(Clone, Copy, Default)]
struct TreeScope {
    form: Option<Id>,
    options: OptionScope,
    in_datalist: bool,
    fieldset: Option<Id>,
    disabled_fieldset: Option<Id>,
    pointer_label: Option<Id>,
}

#[derive(Clone, Copy)]
struct Visit<'a> {
    node: &'a Node,
    depth: usize,
    scope: TreeScope,
    fieldset_parent: Option<Id>,
    first_legend: Option<&'a Node>,
}

fn visit(node: &Node, depth: usize, scope: TreeScope, fieldset_parent: Option<Id>) -> Visit<'_> {
    let first_legend = if html_name(node) == Some("fieldset") {
        node.children()
            .unwrap_or_default()
            .iter()
            .find(|child| html_name(child) == Some("legend"))
    } else {
        None
    };
    Visit {
        node,
        depth,
        scope,
        fieldset_parent,
        first_legend,
    }
}

fn ordinary_tree(root: &Node) -> impl Iterator<Item = Visit<'_>> {
    let mut pending = vec![visit(root, 0, TreeScope::default(), None)];
    std::iter::from_fn(move || {
        let entry = pending.pop()?;
        let Visit {
            node,
            depth,
            scope,
            first_legend,
            ..
        } = entry;
        if let Some(children) = node.children() {
            let fieldset = (html_name(node) == Some("fieldset")).then(|| node.id());
            let disabled_here = fieldset.filter(|_| node.has_attr("disabled"));
            let child_scope = TreeScope {
                form: html_form_id(node).or(scope.form),
                options: scope
                    .options
                    .for_children(node, scope.disabled_fieldset.is_some()),
                in_datalist: scope.in_datalist || html_name(node) == Some("datalist"),
                fieldset: fieldset.or(scope.fieldset),
                disabled_fieldset: disabled_here.or(scope.disabled_fieldset),
                pointer_label: pointer_label(node, scope.pointer_label),
            };
            pending.extend(children.iter().rev().map(|child| {
                let mut child_scope = child_scope;
                if first_legend.is_some_and(|legend| std::ptr::eq(legend, child)) {
                    // This legend exempts only the fieldset that directly contains it.
                    child_scope.disabled_fieldset = scope.disabled_fieldset;
                }
                visit(child, depth + 1, child_scope, fieldset)
            }));
        }
        Some(entry)
    })
}

#[cfg(all(test, feature = "html5"))]
mod tests;
