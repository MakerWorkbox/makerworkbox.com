use super::*;

impl Row {
    pub(super) fn accepts(&self, stock: &Row) -> bool {
        self.stock_id.as_ref().is_none_or(|id| id == &stock.id)
    }
    fn matches_profile(&self, s: &Row, linear: bool) -> bool {
        self.material.trim().to_lowercase() == s.material.trim().to_lowercase()
            && (self.thickness - s.thickness).abs() < engine::EPS
            && (!linear || (self.width - s.width).abs() < engine::EPS)
    }
    pub(super) fn link(&mut self, stock: &Row, linear: bool) {
        self.stock_id = Some(stock.id.clone());
        self.material.clone_from(&stock.material);
        self.thickness = stock.thickness;
        if linear {
            self.width = stock.width;
        }
    }
}
impl Job {
    pub(crate) fn has_links(&self) -> bool {
        self.parts.iter().any(|r| r.stock_id.is_some())
    }
    pub(super) fn portable(&self) -> Self {
        let mut next = self.clone();
        for r in &mut next.parts {
            r.stock_id = None;
        }
        next
    }
    pub(super) fn validate_links(&self) -> Result<(), String> {
        if self.stock.iter().any(|s| s.stock_id.is_some()) {
            return Err("Stock cannot reference another stock row.".into());
        }
        for p in &self.parts {
            if let Some(id) = &p.stock_id
                && !self
                    .stock
                    .iter()
                    .any(|s| &s.id == id && p.matches_profile(s, self.linear()))
            {
                return Err(format!("Check the stock assigned to {}.", p.label));
            }
        }
        Ok(())
    }
    // Legacy files describe compatible material, without choosing a specific blank.
    pub(super) fn group(&self, p: &Row) -> Option<usize> {
        if let Some(id) = &p.stock_id {
            return self.stock.iter().position(|s| &s.id == id);
        }
        let mut options = self
            .stock
            .iter()
            .enumerate()
            .filter(|(_, s)| p.matches_profile(s, self.linear()));
        let (i, _) = options.next()?;
        options.next().is_none().then_some(i)
    }
    pub(super) fn groups(&self) -> Vec<Vec<usize>> {
        let mut groups = vec![Vec::new(); self.stock.len() + 1];
        for (i, p) in self.parts.iter().enumerate() {
            groups[self.group(p).unwrap_or(self.stock.len())].push(i);
        }
        groups
    }
    pub(super) fn assign(&mut self, i: usize, stock: usize) {
        let linear = self.linear();
        self.parts[i].link(&self.stock[stock], linear);
    }
    pub(super) fn stock_name(&self, index: usize) -> String {
        let s = &self.stock[index];
        let label = &s.material;
        let profile = if self.linear() {
            format!("{} × {}", self.dim(s.width), self.dim(s.thickness))
        } else {
            self.dim(s.thickness)
        };
        format!("{} · {label} · {profile} {}", index + 1, self.unit())
    }
    pub(super) fn add_part(&mut self, stock: usize) -> usize {
        let mut i = self.parts.len() + 1;
        while self.parts.iter().any(|p| p.id == format!("Part-{i}")) {
            i += 1;
        }
        let mut part = self.stock[stock].clone();
        part.id = format!("Part-{i}");
        part.label = format!("Part {i}");
        part.quantity = 1;
        part.length = part.length.min(100.);
        if !self.linear() {
            part.width = part.width.min(100.);
        }
        part.grain = Grain::None;
        part.link(&self.stock[stock], self.linear());
        self.parts.push(part);
        self.parts.len() - 1
    }
}

#[test]
fn assignment_survives_save_undo_and_reopen() {
    use crate::project;
    let mut h = project::History::default();
    let mut design = Design::default();
    h.set_cuts(design.clone()).unwrap();
    design.job.assign(0, 1);
    h.set_cuts(design.clone()).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("linked.mwb");
    project::save(&path, h.project()).unwrap();
    let saved = project::open(&path).unwrap().cuts.unwrap();
    assert_eq!(design, saved);
    h.undo();
    assert!(!h.project().cuts.as_ref().unwrap().job.has_links());
}

#[test]
fn links_survive_identical_stock_and_filter_both_solvers() {
    for mut j in [Job::frame(), Job::cabinet()] {
        j.parts.truncate(1);
        j.stock.truncate(1);
        j.parts[0].quantity = 1;
        let mut other = j.stock[0].clone();
        other.id = "second".into();
        j.stock.push(other);
        assert_eq!(j.group(&j.parts[0]), None);
        j.assign(0, 1);
        let mut j: Job = serde_json::from_slice(&serde_json::to_vec(&j).unwrap()).unwrap();
        j.validate().unwrap();
        assert_eq!(j.group(&j.parts[0]), Some(1));
        for plan in engine::optimize(&j) {
            assert_eq!(plan.count(), 1);
            assert!(plan.layouts.iter().all(|l| l.stock == 1));
        }
        assert!(!j.portable().has_links());
        j.stock.pop();
        assert!(j.validate().is_err());
    }
}
