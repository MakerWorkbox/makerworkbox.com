//! Workspace navigation for the browser. Keep routing independent of the tool frames.
use wasm_bindgen::prelude::*;

struct Tool {
    route: &'static str,
    title: &'static str,
    summary: &'static str,
    model: bool,
}

const fn workspace(route: &'static str, title: &'static str, summary: &'static str) -> Tool {
    Tool {
        route,
        title,
        summary,
        model: false,
    }
}

const fn model(route: &'static str, title: &'static str, summary: &'static str) -> Tool {
    Tool {
        route,
        title,
        summary,
        model: true,
    }
}

const TOOLS: &[Tool] = &[
    workspace(
        "#cad",
        "SCAD Editor",
        "Write code and preview a model in 3D",
    ),
    workspace(
        "#customizer",
        "Customizer",
        "Choose a model and adjust its parameters",
    ),
    workspace("#planner", "Planner", "Arrange bins in a drawer or case"),
    workspace("#labels", "Labels", "Design labels and nameplates"),
    workspace(
        "#kerfpath",
        "Cut optimizer",
        "Plan cuts for panels and linear stock",
    ),
    model(
        "#bins",
        "Gridfinity bins",
        "Dividers, pockets and label sockets",
    ),
    model(
        "#storehouse",
        "HF bins",
        "Harbor Freight Storehouse organizers",
    ),
    model(
        "#gridclick",
        "Baseplates",
        "Size and split a Gridfinity baseplate",
    ),
    model("#cases", "Cases", "Rugged cases with a solid or clear lid"),
    model(
        "#enclosures",
        "SBC cases",
        "Enclosures for single-board computers",
    ),
];

#[wasm_bindgen]
pub fn workspace_title(route: &str) -> String {
    match TOOLS.iter().find(|t| t.route == route) {
        Some(t) if t.model => format!("Customizer  /  {}", t.title),
        Some(t) => t.title.into(),
        None if route == "#about" => "About".into(),
        None => "Home".into(),
    }
}

/// Only catalog strings are rendered as markup. Neither the query nor the hash is interpolated.
#[wasm_bindgen]
pub fn picker(route: &str, query: &str) -> String {
    use std::fmt::Write;
    let query = query.trim().to_lowercase();
    let mut output = String::new();
    for models in [false, true] {
        let mut group = String::new();
        for t in TOOLS.iter().filter(|t| t.model == models) {
            let search = format!("{} {} {}", t.title, t.summary, t.route).to_lowercase();
            if !query.split_whitespace().all(|term| search.contains(term)) {
                continue;
            }
            let selected = if t.route == route {
                " aria-current=\"page\""
            } else {
                ""
            };
            write!(
                group,
                r#"<a href="{}"{}><i></i><span>{}<small>{}</small></span></a>"#,
                t.route, selected, t.title, t.summary
            )
            .unwrap();
        }
        if !group.is_empty() {
            let heading = if models { "Models" } else { "Workspaces" };
            write!(output, "<h3>{heading}</h3>{group}").unwrap();
        }
    }
    if output.is_empty() {
        "<p>No matching workspaces or models.</p>".into()
    } else {
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_and_routes() {
        assert_eq!(workspace_title("#bins"), "Customizer  /  Gridfinity bins");
        assert_eq!(workspace_title("#unknown"), "Home");
        assert_eq!(picker("#cad", "").matches("aria-current").count(), 1);
        assert_eq!(picker("", "RUGGED lid").matches("<a ").count(), 1);
        assert!(!picker("<img>", "<img>").contains("<img>"));
    }
}
