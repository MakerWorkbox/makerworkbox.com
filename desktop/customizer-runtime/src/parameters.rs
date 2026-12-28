use crate::{Literal, Overrides, Parameter, Widget};
use scad_engine::syntax::{self, Parsed, ast::StmtKind};
use serde_json::{Value, json};
use std::collections::HashSet;

pub fn analyze(source: &str, parsed: &Parsed) -> Result<Vec<Parameter>, String> {
    let parameters = syntax::customizer::parameters(source, parsed);
    let mut names = HashSet::new();
    for stmt in &parsed.stmts {
        if let StmtKind::Assign(assignment) = &stmt.kind
            && !names.insert(assignment.name)
            && parameters
                .iter()
                .any(|p| p.name == assignment.name.as_str())
        {
            return Err(format!("Duplicate assignment to {}", assignment.name));
        }
    }
    for p in &parameters {
        if !valid_type(&p.default, &p.default) {
            return Err(format!("Invalid default for {}", p.name));
        }
        let numeric = matches!(p.default, Literal::Number(_) | Literal::Vector(_));
        let valid = match &p.widget {
            Widget::Plain => true,
            Widget::Options(items) => {
                !items.is_empty() && items.iter().all(|(v, _)| valid_type(&p.default, v))
            }
            Widget::MaxLength(_) => matches!(p.default, Literal::String(_)),
            Widget::Range { min, max, step } => {
                numeric
                    && max.is_finite()
                    && min.is_none_or(|m| m.is_finite() && m <= *max)
                    && step.is_none_or(|s| s.is_finite() && s > 0.)
            }
            Widget::Step(step) => numeric && step.is_finite() && *step > 0.,
        };
        if !valid {
            return Err(format!("Invalid control annotation for {}", p.name));
        }
        if !allowed(p, &p.default) {
            return Err(format!("Default outside allowed values for {}", p.name));
        }
    }
    Ok(parameters)
}

fn valid_type(default: &Literal, value: &Literal) -> bool {
    match (default, value) {
        (Literal::Number(_), Literal::Number(x)) => x.is_finite(),
        (Literal::String(_), Literal::String(_)) | (Literal::Bool(_), Literal::Bool(_)) => true,
        (Literal::Vector(a), Literal::Vector(b)) => {
            a.len() == b.len() && b.iter().all(|x| x.is_finite())
        }
        _ => false,
    }
}

fn on_step(value: f64, origin: f64, step: f64) -> bool {
    let n = (value - origin) / step;
    (n - n.round()).abs() <= 1e-8
}

fn valid_number(widget: &Widget, value: f64) -> bool {
    match widget {
        Widget::Range { min, max, step } => {
            min.is_none_or(|m| value >= m)
                && value <= *max
                && step.is_none_or(|s| on_step(value, min.unwrap_or_default(), s))
        }
        Widget::Step(step) => on_step(value, 0., *step),
        _ => true,
    }
}

fn allowed(p: &Parameter, value: &Literal) -> bool {
    match (&p.widget, value) {
        (Widget::Options(items), _) => items.iter().any(|(item, _)| item == value),
        (Widget::MaxLength(limit), Literal::String(s)) => s.chars().count() <= *limit,
        (w, Literal::Number(n)) => valid_number(w, *n),
        (w, Literal::Vector(v)) => v.iter().all(|x| valid_number(w, *x)),
        _ => true,
    }
}

pub fn validate(parameters: &[Parameter], values: &Overrides) -> Result<(), String> {
    for (name, value) in values {
        let p = parameters
            .iter()
            .find(|p| &p.name == name)
            .ok_or_else(|| format!("Unknown parameter {name}"))?;
        if !valid_type(&p.default, value) {
            return Err(format!("Invalid type, vector length or number for {name}"));
        }
        if !allowed(p, value) {
            return Err(format!(
                "Value outside the allowed choices, length, range or step for {name}"
            ));
        }
    }
    Ok(())
}

/// Only validated literal data crosses the engine's expression boundary.
pub fn literal(value: &Literal) -> String {
    match value {
        Literal::Number(n) => n.to_string(),
        Literal::Bool(b) => b.to_string(),
        Literal::String(s) => syntax::quote(s),
        Literal::Vector(v) => format!(
            "[{}]",
            v.iter().map(f64::to_string).collect::<Vec<_>>().join(",")
        ),
    }
}

pub fn typed(value: &Literal) -> Value {
    match value {
        Literal::Number(n) => json!(n),
        Literal::Bool(b) => json!(b),
        Literal::String(s) => json!(s),
        Literal::Vector(v) => json!(v),
    }
}

pub fn decode(value: Value) -> Result<Literal, String> {
    let literal = match value {
        Value::Number(n) => n.as_f64().map(Literal::Number),
        Value::Bool(b) => Some(Literal::Bool(b)),
        Value::String(s) => Some(Literal::String(s)),
        Value::Array(v) => v
            .iter()
            .map(Value::as_f64)
            .collect::<Option<_>>()
            .map(Literal::Vector),
        _ => None,
    };
    literal.ok_or_else(|| "Expected a literal number, string, boolean or numeric vector".into())
}

// Arrays keep the schema hash stable when the host enables serde_json/preserve_order.
pub fn schema(parameters: &[Parameter]) -> Vec<Value> {
    parameters
        .iter()
        .map(|p| {
            let widget = match &p.widget {
                Widget::Plain => json!("plain"),
                Widget::Step(step) => json!(["step", step]),
                Widget::MaxLength(n) => json!(["maxLength", n]),
                Widget::Options(items) => {
                    let choices: Vec<_> =
                        items.iter().map(|(v, label)| (typed(v), label)).collect();
                    json!(["options", choices])
                }
                Widget::Range { min, max, step } => json!(["range", min, max, step]),
            };
            json!([p.name, p.group, p.description, typed(&p.default), widget])
        })
        .collect()
}
