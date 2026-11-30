# Build 23 visible Crew acceptance gate

SOL-B23-OBSERVATION-GATE-07. Run from the repository root with Python 3.10+; enable offline Cargo (Rust 1.87.0 was tested) for raw replay. No Python dependencies. The checker does not start, control, inspect, or extract files from either app package. It compares bounded, redacted observations and, when provided, runs the unchanged offline replay verifier against the exact hash-bound synthetic TSV bytes. The verifier builds only the repo's replay tool in scratch space.

One command exercises the good sample pair and the negative controls, including the real predecessor verifier:

```sh
VISIBLE_CREW_RAW_TESTS=1 python -B -m unittest discover -s workstreams/experience/visible_crew_gate -v
```

Call the evidence checker directly:

```sh
python -B -m workstreams.experience.visible_crew_gate POLICY.json CANONICAL.json CANDIDATE.json --raw CANONICAL.tsv CANDIDATE.tsv
```

Use `-` for a missing capture or a missing raw TSV, or omit `--raw` for both raw inputs. An explicitly missing capture never yields a paired pass. Exit `0` = all checks requested by the policy supported; `1` = one or more failures; `2` = invalid invocation, unreadable supplied input, or invalid JSON schema; `3` = incomplete evidence. The JSON report gives independent verdicts for each side and for the pair. A pair cannot pass a dimension unless both appropriate captures are present and identity checks pass. `native_observations` means the pair has eligible native surface observations, not that behavior checks or native acceptance passed. `physical_input` reports separately; accessibility and programmatic runs do not satisfy it.

## Collecting a genuine pair

1. Astra independently computes SHA-256 on the exact canonical and candidate package artifacts and prepares the policy. Never substitute a source commit for an artifact hash or derive the pins from the two capture files. Use different package hashes and distinct capture IDs. No build path, machine name, user name, profile, live logs or screenshots belong in the JSON. The `fixture-` prefix is reserved for synthetic captures; the supplied JSON uses invented artifact and history digests and is not native evidence.
2. Observe the approved original Build 23 Crew surface before collecting the candidate. Record only the ordered region identifiers from [CONTRACT.md](CONTRACT.md), or `null` if the approved appearance cannot be observed. Validate the visible Crew roster, selected-run section, Stop control and read-only receipt area in the actual user-facing surface. Do not collect from a diagnostic window even if its controls behave the same. This checks a human-recorded layout checklist; screenshot similarity and authenticity are outside the checker.
3. Follow the same pinned seat selection journey on both builds. Use one input origin per pair: physical keyboard/pointer, a genuine accessibility action, or a programmatic command. Do not combine origins in one capture. Record monotonic milliseconds immediately before and after each selection, and compute hashes of stable ordered synthetic histories for all four seats. For an explicitly shared update, hash shared history independently and record the same approved event alias at the same transition on each build. Do not combine shared and private digests or use volatile clocks as history. Change selection to each of the four seats; this checks that the other three private histories do not change.
4. A timed Stop leg records what was observed during its bounded interval, not how a receipt was created. An explicit stale acknowledgment requires the actual attempted ACK event with its scope and sequence; a matching confirmation followed by loss requires separate ordered events. Attach only the redacted, v1 raw replay stream, bind its exact bytes by SHA-256, and record the corresponding sequence and timestamp in each evidence slot. Do not reconstruct raw events from a counter, UI label, screenshot or projected transcript. Use `null` for a receipt case without observable evidence.
5. For persistence, save a synthetic receipt, then invoke the intended read-only reopen path in a separately observed process. Use per-launch aliases (not machine process IDs or paths) and hashes of the saved and reopened receipt bytes. Record those aliases and hashes, the order of observation, and whether reopen was read-only. A timed demo or a second render within the same process cannot fill this slot.

The exact raw oracle is the fixed four-seat fixture adapter at the pinned predecessor, not a general telemetry checker. Normalize synthetic seat/run aliases to that contract consistently at collection time and preserve the evidence order. The published verifier also checks the exact ordered receipts and labels. A genuine export using an unsupported shape or meaning cannot silently substitute for that oracle. Package digests and cross-run evidence are checked against the exported metadata and independently supplied pins; the tool cannot establish collector honesty, physical device activity or native app behavior without those observations.

## Pinned desktop source review

The source-only baseline `d015ea6b1a5d95dbf20a61f7355315764650637f` (draft PR #6) was fetched separately, not merged. In `rust/native_acceptance/win32_driver.py`, the button helper uses `SendMessageW(..., BM_CLICK, ...)`; report it as programmatic, not physical or an accessibility action. `rust/app/src/views/crew_run_panel.rs` exposes baseline synthetic roster snapshots and a separate timed-demo projection. `rust/app/src/receipt_file.rs` provides a bounded local JSON receipt import/export path; neither the timed view nor its text is evidence of a separate process reopening that file. The source-only baseline is not a runnable package SHA, a canonical appearance capture, or a native verdict. No shared GUI/package code changed.