# Changelog

All notable public changes to Entropy are tracked here.

Entropy uses public release versions for GitHub releases and internal build versions
for development history. The first public beta is `v0.1.0-beta.1`.

## v0.10

- Added release information and pinned screenshot links for the Linux software catalog. Keyboard configuration and Flatpak device access are unchanged from 0.9.

[Full changelog](https://github.com/ergohaven/entropy/compare/82b90ed4545de3c12d9c8a98f558f05570d3d020...v0.10)

## v0.9

### What's new
- **Auto Shift in Advanced.** Set it up step by step or use the full editor on supported firmware. Try holding a key to produce its shifted character in the interactive tutorial. The Advanced pages now keep their main controls in a consistent footer.
- Entropy can be packaged as a Flatpak. The Flatpak build relies on its package manager for app updates and keeps firmware update notifications.
- Host features such as layout sync and automatic layer switching can run on multiple connected devices without switching the device being edited.
- The Auto theme follows the system appearance. Layer Mod keys in the layout editor now show their modifiers and support separate mouse actions.
- The editor limits available actions to those supported by the firmware. Compatible Phenom devices share display settings, and Entropy remembers the last module view.
- The Linux package and command are `entropy-eh` to avoid a name collision. The app still appears as Entropy, and existing settings and layouts are kept.

[Full changelog](https://github.com/ergohaven/entropy/compare/v0.8...v0.9)

## v0.8

Set up advanced features step by step, transfer layouts between keyboards, and use app-specific layouts on compatible RMK firmware.

### What's new
- **Step-by-step setup in Advanced.** Configure macros, combos, Tap Dance, and Key Overrides one step at a time, or switch back to the full editor.
- **Interactive tutorials.** See what each supported feature does through examples you can replay without changing your layout.
- **Transfer layouts between keyboards.** Open a `.entlayout` from another model. Entropy maps the keys and shows what can and cannot transfer before you apply it. Macropad imports also handle Vial unlock more reliably.
- **App-specific layouts on RMK/Rynk.** Entropy switches key and encoder assignments with the active app without overwriting Default. This requires compatible firmware and Entropy running on the connected computer.
- **A shared action picker.** The layout and feature editors use the same picker, which shows actions supported by the selected control and firmware.
- Phenom, Phenom Mini, and Phenom Micro expose Universal Symbols settings on compatible QMK firmware. Qube display settings and Velvet's automatic mouse layer are easier to configure.
- Entropy shows when a keyboard is reconnecting and displays saved layer names as they load. Battery updates have also been refined.
- Linux packages are available for x86_64 and ARM64. Entropy has a new app icon.
- **Linux package rename.** Entropy now installs as `entropy-eh`, avoiding a conflict with the unrelated `entropy` command. Existing settings and layouts are kept. Update custom scripts or pinned launchers that used the old command.

### Download
If you're upgrading from Entropy 0.6.0 or earlier, download and replace the app manually: those versions don't recognize two-component release tags.

- **Linux** (glibc 2.39 or newer): choose AppImage, `.deb`, `.rpm`, or `.pkg.tar.zst`. The ARM64 ZIP contains all four formats for ARM64.
- **Windows x86_64:** run the installer. If you previously used the portable EXE, quit it before installing and launch Entropy from the Start menu afterward.
- **macOS:** the Universal DMG works on both Apple Silicon and Intel. Quit Entropy before replacing it in Applications. The app is self-signed and not notarized. If macOS blocks launch, use Privacy & Security → Open Anyway. If Entropy 0.7 doesn't offer the Universal download in-app, download it from the release page.

Feature availability depends on your keyboard and firmware. Before updating firmware, save your current layout to a `.entlayout` file in Entropy.

Thanks to @AlexBSoD, @D19ital, @IgorArkhipov and @vintoware.

[Full changelog](https://github.com/ergohaven/entropy/compare/v0.7...v0.8)

## v0.7

Application layouts for more QMK keyboards, new display legends, and improved device settings and backups.

### What's new
- Application-aware layouts now work across more compatible QMK keyboards, not just Macropad: switching applications changes key and encoder assignments automatically.
- Choose a preferred startup keyboard when several devices are connected. A single connected keyboard opens automatically, and connection handling better distinguishes keyboard families.
- Phenom and K:04 module pages gain speed sliders and clearer rotation/auto-layer controls; shared encoder controls are easier to find. SM62 adds per-half Off selection and shared English/Russian display choices.
- Choose Standard, Typewriter or Engineering Russian key legends, with consistent labels in the editor, picker and exported images. QMK Universal Symbols now use the same categories as RMK. Legend profiles change displayed labels, not the computer's input language.
- Special adds dynamic macro recording/playback and Clear EEPROM. Supported Phenom firmware exposes Normal assignments; Magic actions and extended Russian letters appear only when the firmware supports them.
- Layout files now include Macropad v2/v3 display settings. Phenom imports better preserve module settings, LED durations and Phenom Micro home-row Tap-Hold assignments across compatible QMK/RMK firmware.
- Firmware downloads recognize native RMK packages and restore Phenom QMK selection. Update checks handle firmware numbering resets and two-component release labels; macOS UF2 restart guidance helps distinguish a normal restart from a failed copy.

### Download
When upgrading from Entropy 0.6.0, download and replace the application manually; its updater does not recognize this release's two-component tag.

- Linux x86_64: AppImage, Debian/Ubuntu `.deb`, Fedora/openSUSE `.rpm`, or Arch `.pkg.tar.zst`. Make the AppImage executable; install native packages with your package manager. The in-app updater selects the AppImage.
- Windows x86_64: portable `.exe`; Microsoft Visual C++ v14 x64 Redistributable may be required.
- macOS: choose Apple Silicon (`arm64`) or Intel (`x86_64`), then drag the app into Applications. If blocked, use Privacy & Security → Open Anyway. The app is self-signed, not notarized.

Feature availability depends on your keyboard and firmware. Clear EEPROM erases device settings. Before updating firmware or clearing settings, save your current layout to a `.entlayout` file in Entropy so you can restore it. When migrating from RMK 0.2.0 to the native RMK series, follow your model's reset/pairing instructions and update every component with its matching image.

Thanks to @D19ital and @IgorArkhipov.

[Full changelog](https://github.com/ergohaven/entropy/compare/v0.6.0...v0.7)

## v0.6.0

### Main Features

- Added support for Ergohaven RMK keyboards using the Rynk protocol over USB and Bluetooth, alongside existing Vial devices: keymaps, encoders, macros, Tap Dance, Combos, Key Overrides, layer names, module settings, unlock, and Matrix Tester follow the capabilities reported by the firmware
- Added Rynk `.entlayout` import/export with compatibility and loss checks before writing, read-only headless backup, and time, keyboard layout, and media integration for compatible Qube displays
- Added SM62 resident application layouts on compatible firmware, including up to 100 stored profiles, resident inventory/readback, reconnect synchronization, and guarded complete backups before resident-layout imports
- Added SM62 display configuration and host previews for clocks, keymaps, media players, and standby animation, with per-device/half controls, shared-setting confirmation, and firmware-matched artwork
- Expanded macros with modifier combinations, firmware-supported RMK Tap-Hold and Universal actions, complete-slot copy/paste with Undo, and capacity checks against the active firmware storage codec
- Added a Linux system-tray icon with Open and Quit, background startup, and a minimized-window fallback when the desktop has no tray host
- Added a choice of stable releases or published Rynk development builds for application updates, plus separate opt-in macOS notifications for application and firmware updates

### Improvements

- Added persistent Universal Symbols ANSI/ISO geometry and capability-gated universal numero support for compatible Vial/RMK and Rynk firmware, with negotiated native v1/v2 compatibility rather than assuming a codec
- Added Qube display brightness, background, and text-size controls when the firmware exposes them; retained the selected-mode workflow for pointing-module settings
- Extended device backups to preserve confirmed layer/connection colors, LED brightness and timeout, and compatible RGBLight or VialRGB settings, while leaving omitted settings in older backups unchanged
- Allowed `--export-layout` to borrow a running Entropy instance's connection read-only on Linux and macOS, with bounded requests, cancellation, and complete-snapshot checks; Windows still requires the other instance to be closed
- Added desktop-specific Linux Text Expander status and setup guidance, confirmed GNOME input-source replacement/restoration, KDE input-method guidance, and declarative NixOS setup without taking over the user's input method
- Improved USB discovery while Bluetooth devices are connected, stable device-list ordering, and reconnection to the last explicitly selected unambiguous keyboard
- Reduced idle work with event-driven KDE focus/layout tracking, cached complete Linux USB scans, deadline-driven host bridges, and lower background repaint activity
- Bounded preview/texture caches, decoded animation frames on demand, and deferred the Windows graphics window for minimized startup; this is not a measured process-memory saving
- Updated the GUI integration to egui/eframe 0.37, kept module/display controls within the established compact settings layout, and improved Russian picker hints and About-value tooltips
- Retained stable project-certificate macOS signing and the DMG Applications link, added bounded transient DMG verification retries, improved Nix media-tool availability, and hardened pinned dependency downloads and source-bound CI coverage reuse

### Fixes

- Preserved Macropad layer rename drafts across metadata/profile changes, wrote Default layer names through confirmed firmware SET/GET, and retained explicitly cleared or firmware-provided names across reconnect and export
- Scoped Display settings and probes to the selected device's actual firmware, preventing unrelated K:04 settings from being interpreted as Macropad or SM62 display controls
- Preserved background device owners and fresh desktop feedback through USB hotplug, partial inventory, keyboard takeover, and successful empty macOS USB enumeration
- Restored and read back Vial macro bytecode during layout import, including deferred unlock/HID return, without replacing confirmed local macros after failed writes
- Reported failed and partial layout imports with their actual errors and successfully written sections, and refused incomplete or uncertain backups instead of exporting defaults
- Reconciled SM62 resident STORE/QUERY results with authoritative FULL readback, fenced stale owner/library results, and kept existing backups intact when export or publication fails
- Kept pending device edits and Text Expander saves progressing while hidden, and connected keyboards during tray-only startup without requiring a visible graphics frame
- Corrected Rynk bulk paging, USB reply draining, Bluetooth device deduplication, reconnect handling, and Rynk-specific firmware asset selection; pipelined Bluetooth reads and cached verified definitions
- Allowed momentary-layer replacements in RMK Key Overrides, including supported K:04 Vial firmware, while retaining QMK restrictions and firmware capability gates
- Preserved native Tap-Hold retargeting, made macro Bluetooth/layer choices available in both picker views, scrolled modifier choices with the key list, and retained the original Alt captions and side-specific encoded values
- Explained macro text normalization and unsupported characters, rendered escapes in formatted translations, and directed macOS Text Expander setup to the missing permission before offering Restart capture
- Retired Macropad-only application templates from SM62 without deleting device records or automatically creating new profiles

### Contributors

- Special thanks to @AlexBSoD for the Rynk backend, Linux tray and Text Expander integration, read-only running-instance exports, discovery/reconnect, host/KDE efficiency, macro memory accounting, Nix integration, and coauthored GUI/text fixes in #200–#215, #217–#219, #221, #222, #227, and #236, including the ported work from #216, #220, #224, #226, and #230
- Special thanks to @D19ital for stable self-signed macOS packaging and persistent Universal Symbols/native compatibility in #195 and #223
- Special thanks to @IgorArkhipov for modifier/macro editing and restore, lighting backups, Qube controls, layer-name handling, updater/notifications, native lifecycle and CI regressions, RMK momentary-layer overrides, and Universal Symbols/permission fixes in #193, #233, #237, the original #238 macro series, #239–#264, including the ported work from #228, #229, #231, #232, #234, and #235
- Special thanks to @Yurii-Q for Macropad rename persistence, device-owner/hotplug and display repairs, Default layer names, SM62 display/resident-layout integration, and guarded backups in #191, #196, #199, and #265
- Thanks to @kissetfall for release integration, final display/picker/template corrections, packaging corrections, and source-bound CI coverage reuse in #197 and #198

Preparation verification is provisional: this is a local v0.6.0 source candidate, not a built or published release. Build [43601448536](https://github.com/ergohaven/entropy/actions/runs/43601448536) and Nix [43601448524](https://github.com/ergohaven/entropy/actions/runs/43601448524) passed on the pre-version-bump source `fda1c133f90ecdbcfed78e3e1e8c695632a39786`; those binaries still identify as `0.5.0-test.25` and must not be renamed or presented as v0.6.0. Fresh exact-candidate platform builds, signing, checksum/embedded-version checks, and native package/launch verification remain required before publication. No new physical-device or OS permission-retention acceptance is claimed.

## v0.5.0 - Public Beta

### Main Features

- Added per-application layouts and automatic switching for Macropad v2 and v3 on compatible firmware, with editable presets, application categories, and background operation while another keyboard is selected
- Added cross-tab keycode search, including localized descriptions, custom keycodes, named Macro and Tap Dance slots, and Universal Symbols
- Added headless `--export-layout` for scripted `.entlayout` backups, with device selection and read-only keyboard access
- Added local Show/Hide Keys editing per keyboard, preserved in layout backups and exported images
- Extended layout backups to preserve LED brightness and timeout, Bluetooth profile colors, and RGB lighting, with compatible restore and Bluetooth loading
- Extended layout backups to include compatible module settings and, on supported Macropads, Default and all application layouts together with their shared resources

### Improvements

- Added category icons to picker tabs and grouped top menus, with keyboard and screen-reader support for picker controls
- Added a shared, grouped Macropad icon catalog and automatic persistence of Default layout assignments
- Added Linux `.deb`, `.rpm`, and Arch package build targets and a pinned container build path, with shared desktop integration and package checks
- Added expanded Text Expander rule editing and Linux IBus source reinstall and removal controls
- Added English and Russian labels and tooltips for the K:04 auto-layer threshold setting
- Improved encoder settings for K:03 and Imperial44, layer-name editing during loading, and layout editor spacing

### Fixes

- Corrected RMK unlock completion confirmation and Vial protected-page access, cancellation, and return navigation
- Allowed macOS Bluetooth HID connections after stale permission preflight results while preserving actual permission-denial guidance
- Accepted Option-modified text in Typing Trainer and removed blocking System Events lookups from macOS Text Expander settings and typing callbacks
- Aligned Vial alternate layouts, retained matching older-backup assignments, and added readable tri-layer labels
- Preserved Macropad Default edits and custom pictograms, isolated background switching from the selected keyboard, and improved backup validation and recovery after failed transfers
- Preserved Entropy's native X11 window identity and corrected legacy application profiles mislabeled as Vial

### Contributors

- Special thanks to @jidckii for Linux packaging and reproducible build tooling in #152
- Special thanks to @AlexBSoD for the K:04 threshold labels and headless layout export in #168 and #169
- Special thanks to @D19ital for RMK unlock confirmation and shared encoder settings in #170 and #186
- Special thanks to @IgorArkhipov for Typing Trainer input, macOS Bluetooth and Text Expander fixes, Vial lock handling, alternate layouts, and tri-layer labels in #171, #172, #175, #179, and #181
- Special thanks to @Glitchy-Sheep for picker search, category icons, and grouped top menus in #173 and #174
- Special thanks to @Yurii-Q for Macropad application layouts, icons, Default persistence, background switching, and complete layout backups in #177, #185, #187, #189, and #190

## v0.4.0 - Public Beta

### Main Features

- Added full M4CR0Pad firmware 4.0.6 display customization: standby images and animations, startup images, clocks and dates, 32×32 pictograms, macro and Tap Dance assignments, and synchronized host previews
- Added an adaptive symbol typing trainer that follows the active layout and prioritizes characters with more errors
- Added a Nix flake with declarative NixOS and Home Manager modules

### Improvements

- Added GUI chords to Mod-Tap choices and readable labels for Layer Lock
- Added a dedicated label for firmware auto-layer deactivation on key press
- Kept Matrix Tester geometry below the header, honored active layout options, and decoded firmware rows consistently
- Allowed Layer-Tap and Mod-Tap keys as Key Override and RMK Fork triggers while continuing to reject invalid trigger values
- Added bounded, serialized HID ownership for background display updates across keyboard switches and reconnects

### Fixes

- Restored wired QMK/Vial loading for legacy VIA responses and made unsupported compatibility probes fail fast
- Restored update checks after transient GitHub API failures and kept the pinned Layout Indicator visible
- Kept wired keyboards discoverable after unplugging and reconnecting them
- Preserved M4CR0Pad clocks when switching Entropy to another Ergohaven keyboard over USB or Bluetooth
- Kept pictogram saves on the active editor page, waited for firmware 4.0.6 flash commits, and prevented stale or failed transfers from corrupting confirmed state
- Strengthened USB/Bluetooth device identity, HID owner fencing, reconnect drafts, secure Vial unlock handling, and shutdown ordering

### Contributors

- Special thanks to @AlexBSoD for Nix packaging and modules in #115
- Special thanks to @St1ggy for GUI-chord Mod-Tap support in #131
- Special thanks to @IgorArkhipov for update recovery, Layout Indicator, Layer Lock, and CI improvements in #142, #145, #155, and #157
- Special thanks to @av-leschinskiy for the adaptive symbol typing trainer in #144
- Special thanks to @techmech-keeb for Matrix Tester fixes in #160 and #161
- Special thanks to @iakunin for the auto-layer setting label in #162
- Special thanks to @Yurii-Q for wired reconnect recovery and M4CR0Pad display customization in #165 and #166

## v0.3.21-rc.7 - Test Candidate

### Fixes

- Keep the M4CR0Pad clock alive when Entropy switches to a different Ergohaven keyboard over Bluetooth by recognizing the devices as separate product families across transports

## v0.3.21-rc.6 - Test Candidate

### Fixes

- Keep pictogram slot commits on firmware 4.0.6 within their flash-write response window instead of treating them as a disconnect and reloading the whole keyboard
- Keep macropad clocks alive when selecting another physical keyboard by transferring the existing HID owner directly to the background host-data bridge
- Keep pictogram editing visible during a slot save and distinguish saving one slot from reading the full library

## v0.3.21-rc.4 - Test Candidate

### Fixes

- Distinguish Linux USB device parents when Vial keyboards report the same generic serial, preserving separate background display owners while keeping composite interfaces exclusively reserved
- Reject USB fallback to another physical parent with the same model and serial
- Add metadata-only diagnostics for pictogram transfers, unlock operations and per-device clock workers; the reported second-upload hardware failure remains under investigation

## v0.3.21-rc.2 - Test Candidate

### Fixes

- Allowed Layer-Tap and Mod-Tap keys as triggers in the shared QMK Key Override and RMK Fork editor while keeping empty, transparent, and plain-modifier triggers unavailable

## v0.3.21-rc.1 - Test Candidate

### Fixes

- Restored wired QMK-Vial loading for legacy VIA protocol replies and made unsupported RMK capability and Vial dynamic-entry probes fail fast

## v0.3.20 - Public Beta

### Main Features

- Added queued middle-click assignment for keys and encoder slots, with per-action undo and an application setting to choose `None` or `Transparent`
- Added a color Twemoji picker and inline emoji previews to Text Expander replacement fields
- Reworked Macro and Tap Dance assignment into adaptive slot-based settings and compact picker dialogs

### Improvements

- Separated firmware-provided Bluetooth profile and connection controls into a dedicated picker tab
- Moved Macro and Tap Dance assignment into the first Special-key group and added localized, space-aware slot dialogs
- Exposed RMK Repeat/Again independently from unsupported Alt Repeat slots
- Added persistent Linux IBus installation detection and corrected Entropy input-source names
- Made new Key Override entries start with usable QMK/Vial and RMK Fork defaults

### Fixes

- Stabilized Layout Indicator HID polling, focus changes, minimization, and covered-window rendering on native GNOME Wayland
- Removed repeated keymap-read timeouts on incompatible QMK/Vial devices and added fail-fast per-key compatibility handling
- Verified USB Layer LED writes through delayed readback and displayed schema-defined select labels instead of raw values
- Rejected modifier keycodes as Key Override triggers and disabled invalid stored overrides
- Kept Windows automatic startup hidden in the system tray after the first-frame window reveal
- Kept Text Expander emoji rendering consistent by normalizing presentation selectors and reserving square inline slots
- Removed the unavailable right-click Mouse Keys action when connected firmware does not expose Mouse Keys settings

### Contributors

- Special thanks to @suregoodru for verified USB Layer LED write/readback and schema-driven select labels in #147
- Special thanks to @Glitchy-Sheep for queued middle-click clearing of keys and encoders with per-action undo in #153

## v0.3.20-rc.6 - Test Candidate

### Improvements

- Added an application setting that makes middle click assign `Transparent` instead of `None`, including queued key and encoder writes with matching layout hints
- Exposed RMK Repeat/Again in the Special picker independently from the unsupported Alt Repeat slots

### Fixes

- Removed the unavailable right-click Mouse Keys action when connected firmware does not expose Mouse Keys settings

## v0.3.20-rc.5 - Test Candidate

### Fixes

- Kept Layout Indicator responsive when the main Entropy window is minimized on native GNOME Wayland by pacing non-blocking swaps for every Wayland viewport at the monitor refresh rate

## v0.3.20-rc.4 - Test Candidate

### Fixes

- Kept the main Entropy window interactive when Layout Indicator is minimized or covered on native GNOME Wayland by preventing secondary viewports from blocking the shared renderer

## v0.3.20-rc.3 - Test Candidate

### Fixes

- Decoupled the Layout Indicator into an independent deferred viewport so minimizing it cannot suspend pointer input or hover updates in the main Entropy window

## v0.3.20-rc.2 - Test Candidate

### Improvements

- Matched the Macro and Tap Dance slot dialogs to the compact Choose Layer window pattern

### Fixes

- Restored the Layout Indicator viewport to eframe's UI phase so focus transfers cannot paint through the logic-only lifecycle
- Reserved square inline slots for Text Expander Twemoji and kept the emoji-picker trigger monochrome

## v0.3.20-rc.1 - Test Candidate

### Improvements

- Moved Macro and Tap Dance assignment into the first Special-key group and removed the separate Advanced picker tab
- Made Macro and Tap Dance lists and slot dialogs adapt to available window space, including localized action labels
- Rendered Text Expander picker choices and replacement-field emoji with the bundled color Twemoji assets

### Fixes

- Kept Layout Indicator polling in the root background lifecycle and repainted its viewport only after fresh matrix data, preventing focus-return freezes
- Normalized emoji presentation selectors before Twemoji lookup so the smiling-face picker entry no longer falls back to the old font

## v0.3.19-rc.1 - Test Candidate

### Improvements

- Rebuilt Macro actions as sequential in-section slots and anchored shared page actions outside scrolling content
- Aligned Advanced Macro and Tap Dance choices with the compact picker controls and restored interaction after closing slot selection with Escape
- Added persistent Linux IBus installation detection and corrected Entropy input-source names

### Fixes

- Moved Layout Indicator matrix reads to the serialized background HID worker to prevent focus-transfer stalls and reentrant device access
- Removed the repeated keymap-read timeout on incompatible QMK/Vial devices and added a fail-fast per-key compatibility path
- Rejected modifier keycodes as Key Override triggers and disabled invalid stored overrides before they can consume regular input

## v0.3.10 - Public Beta

### Improvements

- Added middle click on a key or encoder to clear it to `None` without opening the picker, with queued writes so fast repeated clearing keeps up

### Fixes

- Kept Windows automatic startup hidden in the system tray after eframe's first-frame window reveal

## v0.3.9 - Public Beta

### Main Features

- Added firmware-native Universal Symbols and Russian letters to Combo outputs and all Tap Dance actions on compatible RMK firmware, with lossless `.entlayout` import and export
- Added per-combo activation layers with `All layers` and individual layer choices on compatible RMK firmware
- Added automatic firmware update checks in About Device with exact package downloads for all 14 supported Ergohaven RMK profiles
- Restored F13–F24 as regular assignable keys in the main and secondary pickers

### Improvements

- Added direct Windows startup in the system tray without creating a taskbar window
- Made K:04 encoder visibility follow the selected module and kept its three actions anchored to the replaced matrix key
- Removed the manual device-data refresh action; firmware checks and device loading now update automatically
- Removed the unsupported deep-sleep control and kept macro writes asynchronous and change-aware

### Fixes

- Prevented failed macro snapshots from retrying indefinitely or rewriting unchanged firmware buffers
- Kept K:04 encoder placement consistent in the editor, indicator, and PNG, SVG, and PDF exports
- Excluded unsupported standalone trackball firmware from RMK update discovery

## v0.3.4 - Public Beta

### Main Features

- Added portable firmware settings to `.entlayout` files so supported device configuration can be exported and restored together with layouts
- Restored explicit per-side K:04 module selection for None, Encoder, Trackball, and Touchpad instead of automatic module detection

### Improvements

- Made settings imports atomic, with structural legacy-field migration and rollback when applying imported application settings fails
- Pinned and verified the Linux AppImage packaging tool and hardened update-download URL validation

### Fixes

- Kept left and right K:04 module readback aligned over Linux Bluetooth after reconnecting or reopening Entropy
- Prevented optional firmware-version probes and disconnect handling from stalling device connections
- Resent layout state after HID reconnect so the device view stays synchronized

## v0.3.2-rc.1 - Public Beta

### Main Features

- Replaced application-injected Universal Symbols with firmware-native EN/RU punctuation actions on compatible RMK keyboards, with autonomous layout controls and optional Entropy Layout Sync
- Added a dedicated firmware-gated Universal picker tab with consistent `Universal` keycap labels in the picker, layout, previews, and exports
- Added firmware-native Russian `х`, `б`, `ю`, and `ъ` keys under Special > International

### Improvements

- Added native Universal Symbols layout tracking for KDE Plasma Wayland and GNOME Wayland
- Removed the legacy F13-F24 symbol transport, desktop Unicode injection, and unsupported typography, arrows, math, and currency extras; Linux IBus remains only for Text Expander
- Replaced direction arrows in Russian inversion-setting labels with text, enlarged circular encoder controls, and rendered macOS Command legends as `Cmd`
- Added native macOS Layout Indicator opacity support

### Fixes

- Prevented a Linux Bluetooth startup panic caused by retaining references to stale HID reports
- Rejected stale RMK native-action scan replies instead of aborting K:04 loading
- Prevented cached Bluetooth encoder replies from being decoded as layer names during staged loading
- Removed the long `Reading keymap…` delay on QMK-Vial keyboards when an unsupported RMK capabilities probe is echoed
- Kept the layer-name hover cursor stable while Bluetooth layers load in the background

## v0.3.1 - Public Beta

### Main Features

- Added a dedicated Trackball Settings page with localized controls for trackball availability and auto-layer timeout
- Added lossless RMK key-action loading and writing so nested shifted Mod-Tap actions remain visible, editable, undoable, mirrorable, and portable through `.entlayout` files
- Exposed shifted HID symbols in the Mod+Key, Mod-Tap, and Tap Dance key pickers whenever the target firmware can represent them
- Added Launch minimized after Launch at startup for Windows, Linux, and macOS
- Added Ctrl+GUI to Mod+Key choices for both Vial-RMK and Vial-QMK keyboards, including compact secondary and Tap Dance pickers

### Fixes

- Stabilized Linux Bluetooth Vial after fresh pairing and reconnects, including composite HOGP discovery, reliable BlueZ writes, kernel HID output routing, GATT replies, vendor-service selection, and keyboard identity preservation
- Made Choose device wait for an explicit selection instead of immediately reconnecting the only detected Bluetooth keyboard
- Retried incomplete split-battery reads promptly until both halves are available instead of keeping a single level for five minutes
- Derived firmware-managed layout geometry from the trackball availability setting and removed the duplicate Velvet control from Display Presets
- Restored right-click editing, modifier-side switching, hover tooltips, and layout hints for lossless RMK Mod-Tap actions with shifted tap symbols
- Restored separate List and Layout views in the Mod+Key and Mod-Tap secondary pickers
- Kept Bluetooth Settings stable while the shared Bluetooth HID session finishes background device loading
- Preloaded K:04 module selectors so installed encoders render as round controls on the first layout view
- Removed the redundant USB suffix from K:04 Qube device names while keeping Standalone USB and Bluetooth connections labeled
- Fixed the About Device manufacturer fallback when firmware metadata is incomplete

### Contributors

- Special thanks to @IgorArkhipov for the Clippy cleanup and encoder-visibility refactoring in #113, #114, and #116-#120

## v0.3.0 - Public Beta

### Main Features

- Added full Vial-RMK configuration over Bluetooth on Linux, Windows, and macOS, including dedicated device discovery, safe HID transport selection, clear USB/Bluetooth device labels, and automatic reconnect
- Extended Bluetooth support to Matrix Tester, Layout Indicator, Vial lock/unlock, firmware settings, and QMK Live Features through one shared, serialized HID session
- Added staged Bluetooth loading with schema caching, immediate first-layer availability, background loading for remaining layers and settings, and priority for interactive actions
- Added separate left/right battery levels below the active layer name and a firmware-gated Charge Indicator setting
- Reworked modular-device settings to follow the selected module and pointer mode, colocated encoder visibility with the relevant module, and added configurable encoder steps
- Moved layer operations into the Layout menu and made QMK Live Features availability depend on firmware capabilities instead of the currently selected OLED preset

### Fixes

- Fixed Linux Bluetooth report framing, reply routing, composite HID discovery, BlueZ/kernel transport fallback, and RMK hidraw access
- Fixed Windows and macOS Bluetooth Vial framing and HID sharing, including Windows Layout Indicator and Live Features transport
- Prevented a macOS input-source crash by keeping TIS calls on the main queue, and reduced Bluetooth Matrix Tester/Layout Indicator polling latency
- Kept Bluetooth startup, menus, hover feedback, Vial lock state, and configuration writes responsive while background HID work is active
- Fixed RMK Tap-Hold, module-setting, and Layer LED write responses, and serialized staged Config writes to prevent competing HID operations
- Fixed active-layer indication for Combo and Tap Dance actions and restored reliable Ctrl-wheel UI scaling

### Contributors

- Special thanks to @IgorArkhipov for continued testing and detailed engineering proposals around HID/settings lifecycle, module workflows, inherited-key presentation, and Vial unlock safety
- Special thanks to @ImmortalDragonm for the layer import/export, PDF export, and asynchronous native-dialog foundation that this release continues to build on

## v0.2.8 - Public Beta

### Main Features

- Added Layout/List views to key pickers, including macro, Mod-Tap, and Tap Dance dialogs (@IgorArkhipov, #49)
- Added whole-layer copy/paste, None/Inherit fill, geometry-aware mirroring, and one-step undo (@IgorArkhipov, #76)
- Added printable PDF export with one selected keyboard layer per A4 page and automatic orientation (@ImmortalDragonm, #78)
- Added nonblocking, verified module and touchpad setting saves with Saving, Saved, and Failed states, plus debouncing for rapid slider changes (@IgorArkhipov, #89, #90)
- Added reliable discovery and separate grouping for left/right split touchpad and controller settings (@IgorArkhipov, #94)
- Added automatic firmware-aware cache invalidation and a Refresh Device Data action under About Device (@IgorArkhipov, #87)
- Added runtime firmware-version reporting, Qube Live Features metadata, and separate battery levels for split devices
- Added ASCII hyphen-minus to Universal Symbols with platform-safe transport mappings (@IgorArkhipov, #71)
- Macro names and descriptions now persist across restarts, reconnects, and `.entlayout` import/export (@IgorArkhipov, #70)
- Imported layer names now persist to compatible firmware and survive reconnects (@ImmortalDragonm, #77)

### Fixes

- Prevented incomplete Combo drafts from reaching firmware, moved changed-slot saves off the UI thread, and verified saved values through readback (@IgorArkhipov, #82)
- Fixed Tap Dance and Tap-Hold writeback, stale module-setting readbacks, and mismatched QMK settings responses (@IgorArkhipov, #73, #75, #92)
- Kept Vial unlock sessions recoverable after transient polling failures (@IgorArkhipov, #68)
- Fixed multiline Text Expander output on Windows and prevented the X11 smart-input backend from starting in Wayland sessions (@IgorArkhipov, #72, #84)
- Reduced Windows idle CPU usage and hidden tray background polling (@IgorArkhipov, #69)
- Stabilized module settings grouping for mixed Left, Right, Auto Layer, and shared firmware tabs (@IgorArkhipov, #91)
- Fixed RMK layout apply timing, HID-open recovery, firmware cache refreshes, and stale Live Features media data
- Persisted app theme selection and made Universal Symbols transport safe for Windows shortcuts
- Improved layer editing: dimmed inherited `KC_TRNS` legends, fixed wheel navigation, limited bulk None/Inherit to the selected layer, and kept the layout visible during background operations
- Completed Russian localization for module settings and Bluetooth sleep timeouts
- Restored the standard scrollbar gutter on the Modules page
- Made the device-selection state compact, content-sized, and scrollable only when more than six devices are available
- Kept native import/export dialogs in front of Entropy without blocking the UI, and unified asynchronous PNG/SVG/PDF export handling (@ImmortalDragonm, #80)

### Contributors

- Special thanks to @IgorArkhipov for 25 merged PRs across key pickers, layer tools, HID reliability, module settings, platform input, and lifecycle fixes
- Special thanks to @ImmortalDragonm for persistent imported layer names, PDF export, and nonblocking native file dialogs (#77, #78, #80)

## v0.2.0 - Public Beta

### Main Features

- Added the local Typing Trainer under Advanced with timed and word-count runs, focus mode, EN/RU language packs, punctuation/digits modifiers, result actions, and run history
- Added Live Features layout sync for ru/en custom firmware keys, with an on/off switch
- Added optional macro descriptions for picker tooltips and `.entlayout` export/import
- Added an automatic About Entropy update indicator when a newer GitHub Release is available
- Remapped Universal Symbols transport from F21-F24 to F13-F20 modifier banks for better cross-platform input compatibility (@IgorArkhipov, #51)
- Added One-Shot Mod chord choices for Ctrl+Shift, Ctrl+Alt, Shift+Alt, and Shift+GUI in the keycode picker (@IgorArkhipov, #55)
- Allowed custom keycodes in Tap Dance hold fields while keeping macros limited to tap-style fields (@IgorArkhipov, #52)

### Fixes

- Fixed the Linux udev autoconnect loop
- Key picker now opens on the tab that matches the clicked key's current keycode
- Saved combo entries correctly over Bluetooth (@IgorArkhipov, #33)
- Detected Bluetooth HID transport on macOS (@IgorArkhipov, #24)
- Retried macOS DMG creation when packaging hits transient detach timing (@IgorArkhipov, #57)
- Throttled tray background updates to reduce idle CPU usage (@IgorArkhipov, #54)
- Tried the macOS event tap even when the permission preflight is stale (@IgorArkhipov, #62)
- Fixed rapid Windows Universal Symbols punctuation pairs (@IgorArkhipov, #53)
- Verified keycode writebacks to catch silent device write failures (@IgorArkhipov, #61)
- Verified module setting writebacks to catch silent device write failures (@IgorArkhipov, #56)
- Guarded unsupported RMK macro layer actions (@IgorArkhipov, #60)
- Hid unsupported Tap-Hold settings when firmware support is absent (@IgorArkhipov, #63)
- Improved connect crash diagnostics for failure reports (@IgorArkhipov, #48)
- Polished Typing Trainer history, focus mode, final stats, language controls, and punctuation/digits toggles

## v0.1.5 - Public Beta

### Main Features

- Added About Entropy update checks through GitHub Releases for Linux, Windows, and macOS
- Added platform-aware update asset selection for AppImage, Windows executable, and macOS DMG downloads
- Added Changelog and Download actions to About Entropy after checking for updates
- Added macro choices to Tap Dance assignment for `On tap` and `On double tap`
- Tap Dance fields now show custom macro names when a macro keycode is assigned

- Added pressed-only Layout Indicator mode (@IgorArkhipov, #34)
- Added Universal Symbols arrow key support, including Linux backend sync and EditPlus fallback handling (@IgorArkhipov, #37, #44, #45)
- Exposed trackball module settings tabs (@IgorArkhipov, #36)
- Added single-instance lock override and repeated-launch guard (@IgorArkhipov, #26)
- Improved macOS packaging and CI with explicit release targets, package architecture validation, signed bundle metadata, Apple Silicon diagnostics, and arm64 PR coverage (@IgorArkhipov, #18, #20, #21, #22, #23)

### Fixes

- Centered About Entropy update action buttons under the settings list
- Removed the application version from the native window title bar
- Switched the application package version back to the public GitHub release channel
- Fixed held `MO` layer state in Layout Indicator (@IgorArkhipov, #31)
- Preserved unknown macro bytecode during macro round-trips (@IgorArkhipov, #32)
- Synced duplicate Layer LED color settings (@IgorArkhipov, #39)
- Guarded device connect against zero layer count (@IgorArkhipov, #46)
- Stabilized macOS HID initialization and bounded macOS automation waits (@IgorArkhipov, #19, #25)
- Reduced clippy and deprecation noise around connect-task payloads, complex types, and egui rect allocation (@IgorArkhipov, #29, #30, #40, #41, #43)

## v0.1.0-beta.1 - Public Beta

Based on internal build `v1.13.153`.

### Main Features

- Visual Vial layout editor with layers, key assignment, encoder controls, and custom keycode labels
- Modern keycode picker with Basic, Symbols, Modifiers, Special, RGB, Macro, Tap Dance, and Custom tabs
- Advanced firmware pages for Combos, Key Overrides, Auto Shift, Tap-Hold and One Shot, Mouse Keys, Magic, Grave Escape, Layer LEDs, RGB, Modules, Touchpad, and Live Features where supported by firmware
- Custom names for layers, combos, macros, tap dance entries, and other device objects
- Live Features as a built-in qmk-hid-host replacement for firmware host data
- Macro editor, Tap Dance editor, Combo editor, and Key Override editor
- Matrix Tester for supported Vial devices
- Layout Indicator companion window with opacity, pinning, layer labels, and pressed-key display
- App settings for language, key legends, shifted number symbols, accent color, UI scale, background mode, startup, and Linux Vial udev rules
- Diagnostics mode in App Settings writes focused rotating troubleshooting logs when enabled
- Local Text Expander and Universal Symbols integrations
- Linux IBus helper backend for Wayland input-method workflows

### Distribution

- Linux x86_64 AppImage
- Windows x86_64 portable ZIP
- SHA-256 checksum file

### Documentation

- README screenshot gallery for Key Picker, Matrix Tester, and Text Expander
- README now states the Vial-QMK and Vial-RMK firmware scope near the top
- README documents Linux IBus installation and required system dependencies

### Fixes

- Linux setup actions can run bundled IBus and udev scripts from packaged builds
- Encoder visibility now respects Vial layout-display conditions, so Phenom encoder press keys hide together with their encoder controls
- Segmented controls now shrink long localized labels to stay inside their button bounds
- Windows now keeps Entropy single-instance: repeated launches restore the existing tray instance instead of starting a second app

### Beta Notes

- Windows builds are unsigned during beta
- Firmware-gated features appear only when the connected device exposes the required Vial/QMK settings
- Browser-only configuration and mobile platforms are not supported in this beta
