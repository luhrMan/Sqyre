//! Produced variable bindings (semantic output/value roles), independent of
//! how they are rendered — see `sqyre_ui::model` for pill/tree chrome.

use crate::{kind, EntityName};
use crate::{Action, ActionKind, FieldRef, Visit};

/// Produced variable binding for tree/output chips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingRole {
    OutputX,
    OutputY,
    Value,
    Output,
    Ref,
    Atlas,
    Row,
    Col,
    Collection,
    Length,
}

impl BindingRole {
    /// Whether what is written is always a number: a place, a cell or a length.
    pub(crate) fn is_number(self) -> bool {
        match self {
            Self::OutputX | Self::OutputY | Self::Row | Self::Col | Self::Length => true,
            Self::Value | Self::Output | Self::Ref | Self::Atlas | Self::Collection => false,
        }
    }

    pub fn pill_label(self) -> &'static str {
        match self {
            Self::OutputX => "X",
            Self::OutputY => "Y",
            Self::Length => "Length",
            Self::Value => "Variable",
            _ => "Output",
        }
    }
}

/// Produced variable binding for tree/output chips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableBinding {
    pub name: EntityName<kind::Variable>,
    pub role: BindingRole,
}

impl VariableBinding {
    pub fn pill_label(&self) -> &'static str {
        self.role.pill_label()
    }
}

impl Action {
    pub fn variable_bindings(&self) -> Vec<VariableBinding> {
        self.kind.variable_bindings()
    }
}

impl ActionKind {
    /// Every named output field (rows included), in wire order.
    pub fn variable_bindings(&self) -> Vec<VariableBinding> {
        let mut out = Vec::new();
        self.visit(&mut |_, value| push_outputs(value, &mut out));
        out
    }
}

fn push_outputs(value: FieldRef<'_>, out: &mut Vec<VariableBinding>) {
    match value {
        FieldRef::Output(name, role) if !name.is_empty() => out.push(VariableBinding {
            name: EntityName::<kind::Variable>::new(name),
            role,
        }),
        FieldRef::Rows(rows) => {
            for i in 0..rows.len() {
                rows.row(i).visit(&mut |_, value| push_outputs(value, out));
            }
        }
        FieldRef::Toggle(Some(fields)) | FieldRef::Nested(fields) => {
            fields.visit(&mut |_, value| push_outputs(value, out));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ForEachRow;
    use crate::Millis;
    use crate::SetVariable;
    use crate::{
        DetectionBranch, ListColumn, NavOutputs, NavigateSelect, ScalarValue, VariableAssignment,
    };

    #[test]
    fn pill_labels_cover_roles() {
        assert_eq!(BindingRole::OutputX.pill_label(), "X");
        assert_eq!(BindingRole::OutputY.pill_label(), "Y");
        assert_eq!(BindingRole::Length.pill_label(), "Length");
        assert_eq!(BindingRole::Value.pill_label(), "Variable");
        assert_eq!(BindingRole::Output.pill_label(), "Output");
        assert_eq!(BindingRole::Ref.pill_label(), "Output");
        let binding = VariableBinding {
            name: "n".into(),
            role: BindingRole::Col,
        };
        assert_eq!(binding.pill_label(), "Output");
    }

    #[test]
    fn nav_outputs_bind_all_fields_in_wire_order() {
        let nav = ActionKind::NavigateSelect(Box::new(NavigateSelect {
            outputs: NavOutputs {
                output_ref: "ref".into(),
                output_atlas: "a".into(),
                output_row: "r".into(),
                output_col: "c".into(),
                output_collection: "col".into(),
            },
            ..Default::default()
        }));
        let roles: Vec<BindingRole> = nav.variable_bindings().iter().map(|b| b.role).collect();
        assert_eq!(
            roles,
            vec![
                BindingRole::Ref,
                BindingRole::Atlas,
                BindingRole::Row,
                BindingRole::Col,
                BindingRole::Collection
            ]
        );
    }

    #[test]
    fn kind_variable_bindings_per_action() {
        // SetVariable skips blank names.
        let set = ActionKind::SetVariable(SetVariable {
            assignments: vec![
                VariableAssignment {
                    variable_name: "score".into(),
                    value: ScalarValue::Int(1),
                },
                VariableAssignment::default(),
            ],
        });
        let bindings = set.variable_bindings();
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0].role, BindingRole::Value);

        // Detection kinds delegate to coordinate outputs.
        let mut detection = DetectionBranch::default();
        detection.coords.output_x_variable = "x".into();
        detection.coords.output_y_variable = "y".into();
        let search = ActionKind::ImageSearch(Box::new(crate::ImageSearch {
            tolerance: 0.95,
            match_method: crate::MatchMethod::CcoeffNormed,
            detection,
            ..Default::default()
        }));
        assert_eq!(
            search.variable_bindings(),
            vec![
                VariableBinding {
                    name: "x".into(),
                    role: BindingRole::OutputX
                },
                VariableBinding {
                    name: "y".into(),
                    role: BindingRole::OutputY
                },
            ]
        );

        // ForEachRow binds populated output vars only.
        let fe = ActionKind::ForEachRow(ForEachRow {
            name: String::new(),
            sources: vec![
                ListColumn {
                    source: "t".into(),
                    output_var: "cell".into(),
                    ..Default::default()
                },
                ListColumn::default(),
            ],
            start_row: ScalarValue::Int(1),
            end_row: ScalarValue::Int(1),
            subactions: Vec::new(),
        });
        assert_eq!(
            fe.variable_bindings(),
            vec![VariableBinding {
                name: "cell".into(),
                role: BindingRole::Output
            }]
        );

        // NavigateSelect delegates to NavOutputs.
        let nav = ActionKind::NavigateSelect(Box::new(NavigateSelect {
            outputs: NavOutputs {
                output_row: "r".into(),
                ..Default::default()
            },
            ..Default::default()
        }));
        assert_eq!(
            nav.variable_bindings(),
            vec![VariableBinding {
                name: "r".into(),
                role: BindingRole::Row
            }]
        );

        // Leaf kinds bind nothing.
        assert!(ActionKind::timed_wait(Millis(ScalarValue::Int(0)))
            .variable_bindings()
            .is_empty());
    }
}
