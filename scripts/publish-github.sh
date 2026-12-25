#!/usr/bin/env bash
# SpARK'ı GitHub'a yayımlama betiği.
#
# Ne yapar?
#   1. Depodaki OWNER yer tutucularını GitHub kullanıcı adıyla doldurur ve commit'ler.
#   2. SSH bağlantısını doğrular (isteğe bağlı özel anahtar ile).
#   3. GitHub'da genel (public) depoyu oluşturur: gh CLI ya da GH_TOKEN ile;
#      ikisi de yoksa boş depoyu tarayıcıda oluşturmanızı ister.
#   4. origin uzak deposunu SSH adresine bağlar, main dalını ve etiketi gönderir.
#      Etiket gönderimi GitHub'da sürüm etiketini oluşturur.
#
# Kullanım:
#   scripts/publish-github.sh <github-kullanici> [seçenekler]
#
# Seçenekler:
#   --repo <ad>         Depo adı (varsayılan: SpARK)
#   --tag <vX.Y.Z>      Gönderilecek etiket (varsayılan: v<Cargo.toml sürümü>)
#   --no-tag            Etiket oluşturma / gönderme
#   --ssh-key <yol>     GitHub'a tanımlı SSH özel anahtarının yolu
#                       (örn. ~/.ssh/id_ed25519_github). Verilmezse ssh varsayılanı kullanılır.
#   --ssh-host <ad>     ~/.ssh/config'deki Host takma adı (varsayılan: github.com)
#   --private           Depoyu özel (private) oluştur (varsayılan: public)
#   --no-push           Yalnız hazırlık: OWNER yer tutucularını doldur, itme.
#   --yes               Onay sormadan ilerle (etkileşimsiz ortamlar için)
#   -h, --help          Bu yardımı yazdır
#
# Örnek:
#   scripts/publish-github.sh ustuntas --ssh-key ~/.ssh/id_ed25519_github
#   GH_TOKEN=ghp_xxx scripts/publish-github.sh ustuntas --repo SpARK --tag v0.2.0 --yes
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

usage() {
  sed -n '2,32p' "$0" | sed 's/^# \{0,1\}//'
}

if [ $# -lt 1 ] || [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
  usage
  exit 0
fi

GH_USER="$1"; shift
if ! printf '%s' "$GH_USER" | grep -Eq '^[A-Za-z0-9]([A-Za-z0-9-]{0,38})$'; then
  echo "Geçersiz GitHub kullanıcı adı: ${GH_USER}" >&2
  exit 2
fi

REPO="SpARK"
TAG=""
NO_TAG=0
SSH_KEY=""
SSH_HOST="github.com"
PRIVATE=0
NO_PUSH=0
ASSUME_YES=0

while [ $# -gt 0 ]; do
  case "$1" in
    --repo)     REPO="${2:?--repo için bir ad gerekli}"; shift 2 ;;
    --tag)      TAG="${2:?--tag için bir etiket gerekli}"; shift 2 ;;
    --no-tag)   NO_TAG=1; shift ;;
    --ssh-key)  SSH_KEY="${2:?--ssh-key için bir yol gerekli}"; shift 2 ;;
    --ssh-host) SSH_HOST="${2:?--ssh-host için bir ad gerekli}"; shift 2 ;;
    --private)  PRIVATE=1; shift ;;
    --no-push)  NO_PUSH=1; shift ;;
    --yes)      ASSUME_YES=1; shift ;;
    -h|--help)  usage; exit 0 ;;
    *) echo "Bilinmeyen argüman: $1 (--help yazın)" >&2; exit 2 ;;
  esac
done

say()  { printf '\033[1;36m→\033[0m %s\n' "$*"; }
ok()   { printf '\033[1;32m✔\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m!\033[0m %s\n' "$*" >&2; }
die()  { printf '\033[1;31m✘\033[0m %s\n' "$*" >&2; exit 1; }

