# Entropy design language

This document defines the shared design rules for Entropy's Settings and Advanced pages. Read it before changing the interface. It belongs in the repository so contributors do not need a local agent skill to find the product's design rules.

## Shared owners

Use the existing owners instead of recreating controls or layout rules inside a page:

- [src/ui_style.rs](src/ui_style.rs): shared controls, typography, colors, responsive metrics and navigation-to-content spacing
- [src/ui/layout_chrome.rs](src/ui/layout_chrome.rs): the main navigation and entry into the settings shell
- [src/ui/settings_shell.rs](src/ui/settings_shell.rs): the common content rectangle and page routing
- [src/ui/settings_viewport.rs](src/ui/settings_viewport.rs): the `settings_page` frame, adaptive settings lists, visible rows, scrollbar geometry and fixed action bars
- [src/ui/sm62_scroll.rs](src/ui/sm62_scroll.rs): the SM62 preview/settings group and its floating scrollbar

Keep design rules and their owning implementation consistent. Change a shared rule at its owner; do not compensate for it with offsets, copied painters or alternate state in individual pages. A scoped change is not permission to redesign unrelated pages or migrate every existing control.

## Page origin and navigation

All Config and Advanced pages receive their vertical origin through the common shell. `settings_page_content_top(navigation_top, navigation_height)` in `src/ui_style.rs` places that origin below the visible main navigation, with an 8-point gap.

- Do not reserve space for the Layout tab's layer bar, battery information or application-layout selector on settings pages where those controls are not shown
- Do not make the settings origin depend on application-layout support or whether automatic switching is enabled
- Adjust the common navigation-to-content rule to move all settings pages; do not tune each page separately
- Preserve the Layout tab's keyboard geometry and its actual control reservations when changing settings spacing
- Keep bottom hints and page actions anchored to their existing viewport, rather than moving them with scrolling content

The content origin is not the top of the title's visible glyphs: a page can retain its established internal header layout. The shared origin is the control for moving the entire settings area closer to the navigation.

## Standard page frame

Standard Config/Advanced pages use `settings_viewport::settings_page(ui, content_rect, title, description, body)`. The frame owns the top padding, shared title/description, control gap and page clipping. Pages provide their content and retain existing capability, persistence and device-write owners; do not copy the header or recalculate the body height from the original content rectangle. An empty description omits that line without adding a blank placeholder.

Use the adaptive list's available height, row count and actual footer reserve. Never cap a full settings page to an arbitrary number of visible rows, force a minimum editor height beyond the page, or reserve the Layout tab's absent controls. A short list keeps natural height; a longer list uses every complete row that fits and scrolls only when necessary. Use `settings_action_bar_reserve` together with `fixed_settings_action_bar_rect` for standard page actions so footer allocation and positioning describe the same geometry.

The keyboard matrix tester and focus-mode typing trainer remain specialized canvases inside the common settings shell. Display previews and macro editors retain their specialized body layout inside the standard page frame; uniform chrome does not turn them into ordinary settings rows. Modal dialogs have their own bounded viewport and are not full settings pages.

The geometry regressions cover fitting rows in a large window, the last reachable row in a compact window and stationary in-bounds actions. When adding a standard page, connect it to the shared frame and list rather than copying the nearest page's offsets.

## Titles and descriptions

Use `settings_section_header(ui, title, description)` for the shared title/description presentation. SM62's Display and Shared display settings sections use this component.

Baseline typography and spacing:

- Title: 18 points, bold
- Description: 13 points, using the shared `muted_text` color
- Gap between title and description: 6 points
- Gap before the controls: 24 points

Titles and descriptions do not end with periods. Prefer one sentence or a semicolon to period-separated sentences in a short description. Keep the source copy clean; the shared component also strips terminal periods as a safeguard.

The parent layout owns horizontal alignment. Center a header within the column it describes, not within a wider neighboring preview-and-settings group. Preserve meaningful title hover explanations when replacing an older header implementation.

## Settings lists and responsive sizing

Use `ResponsiveMetrics` rather than copying numeric sizes into a page. Baseline values are logical egui points, not physical pixels; shared responsive sizing and application zoom determine the rendered size.

