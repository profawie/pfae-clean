#!/usr/bin/env bash
# Build and publish a GitHub release with the binaries from dist/.
#
#   ./release.sh                 build for this machine, release v<version>
#   ./release.sh mac-universal   any build.sh arguments are passed through
#
# The tag is v<version> from Cargo.toml (e.g. v0.1.0), created on GitHub at
# the current commit. If the release already exists, the files are uploaded
# to it and replace assets with the same name.
#
#   SKIP_BUILD=1   use what is already in dist/
#   DRY_RUN=1      print the gh commands instead of running them
#
# Needs: gh (logged in, `gh auth status`), the current commit pushed.
set -euo pipefail

cd "$(dirname "$0")"
NAME=pfae-clean
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TAG="v$VERSION"
DIST=dist

log() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }
run() { if [[ ${DRY_RUN:-0} == 1 ]]; then echo "+ $*"; else "$@"; fi; }

command -v gh >/dev/null || die "gh (GitHub CLI) is not installed"
gh auth status >/dev/null 2>&1 || die "gh is not logged in; run: gh auth login"

COMMIT=$(git rev-parse HEAD)
[[ -z $(git status --porcelain --untracked-files=no) ]] || die "uncommitted changes; commit them first"
git fetch --quiet origin
[[ -n $(git branch -r --contains "$COMMIT") ]] || die "commit ${COMMIT:0:7} is not pushed; run: git push"

if [[ ${SKIP_BUILD:-0} != 1 ]]; then
    ./build.sh "$@"
fi

# One checksum file per binary so people can verify downloads.
assets=()
for f in "$DIST/$NAME-$VERSION-"*; do
    [[ -f $f && $f != *.sha256 ]] || continue
    (cd "$DIST" && shasum -a 256 "$(basename "$f")" > "$(basename "$f").sha256")
    assets+=("$f" "$f.sha256")
done
[[ ${#assets[@]} -gt 0 ]] || die "nothing in $DIST/ for version $VERSION"

log "Release $TAG at ${COMMIT:0:7} with:"
printf '    %s\n' "${assets[@]}"

if gh release view "$TAG" >/dev/null 2>&1; then
    log "Release $TAG exists, uploading assets"
    run gh release upload "$TAG" "${assets[@]}" --clobber
else
    log "Creating release $TAG"
    run gh release create "$TAG" "${assets[@]}" --target "$COMMIT" --title "$NAME $VERSION" --generate-notes
fi

[[ ${DRY_RUN:-0} == 1 ]] || gh release view "$TAG" --json url --jq .url
