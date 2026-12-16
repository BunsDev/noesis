#!/bin/sh
# Run from repository root. The temporary examples share a dependency cache.
set -eu
base=22486ff4cc010e3708c690d85b7da92a2a749424c4956b8ec27d0dde8ce34ad8
out="$PWD/target/qualification/perf"
mkdir -p "$out"
export CARGO_TARGET_DIR="$out/build"
case "${1:-all}" in
build|all)
  tmp=$(mktemp -d "$out/sources.XXXXXXXX")
  trap 'rm -rf "$tmp"' EXIT
  for side in original candidate; do
    tree="$tmp/$side"
    mkdir "$tree"
    if [ "$side" = original ]; then
      git archive "$base" Cargo.toml Cargo.lock crates | tar -xf - -C "$tree"
    else
      cp -R Cargo.toml Cargo.lock crates examples "$tree"
    fi
    mkdir -p "$tree/crates/core/examples"
    cp crates/core/benches/projects/durable.rs "$tree/crates/core/examples/$side.rs"
    cat >> "$tree/crates/core/src/ledger.rs" <<'RS'

// Read-only assertion on the same connection used to record decisions.
impl Ledger {
    pub fn assert_settings(&self) {
        assert_eq!(self.0.query_row("PRAGMA synchronous",[],|r|r.get::<_,i64>(0)).unwrap(),2);
        assert_eq!(self.0.query_row("PRAGMA journal_mode",[],|r|r.get::<_,String>(0)).unwrap(),"delete");
        assert_eq!(self.0.query_row("PRAGMA foreign_keys",[],|r|r.get::<_,i64>(0)).unwrap(),1);
        assert_eq!(self.0.query_row("PRAGMA fullfsync",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        assert!(self.0.is_autocommit());
    }
}
RS
    cargo build --offline --locked --release -j2 --manifest-path "$tree/Cargo.toml" -p noesis-core --example "$side"
    cp "$CARGO_TARGET_DIR/release/examples/$side" "$out/$side"
  done
  ;;
run) ;;
*) echo 'Usage: paired.sh [build|run|all]' >&2; exit 2 ;;
esac
if [ "${1:-all}" != build ]; then
  {
    echo "side,example,wall_ns,cpu_ns"
    i=0
    while [ "$i" -lt 24 ]; do
      if [ $((i%2)) = 0 ]; then order="original candidate"; else order="candidate original"; fi
      for side in $order; do "$out/$side" "$side"; done
      i=$((i+1))
    done
  } > "$out/paired.csv"
  python3 crates/core/benches/projects/summarize.py "$out/paired.csv"
fi
