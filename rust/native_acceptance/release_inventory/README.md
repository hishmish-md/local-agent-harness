# Build 23 staged QAT inventory

This read-only diagnostic reconciles the exact layout created by `rust/stage_qat.py`. It does not run the app, adapter, DLLs, or model. It is not a signed manifest, release approval, installed-dependency scan, or verdict on redistribution rights.

## Run

Use Python 3.11+ and Git. From the source repository root, supply a disposable staged **directory**, the full app source commit used by its builder (available in the local Git object store), and the SHA-256 of `SHA256SUMS` obtained separately from the authorized staging handoff. Do not compute a new trust pin from the directory being checked. If supplied a ZIP, verify it against the separate archive pin and extract it safely before running. Keep the staged directory immutable during inspection; the checker is not a sandbox against concurrent writers or a compromised host. Redirect reports outside that directory and retain them only on exit 0.

```sh
D=rust/native_acceptance/release_inventory
python -B "$D/inventory.py" --candidate "$STAGE" --source-revision "$SOURCE_COMMIT" --inventory-sha256 "$SUMS_SHA256" --format json > inventory.json
python -B "$D/inventory.py" --candidate "$STAGE" --source-revision "$SOURCE_COMMIT" --inventory-sha256 "$SUMS_SHA256" --format notices > notices.txt
python -B -m unittest discover -s "$D" -v
```

Exit 0 means structure and bytes reconciled for these inputs. Exit 2 produces no stdout and one fixed diagnostic, such as `missing_payload`, `unexpected_payload`, `inventory_digest`, `payload_digest`, or `runtime_pin`. The checker verifies the independently supplied inventory digest, requires exact inventory-to-disk membership, and checks every file hash. It also verifies the four DLL hashes against the committed staging pins, so reindexing with substituted DLLs does not pass. It rejects links, reparse points, and non-allowlisted names. It reads lock and source blobs from the supplied Git revision, not the working tree; it does not execute the staging script. No CLI output includes the local staging path.

## Reading the reports

- The payload lists file path, byte size, SHA-256, version (or null), and what is and is not established about provenance and licensing. App version is from Cargo.lock, not a binary version or build attestation. The adapter source hash is not proof of how the DLL was built.
- `MODEL-PIN.json` ships; the external `.gguf` does not. No model bytes were inspected. The pinned [publisher snapshot](https://huggingface.co/unsloth/gemma-4-E4B-it-qat-GGUF/tree/8c5a9e4fd5482e2be20fe0bf013b4c262a8f4265) declares Apache-2.0; the report records that declaration, not approval to distribute weights.
- The MIT notice is labeled as a match only when its hash matches `LICENSE` from the pinned [Unsloth source release](https://github.com/unslothai/llama.cpp/releases/tag/b12823-mix-034de92), acquired as `llama.cpp-source-commit-41ac6318ba0dac214b10a3bcabe09567149d49ff.tar.gz`. Its archive SHA-256 and notice digest are pinned in `inventory.py`. A notice match does not establish coverage for the shipped binaries. The third-party notice file's presence does not establish completeness.
- Locked Cargo packages are a separate source list. Their licenses and binary linkage remain unknown. The stated Windows and Visual C++ prerequisites come from `rust/stage_qat.py`; installed prerequisites, imports, and runtime behavior were not probed. The report is not legal clearance; the open review list names the missing evidence.

## Evidence for this checkpoint

The test suite exercises both output formats on a disposable synthetic stage, then checks that missing files, extra files (listed and unlisted), modified payloads, modified inventory, substituted DLLs with a re-pinned inventory, duplicate entries, invalid model metadata, an unpinned source revision, and hard links are refused. It also verifies that editing the working-tree lock does not change the committed evidence read by the checker.

`observed_public_negative.json` records a separate substitution control with real DLL bytes. The Windows x64 CPU ZIP matched the SHA-256 on public release asset 806097436; all four DLLs differed from the exact `rust/stage_qat.py` pins. It used an existing QA executable and inert placeholders for the adapter and unverified notices, with a freshly consistent test manifest. Both formats refused with `runtime_pin`, exit 2, and empty stdout. This control neither used nor reconstructed the authorized candidate. The actual staged candidate, independent `SHA256SUMS` pin, and builder provenance were not available at this checkpoint. No release inventory for that candidate was generated.
