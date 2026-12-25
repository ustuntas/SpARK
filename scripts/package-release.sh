#!/usr/bin/env bash
# Yerel release paketi üretir:
#   dist/spark-<sürüm>-<hedef>.tar.gz
#   dist/spark-<sürüm>-<hedef>.tar.gz.sha256
#
# Kullanım:
#   ./scripts/package-release.sh [--target <üçlü>] [--offline]
#   Örn: ./scripts/package-release.sh                      # bu makinenin hedefi
#        ./scripts/package-release.sh --target aarch64-unknown-linux-gnu
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
ROOT="$(pwd)"

TARGET="$(rustc -vV | awk '/^host:/ {print $2}')"
OFFLINE=0

while [ $# -gt 0 ]; do
  case "$1" in
    --target) TARGET="${2:?--target için bir değer gerekli}"; shift 2 ;;
    --offline) OFFLINE=1; shift ;;
    -h|--help) sed -n '2,11p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Bilinmeyen argüman: $1" >&2; exit 2 ;;
  esac
done

VERSION="$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
NAME="spark-${VERSION}-${TARGET}"

echo "→ SpARK ${VERSION} (${TARGET}) release derlemesi"
CARGO_ARGS=(build --release --locked --target "$TARGET")
if [ "$OFFLINE" = "1" ]; then CARGO_ARGS+=(--offline); fi
cargo "${CARGO_ARGS[@]}"

BIN="target/${TARGET}/release/spark"
if [ ! -x "$BIN" ]; then
  echo "İkili bulunamadı: ${BIN}" >&2
  exit 1
fi

rm -rf "dist/${NAME}"
mkdir -p "dist/${NAME}"
cp "$BIN" "dist/${NAME}/spark"
cp README.md LICENSE DISCLAIMER.md CHANGELOG.md "dist/${NAME}/"
cp packaging/spark.desktop packaging/spark.svg "dist/${NAME}/"
tar -C dist -czf "dist/${NAME}.tar.gz" "${NAME}"
(cd dist && sha256sum "${NAME}.tar.gz" > "${NAME}.tar.gz.sha256")

echo
echo "Paket hazır:"
ls -lh "dist/${NAME}.tar.gz" "dist/${NAME}.tar.gz.sha256"
echo
echo "SHA256: $(cut -d' ' -f1 "dist/${NAME}.tar.gz.sha256")"