The standard settings list has:

- An adaptive centered outer width: 64% of the logical window width, bounded by the 470-point baseline and a 720-point maximum (both responsive-scaled), then clamped to the actual parent column
- A fixed 18-point responsive-scaled scrollbar gutter; row width is the resulting outer width minus that gutter
- 54-point rows
- Labels on the left and controls aligned to a common right edge
- Thin graphite separators
- A reserved scrollbar gutter, so the list does not shift when scrolling becomes necessary

Use `ui_style::settings_page_list_width(ui)` for full-page lists and editor wrappers. It derives the target once from the logical window width, so nested wrappers do not repeatedly apply the proportion, and it respects the actual parent bounds. `AdaptiveSettingsListViewport::row_content_width` owns the width of rendered rows; editors receiving its content UI use that allocated width, not the compact baseline. Modal dialogs retain their own bounded widths.

Use `settings_list_row_with_tooltip` for labeled settings. Labels must stay within their own column. Long translations can wrap over two lines, but must not overlap the control or paint beyond the row. Widen the distance between labels and right-aligned actions as the window grows, not the fonts, row heights or control sizes. The maximum width preserves a readable relationship on ultrawide windows; narrow windows shrink to the available space. Typography follows `ResponsiveMetrics::scale`, never the expanded row width.

## Semantic groups and read-only values

Keep accepted page widths unchanged when improving hierarchy. Group switching/behavior
controls, the object being edited, and runtime status separately when they coexist.
Use `settings_list_group_heading` for quiet, left-aligned subsection labels inside
an adaptive list: no card surfaces, extra outlines or icons. Its allocated height
must match the viewport slot, including when a group is partially scrolled.

Name the edited object explicitly (for example, **Layout to edit**) independently
of the active runtime object (**Active layout**). Name standalone actions with their
object, such as **Add layout** and **Delete layout**, in both interface languages.

Use `settings_value_label` for read-only values and explanations, not noninteractive
text fields. A value changed through a separate picker stays plain text beside its
compact Edit button. For Default's application explanation, omit that unavailable
Edit action instead of presenting it as an input. Retain the shared disabled-button
state and explanatory hover for actions that remain meaningful but unavailable,
such as deleting Default. Never distinguish these semantics only through gray shades.

Reuse shared dropdown dimensions, text-field padding, hover and focus states.
Compact action buttons do not need to match dropdown widths; align their right
edges on the same row grid. Keep page-level actions outside scrolling content.

Key Overrides reads as one rule: slot and name, then one Key replacement row
with standard keycaps in original → replacement order. Keep the row label the
same before and after assignment; put guidance for each empty keycap on hover.
Separate match conditions (layers, required
and blocking modifiers) from output behavior. Show selected modifiers by side
with the platform-specific GUI name; keep the full selection available on hover
when the caption would overflow. Keep conditions visible and place timing and
lifetime options under a closed-by-default disclosure. Opening that disclosure
must not edit the rule or mark it for a device write.

## About pages

Put the installed version, update status and available actions first. About
Entropy checks official releases only. About Device uses the keyboard's display
name, shows battery levels only when reported, and keeps the layout backup
reminder visible when a firmware download is offered. Show update results in
plain language without exposing package filenames or network errors. Keep build
identifiers, protocol information and other diagnostics under Details for
support, closed on first use. Both pages use the standard settings list and
fixed action bar.

On Rynk Bluetooth keyboards that report both halves' battery levels, Layout
and About Device use the same snapshot. Keep physical side placement even if
only one level is available. Refresh once a minute while a battery view has
focus, on reconnection, and on return if the snapshot was not just read. Use
the firmware's side-mapped percentages when its role-based statuses cannot be
assigned safely. Show USB power separately only where the firmware supplies a
verified power signal for that half; it does not prove the cell is charging or full.

## Guided settings

