#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

log=$(mktemp)
trap 'rm -f "$log"' EXIT

cargo check --all-targets --message-format short 2>&1 | tee "$log" >/dev/null

if grep -q 'warning:' "$log"; then
  echo "build.sh: warnings present, not building" >&2
  grep 'warning:' "$log" >&2
  exit 1
fi

cargo build --release

stale=0
found=0

while IFS= read -r bin; do
  [ -n "$bin" ] || continue
  found=1
  newer=$(find src Cargo.toml Cargo.lock build.rs rust-toolchain.toml .cargo -newer "$bin" -print -quit 2>/dev/null || true)
  if [ -z "$newer" ]; then
    echo "ok: $bin is newer than every source file"
    continue
  fi
  echo "built ok, stale install: $bin" >&2
  echo "  older than: $newer" >&2
  case "$bin" in
    */bin/*) echo "  fix: cargo install --path . --root ${bin%/bin/*} --force" >&2 ;;
    *) echo "  fix: reinstall however $bin got there" >&2 ;;
  esac
  stale=1
done < <(which -a diffnote 2>/dev/null || true)

[ "$found" = 1 ] || echo "note: diffnote is not on PATH"
[ "$stale" = 0 ] || exit 2
