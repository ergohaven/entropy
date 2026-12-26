# Installing Entropy

[Back to Entropy](../README.md)

## Downloads

[GitHub Releases](https://github.com/ergohaven/entropy/releases) page:

Look for these filenames in the release assets
(`VERSION` is the release number, for example `0.6`):

| Linux format | x86_64 | ARM64 |
| --- | --- | --- |
| Portable AppImage | `entropy-vVERSION-x86_64.AppImage` | `entropy-vVERSION-aarch64.AppImage` |
| Debian/Ubuntu | `entropy-vVERSION-amd64.deb` | `entropy-vVERSION-arm64.deb` |
| Fedora/openSUSE | `entropy-vVERSION-x86_64.rpm` | `entropy-vVERSION-aarch64.rpm` |
| Arch / Arch Linux ARM | `entropy-vVERSION-x86_64.pkg.tar.zst` | `entropy-vVERSION-aarch64.pkg.tar.zst` |

Windows and macOS downloads:

- `entropy-vVERSION-windows-x86_64.exe`
- `entropy-vVERSION-macos-arm64.dmg`
- `entropy-vVERSION-macos-x86_64.dmg`

Older releases may not include all Linux formats or architectures. Install native
packages with your system package manager. On Linux, the in-app updater selects
the AppImage for your architecture.

Linux packages install **Entropy**, launched as `entropy-eh` from a terminal.
It can be installed alongside the unrelated `entropy` command-line tool. When
upgrading from `ergohaven-entropy`, install the new package file rather than
looking for an update under the old name. If your package manager asks to remove
`ergohaven-entropy`, confirm the replacement; do not remove `entropy`. Your settings
and layouts stay in place. Open Entropy once to migrate an app-created login
launcher. Re-pin the new launcher if needed and update any scripts that used the
old `entropy` command. AppImage download filenames are unchanged.

## Windows

Run the portable `entropy-vVERSION-windows-x86_64.exe`. Windows SmartScreen may
warn because the executable is unsigned. Check that the file came from the
official release page.

## macOS installation and updates

With Homebrew, install the app from Ergohaven's tap:

```sh
brew install --cask ergohaven/tap/entropy
```

Homebrew selects the Apple Silicon or Intel DMG automatically. To update, quit
Entropy with **⌘Q**, then run:

```sh
brew update
brew upgrade --cask ergohaven/tap/entropy
```

Homebrew does not bypass Gatekeeper. If macOS blocks the first launch, follow
the **Open Anyway** instructions below. Existing layouts and settings are kept.

For a manual installation:

Use `macos-arm64` for Apple Silicon or `macos-x86_64` for Intel. Self-signing
preserves the app's permission identity across updates; it does **not** remove
Gatekeeper warnings or provide Apple notarization.

1. Open the `.dmg` and drag **Entropy.app** onto **Applications** in the same window.
2. Eject the disk image, then open Entropy from Applications.
3. If macOS blocks it, click **Done**, open **System Settings → Privacy & Security**,
   scroll to **Security**, and click **Open Anyway**. Confirm opening Entropy.
4. For Text Expander, allow Entropy in **Accessibility** and **Input Monitoring**
   under Privacy & Security. Fully quit with **⌘Q** and reopen Entropy.

To update, quit Entropy with **⌘Q**, open the new DMG, and drag Entropy onto
Applications, choosing **Replace**. Eject the image and launch the installed app.
Use **Open Anyway** again if macOS asks. Do not toggle, remove, or re-add existing
Accessibility/Input Monitoring grants during a normal update. The first move
from an older unsigned/ad-hoc build may require granting access once to the
new stable identity.

On the Text Expander setup page, the main button opens the missing permission's
settings, then offers **Restart capture** once both permissions are granted.
If System Settings shows access enabled but Entropy still reports it missing,
fully quit Entropy, remove its outdated entry from the affected permission list,
add `/Applications/Entropy.app` again, and reopen it. Firmware-native Universal
Symbols do not require these Text Expander permissions.

## Linux device access

Vial devices use hidraw access on Linux. If your device appears but cannot be opened,
use **Entropy device access → Install rules** in Entropy settings, or install the
included udev rule manually from a source checkout:

```sh
./linux/udev/install-vial-rules.sh
```

Replug the device after installing the rule.

## Linux Text Expander (IBus)

On Linux, Entropy uses IBus for Text Expander input. Use
the **Install IBus** action in Entropy settings to install the bundled Entropy
IBus engine. The AppImage includes the installer and engine, so a separate source
checkout is not required.

IBus itself and its Python bindings must still be installed by the system package
manager. On Debian/Ubuntu-like systems:

```sh
sudo apt-get install ibus python3-gi gir1.2-ibus-1.0
```

After installation, restart IBus if Entropy did not do it automatically, then add
an **Entropy Text Expander** layout as an input source in your desktop input settings.

## NixOS

A flake is included. Run without installing:

```sh
nix run github:ergohaven/entropy
```

The in-app setup actions cannot work on NixOS: **Entropy device access → Install rules**
writes to `/etc/udev/rules.d`, and IBus loads engines only from its own store
path, so a copy under `~/.local/share` is never picked up. Use the NixOS module
instead, which covers both declaratively:

```nix
{
  inputs.entropy.url = "github:ergohaven/entropy";

  outputs = { nixpkgs, entropy, ... }: {
    nixosConfigurations.myhost = nixpkgs.lib.nixosSystem {
      modules = [
        entropy.nixosModules.default
        { programs.entropy.enable = true; }
      ];
    };
  };
}
```

This installs the app and the Vial hidraw udev rule. Nothing else is touched:
no input method is enabled or selected on your behalf.

Text Expander needs the Entropy IBus engine, which is opt-in and expects IBus
to be the input method you already run:

```nix
{
  programs.entropy = {
    enable = true;
    ibus.enable = true;
  };

  i18n.inputMethod = {
    enable = true;
    type = "ibus";
  };
}
```

Enabling `programs.entropy.ibus` while some other input method is active only
produces a warning — the engine is never loaded in that case. Universal Symbols
need no input method at all on firmware that exposes native RMK key actions.

After rebuilding, add **Entropy Text Expander** — or a layout-specific variant,
e.g. **Entropy Text Expander EN** — as an input source. Entropy detects an
engine registered this way and replaces the **Install IBus** action with
**Reload IBus registry**: a daemon started before the rebuild still serves its
old registry, so the new layouts show up only after it reloads (or after you
log out and back in).

`programs.entropy.group` (default `entropy`) is the dedicated group the udev
rule grants access to. It is created automatically. Active local sessions
normally receive access through uaccess; add users that also need direct
hidraw access outside the active seat (for example over SSH) explicitly:

```nix
users.users.alice.extraGroups = [ "entropy" ];
```

nixpkgs ships its own `programs.entropy` module around `pkgs.ergohaven-entropy`.
Both declare the same option, so this module disables the nixpkgs one
(`disabledModules`) and takes over: it follows the version in this repository
and exposes `package`, `group` and the `ibus` options. Use one or the other,
not both — importing this module is what makes the choice.

A `homeManagerModules.default` is also available, but the udev rule needs root,
so it only covers the app and the IBus engine, and its IBus registration works
only under standalone home-manager.
