//! Pure-std original-vs-port parity harness for the crew workspace / receipt contract.
//!
//! Encodes the canonical synthetic scenarios from `tests/receipt_contract/cases.json`,
//! `tests/crew_workspace_model.cjs`, and `tests/crew_contact.cjs`, and compares the
//! expected JS/Python contract fields against the Rust reference evaluator.

use std::collections::HashSet;
use std::fmt;

/// Contract lifecycle status corresponding to `apps/crew_workspace/model.js`
/// and `tests/receipt_contract/cases.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ready,
    Running,
    HaltRequested,
    HaltConfirmed,
    ContactLost,
    Completed,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Ready => "ready",
            Status::Running => "running",
            Status::HaltRequested => "halt_requested",
            Status::HaltConfirmed => "halt_confirmed",
            Status::ContactLost => "contact_lost",
            Status::Completed => "completed",
        }
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Contact state of the active or last-known worker session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactState {
    Unestablished,
    Connected,
    Lost,
}

impl ContactState {
    pub fn as_str(self) -> &'static str {
        match self {
            ContactState::Unestablished => "none",
            ContactState::Connected => "connected",
            ContactState::Lost => "lost",
        }
    }
}

impl fmt::Display for ContactState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Canonical contract snapshot fields compared by the parity harness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractSnapshot {
    pub status: Status,
    pub dispatches: u64,
    pub completed: Option<u64>,
    pub contact: ContactState,
    pub current_in_flight: Option<u64>,
    pub last_reported_in_flight: Option<u64>,
    pub observations: Vec<String>,
}

/// Synthetic event stream inputs matching `model.js` and `cases.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Start {
        run_id: String,
        time_ms: u64,
    },
    Step {
        run_id: String,
        time_ms: u64,
    },
    ReportCompleted {
        run_id: String,
        count: u64,
    },
    ReportInFlight {
        run_id: String,
        count: u64,
    },
    Stop {
        time_ms: u64,
    },
    Ack {
        run_id: String,
        request: Option<String>,
        time_ms: u64,
    },
    AckCurrent {
        time_ms: u64,
    },
    AckWrongRun {
        run_id: String,
        time_ms: u64,
    },
    ContactLost {
        run_id: String,
        time_ms: u64,
    },
    Finish,
}

/// Reference Rust evaluator mirroring `apps/crew_workspace/model.js`.
#[derive(Debug, Clone)]
pub struct CrewEvaluator {
    state: Status,
    run_id: Option<String>,
    seen_run_ids: HashSet<String>,
    done_count: u64,
    request: Option<String>,
    unresolved: bool,
    dispatches: u64,
    last_reported_completed: Option<u64>,
    last_reported_in_flight: Option<u64>,
    observations: Vec<String>,
}

impl Default for CrewEvaluator {
    fn default() -> Self {
        Self::new()
    }
}

impl CrewEvaluator {
    pub fn new() -> Self {
        Self {
            state: Status::Ready,
            run_id: None,
            seen_run_ids: HashSet::new(),
            done_count: 0,
            request: None,
            unresolved: false,
            dispatches: 0,
            last_reported_completed: None,
            last_reported_in_flight: None,
            observations: Vec::new(),
        }
    }

    pub fn is_unresolved(&self) -> bool {
        self.unresolved
    }

    pub fn apply(&mut self, event: &Event) {
        match event {
            Event::Start { run_id, .. } => self.start(run_id),
            Event::Step { run_id, .. } => self.step(run_id),
            Event::ReportCompleted { run_id, count } => self.report_completed(run_id, *count),
            Event::ReportInFlight { run_id, count } => self.report_in_flight(run_id, *count),
            Event::Stop { .. } => self.stop(),
            Event::Ack {
                run_id, request, ..
            } => self.ack(run_id, request.as_deref()),
            Event::AckCurrent { .. } => {
                if let (Some(id), Some(req)) = (self.run_id.clone(), self.request.clone()) {
                    self.ack(&id, Some(&req));
                }
            }
            Event::AckWrongRun { run_id, .. } => {
                let req = self.request.clone();
                self.ack(run_id, req.as_deref());
            }
            Event::ContactLost { run_id, .. } => self.contact_lost(run_id),
            Event::Finish => {}
        }
    }