need() { command -v "$1" >/dev/null 2>&1 || die "Gerekli araç yok: $1"; }
need git; need ssh

# ---------------------------------------------------------------------------
# 1) Git deposu ve kimlik
# ---------------------------------------------------------------------------
if [ ! -d .git ]; then
  say "Git deposu başlatılıyor (main dalı)"
  git init -q -b main
fi

if ! git config user.name >/dev/null 2>&1; then
  die "git user.name tanımlı değil. Örn: git config --global user.name \"Ad Soyad\""
fi
if ! git config user.email >/dev/null 2>&1; then
  die "git user.email tanımlı değil. Örn: git config --global user.email \"siz@example.com\""
fi

VERSION="$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
if [ -z "$TAG" ] && [ "$NO_TAG" = "0" ]; then
  TAG="v${VERSION}"
fi

# ---------------------------------------------------------------------------
# 2) OWNER yer tutucularını doldur
# ---------------------------------------------------------------------------
# Not: docs/PUBLISHING.md ve bu betik yer tutucu mekanizmasını anlattığı için
# değiştirilmez; onlarda OWNER açıklayıcı metin olarak kalır.
if grep -rIl --exclude-dir=.git --exclude-dir=target --exclude-dir=dist \
     --exclude=PUBLISHING.md --exclude=publish-github.sh 'OWNER' . >/dev/null 2>&1; then
  mapfile -t owner_files < <(grep -rIl --exclude-dir=.git --exclude-dir=target --exclude-dir=dist \
     --exclude=PUBLISHING.md --exclude=publish-github.sh 'OWNER' .)
  say "OWNER yer tutucuları '${GH_USER}' ile dolduruluyor (${#owner_files[@]} dosya)"
  for f in "${owner_files[@]}"; do
    sed -i "s|OWNER|${GH_USER}|g" "$f"
  done
  git add -A
  if ! git diff --cached --quiet; then
    git commit -q -m "chore: GitHub deposu adreslerini doldur (${GH_USER}/${REPO})" || true
    ok "Adres güncellemesi commit'lendi"
  fi
else
  ok "OWNER yer tutucusu kalmamış"
fi

if [ "$NO_PUSH" = "1" ]; then
  ok "Hazırlık tamam (--no-push): değişiklikler yerel depoda, itilmedi."
  exit 0
fi

# ---------------------------------------------------------------------------
# 3) SSH bağlantısı
# ---------------------------------------------------------------------------
SSH_OPTS=(-o BatchMode=yes -o StrictHostKeyChecking=accept-new -o ConnectTimeout=15)
if [ -n "$SSH_KEY" ]; then
  # ~ genişletmesi
  case "$SSH_KEY" in
    "~/"*) SSH_KEY="${HOME}/${SSH_KEY#\~/}" ;;
  esac
  [ -r "$SSH_KEY" ] || die "SSH anahtarı okunamıyor: ${SSH_KEY}"
  SSH_OPTS+=(-i "$SSH_KEY" -o IdentitiesOnly=yes)
fi

say "GitHub SSH bağlantısı sınanıyor (${SSH_HOST})"
set +e
SSH_OUT="$(ssh -T "${SSH_OPTS[@]}" "git@${SSH_HOST}" 2>&1)"
SSH_RC=$?
set -e
if ! printf '%s' "$SSH_OUT" | grep -q "successfully authenticated"; then
  echo "$SSH_OUT" >&2
  if [ -n "$SSH_KEY" ]; then
    die "SSH kimlik doğrulaması başarısız. '${SSH_KEY}' anahtarının GitHub hesabınıza eklendiğinden emin olun: https://github.com/settings/keys"
  else
    die "SSH kimlik doğrulaması başarısız. Anahtarınızı GitHub'a ekleyin ya da --ssh-key <yol> verin."
  fi
