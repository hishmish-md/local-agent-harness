# Offline Lifecycle 12: operator acceptance

This is a test runner for a new disposable Windows workspace, not an installer or production removal tool. It does not download, sign, publish, change the firewall, or use an operator profile. It does not test model inference or grant release approval.

## Inputs and trust

Use local, independently approved prior and candidate ZIP files. Each ZIP must contain a root `crew-native.exe`, a root `SHA256SUMS`, and exactly the files named by that inventory. Archive file paths use forward slashes; omit explicit directory entries. The inventory follows `rust/stage_qat.py`: lowercase SHA-256, two spaces, relative file name, LF. It covers every member except itself. ZIPs are limited to 1 GiB compressed and expanded and 512 members, with Windows-safe names and no links, devices, case aliases or encrypted members.

Obtain a separate `pins.json` through the approved channel. Its entire schema is `{"prior":{"archive":"<64 lowercase hex>","inventory":"<64 lowercase hex>"},"candidate":{"archive":"<64 lowercase hex>","inventory":"<64 lowercase hex>"}}`. `archive` hashes the entire ZIP; `inventory` hashes the exact bytes of its inner `SHA256SUMS`. Do not take both pins on trust from the archive being evaluated. The runner is not a signature verifier. Use a non-operator disposable Windows x64 guest with networking already disabled, the bundle's documented Windows runtime prerequisites, Python 3.11+ and pywin32. If using a host, report host-only. The runner checks neither VM cleanliness nor network isolation. Do not modify host network settings to satisfy this test.

## Run from the repository root

```sh
lane=rust/native_acceptance/offline_lifecycle
python -B -m unittest discover -s "$lane" -v
python -B "$lane/runner.py" --prior "$fixtures/prior.zip" \
  --candidate "$fixtures/candidate.zip" --pins "$fixtures/pins.json" \
  --workspace "$fresh_disposable_path"
```

Set `fixtures` and `fresh_disposable_path` to native Windows paths. The workspace must **not exist**, and its parent must be an existing local fixed-drive directory, without a symlink or junction on the path. The runner refuses even empty preexisting directories. Do not pass an operator directory; a failed run can leave diagnostic state in the fresh test directory. Use a new workspace for every retry. For success, expect exit 0 and one JSON result with six ordered events and both package/inventory pins. Exit 2 is refusal, not acceptance. Exit 1 is a native journey failure; preserve state and investigate. Each process is closed before replacement/rollback/removal.

1. Verify both pins and extract the prior version. Launch the relocated binary on a private desktop and save an invented display name through the native Home UI in a disposable profile.
2. Verify the candidate into a sibling stage. Swap only complete directories, keep the prior version, and launch the new executable. Check the saved name in the actual Home UI and verify settings and an unrelated file byte-for-byte.
3. Corrupt one executable byte while preserving its length and the original inventory. Re-pin only the outer test ZIP so the test reaches the inner payload check. Require `payload_digest` before changing the active package, prove both retained trees and profile bytes are unchanged, and relaunch the still-active candidate.
4. Reverify the retained prior tree, restore it, and relaunch it. Remove only the two verified package directories. Leave the synthetic profile and unrelated file in the workspace.

A failed second rename is restored while the runner is alive. This is not power-loss or installer migration recovery: if externally interrupted, keep the failed workspace as evidence, do not manually resume its swap, and rerun in a fresh directory. No ACL preservation, shipping prerequisites, actual offline enforcement or full guest isolation test is implied by the synthetic file comparisons.

## Local, unsigned QA fixture reproduction

Where no approved prior/candidate ZIPs are available, build two distinct native revisions with `cargo build --release --locked --offline --manifest-path rust/app/Cargo.toml` from their respective clean checkouts. Record the resulting EXE SHA-256 values independently. The builder below makes deterministic ZIPs for those bytes plus the existing QA Common Controls sidecar. Rebuilt EXE bytes may differ across toolchain or checkout paths; do not reuse someone else's EXE pins for your rebuild.

```sh
python -B "$lane/stage_fixture.py" --out "$fixtures" \
  --prior "$prior_exe" --prior-exe-sha256 "$prior_exe_pin" \
  --candidate "$candidate_exe" --candidate-exe-sha256 "$candidate_exe_pin"
```

Run the previous acceptance command using the generated, local fixture pins. Do not publish these binaries. This tests portable replacement behavior with real native executables, not a signed package, model runtime, or production install.

## Recorded host run

Prior source `02192bde189694a151dc93479b84edf23a213e09` (Settings 10); candidate `67a4dbbb08f54d9ea8c3bf532d4c56f89a8ffb03` (Access 11). See `observed_host.json` for the exact exercised pins and outcome. The available environment was a Windows host with a private desktop/disposable profile; no clean disconnected Windows guest or packet trace was available. No binaries are checked in.