A supported page can start in a guided view: a bounded, borderless column with
a prominent step title and one readable explanation. Keep extra height around
the composition, not between its elements. Leave the application chrome and
standard keycap sizes unchanged. Share the same header bounds, type sizes, and
text positions with feature tutorials: quiet context, headline, explanation.
Keep the position in the flow as a text counter on the context line, without a
separate progress bar. On guide steps, the same line includes the page name;
tutorials keep the demo notice there. Center a single control
directly on the page, without a plate or redundant label. A focused row in the guided editor
uses the same center line as the tutorial key row, close to the instructions
and independent of title or caption length. Compact layouts give wrapped
instructions room without covering the control; multi-row steps retain their
normal list layout and scrolling. In Key Overrides, show a quiet text summary
below the replacement key only when both bindings are present. Do not add a
duplicate interactive key or a decorative preview on the original-key step.
The guided editor and feature tutorial use the same borderless two-row footer,
anchored before content layout. Steps with up to two control rows and tutorials
use the compact composition. A longer fixed list with a known row stride
extends the compact body only as far as those rows need, clamped to the shell.
Variable-length sequences and lists without a measured stride can extend to
the shell's lower footer inset. Keep the header in place and scroll the body
when its content does not fit. Center the Back and Forward pair as a group, with
equal-sized buttons and a small gap. Keep Back neutral and reserve the accent
for Forward. On the first step, keep Back visible but disabled. Next, Done and
Start setup use the same size. Explain what can stay blank or unchanged in the
subtitle, not in a separate badge or a longer button caption.
Put quiet links on the lower row: Show all settings and Show tutorial in the
guide, Replay and (when available) Skip in the tutorial. The Macro tutorial
keeps Run example beside the result instead.
In the full feature editor, use the expanded footer's button height and
button-to-link spacing. Pin the editor's own actions and the centered
Step by step and Show tutorial links together, independent of list height.
The links do not scroll, change bindings, or reset the selected slot or guide step.
The body ends above the footer and may scroll independently. Optional steps
keep their current values on Next. Multi-control steps use the existing bounded settings list. The full view is
always reachable and can return to the same step. Keep step and view state
transient; a single App Settings preference controls whether to start guided.
Both views use the same editor, picker, undo and save path. Navigation is
read-only, and Done opens the full view rather than applying a second draft.
Update the text counter immediately. Begin the new headline near the end of
the old one's fade, then reveal its explanation. Only decorative pixels move;
outgoing copy has no hit area or accessibility node. Keep navigation immediately
responsive. After assigning a key, show its new legend with the normal keycap
border. Next updates its enabled state without a pulse or outline. A slot change
can still use a short local halo (static with reduced motion); it does not indicate
a confirmed firmware write. Reduced motion skips the step transition.
Macro, Tap Dance, Combo, Key Overrides, Alt Repeat, Auto Shift, Autolayer and Text Expander
share the guided editor system. A guide selects the visible controls of the
normal editor; it does not own a second draft, assign sample bindings, or save
just because a step was opened. In full lists of named keyboard actions, put
Name and Description in the first group. Keep metadata optional in the guide.
Use the common description field and hover-note formatter. Resolve Macro and
Tap Dance by exact resource slot, not by painted legend. Show conditional notes
on related Combo inputs, enabled Override triggers on the displayed layer, and
Alt Repeat activation bindings, never on a rule’s output key. In the Macro sequence guide, place the same Add step row
below the sequence, outside its scrollable list. A new Tap, Press or Release
opens the key picker; no default binding is assigned just by opening it.

Auto Shift pairs activation with the hold threshold, then exposes key scope and
optional repeat behavior. The tutorial shows tap versus hold, an excluded key
group and repeat using example settings; it never enables the feature on the keyboard.

## Interface tour

Teach the first useful tasks instead of listing regions: select a keyboard,
assign Esc to the sample Caps Lock, switch and name layers, find the native
layout backup command, and choose a follow-up lesson. Use the normal picker
with an isolated, disposable result; never send it to the live layout editor.
Highlight the export item in the real menu with its actions disabled. Link to
existing read-only lessons by capability. Preserve the existing first-run
marker so the updated tour does not reopen for people who already saw it.

## Feature tutorials

