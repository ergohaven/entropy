# Building and packaging Entropy

For prebuilt downloads, see the [installation guide](docs/installation.md).

## Local development

Install the Rust toolchain pinned in this repository. On Linux, see
[Prerequisites](#prerequisites) or run `task prepare` to install the native build
and packaging dependencies. Then, from the repository root:

```sh
cargo run
cargo build --release
```

If you use Nix, `nix develop` opens a shell with the toolchain and native dependencies.

## macOS and Windows builds

To build a macOS app bundle and DMG on macOS:

```sh
scripts/build_macos_app.sh
```

This compiles `entropy` once and uses that executable for both `.app.zip` and
`.dmg`. Set `TARGET=aarch64-apple-darwin` for Apple Silicon or
`TARGET=x86_64-apple-darwin` for Intel to select the slice explicitly. After a
local packaging failure, reuse the binary and recorded digest from the successful
build of that same target and source:

```sh
TARGET=aarch64-apple-darwin scripts/build_macos_app.sh --from-binary "$binary" "$expected_sha256"
```

This is the local packaging path, not a way to feed an unqualified binary to
release signing. The signed release still starts from its qualified native app.

To build a Windows x86_64 portable executable on Windows (PowerShell):

```powershell
.\scripts\build_windows_installer.ps1 -Target x86_64-pc-windows-msvc -Portable
```

Omit `-Portable` to make the local installer instead (requires `ISCC.exe`).
To package either format without running Cargo again, use the matching executable
and digest printed by the successful build, for example:

```powershell
.\scripts\build_windows_installer.ps1 -Portable -FromBinary $binary -BinarySha256 $expectedSha256
```

Both packagers honor `CARGO_TARGET_DIR`. Windows reads the public version from the
executable unless `-Version` is specified. These commands do not change the
release asset names, CI qualification or signing requirements.

To compile a Windows executable from Linux with the GNU target:

```sh
cargo build --locked --release --target x86_64-pc-windows-gnu --bin entropy
```

For Linux packages and AppImages, use [go-task](https://taskfile.dev). Run `task`
without arguments to list the available targets.

## Local checks and GitHub releases

Branch pushes and pull requests do not start GitHub Actions. Build the change
locally for the platform it affects and run its relevant tests before pushing or
merging. For a Linux test AppImage, run `task linux:appimage`. For the local
Windows and macOS build commands, see above. A native test artifact is not a
substitute for the pinned Linux packages or stable-signed macOS DMGs.

`task linux:appimage` builds only the `entropy` release binary and packages it
once. `task linux:all` shares one Cargo build across all Linux package formats.
Both use the same Cargo target directory, including an explicit
`CARGO_TARGET_DIR`; keep it stable to reuse dependency and build caches.

If only AppImage packaging failed, retry the package step without Cargo. Use
the executable and SHA-256 from the successful build for the intended source
and host architecture (the AppImage task logs both before it starts packing):

```sh
scripts/build_linux_appimage.sh "v$(sh scripts/public_version.sh)" \
  dist/entropy-retry.AppImage --from-binary "$binary" "$expected_sha256"
```

This verifies the executable digest and the staged ELF architecture, then uses
the same pinned packager. It does not silently select an old binary or replace
release qualification. To exercise the build flow without compiling Rust or
downloading packaging tools, run `bash scripts/test_linux_build_flow.sh` with
go-task on `PATH`.

If you change release infrastructure, run the workflow contract tests locally:

```sh
python3 -m unittest discover -s .github/scripts -p 'test_*.py' -v
python3 scripts/test_macos_manual_workflow.py
```

The deployed release workflow still runs qualification on GitHub Actions.
Use the local path below to qualify its replacement without publishing files
or changing the deployed workflow.

### Qualify a local release candidate

Use a dedicated clean checkout at the same commit on each native build host.
Set up the usual build dependencies on each host (see the platform sections
below). Linux package checks also need Docker, Task, Xvfb, D-Bus, and Pillow;
the Nix checks need a local Nix store with flakes enabled. Use a fresh release
output directory outside the checkout for each gate. Pass the same full commit
SHA to all of them:

```sh
python3 -B scripts/qualify_local_release.py <gate> --source-sha "$SOURCE_SHA" --output "$OUT/<gate>"
```

Run `linux-x86_64-native`, `linux-x86_64-packages`, and `nix-x86_64` on Linux
x86_64; `linux-aarch64-packages` and `nix-aarch64` on Linux ARM64;
`windows-x86_64-native` on Windows with the MSVC Rust toolchain and Git Bash on
PATH; and `macos-arm64-native` / `macos-x86_64-native` on their respective Macs.
Each successful gate retains a receipt and its log. The Linux package gates
and the Windows gate also retain the exact distributable files.

On either native Mac, use the same clean checkout and assemble a private
`CARGO_TARGET_DIR` with the two qualified executables at
`aarch64-apple-darwin/release/entropy` and `x86_64-apple-darwin/release/entropy`.
Use `TARGET=universal` and a private, fresh `RUNNER_TEMP`. Compile `scripts/import_macos_certificate.swift`
with `swiftc` to `$RUNNER_TEMP/entropy-certificate-import` **before** exposing
signing credentials. Set `ENTROPY_LOCAL_SIGNING_SHA` to `$SOURCE_SHA`, and
`ENTROPY_LOCAL_ARM64_SHA256` and `ENTROPY_LOCAL_X86_64_SHA256` to the
`binary_sha256` values from their respective native receipts. Run
`bash scripts/sign_macos_release.sh` with the existing release certificate via
the Mac's approved secret provisioning. Run `bash
scripts/collect_macos_signing_evidence.sh` without signing credentials.
The signer checks both input hashes, combines and signs the app once without
rebuilding, and writes `dist/macos-universal/entropy-$TAG-macos-universal.dmg`.
The collector mounts that exact DMG read-only and verifies the app and executable
for both architectures with the existing certificate pin. Do not copy credentials
into receipts or release outputs. Before publishing, verify installation and
launch on Intel and Apple Silicon. Entropy 0.7 on macOS can open the release page
for the first universal upgrade; its direct-download matcher predates Universal 2.

Gather only the `.log`/`.json` pairs under `$OUT/proofs`, the ten original
input files (four per Linux architecture, one Windows EXE, and one signed Mac
DMG) under `$OUT/assets`, and
`signing-evidence.txt` plus `SHA256SUMS` under
`$OUT/signing/release-signing-evidence-universal`. `pack-local` keeps the four
Linux x86_64 files separate, but wraps the four unchanged ARM64 packages in
`entropy-$TAG-linux-arm64.zip`. Each ARM64 member is checked against its native
receipt. The public set has seven downloads plus `SHA256SUMS.txt`, which
covers the ZIP as a whole. Freeze and check the candidate offline:

```sh
python3 -B scripts/release_candidate.py pack-local --tag "$TAG" \
  --assets "$OUT/assets" --proofs "$OUT/proofs" --signing "$OUT/signing" \
  --output "$OUT/candidate"
```

Before retiring the old workflow, verify this complete candidate and exercise
installation/startup on the native platforms, including the signed macOS
upgrade. Do not tag or publish during this trial. After the cutover is approved
and deployed, `publish-local --candidate … --output …` requires an authorized,
already pushed annotated tag at the candidate commit and rejects a commit that
still contains the old tag workflow. It uploads the original bytes into a
draft, verifies them before publishing, then verifies anonymous downloads.
After that succeeds, use `scripts/update_homebrew.py --tag "$TAG" --publish`
with the authorized release identity; it checks the actual public DMGs again.

### Deployed GitHub route (until cutover)

Prepare the intended public version and changelog on `main`, then run
**Actions → Release → Run workflow** on `main` with **prepare_release** enabled
and **macos_signing_test** disabled. An already tagged or published version is
rejected before expensive work starts.

Preparation calls `release-validation.yml` for the full native suites,
reproducible Linux container builds and clean-distribution installation checks,
and `nix.yml` for both supported systems. The exact Linux AppImage is also started
under an isolated virtual display, with its startup receipt and screenshot retained.
Linux and Windows release files come
from those successful owners, without a second production build. macOS signing
reuses the qualified app executable; its importer is compiled before credentials
are provided, and signatures, readonly-mounted DMGs and keychain cleanup retain
their existing checks. The separate opted-in signing-test branch is unchanged.

The successful run retains a **release-candidate** artifact for 14 days. Repeating
preparation for the same commit reuses an available qualified candidate instead
of rerunning the matrix; the new run summary links to the original artifact. It binds
the exact commit, tree, version, qualification proofs, signing evidence and eleven
public binaries plus their checksum file. Nothing is published during preparation.

To publish, create and push the intended annotated `v0.*` tag at that candidate's
exact commit, using the authorized maintainer identity. The tag workflow finds
the successful candidate and verifies its source and frozen bytes. It performs
no Rust builds or native test reruns: the same files are staged in a draft,
downloaded and checked before publication as Latest, then downloaded again
through their anonymous public URLs.

A missing, expired, failed or different-source candidate blocks promotion; it
never silently starts another full build. If source, version or packaging changes,
prepare the corrected commit explicitly. A publication retry reuses matching
stored files and never overwrites a conflicting asset or moves an existing tag.
Publications are serialized across tags, and an older delayed candidate cannot
replace an already newer Latest release.

## Two ways to build

- **native** — build on the host, with the prerequisites installed there.
  Entry points: `task build`, `task linux:all`.
- **container** — the same artifacts from a pinned toolchain image, on any host
  with Docker and nothing else installed. Entry point: `task docker:linux`.

Both run the same tasks and produce the same files in `dist/linux/`. The
container is the canonical release path: it is the only one with a fully pinned
toolchain. A native build is for development and test artifacts — its
compiler and system libraries are whatever the host happens to have.

## Quick start

```sh
task prepare        # install the prerequisites for this host
task build          # release binary
task linux:all      # deb, rpm, archlinux and AppImage in dist/linux/
```

Or, with nothing installed but Docker:

```sh
task docker:linux
```

`task prepare` accepts flags after `--`; `task prepare -- --dry-run` prints what
would be installed without touching anything. It exits non-zero when a tool it
needs is still missing afterwards, so it works as a gate in scripts; pass
`-- --no-strict` to install what is available and ignore the rest.

## Prerequisites

`task prepare` installs these for you. It knows the Debian/Ubuntu, openSUSE,
Fedora, Arch and Alpine package managers; on anything else install the
equivalents by hand.

| Tool | Needed for | Where it comes from |
| --- | --- | --- |
| Rust toolchain | everything | [asdf](https://asdf-vm.com) from `.tool-versions`, or [rustup](https://rustup.rs) |
| GUI/HID build headers | `cargo build` | distro packages, same set as CI |
| `nfpm` | deb/rpm/archlinux | downloaded into `.cache/tools/` |
| `appimagetool` | AppImage | downloaded into `.cache/tools/` on first use |
| `bsdtar` | `scripts/test_linux_packages.sh` | `libarchive-tools` / `bsdtar` / `libarchive` |
| Python 3 + Pillow | `task icons`, only when the logo changes | install separately in the icon-maintenance environment |

Downloaded tools live in `.cache/tools/` inside the repository rather than being
installed system-wide. The Taskfile appends that directory to `PATH` for the
duration of a command, so nothing leaks into your shell, and anything already on
your `PATH` wins — a system-wide `nfpm` is used as-is and never downloaded.
Deleting `.cache/` undoes all of it.

Every download is checksummed before use. The nfpm version and digests live in
`scripts/tool_pins.sh`; the appimagetool release and its x86_64 and aarch64
digests live in `scripts/appimagetool_pin.sh` and are moved together by
`bash scripts/update_appimagetool_pin.sh <release-tag>`. An unknown platform is
an error rather than an unverified download.

## Task reference

| Task | What it does |
| --- | --- |
| `task` | list all tasks |
| `task version` | print the version parsed from `Cargo.toml` |
| `task prepare` | install the build and packaging prerequisites |
| `task build` | `cargo build --release --locked --bin entropy` |
| `task clean` | remove `dist/`, `target/appimage`, `target/nfpm`, `target/repro` |
| `task icons` | generate ICO, ICNS and hicolor icons from `assets/entropy.png` (Python 3 + Pillow) |
| `task linux:deb` | `.deb` in `dist/linux/` |
| `task linux:rpm` | `.rpm` |
| `task linux:arch` | `.pkg.tar.zst` |
| `task linux:pkg` | all three |
| `task linux:appimage` | `.AppImage` |
| `task linux:all` | packages + AppImage |
| `task linux:test` | assert the contents, modes and versions of what was built |
| `task linux:repro` | build twice from the same tree and compare checksums |
| `task linux:install-test` | clean-install the packages in Debian/Fedora/Arch containers (Arch Linux ARM on aarch64) |
| `task docker:image` | build the `entropy-build:local` toolchain image |
| `task docker:linux` | `linux:all` inside that image |
| `task docker:repro` | `linux:repro` inside that image |

`task docker:linux` builds the image first if needed. The container mounts the
repository at `/work` and runs as your own user, so everything it writes —
`dist/`, `target/`, `.task/` — belongs to you and needs no ownership fixup
afterwards. Setting `DOCKER_IMAGE_READY=1` skips the image build, for CI setups
that build it in a separate, layer-cached step.

The image pins its base by digest, not by tag: `rust:1.97-bookworm` is rebuilt
upstream, and without the digest the same `Dockerfile` would give a different
toolchain on different days. The Debian archive is pinned too — `DEBIAN_SNAPSHOT`
points `apt` at a dated snapshot instead of the rolling mirror, so the build
headers and runtime do not change under the same `Dockerfile`. `nfpm`, `go-task`
and `appimagetool` come from the same pins the host path uses;
`scripts/test_toolchain_pins.sh` fails the build if `.tool-versions`, the
`Dockerfile` and the CI `setup-task` version ever disagree.

`install_debian_dependencies.sh` keeps package selection on that authenticated
snapshot. If a snapshot package download fails, it can fetch the same pool path
from `deb.debian.org`, but only with the exact SHA-256 supplied by the snapshot's
APT metadata. It does not add rolling package indexes, select newer versions or
disable signature checks. Missing snapshot indexes, unavailable matching pool
objects and checksum mismatches still fail the build. This is a transport
fallback, not a replacement archive: packages removed from both services need
an intentional pin update or restoration of the snapshot service.

The dependency-layer regression tests run with the other cheap CI contracts:
`python3 -m unittest discover -s .github/scripts -p 'test_*.py' -v`.

## Reproducibility

Same tree in, same bytes out — `task linux:repro` (or `task docker:repro`) is
what makes that a checked claim rather than a hope: it builds everything twice
and compares SHA-256 sums. Release validation runs the container variant and
retains the build it verified; ordinary test builds do not repeat this work.

Three things make it hold. Timestamps come from the commit rather than the clock:
`SOURCE_DATE_EPOCH` is derived from `git log -1 --pretty=%ct` and honoured by
both nfpm and the AppImage (whose `AppDir` mtimes are normalised before
`mksquashfs` sees them). The toolchain is fixed by digest, snapshot and
version pin as described above. And `mksquashfs` runs single-threaded: the
4.3 build inside the pinned appimagetool packs file tails into fragments in
whatever order its threads finish, so the same `AppDir` produced different
images. appimagetool passes no options through, so the build runs an extracted
copy of it whose `mksquashfs` is wrapped with `-processors 1`.

Overriding `SOURCE_DATE_EPOCH` in the environment wins, which is what a release
pipeline building from a tag should do.

## What ends up in a package

| Path | Source |
| --- | --- |
| `/usr/bin/entropy-eh` | `cargo build --release` |
| `/usr/share/applications/entropy-eh.desktop` | `packaging/linux/entropy-eh.desktop` |
| `/usr/share/metainfo/com.ergohaven.entropy.metainfo.xml` | `packaging/linux/` |
| `/usr/lib/udev/rules.d/59-vial.rules` | `packaging/linux/59-vial.rules` |
| `/usr/share/icons/hicolor/*/apps/entropy-eh.png` | `assets/icons/` |
| `/usr/share/doc/entropy-eh/LICENSE` | `LICENSE` |

The AppImage ships the same desktop entry, metainfo and icons, so an app
installed from a package and one launched from the AppImage describe themselves
identically.

Two levels of checks cover this, both run during release validation:

- `scripts/test_linux_packages.sh` (`task linux:test`) reads the built artifacts
  and asserts every path, its mode (`0755` for the binary, `0644` for everything
  else), the udev rule marker and the version each format recorded. It also
  extracts the AppImage and runs it: the executable bit says nothing about
  whether it starts.
- `scripts/test_linux_install.sh` (`task linux:install-test`) installs the
  packages in pinned, minimal Debian, Fedora and Arch images (Arch Linux ARM
  on aarch64) with their own package managers, starts the app there, checks the
  version ordering with the distro's own comparator and then removes the package
  again. Only a clean image
  proves the hand-written dependencies resolve — on a build host everything they
  name is already present as a build dependency.

The packaged udev rule uses `TAG+="uaccess"` and hands the device to the logged
in session, so no group membership is needed. It lands in `/usr/lib/udev`, which
does not collide with the `/etc/udev` copy that `linux/udev/install-vial-rules.sh`
writes for source checkouts; the `/etc` copy keeps taking precedence.

### Dependencies

Package dependencies are declared by hand rather than auto-detected. The binary
has exactly three ELF dependencies — `libc`, `libm` and `libgcc_s` — because the
whole GUI stack is loaded through `dlopen`, hidapi uses its pure-Rust hidraw
backend instead of libudev, and file dialogs go through xdg-desktop-portal rather
than GTK. Auto-detection would therefore declare almost nothing, and the app
would install and fail to start.

The declared set is the closure of what the binary actually loads: `libGL`,
`libEGL`, `libX11`, `libX11-xcb`, `libXcursor`, `libXi`, `libXrender`,
`libxkbcommon`, `libxkbcommon-x11`, `libwayland-client`, `libwayland-egl`, plus
`libc`/`libm`/`libgcc_s`. Both the X11 and the Wayland stack are required, because
which one gets used is decided at runtime. Re-derive the list with:

```sh
strings -a target/release/entropy | grep -oE 'lib[A-Za-z0-9_+-]*\.so[0-9.]*' | sort -u
readelf -d target/release/entropy | grep NEEDED
```

The rpm dependencies are declared as soname provides (`libX11.so.6()(64bit)`)
rather than package names, because those names differ between rpm distros
(`libX11` on Fedora, `libX11-6` on openSUSE) while the sonames do not.

#### glibc baseline

A binary built on a newer distro silently requires newer glibc symbols, and a
bare `libc6` dependency lets it install on a system where it cannot start
(`version 'GLIBC_2.39' not found`). `scripts/glibc_baseline.sh` reads the highest
`GLIBC_*` symbol version out of the binary itself, and the packages declare it
per format — for the current tree that is `libc6 (>= 2.35)`,
`libc.so.6(GLIBC_2.35)(64bit)` and `glibc>=2.35`. The number therefore follows
the binary being packaged, not the machine that packaged it. The published
artifacts come from the pinned Debian bookworm container, which fixes that
baseline for releases.

### Architecture and version

`PKG_ARCH` follows the host (`amd64` or `arm64`) instead of assuming x86_64. To
package a binary built elsewhere, override both:

```sh
task linux:deb PKG_ARCH=arm64 ENTROPY_BIN=path/to/arm64/entropy
```

The label is checked against the binary with `readelf` before packaging, so a
mismatch fails the build instead of shipping a package that installs and then
does not start.

The AppImage is built for the host as well: x86_64 or aarch64, each with the
matching pinned `appimagetool` build, whose embedded runtime is what makes the
image start on that architecture. There is no cross-building — the binary and
the tool both run on the host — so `scripts/build_linux_appimage.sh` rejects an
`APPIMAGE_ARCH` other than the host's, and any other host architecture fails
with an explanation instead of an unverified download.

Releases build aarch64 natively on an arm64 runner with the same toolchain
container. They ship the AppImage, `.deb`, `.rpm` and Arch package for aarch64.
The official `archlinux` image is x86_64-only, so on aarch64
`scripts/test_linux_install.sh` clean-installs the Arch package in Arch Linux
ARM instead: the community `menci/archlinuxarm` image, pinned by the digest of
its arm64 manifest. That image only hosts the test; nothing from it ships.

`VERSION` defaults to the version in `Cargo.toml` and can be overridden the same
way (`task linux:pkg VERSION=0.3.10-rc.1`). Everything that can be overridden —
`VERSION`, `PKG_ARCH`, `DIST`, `ENTROPY_BIN`, `SOURCE_DATE_EPOCH` — is validated
before it reaches a filename or a package, and reaches the shell through the
environment rather than string interpolation. `DIST` has to stay under `dist/`
or `target/`: `scripts/build_linux_appimage.sh` refuses an output path outside
`target/`, `dist/` and `.cache/` whatever `DIST` or `TMPDIR` say. It never
deletes a path it was given: the image is assembled in a private directory under
`target/appimage/` and the finished file is renamed into place.

A prerelease has to sort *before* the stable release it precedes, or the upgrade
from `0.3.10-rc.1` to `0.3.10` never happens. The three formats disagree on how,
so `scripts/pkg_version.sh` maps the semver to each of them:

| Format | `0.3.10-rc.1` | `0.3.10` | Why |
| --- | --- | --- | --- |
| deb | `0.3.10~rc.1` | `0.3.10` | dpkg sorts `~` before the empty string |
| rpm | `0.3.10~rc.1` | `0.3.10` | rpm ≥ 4.10 sorts `~` the same way |
| archlinux | `0.3.10rc.1` | `0.3.10` | pacman has no `~`, but a trailing alphabetic segment loses to none |

nfpm cannot be left to do this: with a semver prerelease it drops the suffix from
the Arch `.PKGINFO` entirely, so `0.3.10-rc.1` and `0.3.10` both become
`pkgver = 0.3.10-1` and pacman sees no upgrade at all.
`scripts/test_pkg_version.sh` covers the mapping, and the clean-install test
compares the resulting strings with `dpkg --compare-versions`, `rpmdev-vercmp`
and `vercmp` — each distro's own comparator, not a re-implementation.

### Icons

`assets/entropy.png` is the original 1024-pixel (or larger) square PNG artwork.
The application window and tray read that same image. Run `task icons` with
Python 3 and Pillow installed after replacing it; this regenerates
`assets/entropy.ico`, `assets/entropy.icns` and `assets/icons/hicolor/` without
changing the artwork. Commit the original and derived files together.
Normal application/package builds need no image-conversion tools.

## Troubleshooting

**`file does not exist` when running `task docker:linux`.** SELinux (openSUSE,
Fedora) labels the repository `user_home_t`, which the container's `container_t`
domain cannot read. The Taskfile adds `--security-opt label=disable` when
`getenforce` reports SELinux is active; if you invoke `docker run` by hand, add
it yourself.

**Local and container builds keep recompiling.** They share one `target/`
directory. Set `CARGO_TARGET_DIR` to keep them apart.

**`no matching files` from nfpm.** nfpm expands `${...}` in scalar fields but not
in `contents[].src`, so the binary is staged to `target/nfpm/entropy` first. Run
`task linux:pkg` rather than calling nfpm directly.

**`need bsdtar` from the package test.** Only the test script needs it, not the
build: install `libarchive-tools` (Debian/Ubuntu), `bsdtar` (openSUSE/Fedora) or
`libarchive` (Arch).

**Rust version drift.** `.tool-versions` pins the toolchain for asdf users;
without asdf, `prepare` leaves your existing Rust alone and only warns.
