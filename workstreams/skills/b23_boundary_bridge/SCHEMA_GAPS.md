# Cross-Branch Schema Representation Gaps (`b23_boundary_bridge_contract_v1`)

Both source modules are frozen and unmodified:
- F-NEON-01 producer: `workstreams/skills/rust_plan_parity/` (`plan_controller_input_v1`, base `5506e1085a3a82ce987425706dd426858a11c425`)
- fSol consumer: `workstreams/experience/rust_receipt_replay/` (`receipt-replay.v1` -> `receipt-view.v1`, pinned `5ea1f26b87f71c3db6e843e03c189668bf5fb913`)

Where the two schemas cannot represent the same fact, this bridge documents the gap and **fails closed** rather than extending product policy or fabricating missing evidence.

## 1. `GAP-01-SEAT-RUN-IDENTITY` — No Seat/Run Scope in Plan Output
- **Mismatch:** `plan_controller_input_v1` carries `skill_id`, `approved_revision`, and `plan_fingerprint`, but no `seat_id` or `run_id`. `receipt-replay.v1` requires explicit `seat` and `run` on every TSV event line and CLI call (`--stdin SEAT RUN`).
- **Fail-Closed Rule:** The bridge requires an explicit `(seat_id, run_id)` binding on the bridge fixture and verifies that every scoped observation in the independently supplied controller stream matches that exact `(seat_id, run_id)`. Any seat switch, run switch, or cross-seat/cross-run observation mismatch fails closed (`refused_seat_run_mismatch` or `refused_replay_unavailable`).

## 2. `GAP-02-ELIGIBILITY-NOT-DISPATCH` — Eligibility Cannot Prove Execution
- **Mismatch:** `plan_controller_input_v1` always enforces `simulated=true`, `executed=false`, `execution_triggered=false`, `live_action_authorized=false`. `receipt-replay.v1` has no `plan_eligible` or `consent_approved` event kind; it only projects controller-observed lifecycle events (`run_started`, `halt_requested`, `halt_acknowledged`, `step_count_reported`, `run_completed`, `contact_lost`, `reconnected`).
- **Fail-Closed Rule:** Step 1 (`rust_plan_parity`) yields eligibility only. Step 2 (`rust_receipt_replay`) runs only when independently supplied synthetic controller observations exist. If controller observations are absent, the bridge reports `unknown_no_controller_evidence` and never fabricates `run_started`, `run_completed`, or execution claims. Any fixture asserting `executed=true` or `dispatch_admitted=true` without matching Step 1 + Step 2 evidence fails closed (`refused_false_execution_claim`).

## 3. `GAP-03-STEP-ALIAS-VOCABULARY` — Incompatible Step Identifier Spaces
- **Mismatch:** `plan_controller_input_v1` emits planner `step_id` values (e.g. `step-inspect`, `step-validate`, `step-preview`), while `receipt-replay.v1` restricts `simulated_step_observed` strictly to `{alpha, bravo, charlie, delta}` (recorded only after the first `halt_requested`).
- **Fail-Closed Rule:** The bridge never rewrites or guesses step identity across schemas. Plan-side same-count step-alias swaps are caught by `rust_plan_parity` (`plan_order_or_content_mismatch`, exit `2`); replay-side same-count alias swaps (e.g. `alpha` -> `delta`) are caught by exact ordered `steps` comparison against expected view output.

## 4. `GAP-04-CONSENT-VS-STOP-CORRELATION` — Disjoint Correlation Tokens
- **Mismatch:** `plan_controller_input_v1` binds `approved_revision` and SHA-256 `plan_fingerprint`; `receipt-replay.v1` binds `request_id` and optional `epoch` on `halt_requested` / `halt_acknowledged`.
- **Fail-Closed Rule:** Consent approval never proves Stop confirmation. A fixture claiming Stop confirmation is rejected (`refused_false_stop_confirmation`) unless `rust_receipt_replay` itself projects `stop=acknowledged` for the exact `(seat_id, run_id)` (so wrong seat, wrong run, wrong request/epoch, or tied ACK+loss cannot pass as confirmed Stop).