    fn start(&mut self, id: &str) {
        if id.is_empty()
            || !matches!(
                self.state,
                Status::Ready | Status::Completed | Status::HaltConfirmed
            )
        {
            return;
        }
        if !self.seen_run_ids.insert(id.to_string()) {
            return;
        }
        self.state = Status::Running;
        self.run_id = Some(id.to_string());
        self.done_count = 0;
        self.request = None;
        self.unresolved = false;
        self.last_reported_completed = None;
        self.last_reported_in_flight = None;
        self.observations.clear();
        self.dispatches += 1;
        self.observations.push("Demo run started".to_string());
    }

    fn report_completed(&mut self, id: &str, count: u64) {
        if self.run_id.as_deref() == Some(id)
            && matches!(self.state, Status::Running | Status::HaltRequested)
        {
            self.last_reported_completed = Some(count);
        }
    }

    fn report_in_flight(&mut self, id: &str, count: u64) {
        if self.run_id.as_deref() == Some(id)
            && matches!(self.state, Status::Running | Status::HaltRequested)
        {
            self.last_reported_in_flight = Some(count);
        }
    }

    fn step(&mut self, id: &str) {
        if self.run_id.as_deref() != Some(id) || self.state != Status::Running {
            return;
        }
        self.done_count += 1;
        self.report_completed(id, self.done_count);
        self.observations
            .push(format!("Step {} completed", self.done_count));
        if self.done_count == 4 {
            self.state = Status::Completed;
            self.observations.push("Run complete".to_string());
        }
    }

    fn stop(&mut self) {
        if self.state != Status::Running {
            return;
        }
        let id = match self.run_id.as_deref() {
            Some(id) => id,
            None => return,
        };
        self.state = Status::HaltRequested;
        self.request = Some(format!("stop-{id}"));
        self.unresolved = true;
        self.observations
            .push("Stop requested by tester".to_string());
    }

    fn ack(&mut self, id: &str, request: Option<&str>) {
        if self.state != Status::HaltRequested
            || self.run_id.as_deref() != Some(id)
            || self.request.as_deref() != request
            || request.is_none()
        {
            return;
        }
        self.state = Status::HaltConfirmed;
        self.observations
            .push("Matching simulated acknowledgment received".to_string());
    }

    fn contact_lost(&mut self, id: &str) {
        if self.run_id.as_deref() != Some(id)
            || !matches!(self.state, Status::Running | Status::HaltRequested)
        {
            return;
        }
        self.state = Status::ContactLost;
        self.observations
            .push("Contact lost; current activity unknown".to_string());
    }

    pub fn snapshot(&self) -> ContractSnapshot {
        let contact = match self.state {
            Status::Ready => ContactState::Unestablished,
            Status::ContactLost => ContactState::Lost,
            Status::Running
            | Status::HaltRequested
            | Status::HaltConfirmed
            | Status::Completed => ContactState::Connected,
        };
        let current_in_flight = match self.state {
            Status::Running | Status::HaltRequested => self.last_reported_in_flight,
            Status::Ready | Status::ContactLost | Status::HaltConfirmed | Status::Completed => None,
        };
        ContractSnapshot {
            status: self.state,
            dispatches: self.dispatches,
            completed: self.last_reported_completed,
            contact,
            current_in_flight,
            last_reported_in_flight: self.last_reported_in_flight,
            observations: self.observations.clone(),
        }
    }
}

/// Evaluates an event stream with the reference `CrewEvaluator`.
pub fn evaluate_reference(events: &[Event]) -> ContractSnapshot {
    let mut eval = CrewEvaluator::new();
    for event in events {
        eval.apply(event);
    }
    eval.snapshot()
}

/// Field-level mismatch between expected original contract output and Rust evaluator output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDiff {
    pub field: &'static str,
    pub expected: String,
    pub actual: String,
}

impl fmt::Display for FieldDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "field `{}` mismatch: expected {}, got {}",
            self.field, self.expected, self.actual
        )
    }
}

/// Result of running a single scenario through the parity harness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParityReport {
    pub scenario: String,
    pub source: String,
    pub passed: bool,
    pub diffs: Vec<FieldDiff>,
}

