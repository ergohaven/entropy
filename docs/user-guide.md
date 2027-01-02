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

## Guided firmware updates

Entropy can guide a USB update to a newer stable release for a
supported model and hardware revision. It updates **QMK/Vial to QMK/Vial** or
**native RMK/Rynk 0.3.0 or later to newer native RMK/Rynk**. RMK with Vial is not
eligible. Use the [manual firmware instructions](#manual-firmware-updates) for
switching families, reinstalling the same version, or updating unsupported
firmware. QMK updates follow official release publication dates, so 1.0 can
update 4.2.0 despite the numbering reset. If Entropy cannot confirm the order of
the installed and proposed QMK releases, use the manual instructions. The
guide does not flash over Bluetooth or install bootloaders.

1. Connect and select the keyboard's main USB component in Entropy. Open
   **About device**, check for updates, and choose **Update firmware…** if
   offered. Wait for pending keyboard edits to finish, then select **Back up
   and prepare**. Keep the saved `.entlayout` backup.
   Entropy verifies the release checksum and the firmware images before writing.
2. Follow the component order in the same guide. Connect only the requested
   component by USB and keep using the original port on the computer. Move the
   cable only when prompted. Let the OS mount the bootloader drive and keep
   the target connected while Entropy writes and checks it.
   - **QMK** updates the USB-connected half first on a split keyboard. It then
     asks you to connect and select the other half in Entropy. A one-piece
     keyboard has one step. For each target, unlock the active Vial connection
     with the keys shown by Entropy and choose **Flash this target**. The guide
     cannot start a QMK update from BOOTSEL.
   - **RMK standalone** updates the other half first, then asks you to reconnect
     and select the original USB primary. K:04 (including Mini and Micro),
     K:03, Imperial44, and OP36 go right then left. Velvet goes left then right.
     On Phenom, Phenom Mini, and Phenom Micro, keep the inter-half link connected
     and move only the computer's USB cable. For these three models, Rynk
     revision 2 requires starting with the fixed primary. Revision 3 and later
     let you start with either half. The half you start with goes last.
   - **RMK with Qube** starts with Qube selected for preparation. The guide
     updates the left half, the right half, then asks you to reconnect and
     select Qube for its update.

   See the [native RMK profiles](firmware-update-profiles.md) for the
   complete list.
3. For an RMK peripheral, choose **Start transfer** and wait for the cable-swap
   prompt. If the half supports USB maintenance, connect it normally and unlock
   using the keys shown. For older firmware, follow the guide's physical
   fallback for the exact part. On RP2040 hold **BOOT** while reconnecting. On
   nRF52840 double-press **Reset**. Check the physical side first, since the
   bootloader cannot confirm left versus right for you. On the primary or
   Qube, unlock and choose **Flash this target**, or use the physical fallback
   offered by the guide.

When a component shows **version verified**, it restarted and reported the
expected version over USB. Entropy requires this for every QMK part, the final
RMK primary or Qube, and RMK peripherals that enter update mode through the app.
A peripheral that entered through physical BOOT or Reset can also be verified
if its new firmware supports USB readback. If no version can be read, a
successful write and exit from update mode can show
**transfer complete, version unverified**.
The primary's version does not verify a peripheral.

If a transfer fails, follow the guide's retry or recovery instructions for the
same part. If offered, **Check firmware version** checks the target without
writing it again. Reconnect only that part normally to the original USB port,
wait for discovery, and leave it unselected in Entropy. For an RMK retry, follow
the guide's BOOT or Reset prompt if needed. If a QMK part stays in BOOTSEL, use
the manual instructions and matching image for its exact model and revision,
then check its version.

Update all parts from the same release, restore your normal connection, and
test the keyboard. Import the backup if needed. If a Bluetooth model no longer
connects, forget it in the system settings and pair it again.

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
