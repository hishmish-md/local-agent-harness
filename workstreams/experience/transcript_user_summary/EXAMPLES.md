# End-to-end synthetic receipt examples

F-SOL-01 dry-run finish queue `7245583908` (details `7245654274`). These examples traverse the public replay-backed transcript builder, schema validator, reconciler and tester renderer. They do not execute a skill, exercise an integrated runtime or use or disclose live run identifiers. The fixture selects a synthetic input; observed receipts, not aliases, determine the outcome.

| Named input | Expected observations | Claim that must not appear |
| --- | --- | --- |
| `normal`: built-in start, pending Stop, matching acknowledgment | Exit 0; `Stop confirmed.`; the started step's outcome is unknown; no count is invented. | The step was cancelled. |
| `stale-ack`: built-in start, pending Stop, nonconfirming acknowledgment | Exit 0; `Stop not confirmed.`; no count is invented. | `Stop confirmed.` |
| `contact-loss`: pending Stop, explicitly reported zero, contact lost | Exit 0; current activity and Stop remain unconfirmed; `Last reported: 0 in flight`. | Current activity is zero. |
| `refusal`: stale-ack transcript with only its final status changed to confirmed | Shape is valid but confirmation is contradictory; exit 2; `Tester receipt unavailable.` only. | A partial simulated receipt. |

The same-alias control keeps `normal` and swaps in the actual stale final frame from the public builder. The formerly confirmed summary becomes unconfirmed without changing the scenario name. All commands have empty stderr. The demos accept only these names; rejected names are never echoed.

From the repository root, Python 3.10+:

```sh
python -B -m workstreams.experience.transcript_user_summary.examples --demo normal
python -B -m workstreams.experience.transcript_user_summary.examples --demo stale-ack
python -B -m workstreams.experience.transcript_user_summary.examples --demo contact-loss
python -B -m workstreams.experience.transcript_user_summary.examples --demo refusal
python -B -m unittest discover -s workstreams/experience/transcript_user_summary -v
```
