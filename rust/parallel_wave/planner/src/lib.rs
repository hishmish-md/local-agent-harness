//! Deterministic planner, roadmap, and rollup state machine.
//!
//! Mirrors the deterministic invariants of `apps/crew_workspace/planner.js` and
//! `apps/crew_workspace/roadmap.js` in pure `std` Rust:
//! - Ordered step dependencies with cycle and missing-reference rejection.
//! - Explicit stop-blocks-subsequent-step invariant (both plan-level and step-level).
//! - No invented completion from partial progress.
//! - Deterministic status rollups and coverage metrics.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

/// Built-in crew agents matching `apps/crew_workspace/planner.js`.
pub const BUILT_IN_AGENTS: [&str; 4] = ["Coder", "Chief", "Researcher", "Auditor"];

/// Read-only status label matching `apps/crew_workspace/roadmap.js`.
pub const ROADMAP_IN_PROGRESS_LABEL: &str = "(in progress)";

/// Complete status label for fully satisfied roadmap destinations.
pub const ROADMAP_COMPLETE_LABEL: &str = "(complete)";

/// Suggests a default owner for a task/step title using the keyword rules
/// from `apps/crew_workspace/planner.js`.
pub fn suggest_owner(title: &str) -> &'static str {
    let lower = title.to_ascii_lowercase();
    if contains_any(&lower, &["audit", "review", "verify", "check"]) {
        "Auditor"
    } else if contains_any(&lower, &["research", "source", "investigate"]) {
        "Researcher"
    } else if contains_any(&lower, &["build", "code", "fix", "implement"]) {
        "Coder"
    } else if contains_any(&lower, &["plan", "schedule", "organize"]) {
        "Chief"
    } else {
        "Unassigned"
    }
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

/// A custom agent profile in the crew roster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentProfile {
    pub name: String,
    pub role: String,
    pub icon_index: usize,
}

/// Errors returned by [`AgentRoster`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RosterError {
    EmptyName,
    EmptyRole,
    DuplicateName(String),
}

impl fmt::Display for RosterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => write!(f, "agent name must not be empty"),
            Self::EmptyRole => write!(f, "agent role must not be empty"),
            Self::DuplicateName(name) => write!(f, "agent name '{name}' already exists"),
        }
    }
}

impl std::error::Error for RosterError {}

/// Crew agent roster preserving built-in agents and validated custom agents.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentRoster {
    custom_agents: Vec<AgentProfile>,
}

impl AgentRoster {
    /// Creates an empty custom roster (built-in agents are always present).
    pub fn new() -> Self {
        Self {
            custom_agents: Vec::new(),
        }
    }

    /// Returns all available agent names in deterministic order:
    /// built-in agents followed by custom agents in insertion order.
    pub fn list_names(&self) -> Vec<String> {
        let mut names: Vec<String> = BUILT_IN_AGENTS.iter().map(|s| (*s).to_string()).collect();
        for agent in &self.custom_agents {
            names.push(agent.name.clone());
        }
        names
    }

    /// Adds a custom agent, enforcing non-empty name/role and case-insensitive uniqueness.
    pub fn add_agent(
        &mut self,
        name: &str,
        role: &str,
        icon_index: usize,
    ) -> Result<AgentProfile, RosterError> {
        let trimmed_name = name.trim();
        let trimmed_role = role.trim();
        if trimmed_name.is_empty() {
            return Err(RosterError::EmptyName);
        }
        if trimmed_role.is_empty() {
            return Err(RosterError::EmptyRole);
        }

        let lower = trimmed_name.to_ascii_lowercase();
        let exists = self
            .list_names()
            .iter()
            .any(|existing| existing.to_ascii_lowercase() == lower);
        if exists {
            return Err(RosterError::DuplicateName(trimmed_name.to_string()));
        }

        let profile = AgentProfile {
            name: trimmed_name.to_string(),
            role: trimmed_role.to_string(),
            icon_index,
        };
        self.custom_agents.push(profile.clone());
        Ok(profile)
    }
}

/// Lifecycle state of a single [`PlanStep`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StepStatus {
    Pending,
    InProgress,
    Completed,
    Stopped,
    Failed,
}

impl StepStatus {
    /// Returns `true` only when the step has finished successfully.
    pub fn is_completed(self) -> bool {
        matches!(self, Self::Completed)
    }

    /// Returns `true` when the step is in a terminal state.
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Stopped | Self::Failed)
    }
}

/// A single step within a [`Plan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStep {
    pub id: String,
    pub title: String,
    pub owner: String,
    pub depends_on: Vec<String>,
    pub status: StepStatus,
    pub stop_reason: Option<String>,
    pub failure_reason: Option<String>,
}

impl PlanStep {
    /// Constructs a new `Pending` step with an auto-suggested owner when `owner` is `None`.
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        owner: Option<&str>,
        depends_on: Vec<String>,
    ) -> Self {
        let title_str = title.into();
        let resolved_owner = owner
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| suggest_owner(&title_str).to_string());

        Self {
            id: id.into(),
            title: title_str,
            owner: resolved_owner,
            depends_on,
            status: StepStatus::Pending,
            stop_reason: None,
            failure_reason: None,
        }
    }
}

