#!/usr/bin/env bash
# Install, update and remove the Debian package in dist the way a user would.
# The update starts from the newest release before it.
# This replaces the installed kram, so it only runs on the throwaway machines of GitHub Actions.
# It needs a token in GH_TOKEN to download the older package.
set -euo pipefail

fail() {
    echo "$*" >&2
    exit 1
}

if [[ "${GITHUB_ACTIONS:-}" != true ]]; then
    fail "This test changes the installed kram. It only runs on GitHub Actions."
fi
cd "$(dirname "${BASH_SOURCE[0]}")/.."
WORK_DIR="$(mktemp -d)"
chmod 755 "$WORK_DIR" # apt reads the packages as another user.

PACKAGES=(dist/kram_*_amd64.deb)
[[ ${#PACKAGES[@]} == 1 && -f "${PACKAGES[0]}" ]] || fail "Expected one Debian package in dist."
NEW="$(dpkg-deb -f "${PACKAGES[0]}" Version)"
OLD=""
RELEASES="$(gh release list --limit 100 --exclude-drafts --exclude-pre-releases \
    --json tagName --jq '.[].tagName | ltrimstr("v")' | sort -V)"
for VERSION in $RELEASES; do
    if dpkg --compare-versions "$VERSION" lt "$NEW"; then OLD="$VERSION"; fi
done
[[ -n "$OLD" ]] || fail "Found no release before $NEW."
gh release download "v$OLD" --pattern "kram_${OLD}_amd64.deb" --dir "$WORK_DIR"
cp "${PACKAGES[0]}" "$WORK_DIR/new.deb"

mkdir -p "$WORK_DIR/data/Łódź"
cp -r src docs README.md "$WORK_DIR/data/"
echo hello > "$WORK_DIR/data/Łódź/Letter ~1.txt"

echo "Install $OLD"
sudo apt-get install -y "$WORK_DIR/kram_${OLD}_amd64.deb"
[[ "$(kram --version)" == "kram $OLD" ]] || fail "Expected kram $OLD."
for FORMAT in krm zip rar arj; do
    kram pack "$WORK_DIR/data" "$WORK_DIR/old.$FORMAT"
done

echo "Update to $NEW"
sudo apt-get install -y "$WORK_DIR/new.deb"
[[ "$(kram --version)" == "kram $NEW" ]] || fail "Expected kram $NEW."
zgrep -q "KRAM $NEW" /usr/share/man/man1/kram.1.gz || fail "Expected the manual page of $NEW."
for FORMAT in krm zip rar arj; do
    kram verify "$WORK_DIR/old.$FORMAT"
    kram unpack "$WORK_DIR/old.$FORMAT" "$WORK_DIR/old-$FORMAT"
    diff -r "$WORK_DIR/data" "$WORK_DIR/old-$FORMAT"
    kram pack "$WORK_DIR/data" "$WORK_DIR/new.$FORMAT"
    kram unpack "$WORK_DIR/new.$FORMAT" "$WORK_DIR/new-$FORMAT"
    diff -r "$WORK_DIR/data" "$WORK_DIR/new-$FORMAT"
done
kram pack "$WORK_DIR/data" "$WORK_DIR/new.iso"
kram info "$WORK_DIR/new.iso" > "$WORK_DIR/iso-list.txt"
grep -Fq 'ISO 9660 / Joliet' "$WORK_DIR/iso-list.txt"
kram verify "$WORK_DIR/new.iso"
kram unpack "$WORK_DIR/new.iso" "$WORK_DIR/new-iso"
diff -r "$WORK_DIR/data" "$WORK_DIR/new-iso"

echo "Remove $NEW"
sudo apt-get remove -y kram-archiver
hash -r
if command -v kram; then fail "kram is still installed."; fi

echo "Install $NEW on a machine without kram"
sudo apt-get install -y "$WORK_DIR/new.deb"
[[ "$(kram --version)" == "kram $NEW" ]] || fail "Expected kram $NEW."
sudo apt-get remove -y kram-archiver
echo "All package checks passed."
