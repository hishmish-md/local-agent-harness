# Synthetic runtime receipt projection

This directory contains the synthetic receipt projector for offline review.

`project(run_id, events)` folds one ordered log of typed synthetic lifecycle events. The caller supplies the selected run ID and an already-scoped test log; this is not an authorization layer, a JSON parser, or a live adapter. The output has only `status`, `known`, and `unknown`. It never includes input IDs, event representations, or raw payloads. The function makes no writes, network calls, or simulator changes.

| Evidence for the selected run | Status | Boundary |
| --- | --- | --- |
| No start; or started without any outcome or halt request | `ready` or `running` | Ignore events for other runs and anything before this run's start. |
| Halt requested, with neither completion nor matching acknowledgment | `halt_requested` | Only the first valid request is pending. An acknowledgment must follow it and match both IDs. A zero count is not acknowledgment. |
| Matching halt acknowledgment | `halt_confirmed` | Confirms halt for this run, not the outcome of any step that already started, or reversal of any action. |
| Explicit normal completion | `completed` | The first confirmed outcome takes precedence. Completion does not turn a pending halt into an acknowledged one. |
| Contact loss before a confirmed outcome | `contact_lost` | Current activity is unknown. A pending halt remains unconfirmed. |

Run and request IDs must be nonempty strings and match exactly. An invalid selected run ID yields `ready` with no facts. Events with an invalid run ID, and halt requests or acknowledgments with an invalid request ID, are ignored without echoing the ID.

Contact loss ends the evidence window for this offline projector; it has no reconnect event. It preserves a previously confirmed halt or completion while adding `current_activity` to `unknown`. Counts are always historical: `known.last_reported_in_flight_steps` contains the latest eligible report, including `0`, or is absent if no report arrived. After a confirmed outcome, unrelated later events cannot change it or update counts; a subsequent loss of contact can still be recorded. `started_step_outcome` means no outcome evidence for any already-started step, not that such a step necessarily exists. Counts must be nonnegative integers; booleans and other types raise a fixed error.

From the repo root (Python 3.10+):

```sh
python -B -m unittest discover -s workstreams/experience/runtime_receipt_projection -v
python -B workstreams/experience/runtime_receipt_projection/projection.py --demo
```

The fixed demo exits 0 and prints one JSON line: a confirmed halt survives contact loss, the last-reported count is `0`, and current activity and the outcome of any already-started step are unknown. Other arguments produce fixed usage text, exit 2, and do not echo input. Tests cover ID isolation, evidence order, zero versus absence, redaction, and the exercised CLI paths under a guard against writes, sockets, and process launch. No existing UI or receipt code is imported or changed.