/// Errors produced during [`Plan`] construction or state transitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    EmptyStepId,
    EmptyTitle(String),
    DuplicateStepId(String),
    UnknownDependency {
        step_id: String,
        dependency_id: String,
    },
    SelfDependency(String),
    DependencyCycle(Vec<String>),
    UnknownStep(String),
    PlanStopped {
        reason: String,
    },
    BlockedByStoppedDependency {
        step_id: String,
        stopped_dependencies: Vec<String>,
    },
    BlockedByFailedDependency {
        step_id: String,
        failed_dependencies: Vec<String>,
    },
    OutOfOrderDispatch {
        step_id: String,
        unmet_dependencies: Vec<String>,
    },
    InvalidTransition {
        step_id: String,
        from: StepStatus,
        action: &'static str,
    },
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyStepId => write!(f, "step id must not be empty"),
            Self::EmptyTitle(id) => write!(f, "step '{id}' title must not be empty"),
            Self::DuplicateStepId(id) => write!(f, "duplicate step id '{id}'"),
            Self::UnknownDependency {
                step_id,
                dependency_id,
            } => write!(
                f,
                "step '{step_id}' references unknown dependency '{dependency_id}'"
            ),
            Self::SelfDependency(id) => write!(f, "step '{id}' cannot depend on itself"),
            Self::DependencyCycle(nodes) => {
                write!(f, "dependency cycle detected involving: {}", nodes.join(", "))
            }
            Self::UnknownStep(id) => write!(f, "unknown step '{id}'"),
            Self::PlanStopped { reason } => write!(f, "plan is stopped: {reason}"),
            Self::BlockedByStoppedDependency {
                step_id,
                stopped_dependencies,
            } => write!(
                f,
                "step '{step_id}' blocked by stopped dependencies: {}",
                stopped_dependencies.join(", ")
            ),
            Self::BlockedByFailedDependency {
                step_id,
                failed_dependencies,
            } => write!(
                f,
                "step '{step_id}' blocked by failed dependencies: {}",
                failed_dependencies.join(", ")
            ),
            Self::OutOfOrderDispatch {
                step_id,
                unmet_dependencies,
            } => write!(
                f,
                "cannot dispatch step '{step_id}' before dependencies complete: {}",
                unmet_dependencies.join(", ")
            ),
            Self::InvalidTransition {
                step_id,
                from,
                action,
            } => write!(
                f,
                "cannot {action} step '{step_id}' from state {from:?}"
            ),
        }
    }
}

impl std::error::Error for PlanError {}

/// Overall deterministic status of a [`Plan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanStatus {
    Empty,
    Pending,
    InProgress,
    Stopped,
    Failed,
    Complete,
}

/// Deterministic rollup summary of a [`Plan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRollup {
    pub status: PlanStatus,
    pub total_steps: usize,
    pub pending_steps: usize,
    pub in_progress_steps: usize,
    pub completed_steps: usize,
    pub stopped_steps: usize,
    pub failed_steps: usize,
    pub is_complete: bool,
    /// Completion ratio in basis points (0..=10000).
    /// Only equals 10000 when `total_steps > 0 && completed_steps == total_steps`.
    pub completion_basis_points: u16,
    pub blockers: Vec<String>,
}

/// Deterministic dependency-ordered execution plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    step_order: Vec<String>,
    steps: BTreeMap<String, PlanStep>,
    stopped: bool,
    stop_reason: Option<String>,
}

impl Plan {
    /// Builds and validates a `Plan` from ordered steps.
    ///
    /// Rejects empty IDs, empty titles, duplicate IDs, unknown dependencies,
    /// self-dependencies, and dependency cycles.
    pub fn new(steps: Vec<PlanStep>) -> Result<Self, PlanError> {
        let mut step_order = Vec::with_capacity(steps.len());
        let mut step_map = BTreeMap::new();

        for mut step in steps {
            let trimmed_id = step.id.trim().to_string();
            if trimmed_id.is_empty() {
                return Err(PlanError::EmptyStepId);
            }
            if step.title.trim().is_empty() {
                return Err(PlanError::EmptyTitle(trimmed_id));
            }
            if step_map.contains_key(&trimmed_id) {
                return Err(PlanError::DuplicateStepId(trimmed_id));
            }
            step.id = trimmed_id.clone();
            step_order.push(trimmed_id.clone());
            step_map.insert(trimmed_id, step);
        }

        // Validate dependency references and self-dependencies.
        for id in &step_order {
            let step = &step_map[id];
            for dep in &step.depends_on {
                if dep == id {
                    return Err(PlanError::SelfDependency(id.clone()));
                }
                if !step_map.contains_key(dep) {
                    return Err(PlanError::UnknownDependency {
                        step_id: id.clone(),
                        dependency_id: dep.clone(),
                    });
                }
            }
        }

        // Detect cycles deterministically using Kahn's topological sort.
        detect_cycles(&step_order, &step_map)?;

        Ok(Self {
            step_order,
            steps: step_map,
            stopped: false,
            stop_reason: None,
        })
    }

    /// Returns whether a plan-level stop has been triggered.
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// Returns the plan-level stop reason if stopped.
    pub fn stop_reason(&self) -> Option<&str> {
        self.stop_reason.as_deref()
    }

    /// Looks up a step by ID.
    pub fn step(&self, step_id: &str) -> Option<&PlanStep> {
        self.steps.get(step_id)
    }

    /// Returns steps in their deterministic plan order.
    pub fn steps(&self) -> Vec<&PlanStep> {
        self.step_order.iter().map(|id| &self.steps[id]).collect()
    }

    /// Returns IDs of `Pending` steps whose dependencies are all `Completed`.
    /// Returns an empty list if the plan is stopped.
    pub fn ready_steps(&self) -> Vec<&str> {
        if self.stopped {
            return Vec::new();
        }
        self.step_order
            .iter()
            .filter_map(|id| {
                let step = &self.steps[id];
                if step.status != StepStatus::Pending {
                    return None;
                }
                let all_deps_done = step
                    .depends_on
                    .iter()
                    .all(|dep| self.steps[dep].status == StepStatus::Completed);
                if all_deps_done {
                    Some(id.as_str())
                } else {
                    None
                }
            })
            .collect()
    }

