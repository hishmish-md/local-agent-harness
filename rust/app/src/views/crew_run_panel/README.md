# Native Crew Runs, Build 23 source parity

Goal: reproduce the canonical Crew roster, selected-run well, companion/evidence dock and ordered event log with real Win32 buttons and read-only controls. Non-goals: WebView/images, model calls, modifying shared chrome/Home, changing events or persisting a receipt from the timed demo. Affected paths: this Crew module, a read-only timed-demo projection hook, and narrow dispatch/layout hooks. Done: app and existing timer tests pass, and one built release EXE journey switches through all seats then requests Stop, loses contact and waits past the ACK deadline without mutating other seat histories or finishing a later step.

Canonical at `2f264cee16ad93e9002531e763b4e4a28fe04e98`: `apps/crew_workspace/index.html` (distinct roster, `.well`, `.dock`), `shell.css` (wide two-panel vs compact layout), and `workspace.js` (labels, separate activity/event/known/unknown views). Native controls keep readable labels, selected state and focus. The existing controller fixture commands remain in a labeled separate row, not on the timed demo action path. The shared native application minimum viewport and DPI handling are unchanged.

Invariants: switching only changes the displayed seat; another session's timer can continue independently. UI reads neither advance the clock nor derive receipts from visual text. A pending Stop blocks new steps; loss before ACK keeps confirmation and current activity unknown. During Pending or Lost, the evidence puts uncertainty first so it remains visible at the smallest supported window; read-only panes scroll for details. The existing model-backed controller and receipt schema are unchanged.

## Reproduce the focused native milestone

On Windows, provision the locked Cargo dependencies separately; the app build and journey are offline. The isolated QA runner uses Python with pywin32 and Pillow. From the repository root in a POSIX-compatible shell:

```sh
cargo build --release --locked --offline --manifest-path rust/app/Cargo.toml
d=rust/app/src/views/crew_run_panel
qa=$(mktemp -d)
cp "${CARGO_TARGET_DIR:-rust/app/target}/release/crew-native.exe" "$qa/crew-native.exe"
cp "$d/crew_qa.manifest" "$qa/crew-native.exe.manifest"
python -B "$d/qa.py" "$qa/crew-native.exe" "$qa/evidence"
```

Use a Windows-accessible scratch directory for `qa` (e.g., set TMPDIR to the test workspace). `crew_qa.manifest` is a local QA launcher sidecar for Common Controls v6. On Windows GNU, the unmodified baseline EXE also exited `0xC0000139` without it. The runner performs background-only `BM_CLICK` and readback on a new desktop with a disposable profile. It verifies actual HWND bounds, native tab-stop/read-only styles, the selected run and 3 unchanged unrelated histories, and no late confirmation or later step after loss. It emits `evidence.json`, `crew-wide.png` and `crew-compact.png`. To execute the Rust harness on the same GNU toolchain, run `cargo test --locked --offline --no-run --manifest-path rust/app/Cargo.toml`, copy the named test EXE to scratch, give it the same `.exe.manifest` sidecar and run it directly. This does not modify the shipping EXE, manifests or package scripts.

Candidate EXE evidence is not a paired package verdict or a physical keyboard/pointer or assistive-technology test. Canonical source is the structural reference; paired screenshots at equivalent client size/DPI still require the owner-approved package.
