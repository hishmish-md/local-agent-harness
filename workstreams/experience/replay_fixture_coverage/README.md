# Synthetic replay fixture coverage

F-SOL-01 REPLAY-FIXTURE-COVERAGE, source `7244349917`. This report reads only the public `receipt_replay_demo.cli.replay` interface for the built-ins `contact-loss`, `normal`, and `stale-ack`. It does not run work or assess whether a behavior passed. It emits the fixed aliases, not event IDs, receipt contents, or raw payloads.

From the repository root with Python 3.10 or newer:

```sh
python -B -m workstreams.experience.replay_fixture_coverage --demo
python -B -m unittest discover -s workstreams/experience/replay_fixture_coverage -v
```

The demo exits 0 with one JSON line. `scenarios` lists the aliases in lexical order. Each behavior is `covered` if observed, `not_covered` if no relevant evidence appeared, or `unknown` if the public frames cannot establish it. An unavailable scenario (no frames) is unknown in all columns, not uncovered.

| Demo | Matching Stop | Stale acknowledgment | Contact loss | Missing count | Explicit zero |
| --- | --- | --- | --- | --- | --- |
| `contact-loss` | not covered | not covered | covered | covered | covered |
| `normal` | covered | not covered | not covered | covered | not covered |
| `stale-ack` | not covered | unknown | not covered | covered | not covered |

Matching Stop requires an acknowledgment frame that changes the projected status from requested to confirmed. Other acknowledgment frames cannot prove a stale request ID, even if Stop stays pending. Contact loss uses the event kind and the projected loss fact. The count columns describe evidence across all frames: an omitted last-reported field and a present integer zero are separate observations. A run may exercise both at different points. Neither proves current activity.

Only `--demo` is accepted. Missing or extra arguments and unknown options exit 2 with fixed usage, no report, and no echo. No file inputs, network, runtime writes, model calls, or host actions. Keep `-B` to disable Python import-cache writes.