Tutorials are a separate read-only presentation linked to the same feature
identity as its editor. After the first-run interface tour, a fresh profile can get a short, skippable
keyboard demonstration on the first supported visit to an action editor. Do
not interrupt existing profiles after an update or repeat a shown tutorial on
reconnect, restart or re-entry. Keep the demo inside the settings shell and
leave editors, bindings and device writes untouched. Use a shared read-only tutorial frame with a variable-length scene sequence.
For compact keyboard demonstrations, draw a
row of square keycaps at the guided editor's size, with Layout's legends. Draw
only the participating keys. Put the result below the row and reveal it in
order when it represents a sequence. Teach all four Tap Dance gestures and
teach Macro with independent recipes in standard settings sections. Show the
assignable macro action itself (M0, M1, M2) on a read-only keycap and tell users
to assign it to a key of their choice in Layout. Do not prescribe a physical
key. Keep the editor's numbered Action sequence and label the result by macro,
not by a keypress. Scroll only the sequence when needed. Pin the assignment
and result, with Run example beside the result and navigation
outside the body. The playback follows the current step in the sequence. Use
the same row and keycap components without edit controls. The recipes fill a
draft without sending it, insert a snippet and visibly move the caret without
changing the text, and select the digits of an order number. In the last
example, hold Shift across three Left steps and retain the selection after
releasing Shift. Use the same text selection styling as an editor; never send
real input.
Preserve the sequence and completed result at rest.
For host features, show a simulated app-to-layout change or trigger-to-text
replacement; never switch a real app or type into another window. Change a legend in place only
when a single key takes on a different action, as in Key Overrides and Tap Dance.
In Key Overrides, Shift appears to the left of the centered Backspace and stays
visibly held while that key changes to Delete and in the final frame.
Keep the demo notice visible from the start and highlight the example presses in order.
Hold the result until the user moves on or uses the fixed replay action.
Reduced motion shows the complete example immediately. Existing guide opt-out bypasses these
introductions too. The guided footer can explicitly replay the feature tutorial
on any profile; return to the same guide step without updating onboarding flags.

## Text Expander

Start the full list and the guide with replacement rules. Add rule opens the
same focused rule editor in either mode. Then offer an in-app field that
uses the current rules without saving the sample or sending input elsewhere.
Keep its editable background stable during hover and focus. On Linux the
practice field uses direct keyboard input so system expansion cannot intercept
the shortcut before the local engine receives it; other fields keep normal IME.
Follow with platform setup when available and optional exclusions. Keep the
global enable switch in the full editor, not on its own guide step.

## Autolayer

Start with the application-to-layout mapping in both views. Group automatic
switching and fallback together, then show runtime status and optional app
categories. Demonstrate the focused app, matching rule, and keyboard layout
as separate changing values, without switching the real app or keyboard.

## Ordered action editors

Macro properties and the action sequence are separate, quiet groups inside the
existing page width. Derive viewport rows from one presentation inventory;
conditional memory/status and warning rows must not change stored step indices.
Display step numbers in execution order, without counting explanatory warnings.

Compose sequence values and toolbars through `ui_style::settings_sequence_row_with_tooltip`.
The type/number column stays readable, the value uses the remaining width, and
reorder/delete controls occupy a fixed right-hand toolbar. A short duration must
not pull its delete button left; show its localized time unit beside the value.
Keep key selection, text editing, warnings and raw-byte preservation on their
existing owners, not new persistence paths.

A value slot is not a mandate to stretch every widget. Use `modern_keycap_button`
for assigned-key fields in Macro, Tap Dance, Combo, Key Overrides and Alt Repeat.
The shared component owns the 54-point square and two-level legend renderer;
use `ResponsiveMetrics::settings_keycap_size` to reserve its width and
`settings_keycap_row_height` for the enclosing 62-point row. An unset binding
uses the same blank keycap, with an assignment hint available on hover where
provided. The physical Layout and picker grids keep their own geometry.
In Macro, right-align compact keycaps and the complete
number-plus-unit duration group inside the value slot through
`settings_value_control`; their right edge matches the Text preview's end,
before the separate fixed toolbar. Keep group contents left-to-right and measure
the localized unit with its actual font. This does not move Add step or the
whole-macro commands, stretch keycaps or change Text alignment. Reorder/delete controls
use the shared `modern_row_action_button` (the macro quiet style): glyphs remain visible, the full
hit area is retained, and surface/focus feedback appears only during interaction.
Text action previews use the shared settings-control width (clamped to the
available value slot), right-aligned on the same value boundary; the full text
editor remains accessible by clicking the preview. Show an ellipsis only when
the text exceeds the actual preview width; short text that fits stays unchanged.
Pass the original text to `modern_text_preview_field_sized` and let its real
single-line layout handle elision, rather than appending a synthetic suffix or
clipping overflow behind the frame. Do not stretch a short preview across the
entire flexible value slot.

