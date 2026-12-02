# Finish-through-release, Stage 5: post-download verification kit

Base and package verifier: `bb5b98f0f4bce289414b4cdd060f605de6d26e25`. Reuses Stage 1 operator (`e872932eee00d27ecb8c6af4fc54788063dbff66`), Stage 2 four-seat verifier (`5126b12ed68b4f618236558f807b8076d64c9229`) and Stage 3 installer verifier (`a823d20d78adf1a7184a28a580971395540721a5`) without changes. The tool is offline. It does not create or fetch tags, download assets, extract archives, install, launch the candidate, perform a rollback, check legal rights, sign or publish. The opted-in evidence replay can invoke only the pinned Stage 1 receipt projector through the existing Stage 2 verifier.

## Before publication: run inert controls

From the root of an LF checkout (Python 3.11+):

```sh
r=rust/native_acceptance/sol_finish/release
python -B -m rust.native_acceptance.sol_finish.release.verify --self-test
python -B -m unittest discover -s "$r" -v
python -B -m rust.native_acceptance.sol_finish.release.verify
```

Expected exits `0/0/3`. Self-test: 2 positives and 8 refusals; no processes, writes or network. Integration tests use actual inert ZIP bytes and the Stage 4 package reconciler, not a published asset or real signer. No public asset was downloaded. The Stage 4 observed pair was nondeterministic; it cannot pass this kit. An approved reproducible build pair and candidate/signature evidence are required for a real replay.

## After owner publication: independent preflight, before any guest action

Only Astra or the authorized independent tester acquires the asset. Obtain the intended tag, tag object SHA (equal to the source SHA for a lightweight tag), peeled source commit, exact asset name, candidate and inventory SHA-256 pins, expected signer and trust policy from the approval channel, not from the downloaded archive. Confirm the local repository has the independently obtained exact tag as well as the candidate source and pinned verifier history. Keep originals immutable, in private fixed-drive directories under exclusive control; the verifier is not a concurrent-writer defense. Independently obtain the public asset into a separate regular file with the exact approved name; don't reuse a candidate file, link or path or manufacture a second copy to claim acquisition. A trusted observer must attest to that separate acquisition. Neither file independence nor a SHA proves where bytes were obtained.

Evidence root contains these fixed names:

- `candidate/` with the exact [Stage 4 evidence layout](../repro/README.md), including independent report pins, archived ZIP, staged checksums, notices/SBOM and detached signature evidence. This is checked against the approved staged package and both retained matching build outputs; the kit doesn't rebuild them. The launcher/installer is not implied by the ZIP.
- `release-plan.json`: exact keys `schema_version:1`, `mode:"approved_release_plan"`, `tag`, `tag_object`, `source_revision`, `asset`, `candidate_sha256`, `inventory_sha256`, `signer_sha256`, `stage4_plan_sha256`, `build_a_sha256`, `build_b_sha256`, `candidate_signer_report_sha256`, `journeys`. `tag` is a simple `v`+digit release tag, not a branch or expression. `asset` is a simple lowercase ZIP filename. Freeze and pin the plan before any guest action. A preflight-only plan can use `journeys:null`; do not add after-the-fact journey pins to qualify old runs.
- `download.json`: exact keys `schema_version:1`, `mode:"post_download_observed"`, `tag`, `tag_object`, `source_revision`, `asset`, `candidate_sha256` (digest observed on the separately obtained file), `download_signer_report_sha256`. The independent observer supplies the pin of the exact report bytes separately. Git readback is local and does not attest that a public release exists.
- `download-signer.json` and `download.sig`: same detached-archive report and byte contract as Stage 4, but the authorized signer verifier must check the separately obtained artifact using the approved policy and record the result separately. Do not borrow a signature claim or trust a checksum from the ZIP. No signature is verified cryptographically by the Python kit; it binds independent external verification to the downloaded bytes, signature bytes, expected signer and policy. Do not treat an unsigned or incompatible signing scheme as supported.

