# Build 23 source baseline — local review candidate

Two different products of this checkout: `rust/app` is the Win32 candidate; `rust/reference_desktop` is the WebView2 comparison harness. Passing the latter does not approve replacing the former. The six roadmap entries remain read-only.

On Windows with the MSVC Rust toolchain, Windows SDK, Node and pre-provisioned Cargo dependencies, run from repository root:

    cargo test --locked --offline --manifest-path rust/app/Cargo.toml
    cargo test --locked --offline --manifest-path rust/gemma_fixture_gate/Cargo.toml
    cargo test --locked --offline --manifest-path rust/parallel_wave/Cargo.toml --workspace
    cargo test --locked --offline --manifest-path rust/reference_desktop/Cargo.toml --features qa

These are fixture/source checks, not packaged acceptance. Weights, runtime binaries, operator profiles, private acceptance evidence and signed releases are not included. Do not treat missing runtime data as a passing live model test. Never run against an operator profile. Stage a versioned candidate only with separately verified dependencies. Pending: packaging from a clean source checkout, host-level offline verification, owner acceptance and scope review. No cutover or release.
