# Tester receipt summary

F-SOL-01 TRANSCRIPT-USER-SUMMARY (`7245271527`). `summary.render_summary(value)` accepts an in-memory v1 synthetic transcript, checks it using the read-only validator and reconciler, and returns the complete text or `None`. It never renders partial or raw facts. The fixed CLI demos use the accepted transcript builder.

From the repo root (Python 3.10+):

```sh
python -B -m workstreams.experience.transcript_user_summary --demo valid
python -B -m workstreams.experience.transcript_user_summary --demo invalid
python -B -m unittest discover -s workstreams/experience/transcript_user_summary -v
```

The valid demo (exit 0) labels simulation, contact loss, unknown current activity, and unconfirmed Stop. It shows `Last reported: 0 in flight` only because integer zero was actually reported. Missing values in the final receipt stay absent (`No in-flight count reported.` or `No completed-step count reported.`); completed and in-flight counts are independent. A confirmed Stop never implies earlier work was canceled or undone. Invalid arguments, unsupported data, or contradictory evidence exit 2 with `Tester receipt unavailable.`, empty stderr and no input echo. Use `-B` to prevent import-cache writes. There are no live runs, host actions, file inputs, or network calls.
