# Offline Rust receipt replay and packaged-QA vectors

This QA component uses the accepted `rust_receipt_parity::reduce` as a local path dependency. It correlates raw synthetic observations, then projects each selected observation boundary through the reducer. It does not act on the host, execute steps, open a network connection, start a new run, call a model, or integrate with the desktop. [CONTRACT.md](CONTRACT.md) lists the versioned event schema, producer anchors and evidence gaps. [fixtures/evidence.v1.tsv](fixtures/evidence.v1.tsv) maps individual cases to tests and separates simulator from native evidence.

## Reproduce from the repository root

Python 3.10 or newer and Rust/Cargo with lockfile v4 and `slice::chunk_by` support are required (verified with Rust 1.87.0). Prepare the toolchain separately. Offline builds have no registry dependencies.

```sh
python -B -m workstreams.experience.rust_receipt_replay.check
cargo fmt --manifest-path workstreams/experience/rust_receipt_replay/Cargo.toml --check
cargo clippy --locked --offline --all-targets --manifest-path workstreams/experience/rust_receipt_replay/Cargo.toml -- -D warnings
cargo test --locked --offline --manifest-path workstreams/experience/rust_receipt_replay/Cargo.toml
python -B -m workstreams.experience.rust_receipt_parity.check
```

The first command builds and tests in a temporary directory and compares each selected view byte-for-byte with its checked-in golden. It also runs the comparable Python/Rust differential and three deliberate mutations. The cross-seat mutation moves a matching ACK onto the other seat with exactly the same run and request ID/epoch, producing an earlier false confirmation in that view. The cross-run mutation changes only the run on an otherwise matching ACK. The same-count mutation substitutes `delta` for `alpha`; the subsequent-step count stays 2, but the ordered steps no longer match. The same verifier must reject all three.

For the raw event/producer mapping: Python projection fixtures carry `kind`, `run_id`, optional `request_id`, and `in_flight`. The adapter wraps those fields in synthetic sequence/seat metadata and leaves epoch and completed count absent. `receipt_replay_demo` already emits scoped projected JSONL (`step`, `event`, `receipt`), and transcript v1 emits `steps[]` containing `status`, `facts`, `unknown` and `counts`; neither provides the original seat/run/request/epoch. Do not treat either projected format as raw replay. For example, piping JSONL from `python -B -m workstreams.experience.receipt_replay_demo.cli --demo normal` to `rust_receipt_replay --stdin seat-a run-shared` returns exit 2; it cannot reconstruct the matching ACK. The Python receipt CLI's contradictory projected `refusal` is covered by the unchanged parity check, not fabricated into a raw event. Epochs, simultaneous observations, capture closure, reconnect and step aliases are QA extensions, not claimed Python equivalence.

## Four-seat pack and read-only inspection

The one interleaved raw stream is `fixtures/four_seat.v1.tsv`. Expected ordered frames, fixed visible label lines and reported later-step counts are in `fixtures/seat-{a,b,c,d}.view.v1.tsv`. The Rust tests switch selection from A to C at sequence 11 and compare the other three views at the same boundary. Each entire view also matches its own isolated event subsequence. Seat A has simultaneous first ACK/loss and reconnect, and retains a historical in-flight zero without a completed count. Seat B shares A's run ID but confirms before separate loss and has a sealed capture with no later steps. Seat C has stale/early/wrong-epoch ACK and observes ordered `alpha`, then `bravo`; seat D completes without Stop and reports completed zero with in-flight absent.

```sh
cargo run --quiet --locked --offline --manifest-path workstreams/experience/rust_receipt_replay/Cargo.toml -- --demo seat-a run-shared
cargo run --quiet --locked --offline --manifest-path workstreams/experience/rust_receipt_replay/Cargo.toml -- --inspect workstreams/experience/rust_receipt_replay/fixtures/four_seat.v1.tsv seat-b run-shared
python -B -m workstreams.experience.rust_receipt_replay.check --verify workstreams/experience/rust_receipt_replay/fixtures/four_seat.v1.tsv
```

For a relocated candidate, play the same four-seat scenario and export its synthetic raw observations to an external file using the v1 field mapping. Pass that path to `--verify`. The verifier reads a single bounded snapshot, checks all four ordered views and runs the replay executable from a temporary working directory. For use from outside the checkout, invoke `python -B /absolute/path/to/check.py --verify /absolute/path/to/export.tsv`. Cargo and the checked-out verifier remain prerequisites; the candidate is not launched by the verifier.

`--inspect FILE SEAT RUN` reads a caller-selected regular file without writing to it and emits the same view as `--demo` for the same record, even when started from another working directory. `--stdin SEAT RUN` is the equivalent offline byte input. The input accepts LF or CRLF and requires a newline-terminated version footer; that detects truncation, not tampering with a complete record. Wrong identity (no scoped start), missing file, bad version, unsupported ordering, oversized input, malformed UTF-8 and malformed fields all exit 2 with `Receipt replay unavailable.` on stdout and empty stderr; no partial output or path/record echo. Success exits 0. Output begins `receipt-view.v1`; frame columns after `frame` are sequence, status, Stop verdict, contact lost, activity unknown, started-step outcome unknown, historical completed count, historical in-flight count, and subsequent observed simulated step count. A dash means unavailable. The remaining fixed `capture`, ordered `steps` and `label` lines are an inspection view, not a new shipping receipt format. The verifier exits 0 for matching exports, 1 for a refused or divergent view, and 2 for invalid invocation, unreadable export or unavailable tooling.

## Native acceptance script (not exercised by this component)

1. In the packaged synthetic QA candidate, use Tab and Enter to select A, where Stop is requested by sequence 9 but not yet confirmed. Switch to C by keyboard at sequence 11 and compare A/B/D to their prior histories at that boundary. Repeat the switch with the pointer.
2. Compare A's simultaneous ACK/loss, reconnect and late ACK to the A golden: contact lost, activity unknown, Stop not confirmed, last in-flight zero, and later steps not established. Verify the unrelated-run loss does not affect A before sequence 15.
3. Select B with the pointer: separate confirmation precedes loss, so B remains Stop acknowledged while current activity and any started step's outcome are unknown. Switch to C and D by keyboard; compare C's ordered observations and D's no-Stop explicit completion.
4. Reopen B's saved synthetic record in a separate process and compare the summary, input hash and an existing sentinel. Export raw synthetic events, run `--verify`, and record the package SHA, input and first divergence by case. No installer, release or production data is required for component-level verification.
