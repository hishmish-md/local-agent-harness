# Synthetic transcript schema validation

F-SOL-01 TRANSCRIPT-VALIDATE, item 1 of queue `7245172372`. `validate.validate_transcript(value)` checks an in-memory v1 transcript and returns a boolean (a type guard for Python callers). It does not parse files, mutate or normalize the object, re-run the projector, or reconcile status transitions. Passing this check does not establish that the facts are consistent across steps, that Stop occurred, or that a run executed.

The v1 envelope has exactly `schema_version` (integer `1`), `scenario` (`normal`, `stale-ack`, or `contact-loss`), `simulated` (`true`), `executed` (`false`), and a nonempty `steps` list. Each step has exactly `step` (consecutive one-based integer), `status` (a fixed v1 status), `facts` and `unknown` (lists of fixed v1 codes without duplicates), and `counts` (an object). Unknown codes are in v1 order. Statuses and codes match the accepted transcript contract. Count keys are optional and independent: `last_reported_completed_steps` and `last_reported_in_flight_steps` each accept only nonnegative integers. A missing key stays missing; integer zero is valid. Booleans, floating-point values, nulls, negative values, and unrecognized keys are refused.

Run with Python 3.10 or newer from the repository root:

```sh
python -B -m workstreams.experience.transcript_dryrun_checks --demo valid
python -B -m workstreams.experience.transcript_dryrun_checks --demo invalid
python -B -m unittest discover -s workstreams/experience/transcript_dryrun_checks -v
```

The valid demo consumes the accepted transcript's contact-loss example: it has both absent and explicitly zero in-flight counts at different steps. It prints `Transcript schema valid.` and exits 0. The invalid demo replaces the final zero with `false` in a copy, prints `Transcript validation refused.` and exits 2. Unknown or malformed arguments and unavailable transcript data receive the same refusal. All cases emit only a fixed line on stdout, with empty stderr; no input echo, transcript, or partial details are printed. Only built-in synthetic inputs are accepted. There are no runtime writes, network calls, host actions, or model calls. Keep `-B` to disable Python import-cache writes.
