# GitHub'a Yayımlama Rehberi

Bu belge SpARK'ın GitHub üzerinde açık kaynak olarak yayımlanması için hazırlanan
altyapıyı ve yayımlama adımlarını anlatır. Depo `ustuntas/SpARK` adresi için
hazırlanmıştır: rozet bağlantıları, `Cargo.toml` `repository` alanı,
`scripts/install.sh`, issue şablonları ve lisans bilgisi `ustuntas` kullanıcısına
ve `Murat Üstüntaş <ustuntas@gmail.com>` kimliğine göre ayarlıdır.
`scripts/publish-github.sh`, `OWNER` yer tutucusu içeren bir kopyada (ör. çatal)
bu yer tutucuyu yine kullanıcı adıyla doldurabilir; bu belge ve betiğin kendisi
mekanizmayı anlattığı için değiştirilmez.

## Depoda hazır olan altyapı

| Dosya | İşlev |
|---|---|
| `LICENSE` | MIT lisansı |
| `DISCLAIMER.md` | Yalnızca eğitim amaçlı kullanım, telif hakları ve sorumluluk reddi bildirimi (TR + EN) |
| `README.md` | Özellikler, kurulum, kullanım, mimari, lisans |
| `CHANGELOG.md` | Keep a Changelog biçiminde sürüm notları (`0.2.0`) |
| `CONTRIBUTING.md` | Geliştirme ortamı, PR süreci, tasarım ilkeleri |
| `CODE_OF_CONDUCT.md` | Contributor Covenant 2.1 |
| `SECURITY.md` | Güvenlik açığı bildirim politikası |
| `.github/ISSUE_TEMPLATE/*` | Hata ve özellik önerisi formları |
| `.github/PULL_REQUEST_TEMPLATE.md` | PR kontrol listesi |
| `.github/dependabot.yml` | Haftalık crate güncellemeleri |
| `packaging/spark.desktop`, `packaging/spark.svg` | Masaüstü kısayolu ve simge |
| `scripts/install.sh` | Release'ten indirip kuran dağıtım betiği |
| `scripts/package-release.sh` | Yerel release paketi (`dist/…tar.gz + .sha256`) |
| `scripts/publish-github.sh` | Depoyu oluşturma, yer tutucuları doldurma, push + etiket |
| `docs/screenshots/` | README için ekran görüntüleri (Türkçe ve İngilizce arayüz) |
| `docs/PUBLISHING.md` | Bu belge |

## Yayımlamak için gereken bilgiler

Aşağıdaki bilgiler verildiğinde yayın tek komutla yapılır:

1. **GitHub kullanıcı adı:** `ustuntas` (depo adresleri bu ada göre ayarlandı).
2. **SSH bağlantısı:** GitHub hesabına tanımlı SSH anahtarının yolu
   (örn. `~/.ssh/id_ed25519_github`) — ya da `~/.ssh/config` içinde
   `github.com` için tanımlı olan anahtarın kullanılacağı bilgisi.
   Anahtar parola korumalıysa `ssh-agent` çalışıyor olmalıdır.
