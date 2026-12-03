//! Pure native Planner state: agents, Today's tasks, ISO task_day, and assignment transitions.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannerAgent {
    pub id: String,
    pub name: String,
    pub role: String,
    pub icon: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannerTask {
    pub id: String,
    pub title: String,
    /// Canonical ISO day (YYYY-MM-DD), kept strictly distinct from locale-dependent display.
    pub task_day: String,
    pub assigned_agent_id: Option<String>,
    pub suggested_agent_id: Option<String>,
    pub override_explicit: bool,
    pub completed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannerState {
    pub schema_version: u32,
    pub agents: Vec<PlannerAgent>,
    pub tasks: Vec<PlannerTask>,
    pub next_agent_seq: u32,
    pub next_task_seq: u32,
}

impl Default for PlannerState {
    fn default() -> Self {
        Self {
            schema_version: 1,
            agents: Vec::new(),
            tasks: Vec::new(),
            next_agent_seq: 1,
            next_task_seq: 1,
        }
    }
}

pub fn is_valid_iso_day(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = [0, 1, 2, 3, 5, 6, 8, 9];
    if !digits.iter().all(|&i| b[i].is_ascii_digit()) {
        return false;
    }
    let month: u32 = s[5..7].parse().unwrap_or(0);
    let day: u32 = s[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// Locale-dependent display formatting that never mutates canonical `task_day`.
pub fn format_display_day(iso_day: &str, locale: &str) -> String {
    if !is_valid_iso_day(iso_day) {
        return "Invalid date".to_string();
    }
    let (y, m, d) = (&iso_day[0..4], &iso_day[5..7], &iso_day[8..10]);
    match locale {
        "en-US" => format!("{m}/{d}/{y}"),
        "en-GB" => format!("{d}/{m}/{y}"),
        _ => iso_day.to_string(),
    }
}

pub const BUILT: [&str; 4] = ["Coder", "Chief", "Researcher", "Auditor"];
impl PlannerState {
    pub fn valid_name(&self, name: &str, editing: Option<&str>) -> bool {
        let key = name.trim().to_lowercase();
        !key.is_empty()
            && !BUILT.iter().any(|n| n.to_lowercase() == key)
            && !self
                .agents
                .iter()
                .any(|a| Some(a.id.as_str()) != editing && a.name.to_lowercase() == key)
    }
    pub fn create_agent(&mut self, name: &str, role: &str) -> Result<String, &'static str> {
        let (n, r) = (name.trim(), role.trim());
        if n.is_empty() || r.is_empty() {
            return Err("agent_name_and_role_required");
        }
        if !self.valid_name(n, None) {
            return Err("duplicate_agent_name");
        }
        while self
            .agents
            .iter()
            .any(|a| a.id == format!("agent-{:03}", self.next_agent_seq))
        {
            self.next_agent_seq = self
                .next_agent_seq
                .checked_add(1)
                .ok_or("agent_ids_exhausted")?;
        }
        let id = format!("agent-{:03}", self.next_agent_seq);
        self.next_agent_seq = self
            .next_agent_seq
            .checked_add(1)
            .ok_or("agent_ids_exhausted")?;
        self.agents.push(PlannerAgent {
            id: id.clone(),
            name: n.into(),
            role: r.into(),
            icon: 0,
        });
        Ok(id)
    }

    pub fn edit_agent(&mut self, id: &str, name: &str, role: &str) -> Result<(), &'static str> {
        let (n, r) = (name.trim(), role.trim());
        if n.is_empty() || r.is_empty() {
            return Err("agent_name_and_role_required");
        }
        if !self.valid_name(n, Some(id)) {
            return Err("duplicate_agent_name");
        }
        let a = self
            .agents
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("agent_not_found")?;
        (a.name, a.role) = (n.into(), r.into());
        Ok(())
    }

    pub fn create_task(&mut self, title: &str, task_day: &str) -> Result<String, &'static str> {
        let t = title.trim();
        if t.is_empty() {
            return Err("task_title_required");
        }
        if !is_valid_iso_day(task_day) {
            return Err("invalid_task_day");
        }
        let id = format!("task-{:03}", self.next_task_seq);
        self.next_task_seq += 1;
        self.tasks.push(PlannerTask {
            id: id.clone(),
            title: t.to_string(),
            task_day: task_day.to_string(),
            assigned_agent_id: None,
            suggested_agent_id: None,
            override_explicit: false,
            completed: false,
        });
        Ok(id)
    }

    pub fn edit_task(
        &mut self,
        id: &str,
        new_title: &str,
        new_day: &str,
    ) -> Result<(), &'static str> {
        let t = new_title.trim();
        if t.is_empty() {
            return Err("task_title_required");
        }
        if !is_valid_iso_day(new_day) {
            return Err("invalid_task_day");
        }
        let task = self
            .tasks
            .iter_mut()
            .find(|x| x.id == id)
            .ok_or("task_not_found")?;
        task.title = t.to_string();
        task.task_day = new_day.to_string();
        Ok(())
    }

    /// Deterministic offline suggestion (no model calls, no dispatch).
    pub fn suggest_assignment(&mut self, task_id: &str) -> Result<Option<String>, &'static str> {
        let title_lc = self
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .ok_or("task_not_found")?
            .title
            .to_ascii_lowercase();
        let suggested = self
            .agents
            .iter()
            .find(|a| title_lc.contains(&a.role.to_ascii_lowercase()))
            .or_else(|| self.agents.first())
            .map(|a| a.id.clone());
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id == task_id) {
            task.suggested_agent_id = suggested.clone();
        }
        Ok(suggested)
    }

    pub fn override_assignment(
        &mut self,
        task_id: &str,
        agent_id: &str,
    ) -> Result<(), &'static str> {
        if !self.agents.iter().any(|a| a.id == agent_id) {
            return Err("agent_not_found");
        }
        let task = self
            .tasks
            .iter_mut()
            .find(|t| t.id == task_id)
            .ok_or("task_not_found")?;
        task.assigned_agent_id = Some(agent_id.to_string());
        task.override_explicit = true;
        Ok(())
    }

    pub fn unassign_task(&mut self, task_id: &str) -> Result<(), &'static str> {
        let task = self
            .tasks
            .iter_mut()
            .find(|t| t.id == task_id)
            .ok_or("task_not_found")?;
        task.assigned_agent_id = None;
        task.override_explicit = false;
        Ok(())
    }

    pub fn set_completed(&mut self, task_id: &str, completed: bool) -> Result<(), &'static str> {
        let task = self
            .tasks
            .iter_mut()
            .find(|t| t.id == task_id)
            .ok_or("task_not_found")?;
        task.completed = completed;
        Ok(())
    }

    pub fn assignment_snapshot(&self) -> Vec<(String, Option<String>)> {
        self.tasks
            .iter()
            .map(|t| (t.id.clone(), t.assigned_agent_id.clone()))
            .collect()
    }

    /// Exact per-task assignment check; detects wrong same-count assignments.
    pub fn verify_assignments_exact(&self, expected: &[(String, Option<String>)]) -> bool {
        self.assignment_snapshot() == expected
    }
}