fi
SSH_LOGIN="$(printf '%s' "$SSH_OUT" | sed -n 's/^Hi \(.*\)! You.*/\1/p' | head -n1)"
ok "SSH doğrulandı${SSH_LOGIN:+ (Hi ${SSH_LOGIN}!)}"

# ---------------------------------------------------------------------------
# 4) Uzak depo (origin)
# ---------------------------------------------------------------------------
REMOTE_URL="git@${SSH_HOST}:${GH_USER}/${REPO}.git"
if git remote get-url origin >/dev/null 2>&1; then
  CUR_URL="$(git remote get-url origin)"
  if [ "$CUR_URL" != "$REMOTE_URL" ]; then
    say "origin adresi güncelleniyor: ${CUR_URL} → ${REMOTE_URL}"
    git remote set-url origin "$REMOTE_URL"
  fi
else
  git remote add origin "$REMOTE_URL"
  ok "origin eklendi: ${REMOTE_URL}"
fi

if [ -n "$SSH_KEY" ]; then
  # Bu depo için her zaman belirtilen anahtarı kullan
  git config core.sshCommand "ssh -i '${SSH_KEY}' -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new"
fi

# ---------------------------------------------------------------------------
# 5) GitHub'da depoyu oluştur (varsa atla)
# ---------------------------------------------------------------------------
REPO_DESC="SpARK v2 — YouTube kanal alternatifleri, video listesi, transkript kütüphanesi ve abonelik kolajı (Rust + egui)"

repo_exists() {
  if command -v gh >/dev/null 2>&1 && gh auth status -h github.com >/dev/null 2>&1; then
    gh repo view "${GH_USER}/${REPO}" >/dev/null 2>&1
  elif [ -n "${GH_TOKEN:-${GITHUB_TOKEN:-}}" ]; then
    curl -fsSL -o /dev/null -H "Authorization: Bearer ${GH_TOKEN:-$GITHUB_TOKEN}" \
      -H "Accept: application/vnd.github+json" \
      "https://api.github.com/repos/${GH_USER}/${REPO}" 2>/dev/null
  else
    # gh/curl yoksa: SSH ile erişilebiliyorsa depo var say (boş depoda da 0 döner)
    GIT_SSH_COMMAND="ssh ${SSH_OPTS[*]}" git ls-remote "$REMOTE_URL" >/dev/null 2>&1
  fi
}

CREATE_FLAGS=(--description "$REPO_DESC")
if [ "$PRIVATE" = "1" ]; then CREATE_FLAGS+=(--private); else CREATE_FLAGS+=(--public); fi

CREATED=0
if repo_exists; then
  ok "Depo zaten var: https://github.com/${GH_USER}/${REPO}"
