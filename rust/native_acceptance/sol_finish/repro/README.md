# Finish-through-release, Stage 4: Windows build and package evidence

Base `a823d20d78adf1a7184a28a580971395540721a5`. The package reconciler consumes the existing `rust/native_acceptance/release_inventory/inventory.py` at that base and the approved source revision's `rust/app/Cargo.lock`, QAT stage descriptor and adapter source. This is not a production build workflow, linker audit, license determination, signer or release decision.

## Replay the inert controls (Windows / Git Bash)

From a clean LF checkout at the repository root, Python 3.11+:

```sh
r=rust.native_acceptance.sol_finish.repro
python -B -m "$r.verify" --self-test
python -B -m unittest discover -s rust/native_acceptance/sol_finish/repro -v
python -B -m "$r.verify"
```

Expected exits `0`, `0`, `3`. The self-test is nonmutating (no processes, writes or network). Its checks cover matching receipts, same bytes versus different bytes, report reuse, tool drift, stale or wrong signer and artifact identity, unsigned reports, missing dependency and missing notice mapping. The tests also read actual inert ZIP/staged bytes through the existing inventory reader (only source blob retrieval is mocked); an altered file using the same name is not rescued by a locally recomputed checksum. No signature was created or verified cryptographically in the fixtures.

## Two isolated release builds of the native EXE

The selected target is a **probe configuration**, not a minimum/support promise: `x86_64-pc-windows-gnu`, Rust and Cargo 1.87.0 (compiler commit `17067e9ac6d7ecb70e50f92c1944e545188d2359`), GCC 15.2.0, GNU `ld`/`windres` 2.46. Prepare the exact toolchain, matching GNU bin directory and a Cargo cache already containing the pinned index and compressed crate archives. Prepare/fetch dependencies separately, on an approved connected machine if needed, with `cargo fetch --locked --target x86_64-pc-windows-gnu --manifest-path rust/app/Cargo.toml`. The checker never fetches anything. Do not set `RUSTFLAGS`, reuse a target directory, or add a `.cargo` config to force a result; the tool rejects ambient Cargo config within the build's source ancestry and isolates the build variables. Host/tool binaries still require trusted provisioning. The script records their hashes; native compiler subprocess and system library identities are not an OS-level attestation.

Run from the acceptance checkout with `rustup` on PATH pointing to the approved `RUSTUP_HOME`. `$ApprovedRepo` is a clean LF checkout of the **source to build**, `$SourceRevision` its independently approved full SHA, `$NewWorkspace` a nonexistent directory on the fixed local drive outside that checkout, `$ExistingCargoCache` the pre-provisioned Cargo home, `$GnuBin` the approved tool directory. The acceptance checkout and source checkout may be the same when that revision contains the tool and is clean. For the original Stage 4 measurement select the base SHA above in a separate source checkout; no public artifacts are needed.

```powershell
python -B -m rust.native_acceptance.sol_finish.repro.build `
  --repo $ApprovedRepo --source $SourceRevision --workspace $NewWorkspace `
  --cargo-cache $ExistingCargoCache --gnu-bin $GnuBin
```

Both copies verify archive membership and every file against the exact committed Git blob, then build with `cargo build --release --locked --offline --target x86_64-pc-windows-gnu`. Each gets a separate source directory, compressed Cargo cache copy, empty target and temp directory. No existing workspace is overwritten. `build-1/report.json` and `build-2/report.json` in the workspace give the app inventory, target-filtered Cargo graph and private tool hashes. `build.log`, executable and report files remain local; the script does not run the EXE, sign, publish or upload anything. Timing is wall-clock build time (not package, model, startup or latency). Exit `0` means byte-identical for this pair, `1` specifically means nondeterministic/different bytes, `2` means refusal/build failure, `3` means missing target/prerequisites. No timing threshold is chosen. Same-hardware runs don't establish cross-host reproducibility. Compare bytes without stripping timestamps, signatures, or padding. When bytes differ, name the changed artifact and don't promote an otherwise good package to reproducible.

Observed on the original pinned source: the initial run refused with `lock_bytes` (exit `2`) because Windows Git archive conversion changed LF lockfile bytes. With LF archive settings and the exact Git blob cross-check, both source builds completed in 38,748 ms and 35,540 ms. Their `crew-native.exe` sizes were 2,431,390 and 2,430,797 bytes; the graph contained 29 entries in each. The comparison returned `nondeterministic_bytes` (exit `1`). The PE headers differed in COFF timestamp, but this does not explain the size difference by itself. No package, signer, guest, or hardware-support claim was evaluated.

`windows-repro.yml` is an **inactive** source template kept here rather than in `.github/workflows`. It mirrors the local command on a dedicated, pre-provisioned disposable Windows runner without release credentials. Astra alone decides whether to copy/activate it. Manual approved `main` dispatch only, least-privilege read access, no upload steps or release actions. Keep retained worker files private; only the fixed JSON summary goes to the job summary. No GitHub workflow run is part of this checkpoint.

