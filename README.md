<p align="center"><img src="assets/social-card.png" width="100%" alt="Flipy: Reverse scrolling for mice only. A grid of black and white penguins, with one red and upside down"></p>

# Flipy

A tiny macOS menu-bar penguin that reverses scrolling for mice only. Wheel
mice and the Magic Mouse scroll the classic way; the built-in trackpad and
the Magic Trackpad keep Natural scrolling. That's all it does.

- **Double-click** the penguin to turn Flipy on or off (dimmed = off).
- **Right-click** (or Control-click) for the menu: status, Launch at Login,
  Uninstall, Quit.
- A **"!" badge** on the penguin means Flipy needs Accessibility permission.

Flipy only reverses anything while macOS Natural scrolling is on. With it
off, mice already scroll classically and Flipy passes everything through.
It notices when you flip that setting; no restart needed.

Requires macOS 13 or later, on Apple silicon or Intel.

## Install

1. Download `Flipy-<version>-universal.zip` from the
   [latest release](../../releases/latest) and unzip it.
2. Move `Flipy.app` to `/Applications` and open it.
3. Flipy isn't notarized by Apple, so macOS blocks it the first time. Go to
   **System Settings > Privacy & Security**, scroll down to the message about
   Flipy and click **Open Anyway**.
4. Allow Flipy under **Accessibility** when macOS asks. It starts working
   right away. See [Permissions](#permissions) for why it needs this.

To update, quit Flipy and replace the app. macOS may ask for Accessibility
again; if the "!" badge stays, see [Troubleshooting](#troubleshooting).

To uninstall, right-click the penguin and choose **Uninstall Flipy…**. It
removes Flipy's Accessibility permission, Launch at Login and saved
settings, moves the app to the Trash, and quits. If you already deleted the
app, select Flipy under **System Settings > Privacy & Security >
Accessibility** and click **–**, then run
`defaults delete io.github.amcocan.flipy` to clear its settings.

## Help wanted: trackpad and Magic Mouse testing

Flipy's mouse reversal has been checked with unit tests and synthetic
scroll events, but **not yet on a real trackpad or Magic Mouse**. Telling
them apart depends on touch data that only real hardware produces, so
these cases are unconfirmed:

- the built-in trackpad and the Magic Trackpad keep Natural scrolling,
  including the momentum after a flick;
- the Magic Mouse is reversed like other mice.

If you have one of these devices, please let us know whether it works.
If Flipy gets it wrong, [open an issue](../../issues) with:

1. your Mac model, macOS version, and the device (for example "Magic
   Trackpad 2, USB-C");
2. what happened, for example "trackpad scrolls classic" or "Magic Mouse
   isn't reversed";
3. a debug log of a short scroll. Quit Flipy, then run:

   ```sh
   FLIPY_DEBUG=1 /Applications/Flipy.app/Contents/MacOS/flipy 2>&1 | tee flipy-debug.log
   ```

   Do one short scroll or flick with the device, press Control-C, and
   attach `flipy-debug.log`. It contains only scroll and touch values, not
   what you were scrolling.

## Build from source

You need [Rust](https://rustup.rs) and the Xcode Command Line Tools
(`xcode-select --install`). A universal build also needs both Rust targets:
`rustup target add aarch64-apple-darwin x86_64-apple-darwin`.

```sh
cargo build                     # debug build
cargo test                      # classifier and reversal tests
cargo clippy -- -D warnings

scripts/bundle.sh               # target/bundle/Flipy.app for this Mac
scripts/bundle.sh --universal   # arm64 + x86_64
open target/bundle/Flipy.app
```

`bundle.sh` quits Flipy if it's running before it replaces the app, so open
it again afterwards.

Use the bundle for real use. `cargo run` works for quick checks, but
Launch at Login needs a `.app`. When you run from a terminal, macOS asks for
Accessibility on behalf of the terminal (or VS Code), not Flipy.

To install your build, copy `Flipy.app` to `/Applications`. Launch at Login
is most reliable from there.

## Permissions

Flipy needs **Accessibility** permission (System Settings > Privacy &
Security > Accessibility) to rewrite scroll events. On first launch macOS
prompts for it. Until it's granted, the penguin shows a "!" badge and the
menu has **Grant Accessibility Permission…**. Flipy checks every 2 seconds
and starts working as soon as you turn it on, with no relaunch.

If you revoke the permission while Flipy runs, it drops its event tap,
shows the badge again, and recovers when you re-grant.

Flipy does not ask for Input Monitoring.

## Code signing

macOS ties the Accessibility grant to the app's code signature.
`scripts/bundle.sh` signs with the identity named in `FLIPY_SIGN_IDENTITY`;
without it, the app is ad-hoc signed and the script prints a warning.

**Ad-hoc signing gets a new signature on every rebuild, so the grant stops
applying and you have to re-grant after each build.** To avoid that, create
a stable self-signed identity once:

1. Open **Keychain Access** > **Keychain Access** menu > **Certificate
   Assistant** > **Create a Certificate…**
2. Name: `Flipy Dev`. Identity Type: **Self Signed Root**. Certificate
   Type: **Code Signing**. Click **Create**.
3. Build with it:

   ```sh
   FLIPY_SIGN_IDENTITY="Flipy Dev" scripts/bundle.sh
   ```

You'll grant Accessibility once more after switching to the new identity,
and from then on it survives rebuilds.

## Debug mode

Run the binary from a terminal with `FLIPY_DEBUG=1`:

```sh
FLIPY_DEBUG=1 target/bundle/Flipy.app/Contents/MacOS/flipy
```

It logs the permission state at startup, the touch count whenever it
changes, and one line per scroll event:

```
[flipy]     3.214 touches 2
[flipy]     3.229 scroll cont=1 phase=1 momentum=0 -> Trackpad passed | in delta=(...) | out delta=(...)
[flipy]     5.871 scroll cont=0 phase=0 momentum=0 -> Mouse REVERSED | in delta=(-1, 0) ... | out delta=(1, 0) ...
```

`in` is what the device sent; `out` is what apps will see. On a reversed
event, every `out` value should be the negation of its `in` value.

When `FLIPY_DEBUG` is unset, nothing is logged and the arguments aren't
even formatted.

## How it tells a trackpad from a mouse

A trackpad scroll is preceded and accompanied by gesture events with two or
more touching fingers. A wheel mouse sends none, and the Magic Mouse scrolls
with one finger. So:

- A discrete (non-continuous) scroll event is always a **mouse**.
- When a scroll gesture starts, it's a **trackpad** if two or more fingers
  were touching within the last 150 ms, otherwise a **mouse**.
- That decision holds for the whole gesture, including the momentum after a
  flick, when your fingers are already off the trackpad.

Flipy reads touches from the same active event tap as the scroll events, so
it needs only Accessibility. The logic lives in [src/classify.rs](src/classify.rs)
and has unit tests.

To reverse an event, Flipy negates both axes of the line delta, the
fixed-point delta and the point (pixel) delta, because different apps read
different fields.

## Troubleshooting

**Scrolling isn't reversed after an update or rebuild.** The ad-hoc
signature changed.
Open System Settings > Privacy & Security > Accessibility, remove Flipy with
the **–** button, and relaunch it to be prompted again. Or reset the entry
from a terminal:

```sh
tccutil reset Accessibility io.github.amcocan.flipy
```

If you build Flipy yourself, use a stable signing identity (see [Code signing](#code-signing)) to stop
this from happening.

**Accessibility shows Flipy as on, but the "!" badge stays.** The entry
belongs to an older build. Remove it and grant it again as above.

**The trackpad gets reversed, or the mouse doesn't.** Run with
`FLIPY_DEBUG=1`, scroll with the device, and check the `touches` lines and
the classification on each `scroll` line. If the trackpad shows no
`touches` lines at all, gesture events aren't reaching Flipy. Either way,
please report it (see [Help wanted](#help-wanted-trackpad-and-magic-mouse-testing)).

**Launch at Login says it needs approval.** Turn Flipy on in System
Settings > General > Login Items; Flipy opens that pane for you. The
checkmark in Flipy's menu shows what macOS actually has registered.

**Launch at Login fails with an error.** It only works from the `.app`
bundle, not `cargo run`, and works best from `/Applications`.

**Another scroll tool is installed.** Scroll Reverser, Mos, LinearMouse or
BetterTouchTool scroll settings will fight with Flipy. Turn off their
scroll reversal.

## Artwork

All of Flipy's artwork comes from [assets/Flipy02.svg](assets/Flipy02.svg).
[scripts/make-art.swift](scripts/make-art.swift) renders it into the app
icon, a PNG copy of it, and the social card shown above. To regenerate them
after a change:

```sh
swift scripts/make-art.swift
```

It writes `packaging/AppIcon.icns`, `assets/icon.png` and
`assets/social-card.png`. GitHub doesn't use the repo's copy for link
previews: upload `assets/social-card.png` under **Settings > General > Social
preview**.

The menu-bar icon in [src/icon.rs](src/icon.rs) embeds the same SVG at
build time and draws its first path, the black one. That path may only use
absolute `M`, `L`, `C` and `Z` commands; `cargo test` checks this.

macOS caches app icons. If Login Items or the Accessibility list still
shows a generic icon after a rebuild, quit Flipy, move the app to
`/Applications` (or `touch` it), and open it again.

## Project layout

| File | Responsibility |
|---|---|
| `src/main.rs` | App setup, permission and settings housekeeping |
| `src/status_item.rs` | Icon, double-click detection, right-click menu |
| `src/icon.rs` | The penguin, drawn as a template image |
| `src/event_tap.rs` | Tap creation, status, field rewriting |
| `src/executable.rs` | Quits Flipy if its app is replaced while running |
| `src/classify.rs` | Pure classification and reversal logic, unit-tested |
| `src/settings.rs` | Natural scrolling setting, persisted on/off state |
| `src/login_item.rs` | `SMAppService` wrapper |
| `src/uninstall.rs` | Removes the permission, login item, settings and app |
| `src/permissions.rs` | Accessibility check, prompt, Settings link |
| `scripts/bundle.sh` | Builds and signs `Flipy.app` |
| `scripts/make-art.swift` | Renders the app icon and social card |
| `packaging/Info.plist` | Bundle metadata template |
| `packaging/AppIcon.icns` | App icon, generated |
| `assets/Flipy02.svg` | The penguin, source of all the artwork |
| `assets/icon.png`, `assets/social-card.png` | PNG app icon and social card, generated |
| `THIRD-PARTY-LICENSES.txt` | Licenses of the libraries built into Flipy |

## License

Flipy is free to use, and you can share unmodified copies free of charge.
You can't sell or monetize it without a written agreement with amcocan that
includes payment terms. The source is available to read, build and contribute
to, but this isn't an open-source license. See [LICENSE](LICENSE) for the
full terms.

Copyright © 2026 amcocan