Add step is a standard labeled section row with the shared separator: caption on
the left, compact quiet buttons grouped on the right. Keep it outside scrolling
content above the whole-macro commands. Reserve its measured wrapped height in
compact windows from the actual control column, not the whole page width; never
fit the buttons by shrinking their font or clipping an action.

Text steps open a separate plain multiline editor through
`modern_multiline_text_field_sized`. Do not offer emoji insertion for firmware
macro Text: the firmware cannot type it. Text Expander retains its existing emoji
editor independently. Keep only transient macro editor identity/focus state;
all content edits still use existing snapshots, normalization, write queue and
local undo. One opening of the Text editor is one macro-undo transaction,
independent of typing pauses; reopening starts a new transaction. Keep detailed
native text undo inside the field and the existing per-edit apply/write path.
Group only history checkpoints using a transient session identity, never a
second content draft. Keep add/remove/reorder actions separate, preserve current
metadata on action/text undo, and drop a session's history entry when its text
returns to the opening value. A last edit on the closing frame still belongs to
that session. Dismiss the editor on slot invalidation, reset and page exit, and
include it in modal guards. Retain the unsupported-character warning for pasted
or previously stored Unicode; do not silently strip content while painting.

After appending an action, request its logical inventory row through
`request_settings_list_row_visible`. The existing adaptive viewport consumes the
one-shot intent against the updated inventory and actual row height; reuse its
scroll offset/target, not a second macro scroll field. Scope the request and
viewport to the editor/slot, reveal even when adding opens a child editor, and
leave later manual scrolling alone.

Comparable row-level reorder and remove icons across settings pages share
`modern_row_action_button`: neutral quiet feedback, visible glyphs and the
caller's existing enabled gate and hit area. Window close, search-clear controls,
actual arrow keycaps and named whole-object commands remain distinct.

Every Pick key uses the main picker: the same search, categories, keycaps and
navigation for Layout/encoders, macro Tap/Press/Release, Combo, Tap Dance,
Override and other feature fields. Represent an active selection with one typed
picker session: its destination, current phase and explicit return to a suspended
parent session/navigation. Replace legacy independent flags rather than keeping
a compatibility copy. A closed picker has no selection session; opening a new
external request resets stale phases/results/search, while opening a feature
field suspends and later restores its actual parent. Keep editor drafts and
resource selections with their existing owners.

Intersect the typed destination/phase with live firmware capabilities and the
qualified native endpoint permission carried by the external request. Filter both primary and secondary row actions before
rendering, hide empty categories and use the same gate for search, physical input
and final assignment. Context changes must invalidate row and search caches.

All four Tap Dance fields use the same device action admission as the shared
catalog, restricted only by the firmware output codec and execution model. Do
not maintain separate tap/hold key lists or reuse the macro bytecode grammar.
Apply the same principle to Macro steps, Combo triggers and outputs, Key
Overrides and Alt Repeat. Enforce each field's storage and execution limits in
the owning admission policy, not by narrowing the editor's visible categories.

The shared named-key metadata catalog defines membership; grid layouts and
curated captions are presentation overrides, not independent available-key lists.
Every admitted named action must remain reachable in a visible category and
search, including additional keyboard usages outside the physical Basic grid.
In standalone feature editors, the first picker tab shows the device's current
layout and selected layer. Read the actual bindings (including inherited ones)
without editing the layout. Dim empty or inadmissible keys, preserve native
payloads, and route selection through the same assignment dispatcher. The
regular catalog and search remain available; the board is not another catalog.
Generate modifier families from all nonempty protocol masks and both sides;
reuse that generator for Mod+Key, Mod-Tap, One-Shot and Layer+Mod. Keep one
domain-owned layer-operation inventory and layer-field encoder, with dynamic
resource bounds and the same destination/firmware admission. Do not append
handpicked missing combinations or broaden codecs to fill a presentation gap.

