# Manual UI Acceptance Script — Plan Preview & Consent Boundary (`NEON-B23-RETURN-PACK-06` Stage C)

> **Scope Note:** Native desktop UI interactions have **not** been exercised on this seat (F-NEON-01); Astra executes this script against the combined Build 23 desktop candidate. This lane is strictly separate from downstream Stop/receipt logic (owned by fSol).

Machine-readable fixture: `fixtures/operator_journey_v1.json` (generated and verified by `operator_journey_pack.py`).

## Keyboard & Pointer Acceptance Cases
1. **Preview -> Cancel (`proposed_integration_safety_check`)**
   - Action: Open plan preview for `seat-alpha` / `run-001`, verify ordered read-only steps `[step-inspect, step-validate, step-preview]` and simulated/not-executed banner, then activate **Cancel** (click or `Escape`).
   - Expected: Consent state clears (`consent=null`), zero steps admitted (`admitted_step_aliases=[]`), no execution triggered.
2. **Preview -> Edit -> Stale Approval Refused (`reference_semantics`)**
   - Action: Preview `seat-alpha` / `run-002` at revision `1`, edit the plan (bumping `current_revision=2`), attempt to submit prior rev-1 consent.
   - Expected: Refused with reason `stale_consent` (exit `2`), `controller_eligible=false`, `Step Count: 0`, zero admitted steps, no execution.
3. **Unchanged Re-Preview -> Explicit Approval Accepted (`reference_semantics`)**
   - Action: Re-preview unchanged `seat-alpha` / `run-003` at revision `1`, explicitly approve via keyboard (`Tab` -> `Enter`) or pointer click.
   - Expected: `status=accepted_simulated` (exit `0`), `controller_eligible=true`, ordered aliases `[step-inspect, step-validate, step-preview]`, banner still shows `simulated=true`, `executed=false`, `execution_triggered=false`, `live_action_authorized=false`.
4. **Change Selected Seat/Run Before Approval (`proposed_integration_safety_check`)**
   - Action: Preview `seat-alpha`, switch selected seat to `seat-beta` (`run-004` reordered or `run-005` same-count substituted alias), attempt to submit `seat-alpha` consent.
   - Expected: Refused with `plan_order_or_content_mismatch` (exit `2`), zero admitted steps, no raw alias echo, no execution.
5. **Close / Reopen -> No Automatic Approval (`proposed_integration_safety_check`)**
   - Action: Close preview dialog/window for `seat-alpha` / `run-006`, reopen the same saved plan.
   - Expected: Preview opens unapproved (`consent=null`), refuses automatic admission (`invalid_consent_type`, exit `2`), requires fresh explicit approval; zero steps admitted and no execution.
