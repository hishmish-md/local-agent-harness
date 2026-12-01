# Setup verifier input, version 1

These records are typed summaries of independently reviewed observations, not replacements for raw evidence. The verifier accepts UTF-8 JSON objects with exactly the fields below, no duplicate keys, and no comments. Digests are 64 lowercase hex digits. Run and boot IDs are 32 lowercase hex digits. The plan and observation digests cover the exact file bytes, independently of JSON serialization. Keep files stable while verifying. Use local regular files without symlinks or reparse points; limits are 256 KiB per JSON file, 8 GiB per media file, and 1 GiB for the trace artifact.

## Run plan

| Key | Value |
| --- | --- |
| `schema_version` | Integer `1` |
| `mode` | `observed_private` for an Astra run; `synthetic` for fixtures |
| `scenario` | `fresh`, `repair`, `cancel`, `tampered`, `reboot_required`, or `uninstall` |
| `run_id` | Fresh ID recorded separately before the case; pass it separately on the CLI. Do not derive it from the evidence. Reusing it does not prove freshness. |
| `candidate_sha256` | Exact approved single-installer digest; must also match the separately supplied CLI pin |
| `media_sha256` | Same as `candidate_sha256`, except for `tampered`: the separately retained altered-copy digest |
| `owned` | Map of approved installed file aliases to expected file digests; include `app`, and include `uninstaller` for uninstall. Use at most 256 aliases matching `[a-z][a-z0-9-]{0,39}`. Use a reviewed same-candidate reference for these expected bytes, not the action under test. |
| `protected` | Object with `shared_runtime` and `user_data`, both digests from the pre-existing protected baseline |
| `clean_scope_sha256` | Digest of the clean app-scope record described below |
| `installed_scope_sha256` | Distinct digest of the expected healthy app-scope record from a same-candidate, reviewed reference. Normalize only artifacts shown by the review to be non-semantic; do not omit residual entries. |
| `repair_target` | Approved owned alias for repair; JSON `null` otherwise |
| `exit_code` | Exact documented expected unsigned 32-bit process exit value; JSON `null` for tampered media (no process). The verifier assigns no meaning to specific numbers. |

## Observation record

Top-level keys: `schema_version` (integer `1`), `mode`, `scenario`, `run_id`, `plan_sha256` (exact plan digest), `before`, `process`, `after`, and `isolation`. Do not add paths, host or account names, prompts, or arbitrary fields.

`before` / `after` each contain these exact keys:

- `order`: integer `1` / `3`. Record from capture order; don't repair order after the fact.
- `boot_id`: stable opaque digest-derived ID of the actual guest boot observation, e.g. the first 32 hex digits of SHA-256 over the normalized boot timestamp and per-guest test token. Collect independently before and after. Same ID is required; do not just copy the before value.
- `owned`: the complete observed owned-file map, same alias rules as the plan. Use `{}` only when confirmed empty. If unexpected leftovers cannot be represented as known owned entries, record them in the scope fingerprint; never silently drop them.
- `protected`: actual independently collected `shared_runtime` and `user_data` digests. Use `null` for either missing item; missing or changed sentinels are rejected.
- `registered`: JSON Boolean for observed app installation registration. `false` must mean confirmed absent.
- `reboot_pending`: JSON Boolean from the documented Setup outcome and relevant guest state; the baseline must start clean and only the reboot case may end pending.
- `scope_sha256`: compute the same way for all snapshots, e.g. SHA-256 of the exact UTF-8 compact JSON of a sorted array of `[logical_id,kind,state,value]` rows with `null` for confirmed absent values. Cover owned directory presence, file digests, app shortcuts, applicable app registration values, and observed leftovers. Keep the private mapping and the exact collection method fixed across reset/before/after. The verifier compares fingerprints; it does not collect or attest to this scope.
- `launch`: JSON `null`, except `fresh` after. There use `{"exe_sha256": "<installed process image digest>", "window_observed": true}` only when the expected visible window actually belongs to that installed process.

`process` contains these exact keys:

- `order`: integer `2`.
- `media_sha256`: identity of the checked Setup media for the run. For uninstall it still binds the approved Setup, not the uninstaller process image.
- `image_sha256`: actual Setup process image digest, or for uninstall the installed `uninstaller` digest; `null` only if no process started for `tampered`. Bind the recorded result to that process, not just a launcher or generic shell.
- `started`, `auto_reboot`: JSON Booleans. `started` is false only for `tampered`; `auto_reboot` must always be false.
- `exit_code`: independently observed raw exit value, or `null` for tampered media.
- `result`: `completed` for fresh/repair/uninstall, `cancelled` for cancel, `media_refused` for tampered, or `reboot_required` for the pending-reboot case. Determine it from the documented interface and observations, not from the required verdict.
- `media_gate`: `matched_before_execution`, or `rejected_before_execution` for `tampered`.

`isolation` keys: `kind`, `network_disabled`, `network_attempts`, `trace_sha256`. In `observed_private`, use `disposable_windows_guest`, `true`, integer `0`, and the SHA-256 of the retained trace bytes supplied with `--trace`. Keep source and procedure evidence private. Hashing those bytes does not independently validate the claim of zero attempts. In `synthetic`, use `fixture` and three `null`s; omit `--trace`.

See `fixtures.py` for the six inert case shapes. Do not reuse synthetic IDs, hashes or exit codes as private-run inputs.