    /// Dispatches a `Pending` step to `InProgress`.
    ///
    /// Enforces:
    /// - Plan-level stop blocks all subsequent step dispatches.
    /// - Stopped or failed dependencies block dispatch.
    /// - Out-of-order dispatch before dependencies are `Completed` is rejected.
    pub fn dispatch_step(&mut self, step_id: &str) -> Result<(), PlanError> {
        if self.stopped {
            return Err(PlanError::PlanStopped {
                reason: self
                    .stop_reason
                    .clone()
                    .unwrap_or_else(|| "stopped".to_string()),
            });
        }

        let step = self
            .steps
            .get(step_id)
            .ok_or_else(|| PlanError::UnknownStep(step_id.to_string()))?;

        if step.status != StepStatus::Pending {
            return Err(PlanError::InvalidTransition {
                step_id: step_id.to_string(),
                from: step.status,
                action: "dispatch",
            });
        }

        let mut stopped_deps = Vec::new();
        let mut failed_deps = Vec::new();
        let mut unmet_deps = Vec::new();

        for dep_id in &step.depends_on {
            match self.steps[dep_id].status {
                StepStatus::Completed => {}
                StepStatus::Stopped => stopped_deps.push(dep_id.clone()),
                StepStatus::Failed => failed_deps.push(dep_id.clone()),
                StepStatus::Pending | StepStatus::InProgress => unmet_deps.push(dep_id.clone()),
            }
        }

        if !stopped_deps.is_empty() {
            return Err(PlanError::BlockedByStoppedDependency {
                step_id: step_id.to_string(),
                stopped_dependencies: stopped_deps,
            });
        }
        if !failed_deps.is_empty() {
            return Err(PlanError::BlockedByFailedDependency {
                step_id: step_id.to_string(),
                failed_dependencies: failed_deps,
            });
        }
        if !unmet_deps.is_empty() {
            return Err(PlanError::OutOfOrderDispatch {
                step_id: step_id.to_string(),
                unmet_dependencies: unmet_deps,
            });
        }

        if let Some(target) = self.steps.get_mut(step_id) {
            target.status = StepStatus::InProgress;
        }
        Ok(())
    }

    /// Marks an `InProgress` step as `Completed`.
    ///
    /// Rejects completion if the plan is stopped or if the step is not `InProgress`.
    pub fn complete_step(&mut self, step_id: &str) -> Result<(), PlanError> {
        if self.stopped {
            return Err(PlanError::PlanStopped {
                reason: self
                    .stop_reason
                    .clone()
                    .unwrap_or_else(|| "stopped".to_string()),
            });
        }

        let step = self
            .steps
            .get_mut(step_id)
            .ok_or_else(|| PlanError::UnknownStep(step_id.to_string()))?;

        if step.status != StepStatus::InProgress {
            return Err(PlanError::InvalidTransition {
                step_id: step_id.to_string(),
                from: step.status,
                action: "complete",
            });
        }

        step.status = StepStatus::Completed;
        Ok(())
    }

    /// Marks an `InProgress` step as `Failed`.
    pub fn fail_step(&mut self, step_id: &str, reason: impl Into<String>) -> Result<(), PlanError> {
        let step = self
            .steps
            .get_mut(step_id)
            .ok_or_else(|| PlanError::UnknownStep(step_id.to_string()))?;

        if step.status != StepStatus::InProgress {
            return Err(PlanError::InvalidTransition {
                step_id: step_id.to_string(),
                from: step.status,
                action: "fail",
            });
        }

        step.status = StepStatus::Failed;
        step.failure_reason = Some(reason.into());
        Ok(())
    }

    /// Explicitly stops a single step (`Pending` or `InProgress`), blocking all
    /// downstream dependent steps from being dispatched.
    pub fn stop_step(&mut self, step_id: &str, reason: impl Into<String>) -> Result<(), PlanError> {
        let step = self
            .steps
            .get_mut(step_id)
            .ok_or_else(|| PlanError::UnknownStep(step_id.to_string()))?;

        if step.status.is_terminal() {
            return Err(PlanError::InvalidTransition {
                step_id: step_id.to_string(),
                from: step.status,
                action: "stop",
            });
        }

        step.status = StepStatus::Stopped;
        step.stop_reason = Some(reason.into());
        Ok(())
    }

    /// Explicitly stops the entire plan, blocking any subsequent step dispatch or completion.
    pub fn stop_plan(&mut self, reason: impl Into<String>) {
        let reason_str = reason.into();
        self.stopped = true;
        self.stop_reason = Some(reason_str.clone());

        for id in &self.step_order {
            if let Some(step) = self.steps.get_mut(id) {
                if step.status == StepStatus::InProgress {
                    step.status = StepStatus::Stopped;
                    step.stop_reason = Some(reason_str.clone());
                }
            }
        }
    }

