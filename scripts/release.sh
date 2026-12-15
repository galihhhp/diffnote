#!/usr/bin/env bash
set -euo pipefail

usage() {
  echo "usage: scripts/release.sh <version>"
  echo "       scripts/release.sh --push"
}

VERSION=""
PUSH_ONLY=0
for arg in "$@"; do
  case "$arg" in
    --push) PUSH_ONLY=1 ;;
    -h|--help) usage; exit 0 ;;
    -*) echo "unknown flag: $arg" >&2; usage >&2; exit 2 ;;
    *) VERSION="$arg" ;;
  esac
done

if [ "$PUSH_ONLY" = 1 ] && [ -n "$VERSION" ]; then
  echo "use --push alone, or a version, not both" >&2
  exit 2
fi
if [ "$PUSH_ONLY" = 0 ] && [ -z "$VERSION" ]; then
  usage >&2
  exit 2
fi

git rev-parse --show-toplevel >/dev/null 2>&1 || {
  echo "not inside a git repository" >&2
  exit 1
}
cd "$(git rev-parse --show-toplevel)"

if [ "$PUSH_ONLY" = 1 ]; then
  git push -u origin HEAD
  exit 0
fi

VERSION="${VERSION#v}"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
  echo "version must look like 1.0.0" >&2
  exit 2
}

if [ -n "$(git status --porcelain)" ]; then
  echo "working tree is dirty; commit or stash first:" >&2
  git status --short >&2
  exit 1
fi

if git rev-parse -q --verify "refs/tags/v$VERSION" >/dev/null; then
  echo "tag v$VERSION already exists" >&2
  exit 1
fi

echo "==> cargo test"
cargo test

CURRENT_VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
if [ "$CURRENT_VERSION" = "$VERSION" ]; then
  echo "==> Cargo.toml is already at $VERSION; tagging the current commit"
else
  echo "==> bump to $VERSION"
  sed -i.bak "s/^version = \".*\"/version = \"$VERSION\"/" Cargo.toml
  rm -f Cargo.toml.bak
  cargo metadata --format-version 1 >/dev/null
  git add Cargo.toml Cargo.lock
  git commit -m "chore(release): v$VERSION"
fi
git tag -a "v$VERSION" -m "chore: Release diffnote version $VERSION"
git push -u origin HEAD
git push origin "v$VERSION"

echo "pushed v$VERSION; cargo-dist publishes the release on the tag push:"
git remote get-url origin
