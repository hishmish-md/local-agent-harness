# Synthetic receipt replay demo

F-SOL-01 RECEIPT-REPLAY-DEMO, source `7243392031`. This demo is a read-only view of the accepted projector, not a runtime, a UI, or an executor. Use Python 3.10 or newer from the repository root.

```sh
python -B -m workstreams.experience.receipt_replay_demo.cli --demo normal
python -B -m workstreams.experience.receipt_replay_demo.cli --demo stale-ack
python -B -m workstreams.experience.receipt_replay_demo.cli --demo contact-loss
python -B -m workstreams.experience.receipt_replay_demo.cli --demo unknown
python -B -m unittest discover -s workstreams/experience/receipt_replay_demo -v
python -B -m unittest discover -s workstreams/experience/runtime_receipt_projection -v
```

| Demo | Expected status after each event (all valid demos exit 0) |
| --- | --- |
| `normal` | `running` → `halt_requested` → `halt_confirmed`. The acknowledgment does not establish what happened to work that already started. |
| `stale-ack` | `running` → `halt_requested` → `halt_requested`. The acknowledgment event is visible by kind only; it does not match the pending request. |
| `contact-loss` | `running` → `halt_requested` → `halt_requested` → `contact_lost`. Zero is still a last-reported count. Current activity and halt confirmation remain unknown. |

There is one UTF-8 JSON line per event, with a one-based `step`, fixed `event` kind, and `receipt` (`status`, `known`, `unknown`). Each receipt comes from the unchanged projector using the event prefix through that step, not from the final state. Run and request IDs and raw payloads are never printed. Invalid selections or extra arguments exit 2 with one fixed usage line on stdout, empty stderr, and no frames.

Only built-in synthetic events are accepted. There is no input file, stdin read, network call, or runtime write. Keep `-B` in the commands to disable Python bytecode writes. Tests assert ordered receipts and fixed refusals and guard the exercised CLI paths against writes, sockets, and process launches.
