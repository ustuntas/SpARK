#!/usr/bin/env bash
# SpARK kurulum betiği — GitHub Releases'ten en son Linux ikilisini indirip kurar.
#
# Kullanım:
#   ./scripts/install.sh                      # en son sürümü ~/.local altına kur
#   ./scripts/install.sh --version v0.2.0     # belirli sürüm
#   ./scripts/install.sh --prefix /usr/local  # başka bir önek (gerekirse sudo)
#   ./scripts/install.sh --dry-run            # indirmeden yalnız planı yazdır
#
# Uzaktan çalıştırma:
#   curl -fsSL https://raw.githubusercontent.com/ustuntas/SpARK/main/scripts/install.sh | bash
#
# Ortam değişkenleri: SPARK_REPO (varsayılan ustuntas/SpARK), SPARK_VERSION, SPARK_PREFIX
set -euo pipefail

REPO="${SPARK_REPO:-ustuntas/SpARK}"
VERSION="${SPARK_VERSION:-latest}"
PREFIX="${SPARK_PREFIX:-$HOME/.local}"
DRY_RUN=0

usage() {
  sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'
}

while [ $# -gt 0 ]; do
  case "$1" in
    --version) VERSION="${2:?--version için bir değer gerekli}"; shift 2 ;;
    --prefix)  PREFIX="${2:?--prefix için bir yol gerekli}"; shift 2 ;;
    --repo)    REPO="${2:?--repo için sahip/ad gerekli}"; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Bilinmeyen argüman: $1 (--help yazın)" >&2; exit 2 ;;
  esac
done

if [ -z "$REPO" ] || [ "${REPO#*/}" = "$REPO" ]; then
  echo "Uyarı: depo adresi 'sahip/ad' biçiminde olmalı (varsayılan: ustuntas/SpARK)." >&2
  echo "        --repo sahip/ad ya da SPARK_REPO ortam değişkeni verin." >&2
  exit 1
fi

need() {
  command -v "$1" >/dev/null 2>&1 || { echo "Gerekli araç bulunamadı: $1" >&2; exit 1; }
}
need curl
need tar
need sha256sum

case "$(uname -s)" in
  Linux) : ;;
  *) echo "Bu betik yalnızca Linux için hazırlanmıştır (bulunan: $(uname -s))." >&2; exit 1 ;;
esac

case "$(uname -m)" in
  x86_64|amd64)  ARCH="x86_64-unknown-linux-gnu" ;;
  aarch64|arm64) ARCH="aarch64-unknown-linux-gnu" ;;
  *) echo "Desteklenmeyen mimari: $(uname -m) — desteklenenler: x86_64, aarch64." >&2; exit 1 ;;
esac

api_url="https://api.github.com/repos/${REPO}/releases"
if [ "$VERSION" = "latest" ]; then
  release_url="${api_url}/latest"
else
  release_url="${api_url}/tags/${VERSION}"
fi

echo "→ Sürüm bilgisi alınıyor: ${REPO} (${VERSION})"
release_json="$(curl -fsSL -H 'Accept: application/vnd.github+json' "$release_url")" || {
  echo "Sürüm bilgisi alınamadı: ${release_url}" >&2
  echo "İnternet bağlantınızı ve depo adresini kontrol edin." >&2
  exit 1
}

latest_tag="$(printf '%s' "$release_json" | grep -o '"tag_name": *"[^"]*"' | head -n1 | sed 's/.*"\([^"]*\)"$/\1/')"
asset_url="$(printf '%s' "$release_json" \
  | grep -o '"browser_download_url": *"[^"]*"' \
  | sed 's/.*"\(https[^"]*\)"$/\1/' \
  | grep -E "spark-.*-${ARCH}\.tar\.gz$" \
  | head -n1 || true)"

if [ -z "$asset_url" ]; then
  echo "Bu sürümde ${ARCH} için paket bulunamadı (${latest_tag:-bilinmiyor})." >&2
  exit 1
fi

asset_name="$(basename "$asset_url")"
sha_url="${asset_url}.sha256"

bin_dir="${PREFIX}/bin"
app_dir="${PREFIX}/share/applications"
icon_dir="${PREFIX}/share/icons/hicolor/scalable/apps"

echo "→ Paket: ${asset_name} (${latest_tag})"
echo "→ Kurulum: ${bin_dir}/spark"
echo "→ Masaüstü kısayolu: ${app_dir}/spark.desktop"
echo "→ Simge: ${icon_dir}/spark.svg"

if [ "$DRY_RUN" = "1" ]; then
  echo "(dry-run) Hiçbir dosya değiştirilmedi."
  exit 0
fi

tmp_dir="$(mktemp -d)"
cleanup() { rm -rf "$tmp_dir"; }
trap cleanup EXIT

echo "→ İndiriliyor: ${asset_url}"
curl -fL --retry 3 --progress-bar -o "${tmp_dir}/${asset_name}" "$asset_url"
curl -fsSL --retry 3 -o "${tmp_dir}/${asset_name}.sha256" "$sha_url" || {
  echo "Uyarı: sha256 dosyası indirilemedi; bütünlük doğrulaması atlanıyor." >&2
}

if [ -s "${tmp_dir}/${asset_name}.sha256" ]; then
  echo "→ Bütünlük doğrulanıyor..."
  (cd "$tmp_dir" && sha256sum -c "${asset_name}.sha256")
fi

tar -C "$tmp_dir" -xzf "${tmp_dir}/${asset_name}"
pkg_dir="${tmp_dir}/$(basename "$asset_name" .tar.gz)"
if [ ! -x "${pkg_dir}/spark" ]; then
  echo "Paket içinde spark ikilisi bulunamadı: ${pkg_dir}" >&2
  exit 1
fi

mkdir -p "$bin_dir" "$app_dir" "$icon_dir"
install -m 755 "${pkg_dir}/spark" "${bin_dir}/spark"
if [ -f "${pkg_dir}/spark.desktop" ]; then
  install -m 644 "${pkg_dir}/spark.desktop" "${app_dir}/spark.desktop"
fi
if [ -f "${pkg_dir}/spark.svg" ]; then
  install -m 644 "${pkg_dir}/spark.svg" "${icon_dir}/spark.svg"
fi

command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$app_dir" >/dev/null 2>&1 || true
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f "${PREFIX}/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo
echo "SpARK kuruldu: ${bin_dir}/spark"
case ":$PATH:" in
  *":${bin_dir}:"*) : ;;
  *)
    echo "Not: ${bin_dir} PATH'te değil. Şunu eklemeyi düşünün:"
    echo "     echo 'export PATH=\"${bin_dir}:\$PATH\"' >> ~/.bashrc  # ya da ~/.zshrc"
    ;;
esac
echo
echo "Gereksinimler (çalışma zamanı): curl (zorunlu), yt-dlp ve ffmpeg (transkript/indirme için),"
echo "xdg-open (tarayıcı açmak için). Eksikse Ayarlar → Araçlar bölümü uyarı gösterir."
echo "Başlatmak için: spark   (veya uygulama menüsünden 'SpARK')"
