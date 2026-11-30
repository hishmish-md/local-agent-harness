# Rust Plan-Preview & Consent-Validation Parity (`rust_plan_parity`)

Portable, zero-dependency Rust library and offline QA CLI implementing exact parity with the Python plan-preview and consent-validation reference (`014b5f54c2e01d2c1f04d2c2af61e3a4a2edddab`) for `F-NEON-01 / NEON-RUST-PLAN-PARITY-04` (`source=7262239910`).

See [SPEC.md](SPEC.md) for full input/output schemas, canonical SHA-256 consent binding, refusal precedence, non-execution invariants, and reference-vs-CLI distinctions.

## 1. Toolchain & Dependency Preparation (Separate from Offline Execution)
- Requires Rust (`rustc`, `cargo`, `rustfmt`, `clippy`, edition 2021) and Python 3.11+.
- Zero external Rust crates are used (`[dependencies]` is empty), so no crates.io downloads are needed once the Rust toolchain is installed.
- If preparing a scratch toolchain on Windows GNU, keep `CARGO_HOME` and `RUSTUP_HOME` outside the repo and pass `--no-modify-path` to `rustup-init`.

## 2. Offline Verification Commands (Repo Root, `PYTHONPATH` Unset)
```sh
# Rust formatting, strict Clippy, and locked offline tests
cargo fmt --manifest-path workstreams/skills/rust_plan_parity/Cargo.toml -- --check
cargo clippy --locked --offline --manifest-path workstreams/skills/rust_plan_parity/Cargo.toml --all-targets -- -D warnings
cargo test --locked --offline --manifest-path workstreams/skills/rust_plan_parity/Cargo.toml

# Differential Python-vs-Rust parity + same-count negative control (uses isolated temp CARGO_TARGET_DIR)
env -u PYTHONPATH python -B workstreams/skills/rust_plan_parity/diff_driver.py

# Predecessor Python suites (all 6 modules)
for d in offline_dryrun_plan dryrun_plan_envelope plan_dryrun_checks plan_preview_card plan_controller_contract plan_controller_acceptance; do
  env -u PYTHONPATH python -B -m unittest discover -s workstreams/skills/$d -v
done
```

## 3. Scope & Limitations
- Pure library API (`evaluate_preview_card`, `evaluate_controller_input`, `render_preview_text`) is independent of the CLI for direct integration without subprocesses.
- Preview readiness and `controller_eligible=true` never trigger execution, host actions, model calls, network calls, or filesystem writes.
- Build 23 desktop integration and live runtime acceptance remain with Astra.
