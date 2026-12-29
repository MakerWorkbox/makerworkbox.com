use super::*;
use crate::project::Project;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Mode {
    #[default]
    Model,
    Layout,
    Split,
}

pub(super) struct Split(f32);

impl Default for Split {
    fn default() -> Self {
        Self(0.5)
    }
}

pub(super) fn pane(ui: &mut Ui, id: &str, rect: Rect) -> Ui {
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
    child.shrink_clip_rect(rect);
    child
}

impl Split {
    pub(super) fn panes(&mut self, ui: &mut Ui, mode: Mode) -> (Option<Rect>, Option<Rect>) {
        let area = ui.available_rect_before_wrap();
        if mode == Mode::Layout {
            return (Some(area), None);
        }
        if mode == Mode::Model {
            return (None, Some(area));
        }
        let horizontal = area.width() > area.height() * 1.15;
        let span = if horizontal {
            area.width()
        } else {
            area.height()
        };
        let gap = 10_f32.min(span.max(0.) * 0.08);
        let space = (span - gap).max(1.);
        let divide = |ratio: f32| {
            let mut first = area;
            let mut second = area;
            let mut bar = area;
            if horizontal {
                first.max.x = area.left() + space * ratio;
                second.min.x = first.right() + gap;
                bar.min.x = first.right();
                bar.max.x = second.left();
            } else {
                first.max.y = area.top() + space * ratio;
                second.min.y = first.bottom() + gap;
                bar.min.y = first.bottom();
                bar.max.y = second.top();
            }
            (first, bar, second)
        };
        let id = ui.scope_id().with("layout-divider");
        let divider = ui
            .interact(divide(self.0).1, id, Sense::click_and_drag())
            .on_hover_cursor(if horizontal {
                egui::CursorIcon::ResizeHorizontal
            } else {
                egui::CursorIcon::ResizeVertical
            })
            .on_hover_text("Drag to resize. Double-click to reset.");
        if divider.double_clicked() {
            self.0 = 0.5;
        } else if divider.dragged() {
            let delta = divider.drag_delta();
            let change = if horizontal { delta.x } else { delta.y };
            self.0 = (self.0 + change / space).clamp(0.25, 0.75);
        }
        let (first, bar, second) = divide(self.0);
        let color = if divider.hovered() || divider.dragged() {
            accent(ui)
        } else {
            ui.visuals().weak_text_color()
        };
        let len = if horizontal {
            vec2(0., 18.)
        } else {
            vec2(18., 0.)
        };
        ui.painter().line_segment(
            [bar.center() - len, bar.center() + len],
            Stroke::new(3., color),
        );
        (Some(first), Some(second))
    }
}

impl Planner {
    fn request(&self, project: &Project) -> Result<Request, String> {
        let plan = self.plan(project);
        if self.interior {
            let case = project
                .rugged
                .as_ref()
                .ok_or("Open the linked case first.")?;
            case.check_plan(plan)?;
            Ok(Request::Case(
                case.clone(),
                crate::cases::Part::Open,
                120,
                true,
                Some(Box::new(plan.clone())),
            ))
        } else {
            Ok(Request::Layout(plan.clone()))
        }
    }

    pub(super) fn refresh(&mut self, ui: &Ui, frame: &eframe::Frame, project: &Project, rev: u64) {
        // Only committed history snapshots receive a revision. A rejected edit
        // must never leave a draft mesh tagged with the committed revision.
        if self.requested != Some(rev) {
            self.requested = Some(rev);
            let request = self.request(project);
            let worker = self
                .worker
                .get_or_insert_with(|| Preview::new(ui.ctx().clone()));
            worker.cancel(rev);
            self.failure = request.and_then(|req| worker.start(rev, req)).err();
        }
        if let Some((result, _)) = self.worker.as_ref().and_then(|w| w.poll(rev)) {
            self.failure = result
                .and_then(|geometry| {
                    self.view.replace(
                        frame.wgpu_render_state().ok_or("GPU unavailable.")?,
                        geometry,
                    )?;
                    self.displayed = Some(rev);
                    Ok(())
                })
                .err();
        }
    }

