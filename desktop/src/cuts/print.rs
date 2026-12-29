use super::{Design, engine};
use crate::project::Project;
use std::fmt::Write;

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn diagram(html: &mut String, j: &super::Job, layout: &engine::Layout) {
    let r = &j.stock[layout.stock];
    let linear = j.linear();
    let width = r.length;
    let height = if linear { width * 0.07 } else { r.width };
    let sy = if linear { height } else { 1. };
    let font = (width / 55.).max(height / 25.);
    // Project the engine's lower-left coordinates into the SVG's upper-left frame.
    let blank = layout.initial;
    write!(html,r##"<svg viewBox="0 0 {width} {height}" xmlns="http://www.w3.org/2000/svg" role="img" aria-label="Stock layout"><rect width="100%" height="100%" fill="#788386"/><rect x="{}" y="{}" width="{}" height="{}" fill="white" stroke="black" vector-effect="non-scaling-stroke"/>"##,blank.x,height-(blank.y+blank.h)*sy,blank.w,blank.h*sy).unwrap();
    let mut labels = Vec::new();
    for (b, label, fill) in layout
        .placements
        .iter()
        .map(|p| (p.rect, format!("#{}", p.part + 1), "#d5eee8"))
        .chain(
            layout
                .free
                .iter()
                .enumerate()
                .map(|(i, b)| (*b, format!("O{}", i + 1), "#edf0f1")),
        )
    {
        let h = b.h * sy;
        let y = height - b.y * sy - h;
        write!(html,r##"<rect x="{}" y="{y}" width="{}" height="{h}" fill="{fill}" stroke="#16453e" vector-effect="non-scaling-stroke"><title>{label}</title></rect>"##,b.x,b.w).unwrap();
        if h > font * 1.3 && b.w > font * (label.len() as f64 * 0.7 + 0.6) {
            let center = (b.x + b.w / 2., y + h / 2.);
            labels.push(center);
            write!(
                html,
                r#"<text x="{}" y="{}" text-anchor="middle" font-size="{font}">{label}</text>"#,
                center.0,
                center.1 + font * 0.33
            )
            .unwrap();
        }
    }
    for (i, c) in layout.cuts.iter().enumerate() {
        let (x1, y1, x2, y2) = if c.x_axis {
            (c.at, height - c.from * sy, c.at, height - c.to * sy)
        } else {
            (c.from, height - c.at * sy, c.to, height - c.at * sy)
        };
        write!(html,r##"<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="#953e10" stroke-dasharray="4 2" vector-effect="non-scaling-stroke"/>"##).unwrap();
        let (x, y) = ((x1 + x2) / 2., (y1 + y2) / 2.);
        let radius = font * (0.44 + 0.29 * (i + 1).to_string().len() as f64);
        if x.min(width - x).min(y).min(height - y) < radius
            || (x2 - x1).abs() + (y2 - y1).abs() < radius * 2.
            || labels.iter().any(|&(a, b)| {
                (a - x).abs() < radius + font * 1.9 && (b - y).abs() < radius + font * 1.4
            })
        {
            continue;
        }
        labels.push((x, y));
        write!(html,r##"<circle cx="{x}" cy="{y}" r="{radius}" fill="white" stroke="#953e10" vector-effect="non-scaling-stroke"/><text x="{x}" y="{}" fill="#803309" text-anchor="middle" font-size="{font}">{}</text>"##,y+font*0.33,i+1).unwrap();
    }
    html.push_str("</svg>");
}

pub(super) fn report(current: &Design, project: &Project) -> Result<String, String> {
    let mut html = String::from(
        r#"<!doctype html><html lang="en"><meta charset="utf-8">
<title>Maker Workbox cut list</title>
<style>
body{max-width:52rem;margin:2em auto;font:10pt/1.35 system-ui;color:#172e37;overflow-wrap:anywhere}
h1,h2,h3{break-after:avoid;margin:.7em 0 .3em} h2{border-bottom:2px solid #19715e}
table{width:100%;border-collapse:collapse;margin:1em 0}
th,td{text-align:left;padding:.25em .5em;border-bottom:1px solid #bbc7cc;font-variant-numeric:tabular-nums}
thead{display:table-header-group}tr,svg,header{break-inside:avoid}header{break-after:avoid}p{margin:.3em 0}th{border-top:1px solid #516269}td:first-child{white-space:nowrap}strong{color:#963e12}svg{display:block;width:100%;max-height:75mm;margin:1em 0}
@page{margin:12mm}@media print{body{margin:0;font-size:9pt}table{margin:.5em 0}section+section,article+article{break-before:page}button{display:none}}
</style><body><button onclick="window.print()">Print or save as PDF</button><h1>Maker Workbox cut list</h1>"#,
    );
    // A preview of a missing mode is not part of a saved project.
    let plans = project.cuts.as_ref().unwrap_or(current);
    for linear in [true, false] {
        let Some(d) = std::iter::once(plans)
            .chain(&project.other_cuts)
            .find(|d| d.job.linear() == linear)
        else {
            continue;
        };
        let j = &d.job;
        let choices = engine::optimize(j);
        let plan = choices.get(d.choice).ok_or("Invalid cutting layout.")?;
        if let Some(error) = &plan.conflict {
            return Err(error.clone());
        }
        let kind = if linear { "Linear" } else { "Sheets" };
        let stock = if linear { "Bar" } else { "Sheet" };
        let dim = |n| j.dim(n);
        write!(html, "<section><h2>{kind} · {}</h2>Layout {} · {} parts · {} cuts · {} unplaced · {:.1}% used",
            escape(&j.name), d.choice+1, plan.count(), plan.cuts(), plan.unplaced.len(), plan.utilization()).unwrap();
        let unit = j.unit();
        let pos_label = if linear { "X" } else { "X, Y" };
        if !plan.layouts.is_empty() {
            write!(html,"<h3>Stock to pull</h3><table><thead><tr><th>Qty</th><th>Stock</th><th>Material</th><th>Length × width × thickness ({unit})</th></tr></thead><tbody>").unwrap();
            let mut counts = std::collections::BTreeMap::new();
            for l in &plan.layouts {
                *counts.entry(l.stock).or_insert(0) += 1;
            }
            for (i, count) in counts {
                let r = &j.stock[i];
                write!(
                    html,
                    "<tr><td>{count}</td><td>{}</td><td>{}</td><td>{} × {} × {}</td></tr>",
                    escape(&r.label),
                    escape(&r.material),
                    dim(r.length),
                    dim(r.width),
                    dim(r.thickness)
                )
                .unwrap();
            }
            html.push_str("</tbody></table>");
        }
        if !plan.unplaced.is_empty() {
            let mut missed = std::collections::BTreeMap::new();
            for &i in &plan.unplaced {
                *missed.entry(i).or_insert(0) += 1;
            }
            html.push_str("<p><strong>Unplaced parts</strong></p><ul>");
            for (i, n) in missed {
                let r = &j.parts[i];
                write!(
                    html,
                    "<li>{n} × #{} {} · {} · {} × {} × {} {}</li>",
                    i + 1,
                    escape(&r.label),
                    escape(&r.material),
                    dim(r.length),
                    dim(r.width),
                    dim(r.thickness),
                    j.unit()
                )
                .unwrap();
            }
            html.push_str("</ul>");
        }
        for (index, l) in plan.layouts.iter().enumerate() {
            let r = &j.stock[l.stock];
            write!(html,"<article><header><h3>{kind} · {stock} {} of {} · {}</h3>{} · {} × {} × {} {} · Trim {} · Kerf {}<p>Trim first. Measure from the original lower left in {}. Kerf extends right or up.</p>",
                index+1,plan.layouts.len(),escape(&r.label),escape(&r.material),dim(r.length),dim(r.width),dim(r.thickness),j.unit(),dim(j.settings.trim),dim(j.settings.kerf),j.unit()).unwrap();
            diagram(&mut html, j, l);
            html.push_str("<p># Part · O Offcut · Circled numbers show cut order · Shaded edges show trim</p></header>");
            write!(html,"<table><thead><tr><th>Part</th><th>Label</th><th>Length × width ({unit})</th><th>{pos_label} ({unit})</th></tr></thead><tbody>").unwrap();
            for p in &l.placements {
                let part = &j.parts[p.part];
                let pos = if linear {
                    dim(p.rect.x)
                } else {
                    format!("{}, {}", dim(p.rect.x), dim(p.rect.y))
                };
                write!(
                    html,
                    "<tr><td>#{} · copy {}</td><td>{}</td><td>{} × {}{}</td><td>{pos}</td></tr>",
                    p.part + 1,
                    p.copy,
                    escape(&part.label),
                    dim(part.length),
                    dim(part.width),
                    if p.rotated { " (rotated)" } else { "" }
                )
                .unwrap();
            }
            html.push_str("</tbody></table>");
            if l.cuts.is_empty() {
                html.push_str("<p>Exact fit after trim. No further cuts needed.</p>");
            } else {
                write!(html,"<table><thead><tr><th>Cut</th><th>Position ({unit})</th><th>Span ({unit})</th><th>From blank edge ({unit})</th></tr></thead><tbody>").unwrap();
                for (i, c) in l.cuts.iter().enumerate() {
                    let span = if linear {
                        "—".into()
                    } else {
                        format!("{} – {}", dim(c.from), dim(c.to))
                    };
                    write!(
                        html,
                        "<tr><td>{}</td><td>{} = {}</td><td>{span}</td><td>{}</td></tr>",
                        i + 1,
                        if c.x_axis { "X" } else { "Y" },
                        dim(c.at),
                        dim(c.offset)
                    )
                    .unwrap();
                }
                html.push_str("</tbody></table>");
            }
            if !l.free.is_empty() {
                write!(html,"<table><thead><tr><th>Offcut</th><th>Length × width ({unit})</th><th>{pos_label} ({unit})</th><th>Reusable</th></tr></thead><tbody>").unwrap();
                for (i, b) in l.free.iter().enumerate() {
                    let pos = if linear {
                        dim(b.x)
                    } else {
                        format!("{}, {}", dim(b.x), dim(b.y))
                    };
                    write!(
                        html,
                        "<tr><td>O{}</td><td>{} × {}</td><td>{pos}</td><td>{}</td></tr>",
                        i + 1,
                        dim(b.w),
                        dim(if linear { r.width } else { b.h }),
                        if l.usable(j, *b) { "Yes" } else { "No" }
                    )
                    .unwrap();
                }
                html.push_str("</tbody></table>");
            }
            html.push_str("</article>");
        }
        html.push_str("</section>");
    }
    html.push_str("</body></html>");
    Ok(html)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cuts::Job,
        project::{self, History},
    };

    #[test]
    fn print_matches_part_ids_and_stock_consumption() {
        let mut job = Job::frame();
        job.parts[0].quantity = 1;
        job.parts[1].quantity = 2;
        job.stock[0].label = "Bar & stock".into();
        let d = Design { job, choice: 0 };
        let html = report(&d, &Project::default()).unwrap();
        assert_eq!(html.matches(">#2</text>").count(), 2);
        assert_eq!(html.matches("<td>#2 · copy ").count(), 2);
        assert!(html.contains("<td>1</td><td>Bar &amp; stock</td>"));
        assert!(html.contains("From blank edge (mm)"));
        assert!(html.contains("<circle "));
        assert!(html.contains("<td>O1</td>"));
        assert!(html.contains(" × 20</td>"));
        assert!(html.contains("<td>Yes</td>"));
    }

    #[test]
    fn both_modes_round_trip_with_selected_layouts_and_print_together() {
        let mut history = History::default();
        let mut panel = Design {
            job: Job::cabinet(),
            choice: 1,
        };
        panel.job.name = "A & B <script>".into();
        let mut linear = Design {
            job: Job::frame(),
            choice: 0,
        };
        linear.job.units = super::super::Units::In;
        history.set_cuts(panel.clone()).unwrap();
        let one = report(&linear, history.project()).unwrap();
        assert!(!one.contains("<h2>Linear"));
        history.set_cuts(linear.clone()).unwrap();
        history.undo();
        assert!(history.project().other_cuts.is_none());
        history.redo();
        panel.job.settings.trim += 0.1;
        history.set_cuts(panel.clone()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("both.mwb");
        project::save(&path, history.project()).unwrap();
        let saved = project::open(&path).unwrap();
        assert_eq!(saved.cuts.as_ref(), Some(&panel));
        assert_eq!(saved.other_cuts.as_ref(), Some(&linear));
        let html = report(&linear, &saved).unwrap();
        assert!(html.contains("<h2>Linear · Workshop frame"));
        assert_eq!(html.matches("<h3>Stock to pull</h3>").count(), 2);
        assert!(html.contains("Length × width (in)") && html.contains("Length × width (mm)"));
        assert!(html.contains("<h2>Sheets · A &amp; B &lt;script&gt;</h2>Layout 2"));
        assert!(html.contains("in · Trim") && html.contains("mm · Trim"));
        assert_eq!(
            html.matches("<svg ").count(),
            engine::optimize(&panel.job)[1].layouts.len()
                + engine::optimize(&linear.job)[0].layouts.len()
        );
        assert!(
            project::save(
                &path,
                &Project {
                    other_cuts: Some(panel),
                    ..saved
                }
            )
            .is_err()
        );
    }
}
