#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if (( $# > 2 )) && { (( $# != 5 )) || [[ "$3" != --from-binary ]]; }; then
  echo "Usage: $0 [version [output [--from-binary path sha256]]]" >&2
  exit 2
fi
VERSION="${1:-${GITHUB_REF_NAME:-}}"
if [[ -z "$VERSION" ]]; then
  VERSION="v$(sh "$ROOT/scripts/public_version.sh")"
fi

# shellcheck disable=SC1091
source "$ROOT/scripts/appimagetool_pin.sh"
# Образ собирается из бинарника этого хоста инструментом этого хоста, поэтому
# архитектура одна на всё: имя файла, пин appimagetool и рантайм внутри образа.
# APPIMAGE_ARCH (его выставляет Taskfile) может только совпасть с хостом.
HOST_APPIMAGE_ARCH="$(appimagetool_arch)"
APPIMAGE_ARCH="$(appimagetool_arch "${APPIMAGE_ARCH:-$HOST_APPIMAGE_ARCH}")"
if [[ "$APPIMAGE_ARCH" != "$HOST_APPIMAGE_ARCH" ]]; then
  echo "APPIMAGE_ARCH=$APPIMAGE_ARCH, but this host builds $HOST_APPIMAGE_ARCH; cross-building an AppImage is not supported" >&2
  exit 1
fi

OUT="${2:-$ROOT/dist/release/entropy-${VERSION}-${APPIMAGE_ARCH}.AppImage}"
# Кэш инструментов общий с nfpm, который кладёт туда же scripts/prepare_env.sh,
# и переживает `cargo clean`.
APPIMAGETOOL="${APPIMAGETOOL:-$ROOT/.cache/tools/appimagetool-${APPIMAGE_ARCH}.AppImage}"
# mksquashfs пишет в образ mtime каждого файла, а AppDir собирается `install`ом
# «сейчас», поэтому две сборки одного дерева иначе дают разные суммы.
SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$ROOT" log -1 --pretty=%ct 2>/dev/null || echo 315532800)}"
export SOURCE_DATE_EPOCH

cd "$ROOT"
APPIMAGETOOL_URL="${APPIMAGETOOL_URL:-$(appimagetool_pinned_url "$APPIMAGE_ARCH")}"
APPIMAGETOOL_SHA256="${APPIMAGETOOL_SHA256:-$(appimagetool_pinned_sha256 "$APPIMAGE_ARCH")}"

# OUT и путь загрузки appimagetool приезжают снаружи: путь канонизируется
# (симлинки, `..`) и обязан лежать строго внутри сборочных каталогов репозитория.
# Корни фиксированные — ни TMPDIR, ни DIST сюда не попадают: иначе вызывающий
# сам выбирает, куда сборке можно писать (`DIST=.` — весь репозиторий).
BUILD_ROOTS=("$ROOT/target" "$ROOT/dist" "$ROOT/.cache")