    /// Computes a deterministic [`PlanRollup`].
    ///
    /// Never invents completion from partial progress: `is_complete` is `true`
    /// only when `total_steps > 0`, `completed_steps == total_steps`, and neither
    /// the plan nor any step is stopped or failed.
    pub fn rollup(&self) -> PlanRollup {
        let total_steps = self.step_order.len();
        let mut pending_steps = 0usize;
        let mut in_progress_steps = 0usize;
        let mut completed_steps = 0usize;
        let mut stopped_steps = 0usize;
        let mut failed_steps = 0usize;
        let mut blockers = Vec::new();

        if let Some(reason) = &self.stop_reason {
            blockers.push(format!("plan stopped: {reason}"));
        }

        for id in &self.step_order {
            let step = &self.steps[id];
            match step.status {
                StepStatus::Pending => {
                    pending_steps += 1;
                }
                StepStatus::InProgress => {
                    in_progress_steps += 1;
                }
                StepStatus::Completed => {
                    completed_steps += 1;
                }
                StepStatus::Stopped => {
                    stopped_steps += 1;
                    let reason = step.stop_reason.as_deref().unwrap_or("stopped");
                    blockers.push(format!("step '{id}' stopped: {reason}"));
                }
                StepStatus::Failed => {
                    failed_steps += 1;
                    let reason = step.failure_reason.as_deref().unwrap_or("failed");
                    blockers.push(format!("step '{id}' failed: {reason}"));
                }
            }
        }

        let status = if total_steps == 0 {
            PlanStatus::Empty
        } else if self.stopped || stopped_steps > 0 {
            PlanStatus::Stopped
        } else if failed_steps > 0 {
            PlanStatus::Failed
        } else if completed_steps == total_steps {
            PlanStatus::Complete
        } else if completed_steps > 0 || in_progress_steps > 0 {
            PlanStatus::InProgress
        } else {
            PlanStatus::Pending
        };

        let is_complete = status == PlanStatus::Complete;
        let completion_basis_points = compute_basis_points(completed_steps, total_steps);

        PlanRollup {
            status,
            total_steps,
            pending_steps,
            in_progress_steps,
            completed_steps,
            stopped_steps,
            failed_steps,
            is_complete,
            completion_basis_points,
            blockers,
        }
    }
}

fn compute_basis_points(completed: usize, total: usize) -> u16 {
    if total == 0 || completed == 0 {
        return 0;
    }
    if completed >= total {
        return 10_000;
    }
    // Integer floor division ensures partial progress never rounds up to 100.00%.
    let raw = ((completed as u128) * 10_000) / (total as u128);
    (raw.min(9_999)) as u16
}

fn detect_cycles(
    step_order: &[String],
    steps: &BTreeMap<String, PlanStep>,
) -> Result<(), PlanError> {
    let mut in_degree: BTreeMap<&str, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();

    for id in step_order {
        in_degree.insert(id.as_str(), 0);
        dependents.insert(id.as_str(), Vec::new());
    }

    for id in step_order {
        let step = &steps[id];
        let unique_deps: BTreeSet<&str> = step.depends_on.iter().map(String::as_str).collect();
        *in_degree.get_mut(id.as_str()).expect("step in map") = unique_deps.len();
        for dep in unique_deps {
            dependents
                .get_mut(dep)
                .expect("validated dependency")
                .push(id.as_str());
        }
    }

    let mut queue = VecDeque::new();
    for id in step_order {
        if in_degree[id.as_str()] == 0 {
            queue.push_back(id.as_str());
        }
    }

    let mut visited = 0usize;
    while let Some(node) = queue.pop_front() {
        visited += 1;
        for &next in &dependents[node] {
            let deg = in_degree.get_mut(next).expect("node in degree map");
            *deg -= 1;
            if *deg == 0 {
                queue.push_back(next);
            }
        }
    }

    if visited != step_order.len() {
        let cycle_nodes: Vec<String> = step_order
            .iter()
            .filter(|id| in_degree[id.as_str()] > 0)
            .cloned()
            .collect();
        return Err(PlanError::DependencyCycle(cycle_nodes));
    }

    Ok(())
}

/// An acceptance criterion on a [`RoadmapDestination`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptanceCriterion {
    pub description: String,
    pub satisfied: bool,
}

impl AcceptanceCriterion {
    pub fn new(description: impl Into<String>, satisfied: bool) -> Self {
        Self {
            description: description.into(),
            satisfied,
        }
    }
}

/// A roadmap destination matching `apps/crew_workspace/roadmap.js`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoadmapDestination {
    pub id: String,
    pub title: String,
    pub gate: String,
    pub workstream: String,
    pub summary: String,
    pub current_capabilities: Vec<String>,
    pub blockers: Vec<String>,
    pub acceptance_criteria: Vec<AcceptanceCriterion>,
}

impl RoadmapDestination {
    /// Returns `true` only when there are zero blockers, at least one acceptance
    /// criterion, and every acceptance criterion is satisfied.
    pub fn is_complete(&self) -> bool {
        self.blockers.is_empty()
            && !self.acceptance_criteria.is_empty()
            && self.acceptance_criteria.iter().all(|c| c.satisfied)
    }

    /// Returns `"(complete)"` or `"(in progress)"` matching `roadmap.js`.
    pub fn status_label(&self) -> &'static str {
        if self.is_complete() {
            ROADMAP_COMPLETE_LABEL
        } else {
            ROADMAP_IN_PROGRESS_LABEL
        }
    }
}

/// Deterministic rollup for a single [`RoadmapDestination`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestinationRollup {
    pub id: String,
    pub title: String,
    pub status_label: &'static str,
    pub is_complete: bool,
    pub blocker_count: usize,
    pub satisfied_criteria: usize,
    pub total_criteria: usize,
}

/// Deterministic rollup across all [`RoadmapDestination`] items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoadmapRollup {
    pub status_label: &'static str,
    pub is_complete: bool,
    pub total_destinations: usize,
    pub completed_destinations: usize,
    pub destinations: Vec<DestinationRollup>,
}

/// Computes a deterministic rollup for a slice of roadmap destinations.
pub fn rollup_roadmap(destinations: &[RoadmapDestination]) -> RoadmapRollup {
    let mut dest_rollups = Vec::with_capacity(destinations.len());
    let mut completed_destinations = 0usize;

    for dest in destinations {
        let is_complete = dest.is_complete();
        if is_complete {
            completed_destinations += 1;
        }
        let satisfied_criteria = dest
            .acceptance_criteria
            .iter()
            .filter(|c| c.satisfied)
            .count();
        dest_rollups.push(DestinationRollup {
            id: dest.id.clone(),
            title: dest.title.clone(),
            status_label: dest.status_label(),
            is_complete,
            blocker_count: dest.blockers.len(),
            satisfied_criteria,
            total_criteria: dest.acceptance_criteria.len(),
        });
    }

    let total_destinations = destinations.len();
    let is_complete = total_destinations > 0 && completed_destinations == total_destinations;
    let status_label = if is_complete {
        ROADMAP_COMPLETE_LABEL
    } else {
        ROADMAP_IN_PROGRESS_LABEL
    };

    RoadmapRollup {
        status_label,
        is_complete,
        total_destinations,
        completed_destinations,
        destinations: dest_rollups,
    }
}

