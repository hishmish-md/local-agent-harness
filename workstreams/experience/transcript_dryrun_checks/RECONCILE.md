# Synthetic transcript reconciliation

F-SOL-01 TRANSCRIPT-RECONCILE, item 2 of queue `7245172372`. `reconcile_transcript(value)` validates the existing v1 schema first and then compares observations in supplied order for one already scoped synthetic run. It does not infer IDs, replay events, mutate input, or replace the projector. `None` means refusal without a partial result; otherwise a frozen result contains `verdict` (`consistent` or `ambiguous`) and `stop_confirmed`. False in that result means **not established by this evidence**, not a finding that Stop failed.

- An adjacent pending status followed by confirmed status with the `stop_confirmed` fact supports confirmation. Unknown outcome of an already-started step is compatible with that confirmation. If first confirmation and contact loss appear in the same observation, their order is unknown, regardless of the order of facts in the list. The result is ambiguous and does not establish Stop. A later contact loss preserves a Stop already established in an earlier observation; it does not prove current activity.
- A stale/unconfirmed acknowledgment does not establish Stop. Confirmation without a supporting adjacent observation is ambiguous, not proof and not automatically a contradiction. Pending Stop and contact loss are also permitted with incomplete evidence.
- Refuse a confirmation paired with an explicitly unknown confirmation or unconfirmed acknowledgment, a confirmation fact on the wrong status, a fresh confirmation after contact loss, or an established halt followed by an incompatible status. Raw known-false fields are not part of v1 and fail validation before reconciliation.

From the repository root, Python 3.10+:

```sh
python -B -m workstreams.experience.transcript_dryrun_checks.reconcile_cli --demo valid
python -B -m workstreams.experience.transcript_dryrun_checks.reconcile_cli --demo inconsistent
python -B -m workstreams.experience.transcript_dryrun_checks.reconcile_cli --demo ambiguous
python -B -m unittest discover -s workstreams/experience/transcript_dryrun_checks -v
```

The three demos respectively print `Transcript consistent.` (0), `Transcript reconciliation refused.` (2), and `Transcript permitted; evidence incomplete.` (0). Invalid selections use the same fixed refusal, empty stderr, and no data echo. No runtime writes, live actions, or network. The separate schema-validation command is unchanged.