Preflight (PowerShell, from the acceptance checkout repo root):

```powershell
$Check = @('--root',$Evidence,'--download',$SeparateDownload,
  '--plan-sha256',$ApprovedReleasePlanSha,'--download-report-sha256',$IndependentDownloadReportSha)
python -B -m rust.native_acceptance.sol_finish.release.verify @Check
```

Only exit `0 download_evidence_consistent` clears **this identity check**, not guest authorization or release approval. Stop on every other verdict. Use identical verified bytes in the guest and verify receipt of the exact bytes before executing any separately authorized action. The ZIP remains inspection-only on the host.

## Opt-in disposable guest steps, then independent replay

Before the first action, `journeys` in the pinned plan must have exact keys `seats_plan_sha256`, `current_setup_sha256`, `prior_setup_sha256`, `rollback_approval_sha256`, `installer_plans`. `installer_plans` is the exact case-to-pre-run-plan-pin map `fresh`, `cancel`, `uac_denied`, `tampered`, `rollback`. `current_setup_sha256` and `prior_setup_sha256` identify separately approved and externally verified Setup media, not the downloaded portable ZIP; the approved plan binds them to this exercise, not to the ZIP's internal bytes. Use separate disposable disconnected Windows guest scopes with no host credentials, profiles or writable host shares. The release gate is not permission to use Setup, the rollback image, a connected control, model, or runtime outside the respective approved scopes.

1. On the separately approved Setup media follow the [unchanged installer process](../installer/README.md): preflight before each case, capture fresh/cancel/UAC denial/tamper observations with retained full watched state and sentinels. Never execute tampered media. Do not infer Setup flags or UAC, restart, or install results. Keep these case roots under `guest/` according to the exact names above.
2. On the byte-matching downloaded ZIP, follow the [four-seat offline instructions](../seats/README.md), including independent connected control and offline denial witness. In `guest/seats/` use the verified downloaded bytes as the `candidate.zip` evidence copy, the approved staged inventory and model, and actual separate save/reopen captures. Run the [operator crate's inert adverse controls](../operator/README.md) independently; the earlier private runner accepts normal evidence only. A real adverse operator journey remains `not_evaluated` rather than inferred from synthetic controls, exit zero or missing captures. Do not use an earlier observation with a different package/run, even if a status string is the same.
3. For rollback, obtain the separate Stage 3 approval **before** media/actions, verify the current and prior media plus exact owned inventories, then follow only the owner-authorized restore path with both protected sentinel digests and prior registration checked. Never interpret accidental downgrade, a portable folder swap or a Setup exit alone as installed rollback. Use `guest/rollback/` and the unchanged Stage 3 commands. If rollback is not authorized or possible, hold replay; no fallback.
4. The independent observer retains `guest/replay.json`: exact `schema_version:1`, `mode:"observed_private"`, `release_plan_sha256`, `download_sha256`, `seats_witness_sha256`, `installer_cases` with the exact five case keys above, each `{before_sha256,observation_sha256}`. Use distinct installer case/run IDs and unchanged Stage 1/2/3 evidence schemas. Use the observer's separately obtained replay pin, not a checksum taken from the captures.

```powershell
python -B -m rust.native_acceptance.sol_finish.release.verify @Check `
  --guest-opt-in --replay-sha256 $IndependentGuestReplaySha
```

The package gate must pass again before any evidence replay. The kit invokes the existing verifiers; it does not execute these journeys. Exit `0 guest_observations_consistent` indicates exact independently pinned records reconcile, including four normal receipt reopens and distinct installer cases. Missing reopen or missing before/after pins do not pass. Exit `2 refused` means conflicting/invalid evidence (including nondeterministic candidate builds); `3 not_evaluated` means prerequisites unavailable. Do not retry with untrusted/recomputed pins. No output grants release approval; no actual private observations, Windows support thresholds, signer trust or publication are claimed by the public fixture run. Share only the sanitized verdict, counts, and limitations; keep paths, pins, reports, logs, media, signer identity and observations private.
