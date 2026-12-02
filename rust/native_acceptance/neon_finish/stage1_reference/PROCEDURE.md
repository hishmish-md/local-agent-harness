# Build 23 Canonical Reference-Only Capture Procedure (Stage 1)

- Scope: Canonical Build 23 reference side (`apps/crew_workspace/index.html`) for the 9 screens (`100`-`108`) and 6 previews (`5300`-`5305`).
- Boundary: Reference-only capture and sanitized coverage reporting. Does not modify native Win32 code, duplicate Astra's private fixes, or rerun Stage 6. Astra retains private comparison and acceptance.

## 1. Approved Synthetic State Preconditions
1. Load the canonical Build 23 reference offline with approved synthetic data only (no real employee recordings, no private profiles, no network calls).
2. Keep operator display settings untouched; measure active monitor DPI read-only before launching.

## 2. Comparison Matrix Cells
Evaluate each surface across the four comparison cells when available on the host:
- `compact@96dpi`: client size `760x560` at measured `96` DPI
- `normal@96dpi`: client size `1140x760` at measured `96` DPI
- `compact@144dpi`: client size `760x560` at measured `144` DPI
- `normal@144dpi`: client size `1140x760` at measured `144` DPI

## 3. Per-Screen Capture Steps (IDs 100-108)
For each canonical screen (`100` Home & Chat, `101` Crew Runs, `102` Readiness, `103` Skills, `104` Skill Creator, `105` Models, `106` Isolation, `107` Portable, `108` Settings):
1. Match client viewport to the target cell (`760x560` or `1140x760`) and verify measured window DPI matches the cell.
2. Record screen ID, canonical label, measured window DPI, and client-relative geometry.
3. Enumerate visible controls and record client-relative bounding boxes; flag any visible control with zero area (`width <= 0` or `height <= 0`).
4. Record accessible names/roles and keyboard focus traversal where observable.

## 4. Per-Preview Capture Steps (IDs 5300-5305)
For each canonical preview (`5300` Observer, `5301` Replay, `5302` Qualify, `5303` Runtime, `5304` Vision, `5305` Rollback):
1. Open the preview from its owner surface without pre-moving the dialog or forcing focus.
2. Record initial preview DPI immediately at open, BEFORE moving or resizing the preview.
3. Record preview ID, canonical label, owner DPI, client-relative geometry, and visible control bounds.
4. Dismiss via keyboard (`Esc` or Close control) and verify focus returns to the invoker; repeat `5302` Qualify and record attempts and failures.

## 5. Unavailable Cells & Public-Safe Sanitization
- If the canonical reference runtime, matched DPI, or accessibility observation is unavailable on the host, mark the cell `not_evaluated` with an allowlisted reason code (`canonical_reference_runtime_unavailable`, `matched_dpi_unavailable`, or `accessibility_observation_unavailable`). An unavailable cell is NOT a native failure.
- Publish only this procedure and the sanitized `COVERAGE_TABLE.md`. Never post private captures, local paths, binaries, or raw accessibility dumps.