Keep one assignment dispatcher and return the admitted full binding to its
existing destination handler; do not move snapshots, Undo, encoding, persistence
or device writes into the picker UI. Preserve native bindings and TapHold timing
profiles without flattening them to display keycodes. Only an explicitly supported
destination codec may project a shared catalog entry, such as a universal symbol
to the firmware macro alias.
QMK/Vial macro Tap uses the exact advertised descriptor binding for Universal
Symbols that type without a nested language switch, never an RMK USER alias.
Older QMK with the confirmed RuEn descriptor and settings contract can expose
those same taps without advertising unrelated optional QMK actions.

Feature assignments select admitted macro/Tap Dance slots from the same shared
slot rows instead of opening a separate feature editor. Ordinary Layout resource
editing remains available. Modifier/Mod-Tap tap-key selection uses the same main
picker; numeric layer selection remains a builder phase, not another key picker.
Escape returns from a composition phase before closing the current selection;
closing or cancelling never assigns a value or closes its parent feature editor.

Single-line text fields must advance the parent cursor past their full painted
frame after allocating their inset editor. Adjacent units must start outside that
frame with the normal shared horizontal gap, not be positioned from its inset.

Keep Add step and whole-macro commands outside scrolling content. Derive the
stacked footer reserve from the same action sizes and gaps used to paint it.
Name whole-object clipboard/clear commands explicitly and distinguish macro-local
undo from the application's global undo; explanations must match the existing
history scope. Shared keyboard memory is read-only status beside the slot's
properties, not an editable field or a per-slot capacity claim.

The macro clipboard stays in Entropy for the current app session, including
across keyboard changes. Paste replaces only the selected destination slot and
uses its own Undo history. Check destination support and shared storage before
replacing a slot; refuse device-local or opaque steps that cannot transfer safely.

## Controls

### Dropdowns

Use `modern_dropdown_button`, `modern_dropdown_button_sized`, `modern_dropdown_select_sized` and the existing popup-option helpers. Do not introduce default `egui::ComboBox` controls or page-local dropdown painters.

For a standard settings dropdown, use:

- `ResponsiveMetrics::settings_control_width()`: 168 points at baseline
- `ResponsiveMetrics::settings_control_height()`: 32 points at baseline
- `ResponsiveMetrics::settings_control_font_size()`: 12.5 points at baseline

Use the same metrics for the trigger and its option text. Clamp width only when actual available space requires it. An intentionally different existing field width is not a reason to create a second size system or silently redesign another page.

SM62's Half, Default mode, standby delay, Layout, layout duration and display timeout dropdowns all use these shared metrics. Do not restore the former page-local 196-by-34 dimensions or add a separate SM62 size helper. A progress/status allowance beside a field is not part of the dropdown's width; reserve that space without shifting the trigger's right edge.

### Switches, buttons and text fields

- Reuse the shared `settings_switch` family, `modern_button` and `modern_text_field`
- Keep ordinary switch states neutral grayscale; green is reserved for an explicit success state, not a general enabled state
- Use existing enabled, disabled, hover, focus and pending-write treatments rather than assigning new page-specific colors
- Do not use default framed `TextEdit` widgets where a shared modern field applies
- In paired actions, place the backward or negative action before the forward or positive action

### Colors

Use the shared palette functions in `src/ui_style.rs`, including `surface_fill`, `hover_fill`, `border_color`, `muted_text` and `modal_outline_stroke`. Preserve both light and dark themes. Do not replace these owners with copied RGB values in a page.

The main window footer offers Auto, Light and Dark in that order, each with a matching theme icon. Auto is the default and follows system appearance as it changes, falling back to Light when no preference is reported. Manual selections and legacy saved choices stay fixed. On Linux, pass the resolved palette to the main window's native decorations; an X11 window manager can ignore the theme hint. Do not replace native window controls. Store only the preference, not the current system appearance. The separate Layout Indicator keeps its own theme setting.

