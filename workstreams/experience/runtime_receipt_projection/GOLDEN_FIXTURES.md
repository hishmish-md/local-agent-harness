# Runtime receipt projection fixtures

These synthetic fixtures exercise the receipt projector in this checkout without modifying its runtime code.

`golden_cases.json` is an offline test catalog (`runtime_receipt_projection_fixtures.v1`). Each entry has a stable `id`, the selected `run_id`, an ordered `events` array, and the exact hand-authored `expected` receipt (`status`, `known`, and `unknown`). The fixture reader only runs in the tests and reads the bundled file, with no path argument or live input.

| Case ID | Expected boundary |
| --- | --- |
| `confirmed-halt-then-contact-loss` | A matching halt remains confirmed after loss; the report of two in-flight steps is historical and their outcome is not confirmed. |
| `lost-contact-count-absent` | No report means the count field is absent, not `null` or `0`. |
| `lost-contact-reported-zero` | A reported integer `0` stays present; current activity and halt confirmation remain unknown. |
| `wrong-request-acknowledgment` | A different request on the right run leaves the halt pending. |
| `wrong-run-acknowledgment` | The same request ID on a different run leaves the halt pending. |

From the repo root:

```sh
python -B -m unittest discover -s workstreams/experience/runtime_receipt_projection -p test_golden_cases.py -v
python -B -m unittest discover -s workstreams/experience/runtime_receipt_projection -v
python -B workstreams/experience/runtime_receipt_projection/projection.py --demo
```

The focused command checks the five stable scenarios and replays each through the accepted projector. Results are compared as JSON so a boolean cannot masquerade as numeric zero. The demo is unchanged and does not load the catalog. These are synthetic regression fixtures, not runtime data or evidence of live Stop or UI behavior. Astra owns independent acceptance.
