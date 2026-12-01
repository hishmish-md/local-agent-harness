# Access 11: native keyboard and focus acceptance

On Windows, use cached Cargo dependencies, Python, pywin32, Pillow and Windows PowerShell with .NET Framework accessibility assemblies. From the repository root in a POSIX-compatible shell with a Windows-accessible scratch directory:

```sh
cargo build --release --locked --offline --manifest-path rust/app/Cargo.toml
qa=$(mktemp -d)
mkdir "$qa/normal" "$qa/high"
for mode in normal high; do
  cp "${CARGO_TARGET_DIR:-rust/app/target}/release/crew-native.exe" "$qa/$mode/crew-native.exe"
done
cp rust/app/src/views/crew_run_panel/crew_qa.manifest "$qa/normal/crew-native.exe.manifest"
cp rust/native_acceptance/access11_system_dpi.manifest "$qa/high/crew-native.exe.manifest"
python -B rust/native_acceptance/access11.py "$qa/normal/crew-native.exe"
python -B rust/native_acceptance/access11.py "$qa/high/crew-native.exe" --system-dpi
```

Use a host already configured above 96 DPI for the second run. The second command fails if the actual window DPI is not greater than 96 or does not match the worker's measured system DPI. The sidecar is for QA copies only; it does not alter shipping DPI awareness, manifests or machine settings. Resizing alone is not a higher-DPI check.

In a private desktop with a disposable profile, the runner posts keys to the currently focused native control, lets the app's message loop handle them, and reads back the GUI thread's real focus. It checks Home's sample receipt entry/return, collapsed rail, keyboard entry and seat selection in Crew Runs, Settings slider/reset, and return to Home. It rejects hidden or disabled stops in the checked Tab paths. It checks 12 names, roles and focusable states via MSAA and tests four rendered focus borders against their unfocused pixels. UI Automation results are queried for diagnostics only: on this private desktop some HWNDs report generic UIA Pane proxies even while MSAA exposes their correct native role. This is not screen-reader or physical-input evidence.

The Settings 10 baseline fails at the Home read-only transcript because its multiline edit retains Tab. Access 11 uses a view-local subclass to clear Tab capture only in the relevant Home, Crew and Settings edits, preserving ordinary selection, copy and editing keys. No global input hooks were changed.
