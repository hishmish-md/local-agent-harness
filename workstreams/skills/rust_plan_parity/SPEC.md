# Rust Plan-Preview & Consent-Validation Boundary Specification (`rust_plan_parity_v1`)

Base reference commit: `014b5f54c2e01d2c1f04d2c2af61e3a4a2edddab` (`friend/neon-controller-review`).
Reference Python modules (read-only, unmodified):
- `workstreams/skills/offline_dryrun_plan/planner.py`
- `workstreams/skills/dryrun_plan_envelope/envelope.py`
- `workstreams/skills/plan_dryrun_checks/validator.py`
- `workstreams/skills/plan_dryrun_checks/consent_check.py`
- `workstreams/skills/plan_preview_card/preview_card.py`
- `workstreams/skills/plan_controller_contract/contract.py`

## 1. Input Schemas
1. **Plan Envelope (`dryrun_plan_envelope_v1`):**
   - Must be a JSON object with exact keys: `schema`, `schema_version`, `planner_schema`, `alias`, `status`, `exit_code`, `simulated`, `executed`, `execution_mode`, `skill_id`, `reason`, `steps`.
   - Invariants: `simulated === true`, `executed === false`, `execution_mode == "simulated_not_executed"`, `schema == "dryrun_plan_envelope_v1"`, `schema_version === 1` (strict integer, not bool), `planner_schema == "offline_dryrun_plan_v1"`.
   - `alias` must be in the fixed allowlist: `valid`, `reordered`, `refused_unknown_target`, `refused_duplicate_step`, `refused_empty_steps`, `refused_extra_field`.
   - If `status == "refused"`: `exit_code === 2` and `steps == []` -> refused as `envelope_refused` (otherwise `invalid_status`).
   - If `status == "ok"`: `exit_code === 0`, `reason == "none"`, `skill_id` non-empty string, `steps` non-empty array.
   - Each step object must have exact keys `{order, step_id, kind, target, mode}` with strict int `order > prev_order` (starting > 0), non-empty unique `step_id`, `kind` in `{inspect_manifest, validate_schema, preview_output}`, `target` in `{fixture://skill/manifest, fixture://skill/schema, fixture://skill/preview}`, `mode == "read_only"`, and unique `(kind, target)` pair.
2. **Synthetic Consent (`synthetic_plan_consent_v1`):**
   - Must be a JSON object with exact keys: `consent_schema`, `approved_fingerprint`, `approved_revision`, `scope`, `live_actions_allowed`.
   - Invariants: `live_actions_allowed === false`, `scope == "simulated_dryrun_only"`, `consent_schema == "synthetic_plan_consent_v1"`, strict positive int `approved_revision >= 1`, `approved_revision === current_revision`, non-empty string `approved_fingerprint`.
3. **`current_revision`:** strict positive integer (`>= 1`, not bool).

## 2. Order, Identity, and Consent Binding
- Canonical plan fingerprint = lowercase hex SHA-256 of compact UTF-8 JSON (`separators=(",", ":")`, preserved key order) of:
  `{schema, schema_version, planner_schema, skill_id, simulated, executed, execution_mode, steps: [[order, step_id, kind, target, mode], ...]}`.
- Step order, step IDs, kinds, targets, and modes are all bound into the digest. Reordering steps or substituting any single `step_id` while keeping step count unchanged alters the digest and must be rejected with `plan_order_or_content_mismatch`.
- Digest comparison uses constant-time equality (`hmac.compare_digest` in Python; fixed-time byte comparison in Rust).

## 3. Output Schemas & Eligibility vs Execution
1. **Preview Card (`plan_preview_card_v1`):**
   - Ready (`exit 0`): `status="preview_ready"`, `advisory="review_simulated_steps_only"`, `reason="none"`, `step_count=len(steps)`, ordered `steps`.
   - Refused (`exit 2`): `status="refused"`, `advisory="do_not_proceed_inspect_reason"`, `skill_id=null`, `step_count=0`, `steps=[]`, fixed allowlisted `reason`.
   - Plain-text rendering uses fixed labels and LF line endings.
2. **Controller Input Contract (`plan_controller_input_v1`, `schema_version=1`):**
   - Eligible (`exit 0`): `status="accepted_simulated"`, `controller_eligible=true`, `advisory="simulated_dryrun_input_only"`, `approved_revision=current_revision`, `plan_fingerprint=<64-hex>`, `reason="none"`, ordered `steps`.
   - Rejected (`exit 2`): `status="rejected"`, `controller_eligible=false`, `advisory="do_not_dispatch"`, `skill_id=null`, `approved_revision=null`, `plan_fingerprint=null`, `steps=[]`, fixed allowlisted `reason`.
3. **Non-Execution Invariants (All Outputs):**
   - Always `simulated=true`, `executed=false`, `execution_triggered=false`, `live_action_authorized=false`.
   - Preview readiness and `controller_eligible=true` never trigger execution, host actions, model calls, network calls, or filesystem writes.

## 4. Refusal Precedence, Determinism & No-Echo Semantics
- Envelope validation runs first: `envelope_refused` is preserved; all other envelope validation failures collapse to `invalid_envelope` at the preview/contract boundary.
- Consent validation precedence matches `consent_check.py`: `invalid_revision` -> `invalid_consent_type` -> `live_action_forbidden` (`live_actions_allowed`, then `scope`) -> `extra_consent_field` -> `missing_consent_field` -> `invalid_consent_schema` -> `invalid_revision` (`approved_revision`) -> `stale_consent` -> `plan_order_or_content_mismatch`.
- Refusals sanitize `alias` (only allowlisted aliases survive; unknown strings become `null`) and `reason` (unknown reasons collapse to `invalid_argument`). Raw untrusted strings, secret tokens, and host paths must never appear in stdout or diagnostics.
- Output is deterministic LF-only JSON/text with empty stderr.

## 5. Reference Guarantees vs Stricter CLI Validation & Ambiguities
- **Duplicate JSON keys in raw text:** Python `json.loads` silently overwrites duplicate object keys in a raw JSON string before `dict` validation runs, whereas a strict Rust JSON parser rejects duplicate object keys in raw JSON as malformed input (`invalid_envelope` / `invalid_consent_type`, exit `2`, zero steps). The differential driver explicitly distinguishes parsed-object reference cases from raw-JSON duplicate-key CLI rejection.
- **`step_id` character syntax:** `planner.py` enforces `^[a-z0-9][a-z0-9_-]{0,63}$`, while `validator.py` checks only non-empty unique `str` when validating an already-constructed envelope. The Rust library mirrors `validator.py` on envelope validation so parity matches the Python reference without inventing hidden policy; any non-planner-originated `step_id` remains ineligible unless bound by an exact matching consent fingerprint.
- **Library vs CLI boundary:** The Rust library crate exposes pure in-memory evaluation APIs (`evaluate_preview_card`, `evaluate_controller_input`, `render_preview_text`) independent of any CLI or subprocess. The offline QA CLI only parses stdin/arguments, invokes the library, prints LF-only output, and exits `0` or `2`.
