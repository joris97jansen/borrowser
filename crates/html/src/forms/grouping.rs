use std::collections::HashMap;

use super::{IdTargets, InputKind, Visit, controls::collapsed_descendant_text, html_name};
use crate::{Node, types::Id};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelAssociation {
    Explicit(Id),
    Implicit(Id),
    EmptyFor,
    MissingFor,
    NonLabelableTarget,
    NoLabelableDescendant,
}

impl LabelAssociation {
    pub fn control(self) -> Option<Id> {
        match self {
            Self::Explicit(id) | Self::Implicit(id) => Some(id),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormLabel {
    pub node: Id,
    pub association: LabelAssociation,
}

impl FormLabel {
    /// Read caption text from the label's source node in the same committed tree.
    /// This is DOM text with HTML whitespace collapsed, not an accessible name.
    pub fn text(self, node: &Node) -> Option<String> {
        (node.id() == self.node && html_name(node) == Some("label"))
            .then(|| collapsed_descendant_text(node))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormGroup {
    Label(FormLabel),
    Fieldset {
        node: Id,
        parent_fieldset: Option<Id>,
        first_legend: Option<Id>,
        disabled_attribute: bool,
        disabled_by_fieldset: Option<Id>,
    },
    Legend {
        node: Id,
        fieldset: Option<Id>,
    },
}

#[derive(Default)]
pub struct FormGrouping {
    pub entries: Vec<FormGroup>,
    /// Eligible source node to label for native pointer activation.
    pub pointer_labels: HashMap<Id, Id>,
}

#[derive(Default)]
pub(super) struct GroupingBuilder {
    grouping: FormGrouping,
    // Implicit labels with no labelable descendant seen yet, by depth.
    pending: Vec<(usize, usize)>,
}

impl GroupingBuilder {
    pub(super) fn observe<'a>(&mut self, visit: Visit<'a>, ids: &mut IdTargets<'a>) {
        let Visit {
            node,
            depth,
            scope,
            fieldset_parent,
            first_legend,
        } = visit;
        while self
            .pending
            .last()
            .is_some_and(|(level, _)| *level >= depth)
        {
            self.pending.pop();
        }
        let id = node.id();
        if !self.pending.is_empty() && is_labelable(node) {
            for (_, entry) in self.pending.drain(..) {
                let FormGroup::Label(label) = &mut self.grouping.entries[entry] else {
                    unreachable!("only implicit labels are pending");
                };
                label.association = LabelAssociation::Implicit(id);
            }
        }
        if let Some(label) = pointer_label(node, scope.pointer_label) {
            self.grouping.pointer_labels.insert(id, label);
        }
        let entry = match html_name(node) {
            Some("label") => {
                let association = match node.attr("for") {
                    None => {
                        self.pending.push((depth, self.grouping.entries.len()));
                        LabelAssociation::NoLabelableDescendant
                    }
                    Some("") => LabelAssociation::EmptyFor,
                    Some(explicit) => match ids.get(explicit) {
                        Some(target) if is_labelable(target) => {
                            LabelAssociation::Explicit(target.id())
                        }
                        Some(_) => LabelAssociation::NonLabelableTarget,
                        None => LabelAssociation::MissingFor,
                    },
                };
                FormGroup::Label(FormLabel {
                    node: id,
                    association,
                })
            }
            Some("fieldset") => FormGroup::Fieldset {
                node: id,
                parent_fieldset: scope.fieldset,
                first_legend: first_legend.map(Node::id),
                disabled_attribute: node.has_attr("disabled"),
                disabled_by_fieldset: scope.disabled_fieldset,
            },
            Some("legend") => FormGroup::Legend {
                node: id,
                fieldset: fieldset_parent,
            },
            _ => return,
        };
        self.grouping.entries.push(entry);
    }

    pub(super) fn finish(self) -> FormGrouping {
        self.grouping
    }
}

fn is_labelable(node: &Node) -> bool {
    match html_name(node) {
        Some("button" | "meter" | "output" | "progress" | "select" | "textarea") => true,
        Some("input") => InputKind::from_type_attribute(node.attr("type")) != InputKind::Hidden,
        _ => false,
    }
}

pub(super) fn pointer_label(node: &Node, label: Option<Id>) -> Option<Id> {
    let name = html_name(node);
    if name == Some("label") {
        return Some(node.id());
    }
    let label = label?;
    let interactive = match name {
        Some("button" | "details" | "embed" | "iframe" | "select" | "textarea") => true,
        Some("input") => is_labelable(node),
        Some("a") => node.has_attr("href"),
        Some("audio" | "video") => node.has_attr("controls"),
        Some("img") => node.has_attr("usemap") || node.has_attr("controls"),
        _ => false,
    };
    (!interactive).then_some(label)
}
