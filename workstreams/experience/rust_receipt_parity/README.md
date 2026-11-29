# Synthetic Rust receipt parity

From the repository root, with Python 3.10+ and a Rust toolchain supporting Cargo lockfile v4:

    python -B -m workstreams.experience.rust_receipt_parity.check

This runs `cargo test --locked --offline --manifest-path workstreams/experience/rust_receipt_parity/Cargo.toml` and builds the parity executable in a temporary directory. No Cargo dependencies or network are needed for the check. Use the Cargo test command by itself for the typed Rust tests.

`expected.json` records stdout and exit codes exported from the public `workstreams.experience.transcript_user_summary.examples --demo` CLI at `690839ed4c24c4a075334f0f10b96fe388760843`. The runner checks the exports against a fresh run of that CLI. It obtains only synthetic observation inputs from the public example API and sends them to the separately compiled Rust reducer. No expected text, exit codes, or scenario names are passed to Rust. It compares exact stdout and exits and requires empty stderr. The negative control removes one ACK evidence flag and verifies that an otherwise identical receipt with the wrong Stop verdict fails the same comparison.

The Rust tests also cover explicit false request/completion claims, contradictory Stop evidence, first acknowledgment and loss in a single observation, and previously confirmed Stop followed by separately observed loss. Counts represent only the last report: absent is not zero, and a confirmed Stop says nothing about rollback or already-started work.

Scope: an offline simulator and a private test transport for public synthetic observations. The transport consumes projected evidence, not raw acknowledgment IDs; it does not implement acknowledgment matching. Explicit false request/completion claims are exercised at the typed Rust reducer boundary because the public transcript format does not carry them. Nothing here controls the host, runs a model, or integrates with the desktop app.
