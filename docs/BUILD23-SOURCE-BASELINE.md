# Build 23 source baseline — local review candidate

Two different products of this checkout: `rust/app` is the Win32 candidate; `rust/reference_desktop` is the WebView2 comparison harness. Passing the latter does not approve replacing the former. The six roadmap entries remain read-only.

On Windows with the MSVC Rust toolchain, Windows SDK, Node and pre-provisioned Cargo dependencies, run from repository root:

    cargo test --locked --offline --manifest-path rust/app/Cargo.toml
    cargo test --locked --offline --manifest-path rust/gemma_fixture_gate/Cargo.toml
    cargo test --locked --offline --manifest-path rust/parallel_wave/Cargo.toml --workspace
    cargo test --locked --offline --manifest-path rust/reference_desktop/Cargo.toml --features qa

These are fixture/source checks, not packaged acceptance. Weights, runtime binaries, operator profiles, private acceptance evidence and signed releases are not included. Do not treat missing runtime data as a passing live model test. Never run against an operator profile. Stage a versioned candidate only with separately verified dependencies. Source publication cleared. Clean-host offline verification and owner release acceptance remain open. No cutover or release.

## Relocated preview (Windows PowerShell, Python 3.12+)

From a clean checkout, set $approved to the approved prior preview package and $dest to a new directory outside it. Stop on any nonzero exit code.

    cargo build --release --locked --offline --manifest-path rust/app/Cargo.toml
    $exe = 'rust/app/target/release/crew-native.exe'
    $pin = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLowerInvariant()
    python -B rust/stage_pinned_preview.py --exe $exe --approved-package $approved --destination $dest
    python -B rust/verify_pinned_preview.py $dest --exe-sha256 $pin

Keep the build hash separately. The runtime and adapter are checked against existing pins, not rebuilt. This is not binary signing or clean-host certification.