impl fmt::Display for ParityReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.passed {
            write!(f, "[PASS] {} ({})", self.scenario, self.source)
        } else {
            writeln!(f, "[FAIL] {} ({}):", self.scenario, self.source)?;
            for diff in &self.diffs {
                writeln!(f, "  - {diff}")?;
            }
            Ok(())
        }
    }
}

/// Compares expected and actual `ContractSnapshot` values field-by-field.
pub fn diff_snapshots(expected: &ContractSnapshot, actual: &ContractSnapshot) -> Vec<FieldDiff> {
    let mut diffs = Vec::new();
    if expected.status != actual.status {
        diffs.push(FieldDiff {
            field: "status",
            expected: expected.status.to_string(),
            actual: actual.status.to_string(),
        });
    }
    if expected.dispatches != actual.dispatches {
        diffs.push(FieldDiff {
            field: "dispatches",
            expected: expected.dispatches.to_string(),
            actual: actual.dispatches.to_string(),
        });
    }
    if expected.completed != actual.completed {
        diffs.push(FieldDiff {
            field: "completed",
            expected: format!("{:?}", expected.completed),
            actual: format!("{:?}", actual.completed),
        });
    }
    if expected.contact != actual.contact {
        diffs.push(FieldDiff {
            field: "contact",
            expected: expected.contact.to_string(),
            actual: actual.contact.to_string(),
        });
    }
    if expected.current_in_flight != actual.current_in_flight {
        diffs.push(FieldDiff {
            field: "current_in_flight",
            expected: format!("{:?}", expected.current_in_flight),
            actual: format!("{:?}", actual.current_in_flight),
        });
    }
    if expected.last_reported_in_flight != actual.last_reported_in_flight {
        diffs.push(FieldDiff {
            field: "last_reported_in_flight",
            expected: format!("{:?}", expected.last_reported_in_flight),
            actual: format!("{:?}", actual.last_reported_in_flight),
        });
    }
    if expected.observations != actual.observations {
        diffs.push(FieldDiff {
            field: "observations",
            expected: format!("{:?}", expected.observations),
            actual: format!("{:?}", actual.observations),
        });
    }
    diffs
}

/// A named scenario fixture pairing input events with expected original contract output.
#[derive(Debug, Clone)]
pub struct ScenarioFixture {
    pub name: &'static str,
    pub source: &'static str,
    pub events: Vec<Event>,
    pub expected: ContractSnapshot,
}

/// Runs a slice of fixtures against an evaluator function and returns field-level parity reports.
pub fn run_parity_with_evaluator<F>(
    fixtures: &[ScenarioFixture],
    mut evaluator: F,
) -> Vec<ParityReport>
where
    F: FnMut(&[Event]) -> ContractSnapshot,
{
    fixtures
        .iter()
        .map(|fixture| {
            let actual = evaluator(&fixture.events);
            let diffs = diff_snapshots(&fixture.expected, &actual);
            ParityReport {
                scenario: fixture.scenario_name(),
                source: fixture.source.to_string(),
                passed: diffs.is_empty(),
                diffs,
            }
        })
        .collect()
}

impl ScenarioFixture {
    fn scenario_name(&self) -> String {
        self.name.to_string()
    }
}

/// Runs all fixtures against the reference `evaluate_reference` implementation.
pub fn run_parity_suite(fixtures: &[ScenarioFixture]) -> Vec<ParityReport> {
    run_parity_with_evaluator(fixtures, evaluate_reference)
}

fn obs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

fn start(run_id: &str, time_ms: u64) -> Event {
    Event::Start {
        run_id: run_id.to_string(),
        time_ms,
    }
}

fn step(run_id: &str, time_ms: u64) -> Event {
    Event::Step {
        run_id: run_id.to_string(),
        time_ms,
    }
}

fn report_completed(run_id: &str, count: u64) -> Event {
    Event::ReportCompleted {
        run_id: run_id.to_string(),
        count,
    }
}

fn report_in_flight(run_id: &str, count: u64) -> Event {
    Event::ReportInFlight {
        run_id: run_id.to_string(),
        count,
    }
}

fn stop(time_ms: u64) -> Event {
    Event::Stop { time_ms }
}

