# Build 23 Cross-Branch Boundary Bridge (`b23_boundary_bridge`)

Offline cross-branch integration harness for `F-NEON-01 / NEON-B23-BOUNDARY-BRIDGE-07` (`source=7279472922`).
Sits between F-NEON-01 plan output (`workstreams/skills/rust_plan_parity/`) and fSol replay input (`workstreams/experience/rust_receipt_replay/`) using the actual predecessor Rust CLIs from separate explicit checkout paths.

## Pinned Revisions & Files
- Neon producer base SHA: `5506e1085a3a82ce987425706dd426858a11c425` (branch `friend/neon-boundary-bridge`)
- fSol consumer pinned SHA: `5ea1f26b87f71c3db6e843e03c189668bf5fb913` (unmodified, separate checkout path)
- `contract_v1.json` — Compact machine-readable cross-branch interface contract
- `SCHEMA_GAPS.md` — Documented schema representation gaps and fail-closed rules
- `fixtures/positive_bridge_v1.json` — Positive two-step synthetic journey fixture
- `fixtures/mismatched_seat_run_v1.json` — Deliberately mismatched seat/run fixture
- `bridge_runner.py` — Revision-pinned CLI bridge driver (Python stdlib + `cargo run --locked --offline`)
- `test_boundary_bridge.py` — Positive, adversarial mutation, false-execution, false-Stop, and revision-refusal tests

## Offline Reproduction (Separate Fresh Clones, `PYTHONPATH` Unset)
```sh
# 1. Run positive and mismatched fixtures via bridge_runner.py
env -u PYTHONPATH python -B "$NEON_CLONE/workstreams/skills/b23_boundary_bridge/bridge_runner.py" \
  --neon-repo "$NEON_CLONE" --fsol-repo "$FSOL_CLONE" \
  --fixture "$NEON_CLONE/workstreams/skills/b23_boundary_bridge/fixtures/positive_bridge_v1.json"

# 2. Run full integration + adversarial mutation suite (11 tests)
B23_NEON_REPO="$NEON_CLONE" B23_FSOL_REPO="$FSOL_CLONE" \
  env -u PYTHONPATH python -B -m unittest discover -s "$NEON_CLONE/workstreams/skills/b23_boundary_bridge" -v
```

## Scope & Non-Claims
- Unchanged plan + matching consent yields `controller_eligible=true` ONLY; it never proves dispatch or execution.
- Missing controller observations remain `unknown_no_controller_evidence` and are never manufactured.
- Zero edits to `rust_plan_parity/`, `rust_receipt_replay/`, shipping app, or GUI; no model/host actions or release.
