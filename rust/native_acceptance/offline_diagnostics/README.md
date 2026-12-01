# Diagnose an offline Build 23 candidate

Use this read-only support command before launching a staged Build 23 QAT package. You need Python 3.11 or newer, an approved extracted stage on local storage, and its independently supplied SHA256SUMS digest. For model checks, you also need the approved external `.gguf` file on local storage.

## Run the check

From the repository root in PowerShell, set `$Stage`, `$SumsHash`, and optionally `$Model` to the approved inputs. Do not calculate a new trust pin from a package you suspect is wrong. Keep inputs unchanged during the check.

```powershell
python -I -B rust/native_acceptance/offline_diagnostics/diagnose.py --package $Stage --inventory-sha256 $SumsHash --model $Model
```

Omit `--model $Model` for a package-only inspection. The report will say `not_provided`, not `missing`. The command does not use `CREW_GGUF_MODEL`. Exit 0 means the checks in this report passed; exit 1 means at least one check found an issue or lacked evidence; exit 2 means invalid arguments with no JSON report.

## Recover from a finding

| Finding | Next action |
| --- | --- |
| `bundled_runtime_missing` | Ask for a complete copy of the approved stage. Do not copy in DLLs from another build. |
| `host_runtime_missing` | Ask the operator for a Windows x64 host with the approved Visual C++ runtime, including VCOMP140. Do not install anything during the check. |
| `external_model_missing` | Ask for the separately approved local model file. The stage includes a descriptor, not weights. |
| Any `checksum_mismatch` | Stop using the affected input. Ask the operator to confirm the independent pin and supply the exact bytes. Do not re-pin suspect files. A bad inventory pin prevents checks that depend on it. |
| `host_unsupported`, `host_unknown`, `host_runtime_unknown` | Use an approved native Windows x64 host. If the host or runtime state is unknown, ask support to confirm it; do not interpret unknown as a pass. |

For other findings, follow the fixed `next_steps` in the report. Rerun against the corrected inputs. The output contains only the schema version, verdict, fixed check states and finding codes, and fixed recovery text. Share the report via the approved support route; do not attach the command line, package paths, environment, prompts, receipts, or model bytes.

## What the report does not prove

Windows host classification uses the native architecture. A native x64 Python process checks file presence for `msvcp140.dll`, `vcruntime140.dll`, and `vcomp140.dll` in the Win32 system directory; it does not load any of those DLLs. The inventory check hashes the allowlisted payload paths and does not enumerate unrelated files. Model inspection checks only the explicitly provided `.gguf` file's size and digest against the verified descriptor. Use Release Inventory 13 for complete staged membership; use Clean Host Handoff 14 for a separate startup observation. This command does not launch the product, run inference, install or download anything, change security settings, or establish compatibility, release readiness or guest isolation.

To exercise the disposable synthetic fixtures:

```powershell
python -B -m unittest discover -s rust/native_acceptance/offline_diagnostics -v
```
