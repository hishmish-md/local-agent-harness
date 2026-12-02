# Stage 1 Canonical Build 23 Reference Capture (Public-Safe)

- Packet: F-NEON-01 / existing finish packet 7345218349 (Stage 1 status correction 7352751748 to 7346045812; not a new ticket)
- Scope: Reference-only capture procedure (`PROCEDURE.md`), strict schema/validator (`capture_schema.py`), and sanitized coverage table (`COVERAGE_TABLE.md`) for the 9 screens (`100`-`108`) and 6 previews (`5300`-`5305`).
- Boundary: Does not modify native Win32 code, duplicate Astra's private fixes, or rerun Stage 6. Astra retains private comparison and acceptance.

## Replay Commands
```bash
python -B rust/native_acceptance/neon_finish/stage1_reference/capture_schema.py --self-test
```

## Host Notes
- `compact@96dpi` and `normal@96dpi`: `not_evaluated (matched_dpi_unavailable)` — single 144-DPI monitor attached; operator display settings not altered.
- `compact@144dpi` and `normal@144dpi`: `not_evaluated (canonical_reference_runtime_unavailable)` — no browser/DOM-geometry automation driver (`playwright`/`selenium`) installed on this seat; no software installed.
- None of the `not_evaluated` cells represent a native failure. No private captures, local paths, binaries, or raw accessibility dumps are included.
