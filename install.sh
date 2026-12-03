#!/bin/sh
# pmusic kurulum betiği.
#
#   curl -fsSL https://raw.githubusercontent.com/Padrosum/pmusic-rs/main/install.sh | sh
#
# Yayımlanmış bir sürüm varsa hazır ikiliyi indirir ve SHA-256 ile doğrular;
# yoksa (ya da PMUSIC_FROM_SOURCE=1 ise) kaynaktan derler. Varsayılan hedef
# ~/.local/bin/pmusic; root gerekmez. Var olan ikili silinmeden
# ~/.local/share/pmusic-backups/ altına yedeklenir.
#
# Ortam değişkenleri:
#   PMUSIC_VERSION       kurulacak etiket (ör. v0.1.0); varsayılan en son sürüm
#   PMUSIC_PREFIX        kurulum öneki; varsayılan ~/.local (ikili: $PREFIX/bin)
#   PMUSIC_FROM_SOURCE   1 ise sürüm aramadan kaynaktan derle
#   PMUSIC_CARGO_FLAGS   kaynak derlemesine ek bayraklar
#                        (ör. "--no-default-features --features lua")
#   PMUSIC_REPO          kaynak deposu (git URL'si)
#   PMUSIC_DOWNLOAD_BASE sürüm dosyalarının adresi (test ve ayna için)

set -eu

REPO_SLUG="Padrosum/pmusic-rs"
REPO="${PMUSIC_REPO:-https://github.com/$REPO_SLUG.git}"
PREFIX="${PMUSIC_PREFIX:-$HOME/.local}"
BIN_DIR="$PREFIX/bin"
BACKUP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/pmusic-backups"

say() { printf 'pmusic: %s\n' "$*"; }
die() { printf 'pmusic: hata: %s\n' "$*" >&2; exit 1; }
has() { command -v "$1" >/dev/null 2>&1; }

fetch() { # fetch URL DOSYA
    if has curl; then
        curl -fsSL --retry 2 -o "$2" "$1"
    elif has wget; then
        wget -q -O "$2" "$1"
    else
        die "curl ya da wget gerekli"
    fi
}

[ "$(uname -s)" = "Linux" ] || die "yalnız Linux destekleniyor ($(uname -s))"
case "$(uname -m)" in
    x86_64 | amd64) ARCH=x86_64 ;;
    aarch64 | arm64) ARCH=aarch64 ;;
    *) ARCH="" ;;
esac

TMP="$(mktemp -d "${TMPDIR:-/tmp}/pmusic-install.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT INT TERM

latest_tag() {
    # Sürüm yoksa API 404 döner; sessizce boş kalır.
    fetch "https://api.github.com/repos/$REPO_SLUG/releases/latest" "$TMP/latest.json" 2>/dev/null || return 0
    sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$TMP/latest.json" | head -n 1
}

install_binary() { # install_binary KAYNAK
    mkdir -p "$BIN_DIR"
    if [ -e "$BIN_DIR/pmusic" ]; then
        mkdir -p "$BACKUP_DIR"
        backup="$BACKUP_DIR/pmusic-$(date +%Y%m%d-%H%M%S)"
        cp -p "$BIN_DIR/pmusic" "$backup"
        say "önceki ikili yedeklendi: $backup"
    fi
    # Çalışan bir pmusic varken de güvenli: önce yanına yaz, sonra taşı.
    cp "$1" "$BIN_DIR/.pmusic.new"
    chmod 755 "$BIN_DIR/.pmusic.new"
    mv -f "$BIN_DIR/.pmusic.new" "$BIN_DIR/pmusic"
}

from_release() { # from_release ETİKET
    tag="$1"
    name="pmusic-$tag-linux-$ARCH"
    base="${PMUSIC_DOWNLOAD_BASE:-https://github.com/$REPO_SLUG/releases/download/$tag}"
    say "$tag indiriliyor ($ARCH)"
    fetch "$base/$name.tar.gz" "$TMP/$name.tar.gz" 2>/dev/null || return 1
    fetch "$base/$name.tar.gz.sha256" "$TMP/$name.tar.gz.sha256" || die "sağlama dosyası indirilemedi"
    if has sha256sum; then
        (cd "$TMP" && sha256sum -c "$name.tar.gz.sha256" >/dev/null) || die "SHA-256 uyuşmuyor; kurulmadı"
    else
        die "sha256sum bulunamadı; doğrulanamayan ikili kurulmaz"
    fi
    tar -xzf "$TMP/$name.tar.gz" -C "$TMP"
    [ -x "$TMP/$name/pmusic" ] || die "arşivde pmusic ikilisi yok"
    install_binary "$TMP/$name/pmusic"
}

from_source() {
    has git || die "kaynaktan derleme için git gerekli"
    has cargo || die "kaynaktan derleme için Rust gerekli: https://rustup.rs"
    if has pkg-config && ! pkg-config --exists alsa 2>/dev/null; then
        say "uyarı: ALSA geliştirme dosyaları bulunamadı (Arch: alsa-lib,"
        say "       Debian/Ubuntu: libasound2-dev, Fedora: alsa-lib-devel)"
    fi
    say "kaynak indiriliyor: $REPO"
    git clone --quiet --depth 1 ${PMUSIC_VERSION:+--branch "$PMUSIC_VERSION"} "$REPO" "$TMP/src" ||
        die "kaynak alınamadı${PMUSIC_VERSION:+ (böyle bir sürüm var mı: $PMUSIC_VERSION?)}"
    say "derleniyor (birkaç dakika sürebilir)"
    # shellcheck disable=SC2086 # bayraklar bilerek bölünür
    (cd "$TMP/src" && cargo build --release --locked -p pmusic-cli ${PMUSIC_CARGO_FLAGS:-})
    install_binary "$TMP/src/target/release/pmusic"
}

if [ "${PMUSIC_FROM_SOURCE:-0}" = "1" ]; then
    from_source
elif [ -z "$ARCH" ]; then
    say "$(uname -m) için hazır ikili yok; kaynaktan derlenecek"
    from_source
else
    tag="${PMUSIC_VERSION:-$(latest_tag)}"
    if [ -n "$tag" ] && from_release "$tag"; then
        :
    else
        say "yayımlanmış ikili bulunamadı; kaynaktan derlenecek"
        from_source
    fi
fi

say "kuruldu: $BIN_DIR/pmusic ($("$BIN_DIR/pmusic" --version 2>/dev/null || echo '?'))"

case ":$PATH:" in
    *":$BIN_DIR:"*)
        first="$(command -v pmusic || true)"
        if [ -n "$first" ] && [ "$first" != "$BIN_DIR/pmusic" ]; then
            say "uyarı: PATH'te önce $first geliyor; bu kurulum gölgede kalır"
        fi
        ;;
    *) say "uyarı: $BIN_DIR PATH'te değil; kabuk ayarına ekle: export PATH=\"$BIN_DIR:\$PATH\"" ;;
esac
say "başlamak için: pmusic"
