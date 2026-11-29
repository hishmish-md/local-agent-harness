# Synthetic run receipt transcript

F-SOL-01 RUN-RECEIPT-TRANSCRIPT, source `7244569638`. This read-only adapter consumes `receipt_replay_demo.cli.replay()` and translates the receipts it returns. It does not run a skill, reimplement the projector, or correlate IDs.

Run from the repository root with Python 3.10 or newer:

```sh
python -B -m workstreams.experience.run_receipt_transcript --demo normal
python -B -m workstreams.experience.run_receipt_transcript --demo stale-ack
python -B -m workstreams.experience.run_receipt_transcript --demo contact-loss
python -B -m workstreams.experience.run_receipt_transcript --demo unknown
python -B -m unittest discover -s workstreams/experience/run_receipt_transcript -v
```

## v1 envelope

One UTF-8 JSON line on success (exit 0): `schema_version` (integer `1`), `scenario` (one of the three fixed aliases), `simulated` (`true`), `executed` (`false`), and `steps` in replay order. Each step contains:

- `step`: consecutive, one-based replay position; `status`: one of the projected `ready`, `running`, `halt_requested`, `halt_confirmed`, `completed`, or `contact_lost`.
- `facts`: fixed observations for this frame, not a log of raw events. `run_started`, `stop_requested`, `stop_confirmed`, and `run_completed` describe observed changes. `stop_unconfirmed_after_ack` means an acknowledgment was observed but Stop remained pending, not that an ID mismatch was proven. `in_flight_count_reported` labels an observed count report. `contact_lost` records newly observed loss even when a previously confirmed outcome remains in effect. A frame with no new observation has an empty facts array.
- `unknown`: the projected `halt_confirmation`, `current_activity`, and `started_step_outcome` codes, emitted only when present, in that order.
- `counts`: historical reports only. `last_reported_completed_steps` and `last_reported_in_flight_steps` are separate optional nonnegative integers. Omit the key when absent; retain a reported integer `0`. The accepted replay does not report completed-step counts, so that key is absent in all three demos. The adapter accepts it only when directly reported; it never derives a count from step numbers, completion, or another field.

`normal` observes requested then confirmed Stop. `stale-ack` ends pending, without a confirmation fact. `contact-loss` retains the historical zero and leaves current activity and halt confirmation unknown. An unknown selection, malformed arguments, or unavailable or incompatible replay exits 2 with `Transcript unavailable.` on stdout, empty stderr, and no partial JSON. The tests check exact output, independent count fields, redaction, and no writes or sockets on the exercised CLI paths. No file or stdin inputs, live events, host actions, or network. Keep `-B` to disable Python import-cache writes.

Every `halt_confirmed` frame must have `known.halt_confirmed` set to the boolean `true` and must not list `halt_confirmation` as unknown. A `halt_requested` frame with `known.halt_requested: false` or a `completed` frame with `known.run_completed: false` also refuses the entire transcript before any JSON is emitted. If the first confirmation and loss of contact appear together, the transcript reports `contact_lost` and leaves confirmation and current activity unknown. A separate loss observation does not erase Stop already confirmed in an earlier observation.