Bluetooth profile LEDs and Layer LEDs share the compact swatch and palette grid. Keep color names in tooltips and accessible labels. For Bluetooth, use the device's exact option list and order; fall back to the text selector if an option has no known color sample.

## Hover explanations and copy

Every left-side settings label needs a meaningful explanation through `settings_list_row_with_tooltip`. A tooltip attached only to the dropdown or switch does not explain the label when the user hovers its text.

- Explain the practical effect in plain language, rather than repeating the label or exposing protocol terminology
- State whether an edit affects the selected half or both halves when that distinction matters
- Describe important exceptions and dependent controls without turning the tooltip into an implementation report
- Do not end tooltips with periods
- Preserve clear explanations on section headings where they are provided
- Use the selected interface language consistently and allow for longer translations
- Use the modifier name appropriate to the target OS; do not show combined strings such as `Win/Cmd/Super`

Displaying an input-language indicator is not the same as changing the computer's input language. Copy must make this distinction clear.

## Scrolling and actions

Use the adaptive settings viewport where it applies, and render only the visible rows. Keep page-level action buttons outside scrolling content, using the existing fixed action-bar geometry.

Scrollbars use the shared floating handle with a reserved gutter. Do not add a permanent framed scrollbar or reclaim its gutter when the handle is hidden. Preserve pointer, wheel and popup interaction when changing layout.

Instruction dialogs use `modal_scroll_content` for a bounded, naturally wrapped body and keep Close/Cancel/Confirm in a stationary centered footer. Use `modal_instruction_step` for short numbered headings with separate body text. Put manual alternatives and last-resort commands in independent disclosures; label a destructive fallback's consequence in its closed heading and keep its full warning immediately above the command when opened. Copying a command must never execute it. Retain the existing confirmation and availability checks for system changes.

## Built-in key legends

Application keycap legends are separate from interface translations, operating-system input and firmware display settings. The repository's [key_legends](key_legends/README.md) catalog contains the reviewed additional display layouts; English remains the base. Adding a profile is a source pull request followed by an application build, not a runtime import or a user-directory lookup.

Use [src/key_legends.rs](src/key_legends.rs) for profile selection, legend order, labels and number-row symbols. Settings, the device menu, canvas, picker/search and image export consume this same owner. Do not add per-language enums, page-local symbol tables or copied painters for a new profile. [src/key_legends_build.rs](src/key_legends_build.rs) discovers and validates repository TOML at build time; invalid profiles fail the build instead of silently changing captions.

