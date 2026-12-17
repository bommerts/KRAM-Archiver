#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

ARCH="$(dpkg --print-architecture)"
if [[ "$ARCH" != amd64 ]]; then
    echo "KRAM supports Debian amd64 builds." >&2
    exit 1
fi
PKG_NAME="kram-archiver"
OUT_DIR="$ROOT_DIR/dist"
VERSION="$(dpkg-parsechangelog -SVersion)"
OUT_DEB="$OUT_DIR/kram_${VERSION}_${ARCH}.deb"

echo "[1/4] Building the KRAM CLI..."
mkdir -p "$OUT_DIR" "$ROOT_DIR/target"
STAGE_DIR="$(mktemp -d "$ROOT_DIR/target/deb.XXXXXXXX")"
trap 'rm -rf -- "$STAGE_DIR"' EXIT
make install DESTDIR="$STAGE_DIR" PREFIX=/usr
CLI="$STAGE_DIR/usr/bin/kram"
if [[ "$("$CLI" --version)" != "kram $VERSION" ]]; then
    echo "The CLI version must match debian/changelog." >&2
    exit 1
fi
echo "[2/4] Preparing kram-archiver $VERSION..."
mkdir -p "$STAGE_DIR/DEBIAN"
gzip -9n "$STAGE_DIR/usr/share/man/man1/kram.1"
install -m 0644 debian/copyright "$STAGE_DIR/usr/share/doc/$PKG_NAME/copyright"
gzip -9nc debian/changelog > "$STAGE_DIR/usr/share/doc/$PKG_NAME/changelog.gz"

INSTALLED_KB="$(du -sk "$STAGE_DIR/usr" | cut -f1)"
DEPENDS="$(dpkg-shlibdeps -O -e"$CLI" | sed -n 's/^shlibs:Depends=//p')"
test -n "$DEPENDS"

cat > "$STAGE_DIR/DEBIAN/control" <<EOF
Package: ${PKG_NAME}
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${INSTALLED_KB}
Depends: $DEPENDS
Provides: kram
Maintainer: KRAM Contributors <noreply@github.com>
Homepage: https://github.com/bommerts/KRAM-Archiver
Description: Multi-format lossless archiver (.kram, .krm, .zip, .rar, .arj)
 KRAM is a 100% bit-for-bit lossless compression format (.kram/.krm) and
 multi-format archiver with semantic domain transforms, FastCDC/BLAKE3
 deduplication, Zstd, LZMA2, rANS, and optional CUDA neural compression,
 plus native ZIP/ZIP64, RAR5/RAR4, and ARJ support.
EOF

cat > "$STAGE_DIR/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "configure" ] && command -v update-mime-database >/dev/null 2>&1; then
    update-mime-database /usr/share/mime >/dev/null 2>&1 || true
fi
exit 0
EOF
chmod 0755 "$STAGE_DIR/DEBIAN/postinst"

cat > "$STAGE_DIR/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-mime-database >/dev/null 2>&1; then
    update-mime-database /usr/share/mime >/dev/null 2>&1 || true
fi
exit 0
EOF
chmod 0755 "$STAGE_DIR/DEBIAN/postrm"

echo "[3/4] Building ${OUT_DEB}..."
dpkg-deb --build --root-owner-group -Zxz -z9 "$STAGE_DIR" "$OUT_DEB"

echo "[4/4] Inspecting package metadata..."
dpkg-deb --info "$OUT_DEB"
dpkg-deb --contents "$OUT_DEB"
echo "BUILT ${OUT_DEB} OK!"
