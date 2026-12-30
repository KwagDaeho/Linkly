# Changelog

All notable changes to this project are documented here.

## [Unreleased]

## [2.6.0] — 2026-12-30

### Added

- **Every input as a trigger** — a device's own tab now takes its mouse buttons, wheels and media keys, not just keyboard keys. Wheel turns (up, down, left, right) can be single triggers, in the Common tab too.
- **One device over dongle, Bluetooth and cable** — connections of the same model share one tab and one set of settings instead of showing up as separate devices.

### Fixed

- **Combo triggers with any mouse** — combos that hold or end with a mouse button run on every mouse; before, only supported trackballs ran them. Back / Forward / zoom buttons show as one button.
- **Auto-click and long press without a supported trackball** — both only ran while a supported trackball was connected; now they work with any keyboard or mouse, and auto-click works on the left and right buttons of any mouse.
- **Device missing from Pointer & scroll** — a mouse with its own rotation, flip or scroll settings could lose its tab there while connected.
- **Buttons that send a shortcut** — mouse and trackball buttons that send a whole keyboard shortcut at once (⌘[ for Back, a zoom wheel's ⌘ + keypad +/−) can be set as a single trigger; capture used to stop at the ⌘. Media keys are captured in the Common tab. The same shortcut typed on a keyboard keeps working normally.

## [2.5.4] — 2026-12-18

### Fixed

- **Rotated trackpad cursor** — moving the cursor with a rotated external trackpad no longer wobbles across the direction of motion when events arrive in bursts or another mouse sends motion at the same time. On displays attached through DisplayLink the cursor can still visibly jitter while rotated (DisplayLink shows macOS's own step for a frame before the turned one).

## [2.5.3] — 2026-12-18

### Added

- **Per-device scroll** — mouse and trackball tabs in Pointer & scroll get extra scroll speed (X / Y axis, on top of Common) and scroll invert, which reverses the Common setting for that device. Like rotation, mice other than catalog trackballs need the HID helper. External trackpads get the same settings on top of macOS scrolling (their invert reverses the macOS direction, and finger-following gestures such as swiping between pages keep their direction).

### Changed

- **Device tabs** — rotation and flips sit under "Pointer orientation", followed by extra pointer speed, then the scroll settings.
- **Applying** — while the HID helper applies a device change, a centered overlay fades in over a dimmed window instead of a small label in the section header.

## [2.5.2] — 2026-12-18

### Changed

- **Pointer tab** — one "Pointer & scroll" section with tabs, as in single triggers: Common, then each connected device's rotation, flips and extra speed. Device tabs have device info (rename) and can be reordered. Both tabs share one row layout and say X / Y axis throughout (scroll speed, scroll invert, flips); "Acceleration" is now "Pointer acceleration".
- **External trackpads** — the trackpad's settings now say that the Notification Center swipe cannot be rotated and stays on its physical right edge.

## [2.5.1] — 2026-12-16

### Changed

- **Window** — opens a little taller, so the System tab fits without scrolling.

## [2.5.0] — 2026-12-16

### Added

- **External trackpads** (Pointer tab → Devices) — rotate a trackpad 90°, 180° or 270°: the cursor, two-finger scrolling and the Mission Control / Spaces swipes all follow. Flips and the extra X / Y speed apply to its cursor. The built-in trackpad is left alone, and the HID helper is not needed. Swipes from a trackpad's edge (Notification Center) stay on their physical edge.
- **⌘W** closes the window and leaves Linkly running in the menu bar (⌘Q still quits).
- **Show icon in the menu bar** (System tab) — turn it off to remove the icon; Linkly keeps running, and opening it from the Dock or Finder brings the window back.

### Changed

- **Pointer tab** — the Mouse tab is now "Pointer": each connected device's own settings (rotation, flips, extra speed) first, then the settings common to mice and trackballs, then ball scroll.

## [2.4.0] — 2026-12-09

### Added

- **Cursor direction** (Mouse tab) — per mouse / trackball: rotate its motion 90°, 180° or 270° for a device turned on the desk, flip horizontal / vertical, and an extra X / Y axis speed (1–5×) on top of the pointer speed. The HID helper takes the device over and replays it through a virtual mouse (Karabiner-DriverKit-VirtualHIDDevice); buttons, wheels and Linkly's mappings keep working. A spinner shows until the helper has applied a change.

### Changed

- **Pointer speed** — now 0.2× to 5×, and applied when the slider is released.
- **HID helper** — the System tab section is "HID helper" and always shown (mouse cursor direction needs it too, with one keyboard). Settings reach the helper at once instead of within a second, and Linkly restarts the helper when the bundled one is newer.

### Fixed

- **Mouse list** — keyboards with a mouse-keys interface are no longer listed as mice.

## [2.3.0] — 2026-12-07

### Changed

- **Pointer speed** — one speed for both axes, from 0.5× to 5×, applied by macOS itself to each mouse and trackball (its per-device acceleration), like LinearMouse. Separate horizontal / vertical speeds are merged into one (the larger of the two); macOS scales both axes together. Trackpads are left to System Settings.

### Fixed

- **Pointer speed** — raising the speed no longer makes the cursor stall, jump or drift one way; it did not actually speed up the cursor before.
- **Trigger tables** — the long press toggle sits under its label, "Long press" is no longer cut off in English, and the Trigger / Action labels line up with the text below them.

## [2.2.3] — 2026-12-05

### Fixed

- **Crash on Caps Lock** — pressing Caps Lock while Linkly's window was focused (with Caps Lock set to switch input sources) crashed the app since 2.2.1.
- **Input source switching** — Linkly now posts the macOS input-source shortcut itself instead of asking System Events, so a shortcut with modifiers (e.g. ⌃⌥Space) switches without the extra delay.

## [2.2.2] — 2026-12-05

### Fixed

- **Modifier keys used as triggers** — a modifier bound as a trigger (e.g. Right ⌘ → next input source) no longer acts as that modifier on keys pressed while it is held: Right ⌘ + A types `a` instead of selecting all.
- **Input viewer** — the macOS input-source shortcut Linkly presses to switch input sources (e.g. F18) no longer shows as extra key rows; the trigger row already names the action.

## [2.2.1] — 2026-12-03

### Fixed

- **Apple-layout F-row with multiple keyboards** — while the helper merges keyboards, F1–F12 on an Apple(-compatible) keyboard work as on macOS again: brightness, Mission Control, Launchpad, keyboard light, media and volume without fn, F-keys with fn (or the reverse when "Use F1, F2, etc. keys as standard function keys" is on).
- **Input viewer** — Mission Control and Launchpad keys show by name instead of `keycode_160` / `keycode_131`, and the Fn key as `fn` instead of `keycode_63`.

### Added

- **Media keys as triggers** — volume, brightness, keyboard light, play / next / previous and other media keys (e.g. an Apple-layout F-row without Fn) show in the input viewer and can be captured as triggers.

## [2.2.0] — 2026-12-02

### Added

- **Multiple keyboards in password fields** — macOS Secure Input hides keys from apps while you type a password, so a modifier on one keyboard (e.g. left keyboard Shift) did not combine with a key on another. A small root helper (`linkly-hidd`) now merges your external keyboards into one virtual keyboard (Karabiner DriverKit VirtualHIDDevice driver), so combos work there too.
  - One-time setup from **System → Multiple keyboards**: driver and helper install with one administrator prompt, then the driver approval in System Settings. A setup window shows each step as it progresses.
  - With two or more external keyboards and setup not done, Linkly offers setup on launch. **Ignore** stops the offer for good; setup stays available in the System tab.
  - With a single keyboard the section is hidden and the helper leaves the keyboard alone.
- **Log file** — `~/Library/Logs/Linkly/linkly.log` (info level, appended, restarted past 4 MB), plus diagnostics for slow or disabled key taps.

### Changed

- **Input viewer shows the whole flow** — every trigger reads `[ key ] Down` → `[Trigger - Common | device] [key] → [action]` → `[ key ] Up`, with the trigger tag in its own color.
  - Keys remapped by a keyboard's own trigger show the key you actually pressed, not the stand-in key or only the result.
  - Clicks, keys and trigger lines are never dropped by the viewer's rate limit (only cursor, scroll and raw reports are thinned).

### Fixed

- **Input viewer** — a key turned into a mouse button showed raw data instead of the action name.

## [2.1.0] — 2026-12-01

### Added

- **Works with any mouse / trackball** —
  - **Ball scroll** turns pointer motion of any device into scroll while its key is active (the ELECOM HUGE included; trackpad motion too).
  - **Cursor speed, acceleration, scroll speed and invert** (Mouse tab) apply to every connected device, not only the HUGE.
  - **Hidden buttons** — while a trigger / hold / toggle key is being captured, buttons that send no normal event (raw HID only, like the HUGE's Fn keys) are detected automatically and can be used as triggers ("Product · Button N"). Normal clicks are never taken for hidden buttons.

### Changed

- **Gesture drawing** — filled arrow head, head and start dot in a slightly different color; the head follows the end of the line; the old shape disappears as soon as a new stroke starts.
- **Dialogs** — with Cancel and Save, Cancel sits on the left edge and Save on the right.

## [2.0.8] — 2026-11-30

### Fixed

- **Duplicate hold / toggle keys** — a key already used as a ball-scroll or gesture hold/toggle key, a single trigger or a combo trigger can no longer be assigned again (gesture keys were not checked at all). A toast says where the key is in use.

## [2.0.7] — 2026-11-30

### Fixed

- **Linkly window dropping behind other apps** when a hold key showed the ball-scroll badge or gesture trail — the overlay no longer switches Linkly to background mode while Linkly itself is the active app.

### Changed

- **Gesture drawing** — wider dialog with clearer one-stroke wording (direction and order matter); with no hold/toggle key set, Add / Redraw shows a two-line toast instead of opening the dialog.
- **Toasts** — pop in and out like a chat bubble (fade only with Reduce Motion); line breaks in messages are shown.

## [2.0.6] — 2026-11-30

### Added

- **Input viewer: trigger → action** — each fired trigger shows as `trigger → action` (with long press / gesture), device triggers by their physical key and keyboard.
- **Input viewer: trackball buttons** — every trackball button (incl. Fn1–3, tilt) is shown with the device name; its duplicate OS copies are hidden.
- **Pause from the menu bar** — "Pause Linkly" in the tray menu replaces the Settings switch; the app shows a notice while paused.

### Fixed

- **Window showing at login with "start minimized"** — a duplicate macOS Login Item launched Linkly twice; it is now removed (launch-at-login uses the LaunchAgent only), the cleanup script itself was fixed, and reopen signals right after a hidden start are ignored (menu bar icon always opens the window).
- **Ball scroll intermittently not scrolling / bouncing back** — ball scroll is now sent as smooth pixel scrolling instead of trackpad-style gestures (no gesture latching, rubber-band or ignored gestures), with a light axis lock; the wheel-echo filter no longer drops continuous scroll events.

## [2.0.5] — 2026-11-27

### Fixed

- **Deleted or re-targeted trackball-button triggers kept firing** — the backup copy of catalog button bindings (`profile.buttons`) was not updated on delete / trigger change, and the engine falls back to it when no row exists. It is now re-derived from the common trigger rows on every change and on launch.
- **Deleted rows coming back** — the legacy migration no longer recreates rows from default copies.
- **Tilt rules** — changing a common trigger to a wheel tilt, or toggling its flags, keeps auto-click on and long press off again.

## [2.0.4] — 2026-11-27

### Fixed

- **Neighbouring mouse buttons no longer trigger each other** — button matching allowed a ±1 number difference, so e.g. a Button 26 key also fired a Button 27 trigger (ball-scroll and gesture hold keys collided). Matching is now exact.

### Changed

- **Gesture triggers** — table matches the other trigger tables (column labels, shape shown in a trigger pill, same hover); toggle/hold key rows use the Mouse tab layout.
- **Accent text** — white text on accents darker than lightness 58 (was ~50), so mid-tones read better.
- **Refactor** — about 4,000 lines of dead or duplicated code removed: shared UI components (capture prompt, modal actions, table head/rows, drag handle, icon button, …), logic moved out of components into hooks/domain, one IOHID helper and one clock in the backend, safer event-tap teardown. No intended behaviour change.

## [2.0.3] — 2026-11-27

### Added

- **Input event viewer** — each key, mouse button, scroll and move shows the device it came from (your device names where set); input Linkly injects itself is marked "Linkly".
- **Reorder triggers** — drag the ⋮⋮ handle to reorder single, combo and gesture triggers (like macro steps).
- **Reorder device tabs** — ⇄ at the end of the single-trigger tabs: drag tabs left/right, then ✓ save / ✕ cancel ("Common" stays first).

### Changed

- Hovering or dragging a reorder handle outlines the whole row (macro steps too); the highlight lands on the moved row right after a drop.
- Action menu: hovered, open and current rows fill with the accent and use its contrast text.
- All buttons share one height (outlined and filled line up); icon buttons keep contrast on hover.
- Single-trigger tabs: tighter padding, count aligned with the label, no clipped glyphs.
- Gesture trigger description rewritten (KO: "제스쳐").

### Fixed

- Tabs jumping on the first reorder after launch (stale slide positions).

## [2.0.2] — 2026-11-27

### Changed

- **Permissions** — larger text on the Accessibility / Input Monitoring rows.

## [2.0.1] — 2026-11-27

### Changed

- **Update banner** — "Skip this version" (that version is not offered again; newer ones are) and "Update & restart" (downloads, installs and restarts right away). Settings and permissions are kept.
- **Release safety** — the update manifest is only produced for builds signed with the Linkly certificate, so an update can never drop granted permissions.

## [2.0.0] — 2026-11-27

### Added

- **In-app updates** — Linkly checks GitHub releases on launch and every 6 hours; one click downloads, installs and restarts.
- **Stable code signature** — builds are signed with a fixed certificate, so Accessibility / Input Monitoring stay granted across updates (grant once more when moving to 2.0).
- **Per-keyboard triggers** — single triggers can be scoped to one keyboard (tabs: Common + each connected keyboard). Applied below the event tap with `hidutil` per VendorID/ProductID; non-trivial bindings route through spare proxy F-keys. Keyboards with saved triggers stay listed while unplugged; device info dialog and rename.
- **Cross-keyboard modifiers** — modifiers held on one keyboard apply to keys and clicks on another (Karabiner-style merge).
- **Gesture triggers** — draw a shape with the cursor while a hold key is held (or between two toggle-key presses); the trail is shown on screen and the closest saved shape's action runs. Size and position do not matter. Shapes are recorded with the same keys.
- **Accent color** — color wheel, HEX/RGB input and recommended colors (default purple). The whole palette, light and dark, follows the accent; text on the accent switches between black and white for contrast. Native overlays use it too.

### Changed

- Key names for Forward Delete, Home, End, Page Up/Down, Help and Clear (no more raw key codes in the UI).
- Wider default window (980 px).
- Input Monitoring is checked live; event taps are not re-enabled while a permission is revoked (avoids input freezes).

### Fixed

- Modal sizing inside sliding panels; device info button sizing and hover contrast.

## [1.5.4] — 2026-11-09

### Fixed

- **Autostart** — turning off “launch at login” also removes stale macOS Login Items (e.g. `/Applications/Linkly.app`) alongside the LaunchAgent entry.
- **Dev builds** — menu/tray/window and bundle show `[DEV] Linkly` (`tauri dev --config tauri.dev.conf.json`).

## [1.5.3] — 2026-11-06

### Fixed

- **Memory** — stop app-wide `getLastReport` / `get_connected` polling from `SessionProvider`; Live HID probe polls only when `ProbePanel` is mounted. Device list uses `list_devices` only on the **Trigger** tab while the window is visible (3s interval). HID worker no longer allocates hex/`LastReport` on every packet unless the event viewer is on. Device registry scans cache `open_device` probes (20s TTL), run only while the Trigger tab is polling, and skip redundant status writes when unchanged.
- **RB / remapped clicks** — sync OS suppress mask from raw HID before debounce; grace window on press and release so native right-click does not leak beside triggers.
- **Release** — disable WebView devtools in shipped builds.

## [1.5.2] — 2026-11-05

### Fixed

- **Event viewer memory** — cap pending `input-event` lines in the UI, flush on an interval, and filter by viewer channel so paused WebViews do not grow unbounded queues.
- **Event emit** — throttle IPC to the WebView (~12ms) and drop redundant HID hex from viewer payloads.

## [1.5.1] — 2026-11-04

### Fixed

- **Fn1–3 / catalog bindings** — engine and OS suppress now follow the same `buttonMappings` list as the Trigger tab (no stale `profile.buttons` middle-click default).
- **RB remapping** — suppress flags use synced list bindings; reduces ghost right-clicks and viewer noise when RB is remapped.
- **Chord → left click** — avoid stuck synthetic left button after combo triggers.
- **RB + ball motion** — hold, trackpad, and suppress/tap ordering improvements on shared HID.
- **Triggers** — duplicate activators rejected per scope; ball-scroll activators read from `profile.ballScroll`.
- **Remap** — tighter OS click suppress for mapped catalog buttons.

### Added

- **Action picker** — Karabiner-style categories, 3-level letters (en/ko/ja), F1–F200, input-source cycle actions.
- **Event viewer** — live keyboard/mouse stream; L/R modifier lines in viewer.
- **Performance** — input emit warmup, viewer scroll stability, adaptive permission polling, probe/device scan throttles.

### Changed

- **ActionSelect** — layout SSOT, combo capture UX, cleaner action labels.

## [1.5.0] — 2026-11-02

### Fixed

- **Permission setup (System tab)** — restore pre–Linkly UI: steps 1–4, Accessibility / Input Monitoring ON·OFF, «Grant access» + «Open System Settings»; no TCC reset on every grant click.
- **Local cleanup** — `clean-local-linkly.sh` resets TCC (`All` + services), LaunchAgent, and app data (not just Application Support).

### Changed

- **`tauri dev`** — permission panel always visible for QA (same copy as release); no auto relaunch in dev so the window stays open while testing.

## [1.4.5] — 2026-11-02

### Fixed

- **Accessibility grant** — relaunch after permission no longer hangs on “restarting”; exit on the main thread and spawn a new instance after the instance lock is released (1.4.4 `request_restart` from IPC did not exit menu-bar apps).
- **Permission UI** — «Retry restart» if auto relaunch fails; clearer failure toast.

### Added

- **`scripts/clean-local-linkly.sh`** — remove app data, LaunchAgent, and macOS TCC rows for a true local reset.

## [1.4.4] — 2026-11-02

### Fixed

- **Accessibility permission** — use Tauri `request_restart` after grant; show toast and “restarting” copy instead of hiding the panel while the process relaunches; stop resetting TCC on every «Grant access» click.
- **Release DMG** — `npm run release:dmg` builds installer layout (large icons, Applications drop link) via Tauri’s `bundle_dmg.sh`.

## [1.4.3] — 2026-11-02

### Changed

- **Main tabs** — order is System, Trigger, Mouse; default tab is System.
- **System tab** — accessibility permission block at the top (always visible when required, no accordion); panel styling matches General and Event viewer sections.

## [1.4.2] — 2026-11-02

### Fixed

- **macOS About** — remove `CFBundleGetInfoString` marketing line; panel shows name, version, and copyright only.
- **App info (System tab)** — align footer block with other sections via `staticSectionBody` indent.
- **GitHub About** — repository description no longer mentions legacy vendor names.
- **Menu bar About** — minimal Linkly About panel (name, version, copyright); neutral bundle/Cargo descriptions.

## [1.4.1] — 2026-11-02

### Changed

- **Branding & storage** — drop legacy ELECOM/HUGE naming, config migration, and old root assets; profiles live under `~/Library/Application Support/linkly/` only.
- **About** — macOS About panel via bundled `Info.plist`; app info block without tagline; contact spacing and Linkly mark bottom-aligned with the GitHub row.
- **Trigger tab** — remove redundant “Common” heading; long-press and mapping accordions start the tab.
- **Mouse tab** — one section group so the divider between pointer scroll and ball scroll matches other tab accent lines.

### Fixed

- **Docs** — changelog and README use neutral Linkly/device wording (no legacy vendor strings).

## [1.4.0] — 2026-11-02

### Added

- **Linkly** — macOS input remapper (`com.kwagdaeho.linkly`).
- **Input event viewer** — live HID/OS event stream in a dedicated window.
- **Device linking** — per-device trigger profiles with scoped overrides and duplicate-trigger guard + toast.
- **Custom combos & hold-chord capture** — OS trigger activators, mapping triggers, and improved capture UX.
- **Connected devices** — list peripherals with link state and transport (wired / RF).

### Changed

- **Shell** — three main tabs (Trigger / Mouse / System) with horizontal swipe transitions and per-tab scroll.
- **Labels** — physical buttons shown as LB / RB in the UI; `ButtonId` serde keys unchanged.
- **Profiles** — stored under `~/Library/Application Support/linkly/`.
- **Performance** — removes RF probe from the HID hot path; throttles device scans; OS trigger dispatch and event emit off worker threads.
- **Docs** — README download links and badges follow `package.json` version via `npm run version:sync`.

### Fixed

- **Fn → synthetic clicks** — pulse down/up for hidden Fn buttons; synthetic mouse posts at Session in shared pointer mode.
- **Input latency** — faster remaps and event viewer updates after worker/dispatch changes.
- **UI** — toast provider crash on duplicate trigger; tab overflow timing during transitions.

## [1.3.2] — 2026-08-24

### Fixed

- **Intermittent quit/crash** — CGEvent tap paths no longer panic when `CGEventSource` creation fails; inject is skipped instead.
- **Key-capture tap** — re-enable after macOS disables the tap (timeout); runloop source failure no longer panics the thread.
- **HID worker** — panic is caught and logged instead of silently killing the remapper thread.

### Changed

- **Diagnostics** — Rust panics append to `~/Library/Logs/Linkly/rust-panic.log` (Linkly builds; legacy DMG used `Linkly Catalog Custom`).

## [1.3.1] — 2026-08-21

### Fixed

- **Gesture profile sync** — HID worker inner loop now refreshes gesture mappings and OS event watch like the outer reconnect loop.
- **Gesture shutdown** — pinned cursor is restored on app exit when a gesture session is active.

### Changed

- **README** — feature tables, architecture/performance notes, and v1.3.1 download links (EN/KO).
- **Editor components** — split into feature subdirs (`macro/`, `gesture/`, `openApp/`, …), shared activator modal, extracted drag/canvas hooks.
- **Rust** — `domain/watch.rs` consolidates OS event tap predicate; removed unused gesture HID helpers.

## [1.3.0] — 2026-08-20

### Added

- **Gesture mapping** — draw custom paths on a canvas recorder and bind them to actions; template thumbnails in the mapping list.
- **Runtime gesture matching** — direction-aware shape checks and Unistroke-style scoring on the Rust side with TS parity tests.

### Fixed

- **Gesture UX** — tighter shape matching, cursor restore after short holds, mapping UI spacing, and trackpad/text-selection quirks during recording.

### Changed

- **Gesture / profile domains** — modular geometry, match, template, canvas, and recorder layers with shared constants.
- **UI styling** — Vanilla Extract co-located styles per component; shared `Modal`, `Panel`, and layout primitives replace legacy global CSS.
- **i18n** — locale and format helpers reorganized under `src/i18n/`.
- **README** — contact, language, and doc jump links formatted by row.

## [1.2.1] — 2026-08-19

### Added

- **Macro editor** — drag-to-reorder steps with pointer-based sorting; popup prompts for adding/editing keys and delays; edit button per step; overlay scrollbar on the step list.

### Fixed

- **Custom mapping chords** — modifier + device button combos no longer leak OS default clicks; chord keystrokes are isolated so Spotlight and foreground apps are not polluted.

### Changed

- **Contact SSOT** — email, Kakao, and GitHub links centralized in `src/meta/app.json`; footer order Email → Kakao → GitHub; README EN section first.
- **Frontend structure** — types, domain, and mapping UI reorganized with barrel exports; hooks/providers replace legacy context; `export const` style codemod.
- **Rust structure** — domain profile/custom_mapping/engine, platform capture, and ball-scroll runtime split into focused modules (same layout philosophy as the FE refactor).
- **UI** — overlay scrollbar idle fade; disabled long-press select styling.

## [1.2.0]

See [release v1.2.0](https://github.com/KwagDaeho/Linkly/releases/tag/v1.2.0).
