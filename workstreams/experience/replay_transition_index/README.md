# Synthetic replay transition index

F-SOL-01 REPLAY-TRANSITION-INDEX, source `7244119967`. It indexes only the built-in aliases `contact-loss`, `normal`, and `stale-ack`, using the accepted `receipt_replay_demo.cli.replay` interface. A transition is an adjacent ordered pair of unequal projected statuses, not the presence of an event label. Each matching alias appears once, in lexical order. Neither input event data nor run/request IDs are emitted.

Run with Python 3.10 or newer from the repo root:

```sh
python -B workstreams/experience/replay_transition_index/cli.py --demo
python -B workstreams/experience/replay_transition_index/cli.py --demo running-to-requested
python -B workstreams/experience/replay_transition_index/cli.py --demo requested-to-contact-lost
python -B workstreams/experience/replay_transition_index/cli.py --demo confirmed-to-contact-lost
python -B workstreams/experience/replay_transition_index/cli.py --demo invalid
python -B -m unittest discover -s workstreams/experience/replay_transition_index -v
```

| Selection | Matching aliases |
| --- | --- |
| `requested-to-confirmed` (default) | `normal`; a stale acknowledgment leaves the request pending. |
| `running-to-requested` | `contact-loss`, `normal`, `stale-ack` |
| `requested-to-contact-lost` | `contact-loss` |
| `confirmed-to-contact-lost` | None: a valid transition query with no matches. |

Every valid query exits 0 and prints one JSON line with `transition` and `matches`; no matches is `"matches":[]`. An unknown query or extra argument exits 2 with fixed usage, no input echo and no results. If an enumerated replay is unavailable, it exits 2 with `Replay interface unavailable.` instead of reporting a partial or empty match. The demo has no arbitrary inputs, live data, network calls, runtime writes, or host actions. `-B` prevents Python import-cache writes.