## Astra-only package reconciliation

This is a read-only QAT ZIP route with detached external signature evidence. It does not verify an installer or an Authenticode PE signature, certify a cryptographic implementation, probe hardware, or assert legal notice coverage. Supply immutable independently approved inputs. Do not take the expected checksum, expected signer or verification report from the same untrusted bundle. Keep the independently received pins private. If the build bytes differ, stop before package promotion; source-only observations do not attest to this archive or its runtime.

Fixed layout in `$Evidence` on a local fixed drive: `plan.json`, `build-a.json`, `build-b.json`, `build-a.exe`, `build-b.exe`, `staged/` (exact QAT stage including its `SHA256SUMS`), final `artifact.zip`, approved `sbom.json`, `signer-report.json` and detached `artifact.sig`. The two build records and EXEs come from distinct isolated builds, not two names for one capture. Independently record each build report digest and the signer report digest from its trusted source. The QAT package must contain the observed app bytes; a signed/modified internal EXE or differently assembled package requires a separate approved contract, not a repin here.

All JSON records have exact keys with v1 integer schema. Pin byte-exact UTF-8 JSON, not a reserialization:

- `plan.json`: `schema_version`, `mode:"approved_package_evidence"`, `source_revision`, `target`, `lock_sha256`, `tool_sha256`, `archive_sha256`, `inventory_sha256`, `sbom_sha256`, `adapter_version`, `signer_sha256`, `trust_policy_sha256`, `notices`. Source is a full local commit, target is the probe target above. `tool_sha256` is the independently reviewed map for `cargo`, `rustc`, `gcc`, `ld`, `windres`; `signer_sha256` is the expected signer certificate fingerprint; `trust_policy_sha256` binds the approved policy used externally. Archive and staged manifest pins are separate. Adapter version is independently observed/approved, not inferred from a DLL filename.
- `build-a.json` and `build-b.json`: exact `report.json` emitted by the local gate (distinct `build_id`, same source, lock, target, release profile, tools and Cargo graph). The explicit independent pins on the command line prevent replacing those reports with locally regenerated manifest rows. The EXEs must match both declared sizes and digests. Graph membership/versions are checked against the committed lock, with the target graph taken from both independently pinned builds rather than assumed from all lockfile entries.
- `sbom.json`: `schema_version`, `source_revision`, `target`, `scope:"archive_members_and_target_cargo_graph"`, `payload`, `cargo_graph`, `notices`. This is a narrow machine-readable bill, not a CycloneDX/SPDX or binary-linkage attestation. `payload` maps exactly each staged payload path (excluding the checksum manifest itself) to `{kind,bytes,sha256,version}`. Use the existing inventory categories and versions, null only where that source reports no version, and `adapter_version` from the plan for the adapter. `cargo_graph` is exactly the resolved `[{name,version}, ...]` set from the independent builds. `notices` lists the independently reviewed sorted, unique nonempty staged notice paths per `cargo:<name>@<version>` and `payload:<exe-or-dll-path>`. Only the existing QAT license/third-party notice paths are supported. The SBOM map must match the separate approved plan map and actual packaged notice files and bytes. That is binding, not proof of legal completeness or distribution rights. Include additional review records on the private route if the actual notice set or format is outside this contract.
- `signer-report.json`: `schema_version`, `mode:"external_verification"`, `source_revision`, `target`, `artifact_sha256`, `scheme:"detached_archive"`, `status:"verified"`, `signer_sha256`, `trust_policy_sha256`, `signature_sha256`, `trusted_chain:true`, `signed_bytes_verified:true`. Only the authorized independent verifier can attest exact signed archive bytes, detached signature and current approved trust policy. The tool checks its independently supplied report pin and binds all those identities to the approved plan and retained bytes. Do not synthesize this report or substitute a Windows file property. False/unavailable/unsigned/untrusted is not a pass.

From the repo root where the plan's source revision is fetchable locally:

```powershell
python -B -m rust.native_acceptance.sol_finish.repro.verify --root $Evidence `
  --plan-sha256 $ApprovedPlanSha --build-a-sha256 $ObservedBuildASha `
  --build-b-sha256 $ObservedBuildBSha --signer-report-sha256 $ExternalSignerReportSha
```

`0 package_evidence_consistent` is exact archive, build, inventory, SBOM, notices and external attestation reconciliation only. `1 nondeterministic_bytes` means the two observed builds differ and package claims were not evaluated. `2 refused` and `3 not_evaluated` describe inconsistent and missing evidence respectively. The verifier never launches a package or installer and never returns release approval. Actual linked dependency completeness, signer assurance, rights and the final release decision remain with Astra and the owner. Do not publish bytes, private checksums, paths, keys, reports or logs.
