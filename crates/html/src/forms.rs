use std::collections::HashMap;

use crate::{ElementNamespace, Node, types::Id};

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
    let mut id_targets = None;
    ordinary_tree(root).filter_map(move |(node, ancestor_form)| {
        let element = node.element()?;
        if element.namespace() != ElementNamespace::Html {
            return None;
        }
        let kind = FormElementKind::from_html_name(element.name())?;
        let ownership = if kind.is_supported_listed() {
            match node.attr("form") {
                None => ancestor_form.map_or(FormOwnership::NoAncestor, FormOwnership::Ancestor),
                Some("") => FormOwnership::EmptyFormId,
                Some(id) => {
                    // Forward references and duplicate IDs use the same tree-order index.
                    let targets = id_targets.get_or_insert_with(|| first_id_targets(root));
                    match targets.get(id) {
                        Some(Some(form)) => FormOwnership::Explicit(*form),
                        Some(None) => FormOwnership::NonFormIdTarget,
                        None => FormOwnership::MissingFormId,
                    }
                }
            }
        } else if matches!(kind, FormElementKind::Unsupported(_)) {
            FormOwnership::Unsupported
        } else {
            FormOwnership::NotApplicable
        };
        Some((
            node,
            FormElement {
                node: element.id(),
                kind,
                ownership,
            },
        ))
    })
}

fn first_id_targets(root: &Node) -> HashMap<&str, Option<Id>> {
    let mut targets = HashMap::new();
    for (node, _) in ordinary_tree(root) {
        if let Some(id) = node.attr("id").filter(|id| !id.is_empty()) {
            // A foreign or non-form element can block a later form with this ID.
            targets.entry(id).or_insert_with(|| html_form_id(node));
        }
    }
    targets
}

fn html_form_id(node: &Node) -> Option<Id> {
    let element = node.element()?;
    (element.namespace() == ElementNamespace::Html && element.name() == "form")
        .then(|| element.id())
}

fn ordinary_tree(root: &Node) -> impl Iterator<Item = (&Node, Option<Id>)> {
    let mut pending = vec![(root, None)];
    std::iter::from_fn(move || {
        let (node, ancestor_form) = pending.pop()?;
        if let Some(children) = node.children() {
            let child_form = html_form_id(node).or(ancestor_form);
            pending.extend(children.iter().rev().map(|child| (child, child_form)));
        }
        Some((node, ancestor_form))
    })
}

#[cfg(all(test, feature = "html5"))]
mod tests;