/// Returns the 6 default roadmap destinations from `apps/crew_workspace/roadmap.js`.
pub fn default_roadmap_destinations() -> Vec<RoadmapDestination> {
    vec![
        RoadmapDestination {
            id: "observer-consent".to_string(),
            title: "Observer & Consent".to_string(),
            gate: "Gate 4 — Feature complete (experience + skills) & Roles/Observation".to_string(),
            workstream: "workstreams/experience · apps/employee_preview".to_string(),
            summary: "Local admin observation is separate, visible, opt-in, and view-only with immediate pipe revocation; observation and recording start only after informed employee consent.".to_string(),
            current_capabilities: vec![
                "apps/preview_readiness and apps/employee_preview provide offline readiness checks and static preview surfaces.".to_string(),
                "apps/crew_workspace includes a declarative skill draft validator with explicit confirmation and password-exclusion flags.".to_string(),
                "No live admin observer pipe or runtime consent broker is active in this static workbench.".to_string(),
            ],
            blockers: vec![
                "Access-controlled OS pipe and policy broker for opt-in, view-only guest observation.".to_string(),
                "Visible on-screen observer indicator and immediate pipe revocation handler.".to_string(),
                "Role separation enforcing that employee accounts cannot modify admin observation settings.".to_string(),
            ],
            acceptance_criteria: vec![
                AcceptanceCriterion::new("Observer is off by default; employee cannot change admin settings.", false),
                AcceptanceCriterion::new("Local authorized view shows only the guest with a visible indicator, rejects input, and terminates on revoke.", false),
                AcceptanceCriterion::new("Audit logs contain no field values; refusing consent creates zero events or files.", false),
            ],
        },
        RoadmapDestination {
            id: "recording-replay".to_string(),
            title: "Recording & Replay".to_string(),
            gate: "Gate 4 — Feature complete (experience + skills) & Skill lifecycle".to_string(),
            workstream: "workstreams/skills · apps/crew_workspace".to_string(),
            summary: "Consent-gated recording converts observed events into a versioned, editable declarative skill (parameters, preconditions, target, bounded wait, action, verification, confirmation) without generating executable scripts.".to_string(),
            current_capabilities: vec![
                "apps/crew_workspace provides an offline declarative skill draft editor and validator with local-only draft inspection.".to_string(),
                "workstreams/isolation/browser_fixture_adapter exists as a fixture adapter for isolated browser testing.".to_string(),
                "Live browser event recording, dry-run execution, and approved skill replay are not yet wired.".to_string(),
            ],
            blockers: vec![
                "Scoped consent prompt naming apps, duration, and purpose with pause, stop, and password-field exclusion.".to_string(),
                "Event-to-declarative-skill converter that discards unapproved drafts and encrypts saved local data per user.".to_string(),
                "Dry-run harness and explicit approval workflow before any skill can be enabled for replay.".to_string(),
            ],
            acceptance_criteria: vec![
                AcceptanceCriterion::new("Grant scoped consent, enter synthetic secret, pause/resume, stop, edit selector/wait, dry run, approve, and replay with zero secrets in artifacts.", false),
                AcceptanceCriterion::new("Refusing consent produces no events or files; revoking mid-recording, crashing, or deleting prevents automatic resume or retained unapproved recordings.", false),
                AcceptanceCriterion::new("Never generate executable scripts; require review, dry run, and approval before enablement.", false),
            ],
        },
        RoadmapDestination {
            id: "qualification-release".to_string(),
            title: "Qualification & Release".to_string(),
            gate: "Gate 5 & Gate 6 — Offline candidate & Release decision".to_string(),
            workstream: "workstreams/qualification · tools/employee_preview_bundle".to_string(),
            summary: "Independent qualification pins toolchain, dependencies, weights, and guest image by digest, generates SBOM and signed offline bundles, and records pass/fail evidence across every acceptance gate.".to_string(),
            current_capabilities: vec![
                "tools/employee_preview_bundle, verify, and portable_tester_* scripts package and verify offline preview packs.".to_string(),
                "apps/preview_readiness provides local readiness check definitions.".to_string(),
                "Portable packs currently emit an unsigned INVENTORY.json; full SBOM, bundle signing, and full-matrix qualification runs are pending.".to_string(),
            ],
            blockers: vec![
                "Pinning toolchain, dependencies, model weights, and guest image by cryptographic digest with SBOM and license inventory.".to_string(),
                "Cryptographic bundle signing and repository/history scan for secrets or non-synthetic artifacts.".to_string(),
                "Clean disconnected reference-machine verification attaching command, machine config, fixture seed, expected/actual, and pass/fail per gate.".to_string(),
            ],
            acceptance_criteria: vec![
                AcceptanceCriterion::new("Cold install, launch, chat, execute, observe, record, update, and uninstall with NIC disabled produce zero network or loopback attempts.", false),
                AcceptanceCriterion::new("Each supported fixture passes all state assertions at least ten times and meets signed kickoff latency and RAM budgets.", false),
                AcceptanceCriterion::new("Any critical privacy, isolation, or offline failure blocks release; tampered bundles are rejected.", false),
            ],
        },
        RoadmapDestination {
            id: "runtime-settings".to_string(),
            title: "Runtime Settings (Context & Pace)".to_string(),
            gate: "Gate 3 & Gate 4 — Vertical slice & Feature complete".to_string(),
            workstream: "workstreams/inference · workstreams/experience".to_string(),
            summary: "Role-separated runtime settings govern context token budgets, output and policy reservations, bounded readiness waits, and slow/fast execution pace presets for embedded local inference.".to_string(),
            current_capabilities: vec![
                "workstreams/inference/model_startup_check.py validates local model startup preconditions offline.".to_string(),
                "apps/crew_workspace includes a static model manifest SHA-256 pin checker and local appearance preferences.".to_string(),
                "Live embedded Gemma E2B context budgeting, readiness-wait polling, and pace-preset enforcement are not yet integrated.".to_string(),
            ],
            blockers: vec![
                "Role-separated configuration store enforcing employee vs. admin boundaries and rejecting out-of-range caps.".to_string(),
                "Context budget manager reserving output and policy space and compacting or asking instead of dropping consent.".to_string(),
                "Bounded readiness-wait loop and slow/fast pace controller with immediate cancellation support.".to_string(),
            ],
            acceptance_criteria: vec![
                AcceptanceCriterion::new("Set two supported caps, reject out-of-range values, exhaust budget, and preserve output, policy, and consent.", false),
                AcceptanceCriterion::new("Inject ready delays of 0, 2, and 8 seconds plus never-ready at slow/fast pace: act exactly once after readiness or time out cleanly.", false),
                AcceptanceCriterion::new("Cancel while waiting and verify no later action occurs; missing or corrupt weights produce a local error with no download.", false),
            ],
        },
        RoadmapDestination {
            id: "vision".to_string(),
            title: "Vision".to_string(),
            gate: "Gate 4 — Feature complete (optional vision)".to_string(),
            workstream: "workstreams/isolation · workstreams/inference".to_string(),
            summary: "Optional vision grounding supplements the default bounded accessibility/DOM tree only when policy and explicit session permission allow it, using a redacted guest region without persisting pixels by default.".to_string(),
            current_capabilities: vec![
                "workstreams/isolation/browser_fixture_adapter supports structured local browser fixture grounding.".to_string(),
                "apps/crew_workspace models isolation boundaries and scenario checks offline.".to_string(),
                "Redacted guest region capture, policy-gated vision permission, and image-only grounding are not yet built.".to_string(),
            ],
            blockers: vec![
                "Policy check and explicit per-session employee permission gate for optional vision.".to_string(),
                "Guest-only redacted region capture pipeline that never persists pixels by default.".to_string(),
                "Immediate capture-stop enforcement upon session permission revocation.".to_string(),
            ],
            acceptance_criteria: vec![
                AcceptanceCriterion::new("Structured-only tasks pass with zero screenshots; ambiguous targets trigger clarification and no click.", false),
                AcceptanceCriterion::new("With separate consent, enable image-only fixture, then revoke and verify capture stops immediately.", false),
                AcceptanceCriterion::new("Guest cannot access host screen, host sentinel, clipboard, or another session.", false),
            ],
        },
        RoadmapDestination {
            id: "rollback".to_string(),
            title: "Rollback & Updates".to_string(),
            gate: "Gate 4 & Gate 6 — Skill rollback & Signed offline updates".to_string(),
            workstream: "workstreams/qualification · tools/employee_preview_bundle".to_string(),
            summary: "Supports versioned skill rollback and manually imported, signed offline application updates with clean rollback on regression and documented user-data keep/delete choices on uninstall.".to_string(),
            current_capabilities: vec![
                "tools/employee_preview_bundle and portable_tester_* exercise offline bundle packaging and verification.".to_string(),
                "apps/crew_workspace tracks declarative skill version fields in static drafts.".to_string(),
                "Signed update import, rollback image switching, and skill version rollback are not yet implemented.".to_string(),
            ],
            blockers: vec![
                "Signed offline update media verifier that rejects tampered or unsigned bundles.".to_string(),
                "Approved rollback image and skill version history mechanism to restore prior working state on regression.".to_string(),
                "Clean upgrade/uninstall flow on disconnected Windows hardware with documented keep/delete user-data choice.".to_string(),
            ],
            acceptance_criteria: vec![
                AcceptanceCriterion::new("Repeat clean install from signed media without developer tools; reject any tampered bundle.", false),
                AcceptanceCriterion::new("Upgrade with an existing approved skill, roll back, and run the skill again successfully.", false),
                AcceptanceCriterion::new("Uninstall removes the application and honors the documented keep/delete choice for local user data; zero silent online channels.", false),
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(id: &str, title: &str, deps: &[&str]) -> PlanStep {
        PlanStep::new(
            id,
            title,
            None,
            deps.iter().map(|s| (*s).to_string()).collect(),
        )
    }

    #[test]
    fn valid_linear_plan_dispatches_in_order_and_completes() {
        let mut plan = Plan::new(vec![
            step("s1", "Research sources", &[]),
            step("s2", "Implement planner", &["s1"]),
            step("s3", "Review checklist", &["s2"]),
        ])
        .expect("valid plan");

        assert_eq!(plan.step("s1").unwrap().owner, "Researcher");
        assert_eq!(plan.step("s2").unwrap().owner, "Coder");
        assert_eq!(plan.step("s3").unwrap().owner, "Auditor");

        let r0 = plan.rollup();
        assert_eq!(r0.status, PlanStatus::Pending);
        assert!(!r0.is_complete);
        assert_eq!(r0.completion_basis_points, 0);
        assert_eq!(plan.ready_steps(), vec!["s1"]);

        plan.dispatch_step("s1").unwrap();
        assert_eq!(plan.rollup().status, PlanStatus::InProgress);
        assert!(!plan.rollup().is_complete);

        plan.complete_step("s1").unwrap();
        assert_eq!(plan.ready_steps(), vec!["s2"]);
        let r1 = plan.rollup();
        assert_eq!(r1.status, PlanStatus::InProgress);
        assert_eq!(r1.completed_steps, 1);
        assert_eq!(r1.completion_basis_points, 3333);
        assert!(!r1.is_complete);

        plan.dispatch_step("s2").unwrap();
        plan.complete_step("s2").unwrap();
        assert_eq!(plan.ready_steps(), vec!["s3"]);

        plan.dispatch_step("s3").unwrap();
        plan.complete_step("s3").unwrap();

        let r_final = plan.rollup();
        assert_eq!(r_final.status, PlanStatus::Complete);
        assert!(r_final.is_complete);
        assert_eq!(r_final.completion_basis_points, 10_000);
        assert!(r_final.blockers.is_empty());
    }

    #[test]
    fn valid_diamond_dag_deterministic_ready_order() {
        let mut plan = Plan::new(vec![
            step("root", "Plan wave", &[]),
            step("left", "Build left", &["root"]),
            step("right", "Verify right", &["root"]),
            step("join", "Audit join", &["left", "right"]),
        ])
        .expect("valid diamond DAG");

        plan.dispatch_step("root").unwrap();
        plan.complete_step("root").unwrap();
        assert_eq!(plan.ready_steps(), vec!["left", "right"]);

        plan.dispatch_step("left").unwrap();
        plan.complete_step("left").unwrap();
        // Join must still wait for right.
        assert_eq!(plan.ready_steps(), vec!["right"]);

        plan.dispatch_step("right").unwrap();
        plan.complete_step("right").unwrap();
        assert_eq!(plan.ready_steps(), vec!["join"]);

        plan.dispatch_step("join").unwrap();
        plan.complete_step("join").unwrap();
        assert!(plan.rollup().is_complete);
    }

    #[test]
    fn counterexample_dependency_cycles_rejected() {
        // 2-node cycle
        let err2 = Plan::new(vec![
            step("a", "Build A", &["b"]),
            step("b", "Build B", &["a"]),
        ])
        .unwrap_err();
        assert_eq!(
            err2,
            PlanError::DependencyCycle(vec!["a".to_string(), "b".to_string()])
        );

        // 3-node cycle
        let err3 = Plan::new(vec![
            step("a", "Build A", &["c"]),
            step("b", "Build B", &["a"]),
            step("c", "Build C", &["b"]),
        ])
        .unwrap_err();
        assert_eq!(
            err3,
            PlanError::DependencyCycle(vec![
                "a".to_string(),
                "b".to_string(),
                "c".to_string()
            ])
        );

        // Self-cycle
        let err_self = Plan::new(vec![step("self", "Build self", &["self"])]).unwrap_err();
        assert_eq!(err_self, PlanError::SelfDependency("self".to_string()));
    }

    #[test]
    fn counterexample_out_of_order_step_dispatch_rejected() {
        let mut plan = Plan::new(vec![
            step("s1", "First", &[]),
            step("s2", "Second", &["s1"]),
        ])
        .unwrap();

        // Dispatching s2 while s1 is Pending
        let err_pending = plan.dispatch_step("s2").unwrap_err();
        assert_eq!(
            err_pending,
            PlanError::OutOfOrderDispatch {
                step_id: "s2".to_string(),
                unmet_dependencies: vec!["s1".to_string()],
            }
        );

        // Dispatching s2 while s1 is InProgress (not yet Completed)
        plan.dispatch_step("s1").unwrap();
        let err_in_prog = plan.dispatch_step("s2").unwrap_err();
        assert_eq!(
            err_in_prog,
            PlanError::OutOfOrderDispatch {
                step_id: "s2".to_string(),
                unmet_dependencies: vec!["s1".to_string()],
            }
        );

        // Completing a Pending step directly without dispatch is also rejected
        let err_skip = plan.complete_step("s2").unwrap_err();
        assert_eq!(
            err_skip,
            PlanError::InvalidTransition {
                step_id: "s2".to_string(),
                from: StepStatus::Pending,
                action: "complete",
            }
        );
    }

    #[test]
    fn counterexample_dispatch_after_plan_stop_rejected() {
        let mut plan = Plan::new(vec![
            step("s1", "First", &[]),
            step("s2", "Second", &["s1"]),
        ])
        .unwrap();

        plan.dispatch_step("s1").unwrap();
        plan.stop_plan("operator halt");

        assert!(plan.is_stopped());
        assert_eq!(plan.stop_reason(), Some("operator halt"));
        assert!(plan.ready_steps().is_empty());

        let err_complete = plan.complete_step("s1").unwrap_err();
        assert_eq!(
            err_complete,
            PlanError::PlanStopped {
                reason: "operator halt".to_string(),
            }
        );

        let err_dispatch = plan.dispatch_step("s2").unwrap_err();
        assert_eq!(
            err_dispatch,
            PlanError::PlanStopped {
                reason: "operator halt".to_string(),
            }
        );

        let rollup = plan.rollup();
        assert_eq!(rollup.status, PlanStatus::Stopped);
        assert!(!rollup.is_complete);
    }

    #[test]
    fn counterexample_dispatch_after_step_stop_blocks_dependents() {
        let mut plan = Plan::new(vec![
            step("s1", "First", &[]),
            step("s2", "Second", &["s1"]),
        ])
        .unwrap();

        plan.stop_step("s1", "blocked upstream").unwrap();
        let err = plan.dispatch_step("s2").unwrap_err();
        assert_eq!(
            err,
            PlanError::BlockedByStoppedDependency {
                step_id: "s2".to_string(),
                stopped_dependencies: vec!["s1".to_string()],
            }
        );

        let rollup = plan.rollup();
        assert_eq!(rollup.status, PlanStatus::Stopped);
        assert!(!rollup.is_complete);
        assert_eq!(rollup.stopped_steps, 1);
    }

    #[test]
    fn counterexample_missing_and_unknown_step_references() {
        let err = Plan::new(vec![step("s1", "First", &["does-not-exist"])]).unwrap_err();
        assert_eq!(
            err,
            PlanError::UnknownDependency {
                step_id: "s1".to_string(),
                dependency_id: "does-not-exist".to_string(),
            }
        );

        let mut plan = Plan::new(vec![step("s1", "First", &[])]).unwrap();
        assert_eq!(
            plan.dispatch_step("missing").unwrap_err(),
            PlanError::UnknownStep("missing".to_string())
        );
        assert_eq!(
            plan.complete_step("missing").unwrap_err(),
            PlanError::UnknownStep("missing".to_string())
        );
        assert_eq!(
            plan.fail_step("missing", "nope").unwrap_err(),
            PlanError::UnknownStep("missing".to_string())
        );
        assert_eq!(
            plan.stop_step("missing", "nope").unwrap_err(),
            PlanError::UnknownStep("missing".to_string())
        );
    }

    #[test]
    fn counterexample_incomplete_rollup_never_reported_as_complete() {
        // Empty plan is never complete.
        let empty = Plan::new(vec![]).unwrap();
        let empty_rollup = empty.rollup();
        assert_eq!(empty_rollup.status, PlanStatus::Empty);
        assert!(!empty_rollup.is_complete);
        assert_eq!(empty_rollup.completion_basis_points, 0);

        // Large partial plan (20000 of 20001 complete) must not round up to 10000 bp or Complete.
        let mut steps = Vec::with_capacity(20_001);
        for i in 0..20_001 {
            steps.push(step(&format!("s{i}"), "Build item", &[]));
        }
        let mut large = Plan::new(steps).unwrap();
        for i in 0..20_000 {
            let id = format!("s{i}");
            large.dispatch_step(&id).unwrap();
            large.complete_step(&id).unwrap();
        }
        let partial_rollup = large.rollup();
        assert_eq!(partial_rollup.status, PlanStatus::InProgress);
        assert!(!partial_rollup.is_complete);
        assert_eq!(partial_rollup.completion_basis_points, 9999);
        assert_eq!(partial_rollup.pending_steps, 1);

        // Failed plan with completed steps is Failed, not Complete.
        let mut failed = Plan::new(vec![
            step("s1", "First", &[]),
            step("s2", "Second", &["s1"]),
        ])
        .unwrap();
        failed.dispatch_step("s1").unwrap();
        failed.complete_step("s1").unwrap();
        failed.dispatch_step("s2").unwrap();
        failed.fail_step("s2", "boom").unwrap();
        let failed_rollup = failed.rollup();
        assert_eq!(failed_rollup.status, PlanStatus::Failed);
        assert!(!failed_rollup.is_complete);
        assert_eq!(failed_rollup.failed_steps, 1);
    }

    #[test]
    fn planner_js_roster_and_owner_suggestion_parity() {
        assert_eq!(suggest_owner("Review checklist"), "Auditor");
        assert_eq!(suggest_owner("Investigate bug"), "Researcher");
        assert_eq!(suggest_owner("Implement parser"), "Coder");
        assert_eq!(suggest_owner("Organize sprint"), "Chief");
        assert_eq!(suggest_owner("Lunch"), "Unassigned");

        let mut roster = AgentRoster::new();
        roster.add_agent("Wren", "Documentation", 6).unwrap();
        assert!(roster.list_names().contains(&"Wren".to_string()));
        assert_eq!(
            roster.add_agent("wren", "Duplicate", 0).unwrap_err(),
            RosterError::DuplicateName("wren".to_string())
        );
        assert_eq!(
            roster.add_agent("coder", "Built-in dup", 0).unwrap_err(),
            RosterError::DuplicateName("coder".to_string())
        );
        assert_eq!(
            roster.add_agent("Nova", "   ", 0).unwrap_err(),
            RosterError::EmptyRole
        );
    }

    #[test]
    fn roadmap_js_rollup_never_invents_completion() {
        let mut destinations = default_roadmap_destinations();
        assert_eq!(destinations.len(), 6);

        let initial = rollup_roadmap(&destinations);
        assert!(!initial.is_complete);
        assert_eq!(initial.status_label, ROADMAP_IN_PROGRESS_LABEL);
        assert_eq!(initial.completed_destinations, 0);

        // Clearing blockers on one destination while criteria remain false stays in progress.
        destinations[0].blockers.clear();
        assert!(!destinations[0].is_complete());
        assert_eq!(destinations[0].status_label(), ROADMAP_IN_PROGRESS_LABEL);

        // Satisfying all criteria on 1 of 6 destinations leaves overall roadmap in progress.
        for criterion in &mut destinations[0].acceptance_criteria {
            criterion.satisfied = true;
        }
        assert!(destinations[0].is_complete());
        assert_eq!(destinations[0].status_label(), ROADMAP_COMPLETE_LABEL);

        let partial = rollup_roadmap(&destinations);
        assert!(!partial.is_complete);
        assert_eq!(partial.status_label, ROADMAP_IN_PROGRESS_LABEL);
        assert_eq!(partial.completed_destinations, 1);

        // Completing all 6 destinations marks overall roadmap complete.
        for dest in &mut destinations {
            dest.blockers.clear();
            for criterion in &mut dest.acceptance_criteria {
                criterion.satisfied = true;
            }
        }
        let complete = rollup_roadmap(&destinations);
        assert!(complete.is_complete);
        assert_eq!(complete.status_label, ROADMAP_COMPLETE_LABEL);
        assert_eq!(complete.completed_destinations, 6);
    }
}
