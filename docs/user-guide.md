# Using Entropy

[Back to Entropy](../README.md)

## Quick start

1. [Install Entropy](installation.md) for your platform.
2. Connect your device, open Entropy, and select it from the top-left device picker.
3. Edit your layout or device settings. Save or write changes when the feature requires it.

If Entropy cannot open the device on Linux, see [Linux device access](installation.md#linux-device-access).

## Compatibility

Entropy configures Vial-compatible QMK and RMK devices, as well as compatible
Ergohaven RMK devices using Rynk over USB or Bluetooth. Keyboards, macropads,
trackballs, touchpads, and modules expose different controls. The app shows
firmware-specific features only when the connected device supports them.

Entropy is a desktop app; it does not run in a browser or on mobile.

## Startup device

When only one keyboard is connected, Entropy opens it automatically, even if a
different keyboard was saved previously. With several connected devices, choose
the startup behavior under **Multiple devices** in Entropy settings:

- **Startup screen** keeps the device picker open until you choose a keyboard.
- A preferred keyboard opens automatically when it is among the connected
  devices. If it is absent or cannot be uniquely identified, Entropy shows the
  device picker instead of choosing another keyboard.

The startup screen is the default for multiple devices. The same rules apply
when Entropy starts at login. A one-device fallback does not replace the saved
preference for future launches with multiple devices.

A launch argument overrides the saved preference for that launch. Examples use
the installed Linux command `entropy-eh`; for an AppImage, macOS, or Windows,
substitute the path to the executable:

```sh
entropy-eh --device "Phenom Mini"
entropy-eh --minimized --device e126:0071
```

The filter accepts a case-insensitive part of the reported product name, a hex
`VID:PID`, or an exact HID path, using the same rules as layout export.
Empty and repeated `--device` filters are rejected.
Entropy connects only when exactly one device matches. While the target is
missing or ambiguous, the picker remains available and discovery continues.
A manual choice ends startup selection for that session. The saved preference
uses device identity rather than the HID path, so USB re-enumeration does not
lose it; indistinguishable devices still require a manual choice.

Close an already-running Entropy before using `--device` for GUI startup.
The argument does not switch devices in an existing instance (exit status `3`).

## Headless layout export

Scripts and backup jobs can save a keyboard's `.entlayout` without opening a
window:

```sh
entropy-eh --export-layout k04.entlayout
entropy-eh --export-layout - --device "K:04 (Qube)" > k04.entlayout
```

The file is the same one **Layout → Export layout** writes. `--device` picks
the keyboard when several are attached, by a part of its name, a hex `VID:PID`
such as `e126:0071`, or its HID path; `--timeout` (seconds, default 60) bounds
both the wait for a Bluetooth keyboard to be discovered and its loading.

When Entropy is already running, it owns the keyboard, so on Linux and macOS
the export asks that instance for the layout over a socket private to the
user. The running Entropy lends its connection to the same read-only export,
even while its window is in the background; its own writes wait until the
export is done. On Windows, close the Entropy window first.

Device backups include compatible module settings, layer and Bluetooth profile
colors, LED brightness and timeout, and QMK RGBLight or VialRGB lighting settings
when successfully read from the keyboard. Import reports unsupported or
incompatible settings; older backups leave settings they do not contain unchanged.
Entropy application preferences use the separate `.entsettings` export.

Before a resident-layout import changes the keyboard, Entropy writes and fully
flushes a complete recovery backup, then publishes it without replacing an
existing backup. Any reported creation, write, flush or publication error refuses
the import. Unix also synchronizes the captured chain of newly created directory
entries. Windows uses file-level flushes without elevation, UAC or a volume-wide
flush; it does not guarantee that a newly created backup path survives sudden
power loss or an OS crash. This limited Windows namespace risk is intentional;
file-level success is not a claim of power-loss certification.


The export is read-only: the HID transport refuses every command that would
change the keyboard. It writes only a complete snapshot of one connection: if a
section fails to load or the keyboard reconnects midway, nothing is written. A
file destination is replaced atomically, so a failed run keeps the previous
backup.

Exit status: `0` exported, `1` export failed, `2` no or ambiguous keyboard,
`3` another Entropy instance is running and did not answer, `4` incomplete (the missing sections
are logged), `64` usage error.

## Manual firmware updates

Follow the [firmware instructions for your model](https://docs.eh.works/firmware/)
and export a `.entlayout` backup before flashing. Update every component with its
matching image from the same release.

After copying a UF2 image, the `NRF52BOOT` drive disconnects automatically as the
device restarts. macOS may report **Disk Not Ejected Properly**. That notification
alone does not mean the flash failed or that all components were updated. Check
the connected device's firmware version in **About device** after it restarts;
the primary's version does not verify a peripheral half. An actual copy/write
failure or a device that does not restart still needs investigation.

RMK 0.3.0 resets settings and Bluetooth pairings when upgrading from 0.2.0.
After updating all parts, follow the model's reset/pairing instructions and
restore the saved layout. See the [RMK 0.3.0 release notes](https://github.com/ergohaven/rmk/releases/tag/v0.3.0).

## Universal Symbols

Universal Symbols are firmware actions for punctuation that should produce the
same character in English and Russian layouts on supported QMK and RMK devices. Supported firmware
tracks the active EN/RU layout and emits ordinary HID key presses, so assigned
symbols work without Entropy or another background service.

When Entropy is running, the existing Layout Sync bridge reports the active OS
layout to the keyboard and corrects firmware state after layout changes made by
the operating system. Manual Toggle, Sync, English, and Russian actions remain
available for fully autonomous use.

Entropy shows the Universal Symbols picker section only when connected firmware
advertises this capability. The catalog intentionally contains only punctuation
implemented by the firmware; the former Unicode typography, arrows, math, and
currency extras are not exposed.
