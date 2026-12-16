#!/bin/sh
# Run from repository root. No checkout, branch switch or dependency update.
set -eu
base=22486ff4cc010e3708c690d85b7da92a2a749424c4956b8ec27d0dde8ce34ad8
mkdir -p target
tmp=$(mktemp -d "$PWD/target/profile.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
git archive "$base" | tar -xf - -C "$tmp"
bench=crates/core/benches/decision
mkdir -p "$tmp/$bench"
sed '/prepared-only begin/,/prepared-only end/d' "$bench/mod.rs" > "$tmp/$bench/mod.rs"
printf '\n#[cfg(test)]\n#[path = "../benches/decision/mod.rs"]\nmod bench;\n' >> "$tmp/crates/core/src/runtime.rs"
cargo test --offline --locked --release --manifest-path "$tmp/Cargo.toml" -p noesis-core --lib decision_profile -- --ignored --nocapture
