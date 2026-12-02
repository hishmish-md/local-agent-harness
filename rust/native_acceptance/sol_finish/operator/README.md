# Finish-through-release, Stage 1: operator evidence

This acceptance runner directly compiles the pinned native `Flow`, uses the existing model-reply gate and consent fixture API, and projects receipts with `pw_receipt`. It does not implement a new queue, authorize actions, or run a product build. `contracts.json` ties the consumed interfaces to their exact source bytes at predecessor `594a45f96c84e3c0d7207ba55d40275796712f8d`. Do not override an interface pin to imply compatibility with a later adapter.

## Nonmutating fixture and parser tests

From a clean checkout with original LF bytes, at the repo root, use Python 3.11+ and a local Rust toolchain with the locked crates already cached. Set `CARGO_TARGET_DIR` outside the checkout. Commands:

```sh
cargo run --quiet --locked --offline --manifest-path rust/native_acceptance/sol_finish/operator/Cargo.toml -- --self-test
cargo test --locked --offline --manifest-path rust/native_acceptance/sol_finish/operator/Cargo.toml
python -B -m unittest discover -s rust/native_acceptance/sol_finish/operator -v
python -B -m rust.native_acceptance.sol_finish.operator.bind
```

Expected exits: `0`, `0`, `0`, `3`. The last means `not_evaluated/missing_prerequisites`. `--self-test` uses only invented model output, receipt bytes and test-only state. `--project` reads a single bounded receipt from stdin and returns fixed fields: status, number of dispatches, reported completion, and current and last reported activity. Null stays distinct from zero. It emits neither raw receipt nor the parser's error text. An exit `2` is a refusal, with no underlying paths or payload. A normal projection/reparse is not reopening a saved receipt in a fresh instance of the native app.

- No write: malformed, duplicate-key or reordered output, an unapproved plan, wrong-seat/stale approval, changed digest, discarded preview, or failed dispatch before contact is available. Cross-seat is two scoped Flow instances with unique generations, as in the pinned host. The pre-send loss test exercises `NativeStopAdapter`, not the Win32 consent screen.
- Sent, result unknown: after the first simulated dispatch, contact loss blocks advancement and leaves current activity and completion unknown, even with an earlier count. Stop cancels the pending second step; a stale epoch, wrong run or wrong request does not confirm it. Matching ACK confirms the simulated Stop; subsequent loss does not erase that earlier ACK. There is no retry.
- Observed effect: the normal fixture has two ordered dispatches and two before/after changes in a separate **in-memory** sink. The canonical receipt still does not report completion. These effects are not product actions, actual QAT inference, UI persistence, or a guest isolation observation.

## Astra-only private Stage 1 normal journey

Prerequisites: the independently approved package, relocated staged directory, source revision, staged inventory, exact app executable, external model digest/revision, and verified adapter/runtime. Use a disconnected disposable Windows guest with a throwaway profile, never a host profile, writable host share or unapproved app. Keep private files and hashes out of logs and issue comments. Offline build this small `sol-operator-evidence` projector from this checkpoint using the locked manifest above; pin its exact executable separately. Never substitute the product executable for the projector. The binder launches only this pinned helper with one constant `--project` argument; it never launches the package/app or model. The tested product run is a separate operator action.

Before the run, independently record the plan and its digest, allocate fresh case and orchestration run IDs, and record the actual source build/package reconciliation. An app-native run identifier may be generated after approval; bind it to these pre-run IDs in the private witness notes, not by guessing from the receipt filename. The normal v1 binder covers a single one-generation journey; run adverse fixtures separately. The native format omits seat/run in saved bytes and does not recover those IDs after restart, so association comes from the independently witnessed origin, not the renderer or SHA alone.

1. Astra launches the approved relocated app in the disposable guest. Set `CREW_GGUF_MODEL` to the approved local file and `CREW_GEMMA_TRACE` to a fresh guest-local trace path before launch. Use the exact package's documented launcher/setup. Request one generation; observe the ordered preview and no dispatch before matching explicit consent. Approve once and explicitly advance the second simulated step. Keep the QAT trace separate from the guest isolation trace. Existing `rust/test_relocated_flow.py <exe> --model <model> --advance --trace <fresh-trace>` is an optional independent smoke check; it deletes its disposable profile and does not retain the receipt bytes needed here. Do not fill missing witness inputs from that smoke check alone.
2. Record the native receipt from the witnessed run, pin its exact bytes, close the app, then reopen that exact receipt via the saved receipt UI in a fresh process of the same app. Separately read back and retain those bytes after the successful observed reopen. Do not synthesize a witness by copying a prior report; a second buffer alone does not attest to UI readback. Keep the saved and reopen captures as two distinct local regular files. Pin the actual trace, isolation observation and final witness record. The binder checks equality of captures, not provenance or chronology without the independent witness.
3. From the repo root on the approved private observer machine/guest, verify the inputs:

```powershell
python -B -m rust.native_acceptance.sol_finish.operator.bind --guest-opt-in `
  --plan '<pre-run-plan>' --plan-sha256 '<pre-run-plan-sha256>' --case-id '<pre-run-case-id>' --run-id '<pre-run-run-id>' `
  --package '<approved-package>' --staged '<relocated-staged-directory>' --model '<approved-model>' `
  --projector '<approved-stage-1-helper.exe>' --observation '<witness-record>' --observation-sha256 '<witness-record-sha256>' `
  --trace '<qat-trace>' --isolation-trace '<guest-isolation-trace>' --saved '<saved-capture>' --reopened '<post-reopen-capture>'
```

Plan v1 exact keys: `schema_version` (integer `1`), `mode` (`observed_private`), `case_id`, `run_id` (distinct fresh 32-character lowercase hex), `seat` (one of `Coder`, `Chief`, `Researcher`, `Auditor`), `source_revision` and `contract_revision` (full Git SHA), `package_sha256`, `inventory_sha256`, `app_sha256`, `model_sha256`, `projector_sha256` and `model_revision` (full pinned snapshot SHA). The approved source must already exist locally with the same consumed product-interface bytes. The staging inspector verifies the existing installed-stage membership, DLL pins and supported descriptor; the raw package digest and staged inventory are separately pinned. The collection procedure must establish the relocation relationship and source-build identity; matching bytes alone do not prove where a process ran.

Witness v1 exact keys: `schema_version`, `mode`, `plan_sha256`, `case_id`, `run_id`, `seat`, `app_sha256`, `trace_sha256`, `isolation_trace_sha256`, `saved_sha256`, `reopened_sha256`, `ordered_preview`, `matching_consent`, `fresh_process_reopen`, `guest_disconnected`. The last four are independently observed Booleans. Never backfill them or substitute a fixture or timer event. `bind.py` composes the guest collector's local directory guard and encoding, the Setup pinned reader, and the release inventory inspector, without changing any of them. The positive trace requires all fixed model-load, generate, validation, preview, dispatch and save events in order; file presence and hashes are not inference proof.

Exit `0`, `private_observations_consistent`, means the supplied materials reconcile. It is not independent guest/network attestation or an installer/release verdict. No approved real QAT/guest input was used for this checkpoint. Exit `2` is refusal; exit `3` means missing prerequisites or missing required witness facts. Keep the public handoff to verdicts, counts, source pins and commands.