fn ack(run_id: &str, request: Option<&str>, time_ms: u64) -> Event {
    Event::Ack {
        run_id: run_id.to_string(),
        request: request.map(str::to_string),
        time_ms,
    }
}

fn loss(run_id: &str, time_ms: u64) -> Event {
    Event::ContactLost {
        run_id: run_id.to_string(),
        time_ms,
    }
}

/// Encodes all 7 cases from `tests/receipt_contract/cases.json`.
pub fn cases_json_fixtures() -> Vec<ScenarioFixture> {
    vec![
        ScenarioFixture {
            name: "no run",
            source: "tests/receipt_contract/cases.json",
            events: vec![],
            expected: ContractSnapshot {
                status: Status::Ready,
                dispatches: 0,
                completed: None,
                contact: ContactState::Unestablished,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: vec![],
            },
        },
        ScenarioFixture {
            name: "loss before report",
            source: "tests/receipt_contract/cases.json",
            events: vec![
                start("1", 0),
                stop(10),
                loss("1", 14),
                Event::AckCurrent { time_ms: 20 },
            ],
            expected: ContractSnapshot {
                status: Status::ContactLost,
                dispatches: 1,
                completed: None,
                contact: ContactState::Lost,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&[
                    "Demo run started",
                    "Stop requested by tester",
                    "Contact lost; current activity unknown",
                ]),
            },
        },
        ScenarioFixture {
            name: "zero completed is not a flight report",
            source: "tests/receipt_contract/cases.json",
            events: vec![start("1", 0), report_completed("1", 0), loss("1", 10)],
            expected: ContractSnapshot {
                status: Status::ContactLost,
                dispatches: 1,
                completed: Some(0),
                contact: ContactState::Lost,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&[
                    "Demo run started",
                    "Contact lost; current activity unknown",
                ]),
            },
        },
        ScenarioFixture {
            name: "zero in flight is not a completion report",
            source: "tests/receipt_contract/cases.json",
            events: vec![
                start("1", 0),
                report_in_flight("1", 0),
                stop(10),
                ack("1", Some("wrong"), 15),
            ],
            expected: ContractSnapshot {
                status: Status::HaltRequested,
                dispatches: 1,
                completed: None,
                contact: ContactState::Connected,
                current_in_flight: Some(0),
                last_reported_in_flight: Some(0),
                observations: obs(&["Demo run started", "Stop requested by tester"]),
            },
        },
        ScenarioFixture {
            name: "unequal counts survive confirmed stop",
            source: "tests/receipt_contract/cases.json",
            events: vec![
                start("1", 0),
                step("1", 5),
                report_in_flight("1", 2),
                stop(10),
                Event::AckCurrent { time_ms: 15 },
                loss("1", 20),
            ],
            expected: ContractSnapshot {
                status: Status::HaltConfirmed,
                dispatches: 1,
                completed: Some(1),
                contact: ContactState::Connected,
                current_in_flight: None,
                last_reported_in_flight: Some(2),
                observations: obs(&[
                    "Demo run started",
                    "Step 1 completed",
                    "Stop requested by tester",
                    "Matching simulated acknowledgment received",
                ]),
            },
        },
        ScenarioFixture {
            name: "no ack before request",
            source: "tests/receipt_contract/cases.json",
            events: vec![start("1", 0), ack("1", None, 5)],
            expected: ContractSnapshot {
                status: Status::Running,
                dispatches: 1,
                completed: None,
                contact: ContactState::Connected,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&["Demo run started"]),
            },
        },
        ScenarioFixture {
            name: "ordinary completion",
            source: "tests/receipt_contract/cases.json",
            events: vec![
                start("1", 0),
                step("1", 1000),
                step("1", 2000),
                step("1", 3000),
                step("1", 4000),
                Event::Finish,
            ],
            expected: ContractSnapshot {
                status: Status::Completed,
                dispatches: 1,
                completed: Some(4),
                contact: ContactState::Connected,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&[
                    "Demo run started",
                    "Step 1 completed",
                    "Step 2 completed",
                    "Step 3 completed",
                    "Step 4 completed",
                    "Run complete",
                ]),
            },
        },
    ]
}