    fn cell(plan: &Layout, [x, y, _]: [f64; 3]) -> Option<(Region, u8, u8)> {
        let [w, d] = plan.area();
        plan.regions().into_iter().find_map(|r| {
            let [col, row] = r.pick([x + w / 2., d / 2. - y])?;
            Some((r, col, row))
        })
    }
    pub(super) fn pick_cell(&mut self, plan: &mut Layout, point: [f64; 3]) -> Result<(), String> {
        if let Some((r, x, y)) = Self::cell(plan, point) {
            self.choose(plan, r.section, x, y)?;
        }
        Ok(())
    }
    pub(crate) fn test_position(&self, p: &Project) -> Option<egui::Pos2> {
        let plan = self.plan(p);
        let [w, d] = plan.area();
        self.view.project_point([105. - w / 2., d / 2. - 105., 0.])
    }
    pub(crate) fn resized_fixture(&self, p: &Project) -> bool {
        self.plan(p)
            .tiles
            .first()
            .is_some_and(|t| t.span() == [4, 2])
    }
    pub(crate) fn test_selected(&self, p: &Project) -> bool {
        self.selected
            .and_then(|i| self.plan(p).tiles.get(i))
            .is_some_and(|t| (t.x, t.y) == (2, 2))
    }
    pub(super) fn highlight(&self, ui: &Ui, project: &Project) {
        let plan = self.plan(project);
        let [w, d] = plan.area();
        let z = if self.interior {
            project.rugged.as_ref().map_or(0., |c| c.bin_origin_z())
        } else {
            0.
        };
        let draw = |[x, y, a, b]: [f64; 4], height: f64, c: Color32| {
            let points = [[x, y], [x + a, y], [x + a, y + b], [x, y + b]]
                .into_iter()
                .map(|[u, v]| {
                    self.view
                        .project_point([u - w / 2., d / 2. - v, height + z])
                })
                .collect::<Option<Vec<_>>>();
            if let Some(points) = points {
                ui.painter().add(egui::Shape::convex_polygon(
                    points,
                    c.gamma_multiply(0.14),
                    Stroke::new(2., c),
                ));
            }
        };
        let tile = |r: Region, t: &Tile, c| {
            if let (Some(mask), Some(h)) = (t.bin.shape, t.bin.hf) {
                for cell in crate::hf::shape::cells(h.case, mask) {
                    draw(cell.rect, h.height, c);
                }
                return;
            }
            draw(
                r.rect(t),
                t.bin
                    .hf
                    .map_or(f64::from(t.bin.height) * 7. + 3.74, |hf| hf.height),
                c,
            )
        };
        if let (Some(mask), Some(case)) = (self.footprint, plan.case) {
            for cell in crate::hf::shape::cells(case, mask) {
                draw(
                    cell.rect,
                    case.preset().height,
                    Color32::from_rgb(117, 255, 202),
                );
            }
            return;
        }
        if let Some(t) = self.selected.and_then(|i| plan.tiles.get(i))
            && let Some(r) = plan.regions().into_iter().find(|r| r.section == t.section)
        {
            tile(r, t, Color32::from_rgb(117, 255, 202));
        }
        if self.resize.is_some() {
            return;
        }
        if let Some(hit) = self.view.hovered_surface()
            && let Some((r, x, y)) = Self::cell(plan, hit.point)
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if !self.moving
                && let Some(t) = plan.tiles.iter().find(|t| t.covers(r.section, x, y))
            {
                tile(r, t, Color32::WHITE);
            } else {
                let Some([x, y]) = self.snap(plan, r.section, x, y) else {
                    return;
                };
                let [w, d] = self
                    .selected
                    .filter(|_| self.moving)
                    .and_then(|i| plan.tiles.get(i))
                    .map_or(self.steps(plan, r.section), |t| {
                        r.section.orient(t.bin.half_units())
                    });
                let [a, b] = r.pitch.map(|n| n / 2.);
                draw(
                    [
                        r.origin[0] + a * (f64::from(x) - 1.),
                        r.origin[1] + b * (f64::from(y) - 1.),
                        a * f64::from(w),
                        b * f64::from(d),
                    ],
                    0.,
                    Color32::WHITE,
                );
            }
        }
    }
    pub(super) fn steps(&self, p: &Layout, section: Section) -> [u8; 2] {
        if !self.half_snap || p.case.is_some_and(|case| !case.offers_half_depth()) {
            [2, 2]
        } else if p.case.is_some() {
            section.orient([2, 1])
        } else {
            [1, 1]
        }
    }
    pub(super) fn snap(&self, p: &Layout, section: Section, x: u8, y: u8) -> Option<[u8; 2]> {
        let steps = self.steps(p, section);
        if steps == [1, 1] {
            return Some([x, y]);
        }
        if x == 0 || y == 0 {
            return None;
        }
        let [x, y] = [0, 1].map(|i| 1 + (([x, y][i] - 1) / steps[i]) * steps[i]);
        if p.case.is_none() {
            let [w, d] = p.grid();
            if x > 2 * w || y > 2 * d {
                return None;
            }
        }
        Some([x, y])
    }
    pub(super) fn draw_tile(p: &Layout, section: Section, start: [u8; 2], span: [u8; 2]) -> Tile {
        let [w, d] = section.orient(span);
        let mut bin = p.new_bin(w.div_ceil(2), d.div_ceil(2));
        bin.set_half_units([w, d]);
        let mut tile = Tile {
            section,
            ..Tile::new(0, 0, bin)
        };
        tile.set_start(start);
        tile
    }
    pub(super) fn choose(
        &mut self,
        p: &mut Layout,
        section: Section,
        x: u8,
        y: u8,
    ) -> Result<(), String> {
        if let Some(mask) = &mut self.footprint
            && p.case.is_some()
        {
            if x == 0 || y == 0 {
                return Ok(());
            }
            let cell = crate::hf::shape::bit(section, (x - 1) / 2, (y - 1) / 2);
            if p.blocked(self.selected.filter(|_| self.bin_panel)) & cell != 0 {
                return Err("A bin already occupies this cell.".into());
            }
            *mask ^= cell;
            return Ok(());
        }
        if self.moving {
            let mut trial = p.clone();
            let t = self
                .selected
                .and_then(|i| trial.tiles.get_mut(i))
                .ok_or("Select a bin to move.")?;
            t.section = section;
            let Some(start) = self.snap(p, section, x, y) else {
                return Ok(());
            };
            t.set_start(start);
            trial.validate()?;
            *p = trial;
            self.moving = false;
        } else if let Some(i) = p.tiles.iter().position(|t| t.covers(section, x, y)) {
            self.selected = Some(i);
        } else {
            let mut trial = p.clone();
            let Some(start) = self.snap(p, section, x, y) else {
                return Ok(());
            };
            trial
                .tiles
                .push(Self::draw_tile(p, section, start, self.steps(p, section)));
            trial.validate()?;
            self.selected = Some(p.tiles.len());
            *p = trial;
        }
        self.reveal_editor = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_follows_the_long_axis() {
        for (w, h) in [(900., 450.), (450., 900.)] {
            let mut harness = egui_kittest::Harness::builder()
                .with_size(vec2(w, h))
                .build_ui(|ui| {
                    let (Some(a), Some(b)) = Split::default().panes(ui, Mode::Split) else {
                        panic!()
                    };
                    assert_eq!(a.size(), b.size());
                    assert!(!a.intersects(b));
                    assert_eq!(a.right() < b.left(), w > h);
                });
            harness.run();
        }
    }

    #[test]
    fn pick_respects_half_edges_and_move_rejects_overlap() {
        let mut p = Layout {
            width: 147.,
            depth: 105.,
            half_edges: [true, false, false, true],
            ..Default::default()
        };
        let mut planner = Planner::default();
        planner.pick_cell(&mut p, [-70., 50., 0.]).unwrap();
        assert!(p.tiles.is_empty());
        planner.pick_cell(&mut p, [-30., 10., 0.]).unwrap();
        planner.pick_cell(&mut p, [10., 10., 0.]).unwrap();
        assert_eq!(p.tiles.len(), 2);
        planner.pick_cell(&mut p, [-30., 10., 0.]).unwrap();
        assert_eq!(planner.selected, Some(0));
        planner.moving = true;
        let old = p.clone();
        assert!(planner.pick_cell(&mut p, [10., 10., 0.]).is_err());
        assert_eq!(p, old);
        planner.pick_cell(&mut p, [55., -30., 0.]).unwrap();
        assert_eq!((p.tiles[0].x, p.tiles[0].y), (2, 1));
        assert!(!planner.moving);
    }

    #[test]
    fn half_snap_hits_each_edge_and_rejects_occupied_destination() {
        let mut p = Layout {
            width: 84.,
            depth: 84.,
            half_edges: [true; 4],
            ..Default::default()
        };
        let mut planner = Planner {
            half_snap: true,
            ..Default::default()
        };
        for point in [
            [-32., 32., 0.],
            [32., 32., 0.],
            [-32., -32., 0.],
            [32., -32., 0.],
        ] {
            planner.pick_cell(&mut p, point).unwrap();
        }
        assert_eq!(p.tiles.len(), 4);
        assert_eq!(p.regions()[0].rect(&p.tiles[0]), [0., 0., 21., 21.]);
        assert_eq!(p.regions()[0].rect(&p.tiles[3]), [63., 63., 21., 21.]);
        let before = p.clone();
        planner.moving = true;
        assert!(planner.pick_cell(&mut p, [-32., 32., 0.]).is_err());
        assert_eq!(before, p);
        planner.pick_cell(&mut p, [10., -10., 0.]).unwrap();
        assert_eq!(p.regions()[0].rect(&p.tiles[3]), [42., 42., 21., 21.]);
        planner.half_snap = false;
        planner.pick_cell(&mut p, [-32., 32., 0.]).unwrap();
        assert_eq!(planner.selected, Some(0));
        p.half_edges[3] = false;
        assert!(p.validate().is_err());
    }

    #[test]
    fn pick_handle_sections_but_ignore_handle() {
        let mut p = Layout::for_case(Case::Medium);
        let mut planner = Planner::default();
        planner.pick_cell(&mut p, [0., -120., 0.]).unwrap();
        assert!(p.tiles.is_empty());
        planner.pick_cell(&mut p, [-170., -120., 0.]).unwrap();
        assert_eq!(p.tiles[0].section, Section::Left);
        planner.moving = true;
        planner.pick_cell(&mut p, [170., -120., 0.]).unwrap();
        assert_eq!(p.tiles[0].section, Section::Right);
    }

    #[test]
    fn empty_interior_requests_open_case() {
        let d = crate::cases::Design::default();
        let project = Project {
            interior: Some(d.blank_plan()),
            rugged: Some(d),
            ..Default::default()
        };
        let req = Planner::interior().request(&project).unwrap();
        assert!(matches!(
            req,
            Request::Case(_, crate::cases::Part::Open, 120, true, Some(_))
        ));
    }
}
