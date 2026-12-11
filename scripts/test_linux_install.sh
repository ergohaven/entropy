#!/usr/bin/env bash
# Ставит собранные пакеты в чистые образы дистрибутивов их штатными пакетными
# менеджерами. Распаковка проверяет только пути, а установка — что руками
# выписанные зависимости существуют, разрешаются и что приложение с ними
# запускается; порядок версий проверяется тем же компаратором, каким его будет
# сравнивать апгрейд у пользователя.
#
# Образы взяты пинами по дайджесту: «последняя fedora» меняется, и падение
# такого теста иначе не отличить от нашей же регрессии.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="${1:-$ROOT/dist/linux}"
VERSION="${VERSION:-$(sh "$ROOT/scripts/public_version.sh")}"
BASE="${VERSION%%-*}"

command -v docker >/dev/null 2>&1 || {
	echo "docker is required for the clean-install test" >&2
	exit 1
}

DIST="$(cd "$DIST" && pwd)"

# Тот же обход SELinux, что в Taskfile: без него контейнер не видит
# смонтированный каталог и тест «падает» на пустом /pkg.
SELINUX=()
if command -v getenforce >/dev/null 2>&1 && [[ "$(getenforce)" != Disabled ]]; then
	SELINUX=(--security-opt label=disable)
fi

# Официальный образ archlinux существует только для x86_64. На aarch64 Arch-пакет
# ставится в Arch Linux ARM — у проекта нет своего образа в Docker Hub, поэтому
# берётся общественный menci/archlinuxarm (github.com/Menci/docker-archlinuxarm),
# запиненный дайджестом манифеста именно arm64, а не мультиарочного индекса:
# в релиз из него ничего не попадает, это только среда для теста.
HOST_ARCH="$(uname -m)"
case "$HOST_ARCH" in
x86_64) ARCH_IMAGE="archlinux@sha256:82b1b08faae9d61e3e7e13d562f4d09114d939105b0d59ff34140f3bd418593a" ;;
aarch64 | arm64) ARCH_IMAGE="menci/archlinuxarm@sha256:eebdb7091f3cf2ed050591d320d9da28a179306075682b4321239ad7750c01c2" ;;
*) ARCH_IMAGE="" ;;
esac

IMAGES=(
	"deb|debian@sha256:88200866dfff7ea7f5cbcb6ec7c8a701889efe6fe859fe64d6990e4b07ea4171"
	"rpm|fedora@sha256:43b29f65a41eb9c35e1cd5323e3bdf3b655c2357a9f4f1ff2f9c2798e5045d80"
	"archlinux|$ARCH_IMAGE"
)

failures=0
verified=()
for spec in "${IMAGES[@]}"; do
	format="${spec%%|*}"
	image="${spec#*|}"
	if [[ -z $image ]]; then
		echo "skip: $format install test, no pinned image for this host ($HOST_ARCH)"
		continue
	fi
	echo "--- $format in $image"
	if ! docker run --rm "${SELINUX[@]}" \
		-v "$DIST":/pkg:ro \
		-v "$ROOT/scripts/test_linux_install_guest.sh":/guest.sh:ro \
		-e PKG_EXPECTED="$("$ROOT/scripts/pkg_version.sh" "$format" "$VERSION")" \
		-e PKG_RC="$("$ROOT/scripts/pkg_version.sh" "$format" "$BASE-rc.1")" \
		-e PKG_RC2="$("$ROOT/scripts/pkg_version.sh" "$format" "$BASE-rc.2")" \
		-e PKG_STABLE="$("$ROOT/scripts/pkg_version.sh" "$format" "$BASE")" \
		"$image" bash /guest.sh; then
		echo "FAIL: $format install test in $image" >&2
		failures=$((failures + 1))
	fi
	verified+=("$format")
done

((failures == 0)) || {
	echo "$failures clean-install test(s) failed" >&2
	exit 1
}
echo "Clean installs verified for: ${verified[*]}"