/// Encodes the 13 canonical scenarios from `tests/crew_contact.cjs`,
/// `tests/crew_workspace_model.cjs`, and `tests/receipt_contract/cases.json`.
pub fn canonical_contact_fixtures() -> Vec<ScenarioFixture> {
    vec![
        ScenarioFixture {
            name: "continue",
            source: "tests/crew_workspace_model.cjs",
            events: vec![start("1", 0), step("1", 1500), report_in_flight("1", 1)],
            expected: ContractSnapshot {
                status: Status::Running,
                dispatches: 1,
                completed: Some(1),
                contact: ContactState::Connected,
                current_in_flight: Some(1),
                last_reported_in_flight: Some(1),
                observations: obs(&["Demo run started", "Step 1 completed"]),
            },
        },
        ScenarioFixture {
            name: "pending",
            source: "tests/crew_workspace_model.cjs",
            events: vec![
                start("1", 0),
                step("1", 1500),
                report_in_flight("1", 1),
                stop(1700),
                step("1", 2200),
                start("2", 2500),
            ],
            expected: ContractSnapshot {
                status: Status::HaltRequested,
                dispatches: 1,
                completed: Some(1),
                contact: ContactState::Connected,
                current_in_flight: Some(1),
                last_reported_in_flight: Some(1),
                observations: obs(&[
                    "Demo run started",
                    "Step 1 completed",
                    "Stop requested by tester",
                ]),
            },
        },
        ScenarioFixture {
            name: "stale",
            source: "tests/crew_workspace_model.cjs",
            events: vec![
                start("1", 0),
                step("1", 1500),
                stop(1700),
                ack("1", None, 2000),
                Event::AckWrongRun {
                    run_id: "2".to_string(),
                    time_ms: 2100,
                },
                ack("1", Some("stale"), 2200),
            ],
            expected: ContractSnapshot {
                status: Status::HaltRequested,
                dispatches: 1,
                completed: Some(1),
                contact: ContactState::Connected,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&[
                    "Demo run started",
                    "Step 1 completed",
                    "Stop requested by tester",
                ]),
            },
        },
        ScenarioFixture {
            name: "confirmed",
            source: "tests/crew_workspace_model.cjs",
            events: vec![
                start("1", 0),
                step("1", 1500),
                stop(1700),
                ack("1", Some("stop-1"), 5000),
            ],
            expected: ContractSnapshot {
                status: Status::HaltConfirmed,
                dispatches: 1,
                completed: Some(1),
                contact: ContactState::Connected,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&[
                    "Demo run started",
                    "Step 1 completed",
                    "Stop requested by tester",
                    "Matching simulated acknowledgment received",
                ]),
            },
        },
        ScenarioFixture {
            name: "loss-unreported",
            source: "tests/crew_contact.cjs",
            events: vec![start("1", 0), stop(10), loss("1", 14)],
            expected: ContractSnapshot {
                status: Status::ContactLost,
                dispatches: 1,
                completed: None,
                contact: ContactState::Lost,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&[
                    "Demo run started",
                    "Stop requested by tester",
                    "Contact lost; current activity unknown",
                ]),
            },
        },
        ScenarioFixture {
            name: "loss-zero",
            source: "tests/crew_contact.cjs",
            events: vec![
                start("1", 0),
                report_completed("1", 0),
                report_in_flight("1", 0),
                stop(10),
                loss("2", 12),
                loss("1", 14),
                step("1", 20),
                start("2", 22),
            ],
            expected: ContractSnapshot {
                status: Status::ContactLost,
                dispatches: 1,
                completed: Some(0),
                contact: ContactState::Lost,
                current_in_flight: None,
                last_reported_in_flight: Some(0),
                observations: obs(&[
                    "Demo run started",
                    "Stop requested by tester",
                    "Contact lost; current activity unknown",
                ]),
            },
        },
        ScenarioFixture {
            name: "loss-one",
            source: "tests/crew_contact.cjs",
            events: vec![
                start("1", 0),
                step("1", 5),
                report_in_flight("1", 1),
                stop(10),
                loss("2", 12),
                loss("1", 14),
                step("1", 20),
                start("2", 22),
            ],
            expected: ContractSnapshot {
                status: Status::ContactLost,
                dispatches: 1,
                completed: Some(1),
                contact: ContactState::Lost,
                current_in_flight: None,
                last_reported_in_flight: Some(1),
                observations: obs(&[
                    "Demo run started",
                    "Step 1 completed",
                    "Stop requested by tester",
                    "Contact lost; current activity unknown",
                ]),
            },
        },
        ScenarioFixture {
            name: "reconnect",
            source: "tests/crew_contact.cjs",
            events: vec![
                start("1", 0),
                step("1", 5),
                stop(10),
                loss("1", 14),
                Event::AckCurrent { time_ms: 25 },
            ],
            expected: ContractSnapshot {
                status: Status::ContactLost,
                dispatches: 1,
                completed: Some(1),
                contact: ContactState::Lost,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&[
                    "Demo run started",
                    "Step 1 completed",
                    "Stop requested by tester",
                    "Contact lost; current activity unknown",
                ]),
            },
        },
        ScenarioFixture {
            name: "reconnect-wrong-run",
            source: "tests/crew_contact.cjs",
            events: vec![
                start("1", 0),
                stop(10),
                loss("1", 14),
                Event::AckWrongRun {
                    run_id: "2".to_string(),
                    time_ms: 25,
                },
            ],
            expected: ContractSnapshot {
                status: Status::ContactLost,
                dispatches: 1,
                completed: None,
                contact: ContactState::Lost,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&[
                    "Demo run started",
                    "Stop requested by tester",
                    "Contact lost; current activity unknown",
                ]),
            },
        },
        ScenarioFixture {
            name: "reconnect-wrong-request",
            source: "tests/crew_contact.cjs",
            events: vec![
                start("1", 0),
                stop(10),
                loss("1", 14),
                ack("1", Some("wrong-request"), 25),
            ],
            expected: ContractSnapshot {
                status: Status::ContactLost,
                dispatches: 1,
                completed: None,
                contact: ContactState::Lost,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&[
                    "Demo run started",
                    "Stop requested by tester",
                    "Contact lost; current activity unknown",
                ]),
            },
        },
        ScenarioFixture {
            name: "reconnect-preloss-ack",
            source: "tests/crew_contact.cjs",
            events: vec![
                start("1", 0),
                ack("1", Some("stop-1"), 5),
                stop(10),
                loss("1", 14),
                ack("1", Some("stop-1"), 25),
            ],
            expected: ContractSnapshot {
                status: Status::ContactLost,
                dispatches: 1,
                completed: None,
                contact: ContactState::Lost,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&[
                    "Demo run started",
                    "Stop requested by tester",
                    "Contact lost; current activity unknown",
                ]),
            },
        },
        ScenarioFixture {
            name: "reconnect-confirmed",
            source: "tests/crew_contact.cjs",
            events: vec![
                start("3", 0),
                stop(1),
                ack("3", Some("stop-3"), 2),
                loss("3", 3),
            ],
            expected: ContractSnapshot {
                status: Status::HaltConfirmed,
                dispatches: 1,
                completed: None,
                contact: ContactState::Connected,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&[
                    "Demo run started",
                    "Stop requested by tester",
                    "Matching simulated acknowledgment received",
                ]),
            },
        },
        ScenarioFixture {
            name: "reconnect-sequence",
            source: "tests/crew_workspace_model.cjs",
            events: vec![
                start("1", 0),
                step("1", 1500),
                stop(1700),
                ack("1", Some("stale"), 2200),
                ack("1", Some("stop-1"), 5000),
                start("2", 6000),
                step("1", 7000),
                step("2", 7000),
                step("2", 8000),
                step("2", 9000),
                step("2", 10000),
            ],
            expected: ContractSnapshot {
                status: Status::Completed,
                dispatches: 2,
                completed: Some(4),
                contact: ContactState::Connected,
                current_in_flight: None,
                last_reported_in_flight: None,
                observations: obs(&[
                    "Demo run started",
                    "Step 1 completed",
                    "Step 2 completed",
                    "Step 3 completed",
                    "Step 4 completed",
                    "Run complete",
                ]),
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_cases_json_fixtures_pass_parity() {
        let fixtures = cases_json_fixtures();
        assert_eq!(fixtures.len(), 7);
        let reports = run_parity_suite(&fixtures);
        for report in &reports {
            assert!(report.passed, "parity failure:\n{report}");
        }
    }

    #[test]
    fn all_canonical_contact_fixtures_pass_parity() {
        let fixtures = canonical_contact_fixtures();
        assert_eq!(fixtures.len(), 13);
        let reports = run_parity_suite(&fixtures);
        for report in &reports {
            assert!(report.passed, "parity failure:\n{report}");
        }
    }

    #[test]
    fn counterexample_invented_completion_produces_parity_diff() {
        let fixtures = canonical_contact_fixtures();
        let reports = run_parity_with_evaluator(&fixtures, |events| {
            let mut snap = evaluate_reference(events);
            // Injected drift: invent an extra completion after stop/loss.
            if snap.status == Status::HaltRequested || snap.status == Status::ContactLost {
                snap.completed = Some(snap.completed.unwrap_or(0) + 1);
            }
            snap
        });

        let pending_report = reports
            .iter()
            .find(|r| r.scenario == "pending")
            .expect("pending fixture must exist");
        assert!(!pending_report.passed);
        assert!(
            pending_report
                .diffs
                .iter()
                .any(|d| d.field == "completed" && d.expected == "Some(1)" && d.actual == "Some(2)"),
            "expected completed diff on pending, got: {:?}",
            pending_report.diffs
        );
    }

    #[test]
    fn counterexample_false_confirmation_on_stale_ack_produces_parity_diff() {
        let fixtures = canonical_contact_fixtures();
        let reports = run_parity_with_evaluator(&fixtures, |events| {
            let mut snap = evaluate_reference(events);
            // Injected drift: treat a stale ack as confirming halt.
            if events.iter().any(|e| {
                matches!(
                    e,
                    Event::Ack {
                        request: Some(req),
                        ..
                    } if req == "stale"
                )
            }) && snap.status == Status::HaltRequested
            {
                snap.status = Status::HaltConfirmed;
            }
            snap
        });

        let stale_report = reports
            .iter()
            .find(|r| r.scenario == "stale")
            .expect("stale fixture must exist");
        assert!(!stale_report.passed);
        assert!(
            stale_report.diffs.iter().any(|d| {
                d.field == "status"
                    && d.expected == "halt_requested"
                    && d.actual == "halt_confirmed"
            }),
            "expected status diff on stale, got: {:?}",
            stale_report.diffs
        );
    }

    #[test]
    fn counterexample_stale_in_flight_count_on_loss_produces_parity_diff() {
        let fixtures = canonical_contact_fixtures();
        let reports = run_parity_with_evaluator(&fixtures, |events| {
            let mut snap = evaluate_reference(events);
            // Injected drift: retain last_reported_in_flight in current_in_flight after contact loss.
            if snap.status == Status::ContactLost {
                snap.current_in_flight = snap.last_reported_in_flight;
            }
            snap
        });

        let loss_one_report = reports
            .iter()
            .find(|r| r.scenario == "loss-one")
            .expect("loss-one fixture must exist");
        assert!(!loss_one_report.passed);
        assert!(
            loss_one_report.diffs.iter().any(|d| {
                d.field == "current_in_flight" && d.expected == "None" && d.actual == "Some(1)"
            }),
            "expected current_in_flight diff on loss-one, got: {:?}",
            loss_one_report.diffs
        );
    }

    #[test]
    fn counterexample_second_dispatch_after_stop_produces_parity_diff() {
        let fixtures = canonical_contact_fixtures();
        let reports = run_parity_with_evaluator(&fixtures, |events| {
            let mut snap = evaluate_reference(events);
            // Injected drift: count a start() attempt made while halt_requested or contact_lost.
            let extra_starts = events
                .iter()
                .filter(|e| matches!(e, Event::Start { run_id, .. } if run_id == "2"))
                .count() as u64;
            if matches!(snap.status, Status::HaltRequested | Status::ContactLost) && extra_starts > 0
            {
                snap.dispatches += extra_starts;
            }
            snap
        });

        let pending_report = reports
            .iter()
            .find(|r| r.scenario == "pending")
            .expect("pending fixture must exist");
        assert!(!pending_report.passed);
        assert!(
            pending_report
                .diffs
                .iter()
                .any(|d| d.field == "dispatches" && d.expected == "1" && d.actual == "2"),
            "expected dispatches diff on pending, got: {:?}",
            pending_report.diffs
        );
    }
}