3. **(İsteğe bağlı) Depoyu otomatik oluşturma yetkisi:**
   - `gh auth login` ile CLI yetkilendirilmişse ya da
   - `GH_TOKEN` / `GITHUB_TOKEN` ortam değişkeninde `repo` yetkili bir
     kişisel erişim belirteci (PAT) varsa depo betik tarafından otomatik açılır.
   - İkisi de yoksa betik sizi boş depoyu tarayıcıda oluşturmaya yönlendirir
     (SSH anahtarı tek başına GitHub API'de depo açamaz).

### GitHub tarafındaki ön koşul

- SSH açık anahtarı GitHub hesabına ekli olmalı:
  <https://github.com/settings/keys>
- Hızlı sınama: `ssh -T git@github.com` → `Hi <kullanıcı>! You've successfully authenticated…`

## Yayımlama adımları

```bash
cd /depo/dizini/SpARK     # örn. ~/SpARK

# 1) (İsteğe bağlı) Önizleme: yalnız hazırlık denetimi yapar, itmez
scripts/publish-github.sh ustuntas --repo SpARK --ssh-key ~/.ssh/id_ed25519_github --no-push

# 2) Yayınla: depoyu oluşturur, main dalını ve v0.2.0 etiketini gönderir
scripts/publish-github.sh ustuntas --repo SpARK --ssh-key ~/.ssh/id_ed25519_github
```

Betiğin yaptıkları:

1. `OWNER` yer tutucularını `Cargo.toml`, `README.md`, `CHANGELOG.md`,
   `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, `.github/**` ve
   `scripts/install.sh` içinde kullanıcı adıyla değiştirir ve commit'ler
   (`docs/PUBLISHING.md` ve `scripts/publish-github.sh` hariç). Bu depoda yer
   tutucu kalmadığı için bu adım "OWNER yer tutucusu kalmamış" deyip geçer.
2. SSH bağlantısını doğrular (`ssh -T git@<host>`); başarısız olursa durur.
3. `origin` uzak deposunu `git@github.com:<kullanici>/<repo>.git` yapar; özel
   anahtar verildiyse bu depo için `core.sshCommand` ayarlar.
4. Depoyu oluşturur (gh CLI → GitHub API → elle oluşturma yönlendirmesi).
5. `main` dalını gönderir; etiketi oluşturup gönderir. Sürüm paketlerini
   `scripts/package-release.sh` ile yerelde üretip GitHub Release sayfasına
   ekleyin (x86_64 ve aarch64 + `.sha256`).
6. Özet ve önerilen depo ayarlarını yazdırır.

### Betik seçenekleri

| Seçenek | Açıklama |
|---|---|
| `--repo <ad>` | Depo adı (varsayılan `SpARK`) |
| `--tag <vX.Y.Z>` | Gönderilecek etiket (varsayılan `v<Cargo.toml sürümü>`) |
| `--no-tag` | Etiket oluşturma/gönderme |
| `--ssh-key <yol>` | Kullanılacak SSH özel anahtarı |
| `--ssh-host <ad>` | `~/.ssh/config` Host takma adı (varsayılan `github.com`) |
| `--private` | Depoyu özel oluştur (varsayılan: public) |
| `--no-push` | Yalnız yer tutucu doldurma (itme yok) |
| `--yes` | Onay sormadan ilerle |

## Yayın sonrası kontrol listesi

GitHub arayüzünde bir kerelik yapılması önerilenler:

- [ ] **Kalite kapıları (yerel):** `cargo fmt --all -- --check`,
      `cargo clippy --all-targets -- -D warnings`, `cargo test` ve
      `cargo build --locked` temiz geçti mi?
- [ ] **Release oluştu:** Depo → Releases → `v0.2.0` altında
      `spark-0.2.0-x86_64-unknown-linux-gnu.tar.gz` ve `…aarch64…` + `.sha256`.
      Paketler `scripts/package-release.sh --target <üçlü>` ile üretilip
      sürüme eklenir (`gh release create v0.2.0 dist/*.tar.gz* --generate-notes`).
- [ ] **Private vulnerability reporting:** Settings → Security →
      *Private vulnerability reporting* açık (SECURITY.md için).
- [ ] **Branch protection:** Settings → Branches → `main` için PR zorunlu, doğrudan push kapalı.
- [ ] **(İsteğe bağlı) Discussions:** Settings → General → Features → Discussions.
- [ ] **About:** Depo sağ üst → About → açıklama ve konular (topics):
      `rust`, `egui`, `youtube`, `desktop-app`, `transcript`, `linux`.
- [ ] `scripts/install.sh --repo ustuntas/SpARK --dry-run` ve ardından gerçek
      kurulumla paketin çalıştığını doğrulayın:

      ```bash
      curl -fsSL https://raw.githubusercontent.com/ustuntas/SpARK/main/scripts/install.sh | bash
      spark
      ```

## Sürüm yükseltme

```bash
# 1) Cargo.toml sürümünü ve CHANGELOG.md'yi güncelle (0.2.0 → 0.3.0)
# 2) Commit'le ve etiketi gönder:
git tag -a v0.3.0 -m "SpARK v0.3.0"
git push origin main v0.3.0
```

Etiket gönderildikten sonra paketleri üretip GitHub Release'e ekleyin:

```bash
./scripts/package-release.sh --target x86_64-unknown-linux-gnu
./scripts/package-release.sh --target aarch64-unknown-linux-gnu
gh release create v0.3.0 dist/*.tar.gz* --generate-notes
```

## Yerel paketleme ve doğrulama

```bash
./scripts/package-release.sh            # dist/spark-0.2.0-<hedef>.tar.gz + .sha256
./scripts/install.sh --dry-run --repo <kullanici>/SpARK
bash -n scripts/*.sh                    # sözdizimi denetimi
```

## Yer tutucu (`OWNER`) durumu

Depo artık `ustuntas` kullanıcısına göre ayarlı olduğundan `OWNER` yer tutucusu
kalmamıştır. Denetim komutu yalnız bu belgeyi ve betiği (açıklayıcı metin
olarak) göstermelidir:

```bash
grep -rn --exclude-dir=.git --exclude-dir=target --exclude-dir=dist 'OWNER' .
```

Başka bir hesap adına yayınlamak için tüm `ustuntas` geçen adresleri yeni
kullanıcı adıyla değiştirin (ör. `grep -rl ... | xargs sed -i 's/ustuntas/<yeni>/g'`)
veya depoyu `OWNER` yer tutuculu bir şablondan çatallayıp betiği olduğu gibi
kullanın.
- `scripts/install.sh` (`SPARK_REPO` varsayılanı)