build_path() {
  local name="$1" path="$2" resolved root root_resolved
  resolved="$(realpath -m -- "$path")"
  for root in "${BUILD_ROOTS[@]}"; do
    root_resolved="$(realpath -m -- "$root")"
    # Только строго внутри: сам корень (`target`, `dist`) — не место для файла.
    if [[ "$resolved" == "$root_resolved"/* ]]; then
      printf '%s\n' "$resolved"
      return 0
    fi
  done
  echo "$name='$path' resolves to '$resolved', outside ${BUILD_ROOTS[*]}" >&2
  return 1
}

OUT="$(build_path OUT "$OUT")"

TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
BINARY="$TARGET_DIR/release/entropy"
if (( $# == 5 )); then
  BINARY="$4"
  "$ROOT/scripts/verify_sha256.sh" "$BINARY" "$5"
else
  cargo build --release --locked --bin entropy
fi

# По пути, пришедшему снаружи, ничего не удаляем: между проверкой и удалением
# идёт долгий cargo build, и каталог-предок успевают подменить симлинком.
# Сборка идёт в собственном каталоге, а в OUT готовый образ попадает rename'ом.
mkdir -p "$TARGET_DIR/appimage"
WORK="$(mktemp -d "$TARGET_DIR/appimage/build.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
APPDIR="$WORK/Entropy.AppDir"
mkdir -p \
  "$APPDIR/usr/bin" \
  "$APPDIR/usr/share/applications" \
  "$APPDIR/usr/share/metainfo" \
  "$APPDIR/usr/share/icons"

install -m 0755 -- "$BINARY" "$APPDIR/usr/bin/entropy-eh"
if (( $# == 5 )); then
  # Verify the staged bytes too, in case the source binary changed during copy.
  "$ROOT/scripts/verify_sha256.sh" "$APPDIR/usr/bin/entropy-eh" "$5"
  MACHINE="$(LC_ALL=C readelf -h "$APPDIR/usr/bin/entropy-eh" | sed -n 's/^ *Machine: *//p')"
  case "$APPIMAGE_ARCH:$MACHINE" in
    'x86_64:Advanced Micro Devices X86-64' | 'aarch64:AArch64') ;;
    *) echo "Cannot package executable marked '$MACHINE' as $APPIMAGE_ARCH" >&2; exit 1 ;;
  esac
  echo "Reusing verified executable: $BINARY (SHA-256 $5)"
fi

# Ничего не бандлим: единственные ELF-зависимости бинарника — libc/libm/libgcc,
# весь GUI-стек (libGL, xkbcommon, X11/xcb, wayland) грузится через dlopen, а
# hidapi собран с чисто растовым hidraw-бэкендом и libudev не требует. Подсовывать
# хостовые библиотеки через LD_LIBRARY_PATH при этом опаснее, чем полезно: они
# перебивали бы системные у всего, что подгрузится позже.
cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/entropy-eh" "$@"
EOF
chmod 0755 "$APPDIR/AppRun"

# Те же .desktop, metainfo и иконки, что уходят в deb/rpm/arch: описание
# приложения должно быть одним во всех форматах.
install -m 0644 "$ROOT/packaging/linux/entropy-eh.desktop" "$APPDIR/usr/share/applications/entropy-eh.desktop"
install -m 0644 "$ROOT/packaging/linux/com.ergohaven.entropy.metainfo.xml" \
  "$APPDIR/usr/share/metainfo/com.ergohaven.entropy.metainfo.xml"
for icon in "$ROOT"/assets/icons/hicolor/*/apps/entropy.png; do
  relative="${icon#"$ROOT/assets/icons/hicolor/"}"
  install -Dm0644 "$icon" "$APPDIR/usr/share/icons/hicolor/${relative%/*}/entropy-eh.png"
done

# appimagetool ищет .desktop и иконку с именем из Icon= в корне AppDir.
install -m 0644 "$ROOT/packaging/linux/entropy-eh.desktop" "$APPDIR/entropy-eh.desktop"
printf 'X-AppImage-Version=%s\n' "${VERSION#v}" >> "$APPDIR/entropy-eh.desktop"
install -m 0644 "$ROOT/assets/icons/hicolor/256x256/apps/entropy.png" "$APPDIR/entropy-eh.png"
# .DirIcon создаём сами: appimagetool делает это уже после нормализации времён,
# и его симлинк со временем «сейчас» ломает воспроизводимость образа.
ln -s entropy-eh.png "$APPDIR/.DirIcon"

find "$APPDIR" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +

if [[ ! -x "$APPIMAGETOOL" ]]; then
  # Проверяется только путь загрузки: готовый инструмент из образа лежит в
  # /usr/local/bin и не переписывается, а сюда мы пишем.
  APPIMAGETOOL="$(build_path APPIMAGETOOL "$APPIMAGETOOL")"
  APPIMAGETOOL_DOWNLOAD="$WORK/appimagetool.download"
  curl -fsSL "$APPIMAGETOOL_URL" -o "$APPIMAGETOOL_DOWNLOAD"
  "$ROOT/scripts/verify_sha256.sh" "$APPIMAGETOOL_DOWNLOAD" "$APPIMAGETOOL_SHA256"
  chmod 0755 "$APPIMAGETOOL_DOWNLOAD"
  mkdir -p "$(dirname "$APPIMAGETOOL")"
  mv "$APPIMAGETOOL_DOWNLOAD" "$APPIMAGETOOL"
else
  "$ROOT/scripts/verify_sha256.sh" "$APPIMAGETOOL" "$APPIMAGETOOL_SHA256"
fi

# mksquashfs 4.3 внутри закреплённого appimagetool пакует хвосты файлов во
# фрагменты в порядке гонки своих потоков, и один и тот же AppDir даёт разные
# образы. Флаги в mksquashfs appimagetool не пробрасывает и берёт его по
# фиксированному пути рядом с собой, поэтому запускаем распакованную копию
# (сумма выше проверена у самого AppImage), где mksquashfs обёрнут в
# `-processors 1`.
TOOL_DIR="$WORK/tool"
mkdir "$TOOL_DIR"
(cd "$TOOL_DIR" && "$APPIMAGETOOL" --appimage-extract >/dev/null)
MKSQUASHFS="$TOOL_DIR/squashfs-root/usr/lib/appimagekit/mksquashfs"
mv "$MKSQUASHFS" "$MKSQUASHFS.real"
cat > "$MKSQUASHFS" <<'EOF'
#!/bin/sh
exec "$0.real" "$@" -processors 1
EOF
chmod 0755 "$MKSQUASHFS"

IMAGE="$WORK/entropy.AppImage"
ARCH="$APPIMAGE_ARCH" "$TOOL_DIR/squashfs-root/AppRun" --comp xz "$APPDIR" "$IMAGE"
chmod 0755 "$IMAGE"
[[ "$(build_path OUT "$OUT")" == "$OUT" ]] || exit 1
mkdir -p "$(dirname "$OUT")"
mv -fT "$IMAGE" "$OUT"
echo "Built $OUT"
