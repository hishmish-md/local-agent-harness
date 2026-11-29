# Relocated offline transcript checks

F-SOL-01 TRANSCRIPT-HANDOFF, item 3 of queue `7245172372`. This developer check stages exactly the two validators and their minimal transcript, replay, and projection dependencies. The fixtures are inert built-ins. It moves the payload outside the source checkout, clears `PYTHONPATH`, verifies every imported module resolves inside that moved copy, and runs the exact CLI commands below. It reserves a fresh destination and never overwrites one. No installed project packages or repo-root imports are required in the moved copy.

From the repo root, using Python 3.10+ and a **new** destination on the same volume, outside the checkout:

```sh
python -B -m workstreams.experience.transcript_dryrun_checks.verify_handoff /absolute/scratch/new-transcript-handoff
python -B -m unittest discover -s workstreams/experience/transcript_dryrun_checks -v
```

The verifier's local JSON output records each child command, current directory, exit, stdout and stderr, plus all module origins. It exits 0 only when every check agrees; a setup or verification failure exits 2 with `Transcript handoff verification refused.`. Run the following in the new destination's `bundle` subdirectory with `PYTHONPATH` unset:

| Command (prefix `python -B -m workstreams.experience.transcript_dryrun_checks`) | Exit | Stdout (one line; stderr empty) |
| --- | --- | --- |
| `--demo valid` | 0 | `Transcript schema valid.` |
| `--demo invalid` | 2 | `Transcript validation refused.` |

| Command (prefix `python -B -m workstreams.experience.transcript_dryrun_checks.reconcile_cli`) | Exit | Stdout (one line; stderr empty) |
| --- | --- | --- |
| `--demo valid` | 0 | `Transcript consistent.` |
| `--demo ambiguous` | 0 | `Transcript permitted; evidence incomplete.` |
| `--demo inconsistent` | 2 | `Transcript reconciliation refused.` |

In a separate disposable copy with the validator module deliberately omitted, the schema invalid command exits 1, emits no stdout, and reports `ModuleNotFoundError` on stderr. That is an observed startup failure, **not** a passing refusal. The verified bundle is left unchanged. Setup copies files only in the explicitly requested developer check; neither product CLI writes or uses the network.