else
  if command -v gh >/dev/null 2>&1 && gh auth status -h github.com >/dev/null 2>&1; then
    say "Depo oluşturuluyor (gh CLI): ${GH_USER}/${REPO}"
    gh repo create "${GH_USER}/${REPO}" "${CREATE_FLAGS[@]}" >/dev/null
    CREATED=1
  elif [ -n "${GH_TOKEN:-${GITHUB_TOKEN:-}}" ]; then
    TOKEN="${GH_TOKEN:-$GITHUB_TOKEN}"
    say "Depo oluşturuluyor (GitHub API): ${GH_USER}/${REPO}"
    PRIV_JSON=false; [ "$PRIVATE" = "1" ] && PRIV_JSON=true
    HTTP="$(curl -sS -o /tmp/spark-gh-create.json -w '%{http_code}' \
      -X POST -H "Authorization: Bearer ${TOKEN}" -H "Accept: application/vnd.github+json" \
      "https://api.github.com/user/repos" \
      -d "{\"name\":\"${REPO}\",\"private\":${PRIV_JSON},\"description\":\"${REPO_DESC}\",\"has_issues\":true,\"has_wiki\":false,\"auto_init\":false}")"
    if [ "$HTTP" = "201" ]; then
      CREATED=1
    elif [ "$HTTP" = "422" ]; then
      ok "Depo zaten var (API 422): ${GH_USER}/${REPO}"
    else
      cat /tmp/spark-gh-create.json >&2 || true
      die "Depo oluşturulamadı (HTTP ${HTTP}). Token'ın 'repo' yetkisi olduğundan emin olun."
    fi
  else
    echo
    echo "GitHub'da boş bir depo oluşturmanız gerekiyor (SSH anahtarı tek başına API ile depo açamaz):"
    echo "  1. Şu adresi açın: https://github.com/new?name=${REPO}&owner=${GH_USER}"
    echo "  2. Repository name: ${REPO} · Visibility: $([ "$PRIVATE" = "1" ] && echo Private || echo Public)"
    echo "  3. README, .gitignore, license EKLEMEYİN (boş depo olmalı)"
    echo "  4. Create repository düğmesine basın"
    echo
    echo "İpucu: gh CLI yetkilendirilmişse (gh auth login) ya da GH_TOKEN verilirse bu adım otomatik yapılır."
    if [ "$ASSUME_YES" = "0" ] && [ -t 0 ]; then
      read -r -p "Depoyu oluşturdunuz mu? Devam etmek için Enter'a basın (iptal: Ctrl+C)… " _
    else
      die "Etkileşimsiz ortamda depo yok ve oluşturma aracı yok. --yes ile de çalıştırabilirsiniz (önce depoyu oluşturun)."
    fi
  fi
fi
[ "$CREATED" = "1" ] && ok "Depo oluşturuldu: https://github.com/${GH_USER}/${REPO}"

# ---------------------------------------------------------------------------
# 6) main dalı + etiket gönder
# ---------------------------------------------------------------------------
BRANCH="$(git branch --show-current)"
[ -n "$BRANCH" ] || BRANCH="main"
say "Gönderiliyor: ${BRANCH} → origin"
git push -u origin "$BRANCH" 2>&1 | sed 's/^/    /' || die "git push başarısız oldu"

if [ "$NO_TAG" = "0" ] && [ -n "$TAG" ]; then
  if ! git rev-parse -q --verify "refs/tags/${TAG}" >/dev/null; then
    git tag -a "$TAG" -m "SpARK ${TAG}"
    ok "Etiket oluşturuldu: ${TAG}"
  fi
  say "Etiket gönderiliyor: ${TAG}"
  git push origin "$TAG" 2>&1 | sed 's/^/    /' || warn "Etiket gönderilemedi (belki zaten uzakta var)"
fi

# ---------------------------------------------------------------------------
# 7) Özet
# ---------------------------------------------------------------------------
echo
ok "Yayın tamamlandı!"
echo
echo "  Depo         : https://github.com/${GH_USER}/${REPO}"
echo "  Releases     : https://github.com/${GH_USER}/${REPO}/releases"
echo
echo "Önerilen bir kerelik depo ayarları (GitHub arayüzünde):"
echo "  • Settings → Security → 'Private vulnerability reporting' açın (SECURITY.md için)."
echo "  • Settings → Branches → main için koruma kuralı (require PR; doğrudan push kapalı)."
echo "  • (İsteğe bağlı) Settings → General → Features → Discussions açın."
echo
if [ "$NO_TAG" = "0" ] && [ -n "$TAG" ]; then
  echo "Sürüm paketlerini üretip Releases sayfasına ekleyin:"
  echo "  ./scripts/package-release.sh --target x86_64-unknown-linux-gnu"
  echo "  ./scripts/package-release.sh --target aarch64-unknown-linux-gnu"
  echo "  gh release create ${TAG} dist/*.tar.gz* --generate-notes"
  echo
  echo "Kurulum (yayımlanan sürümden):"
  echo "  curl -fsSL https://raw.githubusercontent.com/${GH_USER}/${REPO}/main/scripts/install.sh | bash"
fi
