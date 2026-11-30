# Native receipt views

- Home → **View sample Stop receipt** opens a labelled offline example, with the two ordered outcomes from `apps/crew_workspace/sample-stop-receipt.html`. It does not modify chat, inspect a run, or write a receipt.
- **Open saved receipt** opens a separate read-only dialog. Blank input uses the selected controller seat's last successful save. A supplied absolute local path is validated and opened by the existing receipt reader. Invalid, absent, changed known bytes or another seat's known receipt path show a fixed refusal, never the sample.
- The titled dialog uses a native read-only text control and a **Close** button. Escape, Enter on Close, or the window close button returns focus to the originating button. Sample and saved titles are distinct. Display follows the validator's ordering and does not parse or display raw JSON.

The unchanged format does not contain seat or run identity. Only a matching local path and digest from the selected seat's last successful save can identify that controller run in the current process. Older, moved or fresh-process files can be read, but their seat and run are not inferred from a filename, selected seat or content. This is provenance for the view, not a new file format or a file access-control boundary.

## Verify on Windows

With the locked Cargo dependencies already cached, Python and pywin32 available, run from the repository root:

```sh
python -B rust/app/src/receipt_view/verify.py
```

This runs `cargo test --locked --offline --no-run --manifest-path rust/app/Cargo.toml` and `cargo build --release --locked --offline --manifest-path rust/app/Cargo.toml`, stages their executables with the existing Crew Runs QA-side Common Controls manifests in a disposable directory, then executes the Rust suite and `qa.py <release-exe> <test-exe>`. The driver uses an isolated Win32 desktop and disposable profiles. The one ignored Rust test launches the app with a known validated-preview fixture in the test binary only; `qa.py` calls it explicitly. From there, native controls approve, request Stop, drive old and fresh acknowledgments and let the unchanged controller write the receipts. The release EXE is tested separately for sample/focus, fresh-process readback of those actual bytes and refusal. Expect unchanged bytes, unchanged chat, Chief and a current-process run ID on the matching save, old ACK before fresh ACK, no invented completion, and a fixed failure for wrong-seat, changed, malformed and missing inputs. No model or network is used by the journey.

Focus assertions read the actual GUI thread after posted keyboard events. This is programmatic Windows input and is not physical keyboard, screen-reader, package, or model-generation acceptance. `rust/test_relocated_flow.py` reads the new dialog on its existing model-backed journey; that journey separately needs the pinned local model and runtime.
