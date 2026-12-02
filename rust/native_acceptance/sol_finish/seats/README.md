# Finish-through-release, Stage 2: four seats and guest evidence

Base and consumed operator runner: `e872932eee00d27ecb8c6af4fc54788063dbff66`. The runner retains the Stage 1 source contract at `594a45f96c84e3c0d7207ba55d40275796712f8d` and uses Stage 1's existing verification, model/runtime inventory checks, ordered QAT trace and receipt projection; it does not launch the candidate, query a network, execute a tool selected by the model or alter any outside state. The only executable it launches is a separately approved Stage 1 projector with `--project` and a bounded receipt on stdin.

## Public replay (Windows/Git Bash)

Use a clean LF checkout containing both revisions (for a shallow checkout use depth at least 3), cached locked Rust dependencies, Python 3.11 or newer and an absolute `CARGO_TARGET_DIR` outside the checkout. From the repository root:

```sh
op=rust/native_acceptance/sol_finish/operator
seats=rust/native_acceptance/sol_finish/seats
mod=rust.native_acceptance.sol_finish.seats.verify
cargo build --locked --offline --manifest-path "$op/Cargo.toml"
helper="$CARGO_TARGET_DIR/debug/sol-operator-evidence.exe"
pin=$(python -B -c 'from hashlib import sha256; from pathlib import Path; import sys; print(sha256(Path(sys.argv[1]).read_bytes()).hexdigest())' "$helper")
python -B -m "$mod" --self-test --projector "$helper" --projector-sha256 "$pin"
python -B -m unittest discover -s "$seats" -v
python -B -m "$mod"
```

On success, exits are `0`, `0`, `0`, `3` for build, self-test, unit suite and no-input invocation. Without a projector the self-test exercises identity but labels the count cases not evaluated. With the helper the checkout executes the real Stage 1 projector on two inert contact-loss receipts. Unreported historical activity (`null`, the contract's required placeholder) differs from explicitly reported historical zero; current activity and completion remain unknown in both. A physically omitted required JSON key is not valid input. Case/run/seat/profile identity is checked separately from content. The two identity controls hold receipt payload bytes constant and change only seat or run, respectively. Integration tests use distinct on-disk synthetic captures with identical bytes and deny a cross-seat hard link; model inventory and projector invocation are mocked in that integration test, not in the count controls. These tests are neither actual QAT nor network or app-profile isolation.

## Astra-only private replay

Use a newly isolated, disconnected Windows guest, a disposable operator profile, no writable host share, and the approved relocated release candidate/runtime and model. From a separately authorized connected control environment, establish that the approved private test endpoint can be reached. Verify network disablement in guest configuration and observe a denied attempt to that same test endpoint from the disconnected guest; an unreachable endpoint, unperformed check or timeout alone is not proof. Do not re-enable networking for the candidate or change host policies. The independent witness must also observe the actual process/relocated app bound to each intended disposable profile and check that it cannot see a different profile's inert receipt marker through the scoped app journey. Do not browse real profiles. Track these observations and the connected control separately in `isolation.trace`; this verifier hashes the trace and binds the witness, it does not interpret the external recording as hypervisor proof. Record any limitation honestly and leave a required fact false if not observed.

Use the Stage 1 operator guide for each of `Coder`, `Chief`, `Researcher`, `Auditor` in that order. Use one relocated app/runtime and approved model with four distinct throwaway profiles and unique IDs. Follow the pinned app's supported profile and receipt paths; the four slot folders below hold captures, not app profiles. Allocate all case, run and profile IDs and pin all Stage 1 plans and the top plan before any private journey. Do not backfill. In each profile, use only the same invented work request, explicitly approve the matching ordered preview, advance, save, close and reopen the exact receipt in a fresh process. Take two distinct captures per seat from those observations, not a copied first report; identical bytes are valid when provenance is independently witnessed. The native format does not itself record seat/run. Record the app identity and the correspondence of the fresh-process readback to the planned seat/run/profile independently. Pin the Stage 1 observations and combined witness after the run.

Use this fixed input layout under a private fixed-drive directory: `plan.json`, `witness.json`, `isolation.trace`, `candidate.zip`, `staged/`, `model.gguf`, `projector.exe`, and `seat-1/` through `seat-4/`, each containing `plan.json`, `observation.json`, `qat.trace`, `saved.json`, `reopened.json`. Per-seat filenames describe captures, not native receipt location. The verifier refuses linked/reused capture files. As in Stage 1, use stable guest-local inputs under the operator's exclusive control, not paths writable by an untrusted process. Stage 1 validates every supplied run separately, including hashing shared immutable inputs; it never reruns the app.

Top `plan.json` v1 exact fields: `schema_version` (integer `1`), `mode` (`observed_private`), `stage1_revision` (SHA above), `rows`, `source_revision`, `contract_revision`, `package_sha256`, `inventory_sha256`, `app_sha256`, `model_sha256`, `model_revision`, `projector_sha256`. Shared fields must equal the corresponding fields in each Stage 1 plan, including external model snapshot, approved staged inventory and runtime pins from the source. Each plan row has `seat`, `case_id`, `run_id`, `profile_id`, `plan_sha256`. All 12 IDs are distinct 32-character lowercase hex. The row pin is for the corresponding Stage 1 plan, not for a path from the witness.

Top `witness.json` v1 exact fields: `schema_version`, `mode`, `plan_sha256`, `isolation_trace_sha256`, `rows`, and Boolean facts `connected_control_reached_target`, `guest_outbound_denied`, `app_profile_bound`, `no_cross_profile_read`, `network_disabled`. Each witness row has `seat`, `case_id`, `run_id`, `profile_id`, `observation_sha256`, `saved_sha256`. The corresponding Stage 1 observation uses the same saved and isolation hashes. For a different profile, a different run with the same bytes or an incomplete witness, do not reuse the first result.

Run from the pinned repository root with the independently trusted pins:

```powershell
python -B -m rust.native_acceptance.sol_finish.seats.verify --guest-opt-in `
  --root '<private-evidence-root>' --plan-sha256 '<approved-pre-run-plan-pin>' `
  --witness-sha256 '<independent-observer-witness-pin>'
```

Exit `0 private_observations_consistent` binds all four normal journeys and the independent witness; it is not new observation or release approval. Exit `2 refused` is a malformed/contradictory input; `3 not_evaluated` is missing prerequisites. Live zero-count behavior is explicitly not evaluated by the normal journey. Retain separate adverse observation if a later approved native interface can produce this value; never import a fixture as if it were a fresh app receipt. Do not post private evidence, digests, model files, endpoint or paths.