App Settings presents Primary layout (fixed English), Secondary layout (None or a catalog family) and Layout variant (only that family's contributed variants). Keep these as three standard settings rows, with the variant disabled when Secondary is None. Do not offer placeholder variants without key data. A family has one declared default and consistent metadata across its profiles; choosing a family resolves that default, while reselecting the current family preserves its chosen variant.

Persist the stable concrete profile ID and independent legend order, not a catalog index or parallel primary/family/variant settings. Preserve historical English/Russian selections and their order when reading existing settings. Missing key entries retain the existing English/action caption. A profile changes display strings only: do not derive the active OS input method, trainer language or SM62 firmware capabilities from its presence.

Image export offers only **EN** (English only) and **RU** (English and Russian). For RU, resolve the Russian variant and legend order from App Settings at render time; if no Russian secondary layout is configured, use Standard with English first. Older saved Russian export variants still select RU.

## SM62 display page

Keep the display preview and settings as one bounded responsive group.

- In the wide layout, Shared display settings uses the same settings column as the selected-half controls above it
- Align labels, separators and right-hand controls across those sections; center the shared header inside that settings column
- Derive the alignment from the existing preview width and panel gap in `src/ui/sm62_scroll.rs`, not from independent offsets for individual rows
- In the stacked narrow layout, retain a single centered settings column beneath the preview
- Preserve preview geometry, scrolling and the distinction between selected-half and shared edits

Off is a choice in the selected half's Default mode dropdown, backed by the existing per-half display-power setting. It is not a new stored firmware mode. Keep the saved scene and brightness intact while the display is off, and expose the choice only when the firmware supports it. Do not restore a duplicate shared power switch.

The shared Layout dropdown offers English and English + Russian. It presents the existing Cyrillic-legend setting: English keeps English key labels, while English + Russian adds the secondary Russian letters on the base layer. An explicit selection applies to both displays; a mixed stored pair stays unchanged until the user chooses an option. This setting does not change the computer's input language.

## State and firmware capabilities

Phenom, Phenom Mini and Phenom Micro use the same split-display preview, responsive layout and controls as SM62. On Phenom they are only under Modules, after choosing Display for the inspected half. Display is navigation; Entropy remembers it locally for each device and half. Firmware detects the physical panel, and choosing or restoring the Display view never rewrites the saved pointing-module choice. Group rows with the same quiet headings as Advanced settings: screen mode, backlight and power, layout and language, and clock and player. Keep selected-half and shared edits distinct. On Phenom, brightness and timeout belong to the selected half; do not expose the raw rotation field in this editor. Put the color scheme under Shared display settings: it applies to both halves, including when neither screen changes modes. On SM62, brightness and timeout belong to both displays, and brightness is shown only when the firmware explicitly advertises it. Use the same brightness slider in 1% steps, without snapping to round numbers, and queue one persistent write after a drag. Spaceship, idle animation and stars are SM62-only; Phenom shows Clock, Player and Layout and uses Clock to preview a retired Spaceship setting from older firmware without rewriting it.

Presentation-only layout changes must not create new stored settings, shadow values or a second write path.

- Opening a page, changing the inspected half, hovering and repainting are read-only operations
- Preserve mixed values until the user explicitly edits them
- Retain the existing write queue, pending/error feedback and confirmed readback values
- Do not mark an optimistic change as saved before the existing confirmation path succeeds
- Hide unsupported firmware features and choices; use actual capability bits, setting availability and dynamic counts
- Preserve immediate or automatic saving unless a different interaction was explicitly requested

## Action availability contract

Action labels and assignment permission are different concerns. Keep the shared
catalog in `src/keycode.rs` able to recognize existing assignments even when the
connected firmware cannot execute or advertise them. Every new catalog entry
must declare an explicit `action_support::Requirement`; do not add a default
requirement or admit an unknown action merely because its number can be stored.

Use `src/action_support.rs` for the common Supported / Unsupported / Unknown
policy and resource bounds. `src/keycode_picker_support.rs` adapts the current
connection's existing feature flags, descriptor and slot counts to that policy;
it is not a persisted preference or an independent capability registry. Vial is
a transport, not proof of QMK. A positive native-protocol reply identifies RMK;
legacy devices without such evidence remain unclassified.

- Offer a new optional assignment only with positive support evidence
- Distinguish ordinary macro playback slots from on-keyboard Dynamic Macro recording
- Distinguish RGBLight, RGB Matrix and backlight; one lighting backend does not grant another
- Use the same decision for picker rows, search, nested choices and new authored writes
- Check every changed field in a batch before the first persistence or device write
- Bind permission evidence and cached rows to the current connection; revoke it on disconnect or switch
- Preserve existing same-target assignments, backups and exports without filtering them through new-assignment admission
- Do not silently turn an unsupported or unclassified action into None

A feature that the installed firmware cannot report is Unknown, not implicitly
supported. Improving those reports is a separate, versioned protocol change;
do not guess support from a board name or require a reflash just to hide a
confirmed unsupported action. Keep executed policy checks, application
compilation and physical-device acceptance distinct in handoffs.

## Verification and scope

For a UI change, inspect the owning code and nearby established pattern, make the scoped edit, build the requested artifact and hand it off for user acceptance. Check relevant layout, localization and control behavior without adding an unrelated full test, review or CI campaign.

Keep verification claims distinct: source/geometry inspection, compilation, executed tests, application startup and connected-device visual acceptance establish different things. A startup screenshot alone does not verify the settings page on a real keyboard.

Documentation-only edits do not require rebuilding the application. Update this document when an accepted shared design rule changes, and keep it available to Git rather than treating it as an ignored local note. Publication still requires the user's explicit authorization.
