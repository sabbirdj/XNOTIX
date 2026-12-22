# XNOTIX: full build guide

How to build XNOTIX from nothing: an Apple-style notification widget for Windows, written in Rust, and the Android app that feeds it. This guide describes the **process** and every **detail** you need to end up with the same widget: sizes, colors, springs, texts, rules, the order to build things in, how to test each step and which mistakes to avoid.

It describes **XNOTIX 1.2.12**: the widget, its setup program, the phone app (version code 24), its add-on for Truecaller, and the widget for Linux (Part 10). It contains no source code. You write that yourself, step by step. The finished one is in this repository, if you want to compare.

### How to use it

1. Read Part 1, so you know what the result looks like and which decisions are fixed.
2. Set up the tools (Part 2).
3. Build the widget in the order of Part 3, then the phone app in the order of Part 5. Both follow Part 4, which says exactly what goes over the network.
4. After each step, check what's under **Done when** before going on.
5. Install (Part 6), then go through the checklists in Part 7.

Part 8 lists the mistakes that cost the most time. Read it before you start, not afterwards.

### Contents

1. What you are building
2. Tools and project setup
3. The widget, step by step
4. How the phone and the PC talk
5. The phone app, step by step
6. Installing and first start
7. Testing
8. Mistakes to avoid
9. What isn't built yet
10. The widget for Linux

---

# Part 1. What you are building

## 1.1 The two programs

| | Widget | Phone app |
|---|---|---|
| Runs on | Windows 11 (meant for 10 too, not tested there). One exe, about 1.7 MB. A setup program installs it, but it also runs from any folder. | Android 10 or newer (API 29+), built for API 36 |
| Language | Rust, with the Windows functions directly. No web view, no UI framework. | Kotlin, with plain Android views. No Gradle, no AndroidX, no Compose. |
| Does | Waits for the phone, shows cards and pop-ups, has the control center | Reads notifications, finds the PC, connects when there's something new |
| Memory | About 27 to 29 MB, 0% processor when nothing moves | |

They talk directly over the home network, encrypted with a pairing code. There is no account, and notifications never go over the internet. Both only contact a website to look for a newer version, once a day, and only if the user said yes to that.

## 1.2 Fixed decisions

These were chosen by the owner of the project. Keep them.

- **Android only, through our own app over Wi-Fi or cable.** No Bluetooth and no Phone Link, not even as a fallback.
- **The look and motion follow iOS 27**: glass cards, stacks that fan out, springs on everything, swipe to clear.
- **Native Rust.** The first version was C# with WPF and used 202 MB of memory. That's why it was rebuilt.
- **3 or more notifications become one stack.** A click opens it, grouped by app.
- **Swiping clears in both directions**, left and right, with the same distances.
- **The stack and the pop-ups have separate positions.** Nothing about the place or size of one changes the other.
- **The position can be locked**, so that dragging a card can't move the widget by accident.
- **No header bar.** Settings, clear all and "Show less" only show while the stack is open.
- **The phone sleeps until there's something new.** Android wakes the app for a notification, it connects, sends and sleeps again. No accessibility service, nothing that the phone lists as active in the background, and no notification that's always there.
- **Nothing goes to the internet without a yes.** Looking for updates is a question, not a default, and an update is never installed by itself.
- **It's meant to be shared with other people**, so nothing in it may depend on one PC or one phone.

## 1.3 Everything it does

**The widget**

- Shows every notification on the phone as a glass card on the desktop, newest first.
- One or two cards: they show separately. Three or more (adjustable): one stack.
- Click the stack: one smaller stack per app (or per conversation, or none), plus the buttons "Show less", × (clear all) and the gear.
- Click a smaller stack: its cards fan out under a heading with the app's name, "Show less" and ×.
- Click a single card: it shows its whole text. Click again: short again.
- Swipe a card left or right to clear it on the PC and the phone. A short swipe shows a "Clear" button instead, on the side the card moved away from.
- Swiping or clicking × on the closed stack never clears at once. It offers "Clear All", which has to be clicked.
- × on a heading and "clear all" ask once more: the × grows into "Clear" for 4 seconds.
- Drag any card up or down to move the whole widget. The place is remembered. Or choose one of nine places for it, like for the pop-ups. In the bottom row it opens upwards.
- **Lock position** keeps it there: dragging does nothing then, while clicks and swipes still work. It's off at first.
- Each message of a chat is its own card. Group chats show the group's name and the sender's photo with the app icon as a small badge.
- One-time codes get a "Copy 123456" button. Once it has copied, it says "Copied".
- Right-click a card: copy text, remind me later, no pop-ups from this app, settings for this app, control center, clear.
- Ongoing things such as music and downloads sit in their own "Ongoing" group and can't be cleared.
- A call that rings is above everything else, also above a closed stack, with the buttons "Decline" and "Silence". Once somebody answers, it moves to "Ongoing".
- When empty it says "You're all caught up", "Waiting for your phone", or what is wrong.
- An icon next to the clock: left-click shows the widget, right-click opens the menu. Its tooltip says whether the phone is connected.
- Keyboard and screen reader support everywhere.

**Pop-ups**

- New notifications slide in at the edge of the screen (top left by default) and leave after 6 seconds. Their place has nothing to do with the widget's.
- At most 3 at once. One pop-up per conversation, which always shows its newest message.
- They wait while somebody points at one. A pointer that only rests where one appears doesn't count. Swipe to either side to hide. Click to open the widget.
- Over full-screen apps and games too, unless that's switched off. A slide show is one of them, so the README says to turn on Do not disturb before presenting. None while Windows' own presentation mode is on, while the PC is locked, or while the widget is kept on top and shows anyway.
- A call stays until it stops ringing, and the other pop-ups come below it. Only its buttons do something, so it can't be lost with a click.
- The PC only declines and silences. Answering and talking happen on the phone.

**The control center** has 14 pages: Overview, Pop-up position, Stack position, Glass and look, Animation, Pop-ups, Sound, Calls, Quiet time, Apps, Rules, History, Widget and system, Updates. Every change works at once.

**The setup program** is one file with both programs inside. It installs the widget for the current user, updates it, and puts it into Windows' list of installed apps, where it can be removed again. It looks like the widget.

**The phone app** has one page: a big status sign, the setup steps with check marks, and the PC it's paired with. It also has a QR scanner.

**Updates**: both programs can look for a new version once a day, show what's new in it, and install it after a click. They only accept versions that are signed with the project's own key (3.24 and 5.11).

**The connection**

- Only exists while there's something to say. In between the phone sleeps, and the PC wakes it when something is cleared there.
- Comes back by itself after the phone loses Wi-Fi, after the PC sleeps or restarts, after Android stops the app, and when the router gives the PC another address.
- Notifications missed during a short gap still arrive, and still pop up if they're less than 10 minutes old.

## 1.4 How it looks

Closed stack, the normal state with 3 or more:

```
 ╭──────────────────────────────────────────╮
 │ (S)   Sam                         2m ago │   the newest card
 │  ▫    Are we still on for 7?             │
 │       8 more                             │
 ╰──────────────────────────────────────────╯
  ╰────────────────────────────────────────╯     two more edges
    ╰────────────────────────────────────╯       peek out below
```

Open:

```
 ╭ ⌃ Show less ╮                  ( × )  ( ⚙ )   40 high, 12 gap below

 ╭──────────────────────────────────────────╮
 │ (S)   Sam                         2m ago │   one stack per app
 │  ▫    Are we still on for 7?             │
 │       3 more                             │
 ╰──────────────────────────────────────────╯
  ╰────────────────────────────────────────╯
 ╭──────────────────────────────────────────╮
 │ [ ]   Your parcel arrives tomorrow 22m ago
 │       Your order has left our warehouse… │
 ╰──────────────────────────────────────────╯
 ╭ Ongoing ╮
 ╭──────────────────────────────────────────╮
 │ [♪]   Evening mix                 3m ago │
 ╰──────────────────────────────────────────╯
```

An app's stack that was clicked:

```
 ╭ WhatsApp ╮                   ╭ Show less ╮ (×)    28 high
 ╭ card ╮
 ╭ card ╮
```

**The logo** is an X made of two crossing glass cards on blue, with the orange dot of a new notification at its top right end. It stands for the name, the cards and the pop-ups at the same time. The same drawing is the icon of the widget, the setup program and the phone app. On a square of 512 × 512:

| Part | Shape and color |
|---|---|
| Square | Corners 116. Gradient from the top left to the bottom right: `#0B2A8C`, `#1670F2` in the middle, `#27C4F5` |
| Back card | 364 × 106, corners 42, its middle at (250, 262), turned by 45° so it goes from the top left to the bottom right. White, 66% solid at both ends and 30% between a third and two thirds of its length |
| Front card | The same size and middle, turned the other way. White to `#D6EAFF`, solid. Its upper end has a round bite, 80 in radius, around the dot |
| Dot | Radius 58, on the front card's line, 178 from the middle. Gradient from `#FFC46B` to `#FF6F4B` |

The bite leaves a gap of 22 around the dot, so it still reads as a dot when the icon is tiny. For 24 pixels and less there's a second drawing with thicker cards (392 × 124, corners 44), a larger dot (radius 72, bite 96) and a back card that's 82% and 50% solid.

The program icon has the sizes 16, 20, 24, 32, 40, 48, 64 and 256. Draw it once for each size instead of shrinking one picture, so the small ones stay sharp.

## 1.5 How it was made

This is the real history, and why each change happened:

1. **A connection test.** A small script on the PC and a first phone app that only sent text. It proved that Wi-Fi, firewall and encryption work on the real phone, before any time went into the design.
2. **A first widget in C# (WPF)** with the design, then pairing by QR code, because typing a 16-symbol code on a phone is tedious.
3. **Correct grouping, stacks, swiping and the spring motion.** The first grouping was wrong, because a chat's messages share one Android notification (see 3.10).
4. **Research** into what notification settings people expect, then the control center, and the **rebuild in Rust** because WPF used 202 MB.
5. **One stack for everything**, no header, the new phone app and the accessibility service, because the phone kept losing the connection while it slept.
6. **Locking the position** and **swiping in both directions**, after using it for a while.
7. **The setup program**, so that others can install it without help.
8. **Separate positions** for the stack and the pop-ups, because moving one always moved the other.
9. **A name and a logo of its own.** Until then it was called Phone Notify, which says what it does but is used by many things. A name that nobody else uses can be found, and it's needed for a signature (3.23).
10. **A phone that sleeps.** Until 1.2.11 the connection was open all the time, and an accessibility service kept the app alive for it. Now the app connects like a messaging app gets its messages: only when there's something new (5.5).

When building again, **skip the C# step** and go straight to Rust.

## 1.6 The order to build in now

| Step | You build | You can see afterwards |
|---|---|---|
| 1 | Tools, empty project, icon and manifest (Part 2, 3.1) | An exe with an icon that starts and ends |
| 2 | Springs, Windows helpers, drawing, glass (3.2 to 3.5) | A test window with one glass card |
| 3 | Settings, encryption, QR code (3.6 to 3.8) | Passing tests |
| 4 | Network, store, rules (3.9 to 3.11) | Passing tests, and messages from a pretend phone (7.1) in the store |
| 5 | Card, list, widget window (3.12 to 3.15) | Stacks, swiping, dragging, pairing card |
| 6 | Pop-ups, control center, the app around it (3.16 to 3.19) | The finished widget with a pretend phone |
| 7 | Phone app (Part 5) | The finished widget with a real phone |
| 8 | Setup program (3.21) | One file that installs, updates and removes everything |
| 9 | Updates (3.24 and 5.11), and a website that has them (4.6) | An older version that replaces itself with a newer one |
| 10 | The add-on for Truecaller (5.13) | The name of an unknown caller on the PC |
| 11 | Checklists (Part 7) | Something you can give to others |

Build the widget against a pretend phone first. It's much faster to test than a real one, and it can do things a real phone won't do on command, such as vanishing in the middle of a message.

## 1.7 What changed in each version

| Widget | Change |
|---|---|
| 1.2.12 | The phone connects only when there's something new, and sleeps in between (4.3, 5.5). The app has no accessibility service any more and one step less (5.6). Clearing something on the PC wakes the phone. Mistakes 44 and 45. |
| 1.2.11 | After an update from the control center on Windows, the phone connects again within seconds (3.24, mistake 43). The phone app only gets the new number. |
| 1.2.10 | A new user first sees how to get the phone app, with a QR code to the website, and then the code for pairing (3.15). The phone app says so when somebody scans the first one in it. |
| 1.2.9 | Removing XNOTIX asks whether to keep the settings, also on Linux, and a silent removal deletes them and never shows a question (3.21). The same exe also runs in a package for the Microsoft Store (3.25). The phone app only gets the new number. |
| 1.2.8 | Pop-ups show over full-screen apps unless that's switched off. After signing in, the widget is the way it was left. All pages of the control center show at once. Settings survive a damaged or locked file. The setup program loads DLLs only from Windows. A wrong port no longer stops the phone app. The mistakes behind it are 37 to 42 in the list. |
| 1.2.7 | The phone app can add an add-on to itself that shows on the PC the name Truecaller finds for an unknown caller (5.13). The widget only gets the new number. |
| 1.2.4 | Calls show while they ring, and can be declined or silenced (3.10, 3.11, 5.12). The control center has a page for them. |
| 1.1.0 | Both programs can look for new versions and install them (3.24, 5.11). The setup program asks whether that's wanted. |
| 1.0.0 | New name and logo: Phone Notify became XNOTIX. The setup program replaces the old one and keeps the settings (3.22). The phone app has the same version from now on. Its id is new, so it has to be installed, allowed and paired once more. |
| 0.9.0 | The stack and the pop-ups each have their own page for their place, distances and width. The stack can stand in nine places too, and grows upwards at the bottom. |
| 0.8.0 | The phone can get a name of your own. |
| 0.7.1 | The button for one-time codes says whether it worked, and waits its turn if another program is using the clipboard. With phone app 0.6, codes also arrive from Android 15 and newer. |
| 0.7.0 | Setup program. The widget can quit when another program asks, and can remove itself from the PC. |
| 0.6.1 | Swiping right clears too, not only left. New setting "Lock position". |
| 0.6.0 | One stack for 3 or more, no header, buttons only while it's open. The phone connects again by itself. |
| 0.5 | Rebuilt in Rust, with the control center. |

---

# Part 2. Tools and project setup

## 2.1 For the widget

1. Install Rust with `rustup` from https://rustup.rs. Version used: **1.100.1**. Any newer stable version should work.
2. Choose the host `x86_64-pc-windows-gnu` and the `minimal` profile. Visual Studio's `msvc` host doesn't work here, because the libraries from the next step don't exist for it.
3. Add the target the widget is built for, and the libraries that take the place of MinGW:

```powershell
rustup target add x86_64-pc-windows-gnullvm
```

```powershell
rustup component add rust-mingw --target x86_64-pc-windows-gnullvm
```

The first can be written into `rust-toolchain.toml`, so it happens by itself. The second can't, so the build script (3.21) checks for it and gets it.

4. In the project's `.cargo\config.toml`, set three things, so that a plain `cargo build` is right:

| Setting | Value |
|---|---|
| Default target | `x86_64-pc-windows-gnullvm` |
| Linker for that target | `rust-lld` |
| Extra flags for that target | `-Ctarget-feature=+crt-static`, `-Clink-self-contained=yes` and `-Clink-arg=-Xlink=/dependentloadflag:0x800` |

**What the last flag is for:** Windows looks for some of its libraries next to the program first. The setup program usually runs in Downloads, where a fake `dwmapi.dll` would run with it. With this flag they only come from Windows' own folder. It isn't enough alone, because parts of Windows load more of them later. So the first thing the setup program, the uninstaller and the firewall helper do is to call `SetDefaultDllDirectories` with the system folder. The widget itself doesn't, because keyboards and sounds of other makers may need their own folders. A test checks that the flag is in the finished program.

**Why this target:** it needs neither Visual Studio nor MinGW. Rust's own linker and its bundled libraries are enough. The plain `gnu` target fails, because one of its tools (`dlltool`) needs an assembler that isn't included.

## 2.2 For the phone app

1. Install Android Studio. Used: 2026.1.2, with its bundled Java 21 and Kotlin 2.3.10. You never open the project in it. Only its tools are used.
2. In its SDK Manager install **Android SDK Platform 36** and **Build-Tools 36.0.0**.
3. Get the QR reading library, ZXing core 3.5.0 (Apache License 2.0), and save it as `android\libs\zxing-core-3.5.0.jar`:
   - https://repo1.maven.org/maven2/com/google/zxing/core/3.5.0/core-3.5.0.jar
   - SHA-256: `9BE8C1E5D2D2A155DA6F64D3071128BB54D2C7725913079A3F7CA530BC9BAEDC`

## 2.3 The folders

```
project\
  README.md  LICENSE           for people who find the project
  PRIVACY.md                   what is sent and saved, see 3.23
  THIRD-PARTY-NOTICES.md       the libraries and their licenses
  .github\workflows\build.yml  builds and tests every change on GitHub, see 5.10
  .github\workflows\linux.yml  the same for Linux, see 10.6
  .gitignore  .gitattributes   keep keys, pairing codes and built files out of Git
  windows\                     the widget and the setup program
    .cargo\config.toml         see 2.1
    rust-toolchain.toml        the Rust version and the target, so rustup gets them by itself
    Cargo.toml  Cargo.lock     see 2.4
    build.rs                   see 3.1
    build.ps1                  see 3.21
    sign-update.ps1            see 3.24
    build-store.ps1            see 3.25
    AppxManifest.xml           see 3.25
    assets\app.ico             16, 20, 24, 32, 40, 48, 64 and 256 pixels
    assets\update-key.bin      the public half of the key that signs updates, see 3.24
    src\                       one file for each job, see the table in Part 3
  linux\                       the widget for Linux, see Part 10
  android\
    build.ps1                  builds the APK, see 5.9
    libs\zxing-core-3.5.0.jar  from 2.2
    app\src\main\              manifest, Kotlin and resources
    addons\truecaller\         the add-on for Truecaller: manifest, Kotlin and resources, see 5.13
  tools\demo-phone.js          the pretend phone, see 7.1
  docs\                        this guide, and the pictures for the README
  dist\                        made by the two build scripts: the APK, its add-ons and the setup program
```

**Keep these out of the project folder**, not only out of Git: your signing key, your own pairing code and real screenshots. If someone uploads the folder by hand, `.gitignore` doesn't help.

## 2.4 The widget's dependencies

Few on purpose. Everything else is a Windows function.

| Crate | Version | For |
|---|---|---|
| `windows` | 0.101 | All Windows functions |
| `windows-numerics` | 0.101 | Points and matrices for Direct2D |
| `accesskit`, `accesskit_windows` | 0.25, 0.35 | Screen readers |
| `serde` (with `derive`), `serde_json` | 1 | Settings and messages |
| `base64` | 0.22 | Messages and pictures |

The `windows` crate only contains what you ask for. These are the features it needs, all starting with `Win32_`, except `ApplicationModel` and `ApplicationModel_Activation` for 3.25:

| Area | Features |
|---|---|
| Drawing | `Graphics_Direct2D`, `Graphics_Direct2D_Common`, `Graphics_DirectWrite`, `Graphics_Dwm`, `Graphics_Dxgi_Common`, `Graphics_Gdi`, `Graphics_Imaging` |
| Windows and input | `UI_WindowsAndMessaging`, `UI_Controls`, `UI_HiDpi`, `UI_Input_KeyboardAndMouse`, `UI_Shell`, `UI_Shell_Common`, `UI_Accessibility` |
| Network | `Networking_WinHttp`, `Networking_WinSock`, `NetworkManagement_IpHelper`, `NetworkManagement_Ndis`, `NetworkManagement_WindowsFirewall` |
| Security | `Security`, `Security_Cryptography` |
| System | `Foundation`, `Globalization`, `Media_Audio`, `Storage_FileSystem`, `Storage_Packaging_Appx`, `System_Com`, `System_DataExchange`, `System_LibraryLoader`, `System_Memory`, `System_Ole`, `System_Registry`, `System_SystemInformation`, `System_Threading`, `System_Time`, `System_Variant` |

**Package**: name `xnotix`, version 1.2.4, edition 2024, not published. The program is called `XNOTIX`. A second one, `XNOTIX-Setup`, is only built with the feature `setup`, because the finished widget goes inside it (3.21).

**Release build**: `opt-level = 3`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`. Normal builds use `opt-level = 1`, because drawing without any optimization is too slow to judge the motion. Keep `Cargo.lock`, so the versions stay the same on every PC.

**One more feature**, called `snapshots`, only for tests: with it, the windows can write what they show to a file (see 7.1). **Never ship an exe built with it.**

---

# Part 3. The widget, step by step

Build the parts in this order. Each one only needs the ones before it. One file for each job keeps them small; the names are the ones used in the original.

| Step | File | Job |
|---|---|---|
| 3.1 | `build.rs` | Icon, version and manifest of the exe |
| 3.2 | `spring` | How everything moves |
| 3.3 | `win` | Small helpers around Windows |
| 3.4 | `gfx` | Drawing |
| 3.5 | `glass` | Colors and glass |
| 3.6 | `settings` | What it remembers |
| 3.7 | `crypto` | Encryption |
| 3.8 | `qr` | The QR code |
| 3.9 | `phone` | The connection |
| 3.10 | `store` | What's on the phone, sorted into threads |
| 3.11 | `policy` | Rules, quiet time, one-time codes |
| 3.12 | `card` | What's on a card |
| 3.13 | `list` | Placing, moving and swiping cards |
| 3.14 | `spot`, `stage` | What reacts, and what every window has |
| 3.15 | `panel` | The widget window |
| 3.16 | `popups` | The pop-ups window |
| 3.17 | `control` | The control center |
| 3.18 | `app` | Connects the parts |
| 3.19 | `main` | The start and the loop |
| 3.21 | `firewall`, `install`, `setup`, `setup_main` | The setup program, and removing the widget |
| 3.22 | `old_name` | Coming from the old name |
| 3.24 | `update` | Looking for new versions, and checking them |
| 3.25 | `package` | What's different in the version from the Microsoft Store |

**Units.** All sizes are in units: 1 unit is 1 pixel at 100% display scaling. Windows' scaling is applied at the very end, when drawing, so nothing else has to know about it.

**Colors** are written `0xAARRGGBB`. AA is how solid the color is, from 00 to FF.

## 3.1 The exe's icon, version and manifest

The build script writes the Windows resource file by itself, byte for byte, so no resource compiler is needed. It then passes that file to the linker. It does this once for the widget and once for the setup program (3.21), which only differ in their names. It contains:

| Resource | Content |
|---|---|
| Icons (type 3) and icon group (type 14, number 1) | Every size in `app.ico` |
| Version (type 16, number 1) | The version from `Cargo.toml`. File description and product name "XNOTIX", internal name "XNOTIX", original filename "XNOTIX.exe", company "The XNOTIX contributors", and the copyright line of the license. Language 0409, code page 04B0. |
| Manifest (type 24, number 1) | See below |

The file starts with one empty resource of 32 bytes. Every resource is padded to a multiple of 4 bytes. The text parts of the version are padded the same way, and their lengths include the parts inside them.

The manifest says three things:

- It wants version 6 of Windows' Common Controls, for modern-looking controls.
- It supports Windows 10 and 11.
- It needs no administrator rights (`asInvoker`).

Scaling is **not** in the manifest. The program asks for it when it starts (3.19).

**Done when** the exe shows its icon and "XNOTIX" in its properties.

## 3.2 Springs: how everything moves

Every moving number is a spring with a value, a target and a speed. Changing the target halfway keeps the speed, so nothing ever jumps or restarts. This is what makes it feel like an iPhone, so get it right before anything else.

```
damping   = 1 - 0.6 × bounce        (1 for "calm" springs, which never overshoot)
stiffness = (2π / response)²
friction  = 4π × damping / response
each step: speed += (stiffness × (target - value) - friction × speed) × time
           value += speed × time
```

- Steps are never longer than 1/240 second. A longer frame is split into several steps.
- `response` is roughly how many seconds the movement takes. Normal: **0.42**.
- It has arrived when the distance is below the precision and the speed below 20 times that. The precision is 0.1, or 0.002 for "fine" springs, whose values are between 0 and 1. Then it's put exactly on the target.
- The user's `speed` (default 1.0) multiplies time. `bounce` (default 0.35) gives a damping of 0.79.
- If Windows' animation effects are off, every spring jumps to its target.

| Spring | Response | Kind |
|---|---|---|
| Card position, height, sideways, shift | 0.42 | bouncy |
| Card scale | 0.42 | bouncy, fine |
| Card opacity | 0.42 (0.30 when leaving, 0.40 when swiped away) | calm, fine |
| Card content (text of cards inside a stack) | 0.28 | calm, fine |
| List height | 0.42 | calm |
| Widget scrolling | 0.30 | calm |
| Buttons above an open stack | 0.40 | bouncy, fine |
| × growing into "Clear" | 0.35 | bouncy, fine |
| "You're all caught up" card | 0.50 | calm, fine |
| Control center scrolling | 0.25 | calm, always speed 1 |
| Switches in the control center | 0.30 | bounce 0.2, always speed 1 |

**Done when** a spring from 0 to 100 always arrives within 10 seconds, stays below 100.1 without bounce, goes above 115 with full bounce, takes less than half the time at speed 2.5, and no time at all with animations off.

## 3.3 Small helpers around Windows

| Helper | How |
|---|---|
| Light or dark | Registry value `AppsUseLightTheme` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`. 1 is light. |
| Dark menus | Windows has no public function. The unnamed functions 135 and 136 in `uxtheme.dll` do it: call 135 with 2 for dark or 3 for light, then 136. |
| Animations, high contrast | `SystemParametersInfo` |
| Is the user busy | `SHQueryUserNotificationState` tells full screen, presentation and away. "Presentation" is only a mode of Windows that people switch on themselves. A normal slide show is "full screen". |
| Screens | All of them, the main one first, then from left to right and top to bottom. Keep the full area, the area without the taskbar, and the scaling of each. |
| Times on cards | `now` (under a minute, or in the future), `5m ago` (under an hour), `2h ago` (same day), `Yesterday, 18:30`, then `3 Dec`. Clock times follow the user's Windows format, without seconds. |
| Sounds | The `.wav` files in `C:\Windows\Media` below 700,000 bytes, without those starting with "Alarm" or "Ring". Those with "Notify" in the name come first, the rest by name. Playing doesn't wait for the end. |
| Clipboard | Plain text. Only one program at a time can open it, so try up to 10 times with pauses of 25 ms, and tell the caller whether it worked. |
| Menus | Windows' own pop-up menu. Bring the owner window to the front first, otherwise a click elsewhere doesn't close it. Double every `&`, so app names show correctly. |
| Icon | Read from the built-in icon file: the smallest size that's big enough |

**Done when** the times read as above and the first sound has "Notify" in its name.

## 3.4 Drawing

**Use Direct2D in software mode**, drawing into a normal Windows bitmap. The graphics card would be faster, but its driver alone takes more memory than this whole program. Software is fast enough: a frame takes about 2 ms.

Build three things:

1. **A surface**: a 32-bit bitmap the size of the window, with a Direct2D target of the software type that draws into it. Put it on the screen with `UpdateLayeredWindow`, so every pixel has its own transparency and clicks pass through where it's empty. The bitmap exists only while the window is visible. That saves most of the memory.
2. **A canvas** with: filled and outlined rounded rectangles, circles, gradients, shadows, text, icons, pictures, and cutting off at a rectangle.
3. **Stamps**: something drawn once into its own bitmap and then copied every frame. The content of a card and the frame of a glass pane are stamps. This is what makes the animation cheap. Make them whole pixels in size. Copy them exactly when they're at full size on whole pixels, and smoothly otherwise.

**Text**

- DirectWrite with gray smoothing. The start of a text is moved to whole pixels, which makes it sharper.
- Font: **Segoe UI Variable Text**, or Segoe UI if it's missing. Icons: **Segoe Fluent Icons**, or Segoe MDL2 Assets.
- Bold always means semi-bold (600).
- Text with several lines has a line height of `size × 1.36`, rounded, with the baseline at 78% of it. Single lines use the font's own height.
- Text that doesn't fit ends in "…".
- Color emoji are an option for each text (`D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT`), so the setting can turn them off.

**Pictures** from the phone are decoded with Windows' own image functions to 96 pixels wide. For showing them smaller, average the pixels yourself. That looks better than what Direct2D does at small sizes.

**Shadow**: 6 rings around the card. Ring *n* reaches `n × 1.5` further out and is moved down by the same amount, at most 3. Leave out the inside, so the glass stays clean. Each ring has the shadow color from 3.5, so they add up towards the card.

**Gradual fading at the top and bottom of a list**: multiply the pixels of those rows after drawing. It's simpler and faster than a mask.

**Outlines** lie completely inside the edge: draw them half their width further in.

## 3.5 Colors and glass

The glass is **not** a live blur of the screen. It shows a small blurred copy of the desktop wallpaper, which stays still while a card moves, as if you look through it. That works on every PC, uses no processor time and never looks at what's on the screen.

**Colors**

| | Dark | Light |
|---|---|---|
| Solid card | `0xFF2C2C2E` | `0xFFF7F7FA` |
| Added while the pointer is on it | `0x12FFFFFF` | `0x4DFFFFFF` |
| Shadow, per ring | `0x0B000000` | `0x08000000` |
| Sheen, top to middle | `0x12FFFFFF` to `0x00FFFFFF` | `0x66FFFFFF` to `0x1AFFFFFF` |
| Rim, at 0, 35, 70 and 100% | `0x8CFFFFFF` `0x1FFFFFFF` `0x1AFFFFFF` `0x66FFFFFF` | `0xFFFFFFFF` `0x59FFFFFF` `0x33FFFFFF` `0xD9FFFFFF` |
| Control, and with the pointer on it | `0x24FFFFFF`, `0x38FFFFFF` | `0x1F000000`, `0x2E000000` |
| Text | `0xFFFFFFFF` | `0xFF111113` |
| Secondary text | `0xFFDADAE0` | `0xFF48484E` |
| Accent | `0xFF4DA3FF` | `0xFF0057B8` |
| Good | `0xFF30D158` | `0xFF1B7A33` |
| Attention | `0xFFFF9F0A` | `0xFFA34700` |
| Control center page | `0xFF1C1C1E` | `0xFFF2F2F7` |
| Control center group | `0xFF2C2C2E` | `0xFFFFFFFF` |
| Line | `0x1FFFFFFF` | `0x1A000000` |

**Making the glass picture**

1. If the registry value `WallPaper` under `HKCU\Control Panel\Desktop` isn't empty, read Windows' own copy of the wallpaper, `%APPDATA%\Microsoft\Windows\Themes\TranscodedWallpaper`, scaled to 320 pixels wide. Only read it again when the file has changed. Without a wallpaper, use the desktop's background color.
2. Cut it to the shape of the main screen, keeping the middle, like Windows does.
3. Blur it: three passes of averaging, each sideways and then downwards. Repeat the pixels at the edges. The radius is the blur setting × 16 pixels (Clear glass: × 6). At the default 50% that's 8.
4. Narrow the brightness, so text is readable on any wallpaper. The brightness of a pixel is `own = 0.299 red + 0.587 green + 0.114 blue`. Then each channel becomes `darkest + range × own + color × (channel - own)`.

| | darkest | range | color |
|---|---|---|---|
| Light, frosted or tinted | 208 | 0.16 | 0.30 |
| Dark, frosted or tinted | 36 | 0.19 | 0.40 |
| Light, clear | 192 | 0.24 | 0.45 |
| Dark, clear | 18 | 0.27 | 0.48 |

5. **Tinted** glass replaces the last part of that sum. Take the tint's own difference from its brightness, times 0.45 (light) or 0.55 (dark). Then mix: the wallpaper's part × (1 - strength) + the tint's part × strength × 1.6. The tint is as bright as the glass this way, so it only changes the color.
6. **A last check** moves the few pixels that would still be too dark or too bright. Work out the luminance with a gamma of 2.2 and the weights 0.2126, 0.7152, 0.0722. In light mode, mix in 8% white again and again until it's at least 0.50. In dark mode, darken it to at most 0.105.

**Drawing a pane**, from back to front:

1. The part of the glass picture that's behind it, as if the picture covered the whole screen the window is on. With "how solid" below 100%, it's drawn that much see-through.
2. The hover color, if the pointer is on it.
3. The frame: shadow, sheen from the top to the middle, and a 1-unit rim that runs diagonally from top left to bottom right.

The frame reaches 13 units beyond the card for the shadow. Keep frames by size and radius, and empty the collection when there are more than 24, because cards that change their height need a new one on every frame.

**Solid** glass, and Windows' high-contrast mode, use the solid color without sheen, always fully solid.

**Done when** a test finds a contrast of 4.5 to 1 or more between the secondary text and the glass, for light and dark, for every glass style, several tints at 5% and 80%, and black, white, red, green, blue, yellow, cyan and gray wallpapers. Don't judge this by eye.

## 3.6 What it remembers

Saved as `%APPDATA%\XNOTIX\settings.json`, readable, with names written `LikeThis`.

- Write a second file (`settings.part`) first, wait until it's really on the disk (`sync_all`), and then swap them. So a power cut can't leave half a file.
- A missing value means its default. A wrong value costs only itself: keep all others, and keep the damaged file as `settings.damaged`. Removing the widget with its settings deletes that one too.
- A file that can't be opened isn't a first run. Virus scanners hold on to files for a moment, so try for 3 seconds. If it still doesn't work, start with the defaults and save nothing until the next start. Otherwise the pairing is gone.
- Limit every number to its range when reading, because anyone can edit the file. The sound may only be a file name, never a path.
- Save 600 ms after the last change, not on every step of a slider.

| Setting | Saved as | Default | Range or choices |
|---|---|---|---|
| **Widget** | | | |
| Width of the stack | `Width` | 356 | 300 to 520 |
| One stack from | `StackFrom` | 3 | 2 to 10, 0 = never |
| Stacks inside | `GroupBy` | `App` | By app, By conversation (`Conversation`), Off |
| Show ongoing ones | `ShowOngoing` | on | |
| Lines of text | `TextLines` | 4 | 1 to 12 |
| Keep on top | `KeepOnTop` | off | |
| Place | `PanelPlace` | `TopRight` | The same nine as for pop-ups, or where it was dragged (`Free`) |
| Distance from the side, and from the top or bottom | `PanelEdgeX`, `PanelEdgeY` | 12 | 0 to 400 |
| Place it was dragged to | `Left`, `Top` | none | In units of the main screen |
| Lock position | `LockPosition` | off | |
| Key to show or hide | `Hotkey` | `Off` | Ctrl + Alt + N (`CtrlAltN`), Ctrl + Shift + N (`CtrlShiftN`), Alt + N (`AltN`), Ctrl + Alt + Space (`CtrlAltSpace`) |
| **Pop-ups** | | | |
| Show pop-ups | `Popups` | on | |
| Place | `Place` | `TopLeft` | `TopLeft`, `Top`, `TopRight`, `Left`, `Middle`, `Right`, `BottomLeft`, `Bottom`, `BottomRight` |
| Screen | `Screen` | `Main` | Main screen, Where the pointer is (`Pointer`), Second screen (`Second`), Third screen (`Third`) |
| Distance from the side | `EdgeX` | 20 | 0 to 400 |
| Distance from the top or bottom | `EdgeY` | 12 | 0 to 400 |
| Width of the pop-ups | `PopupWidth` | 356 | 300 to 520 |
| Stay for | `Seconds` | 6 | 0 to 60, 0 = until closed |
| Most at the same time | `Most` | 3 | 1 to 6 |
| Newest first | `NewestFirst` | on | |
| Wait while I point at one | `PauseOnHover` | on | |
| Over full-screen apps | `InFullScreen` | on | Up to 1.2.7 it was `OverFullScreen`, and off |
| Show | `Preview` | `Full` | Everything, Only who it's from (`Sender`), Only the app (`App`) |
| Click | `Click` | `Widget` | Open the widget, Show the whole text (`Expand`), Hide the pop-up (`Hide`) |
| Swipe away | `Swipe` | `Hide` | Hide the pop-up, Clear on the phone too (`Clear`) |
| Button to copy codes | `CopyCodes` | on | |
| **Calls** | | | |
| Show calls while they ring | `Calls` | on | |
| Ring on this PC too, and the ringtone | `Ring`, `RingFile` | off, `Ring05.wav` | |
| Show calls in quiet time too | `QuietCalls` | off | |
| **Animation** | | | |
| Style | `Animation` | `Slide` | Slide, Pop, Drop, Fade, Off |
| Come from | `From` | `Auto` | Nearest edge, Left, Right, Top, Bottom |
| Speed, bounce | `Speed`, `Bounce` | 1.0, 0.35 | 0.4 to 2.5, 0 to 1 |
| **Look** | | | |
| Light or dark | `Theme` | `Auto` | Same as Windows, Light, Dark |
| Glass | `Glass` | `Frosted` | Frosted, Clear, Tinted, Solid |
| Blur | `Blur` | 50 | 0 to 100 |
| How solid | `Opacity` | 100 | 35 to 100 |
| Tint, strength | `Tint`, `TintStrength` | `0A84FF`, 35 | 10 colors (3.17), saved as one number. 5 to 80 |
| Round corners | `Radius` | 22 | 4 to 34 |
| Text size | `TextSize` | 100 | 85 to 150 |
| Shadow, app icons and photos, color emoji | `Shadow`, `Pictures`, `ColorEmoji` | on | |
| **Sound** | | | |
| Play a sound | `Sound` | off | |
| Which | `SoundFile` | `Windows Notify Messaging.wav` | |
| Wait before the next | `SoundPause` | 5 | 0 to 120 seconds |
| **Quiet time** | | | |
| Do not disturb, quiet hours | `DoNotDisturb`, `QuietHours` | off | |
| From, to | `QuietFrom`, `QuietTo` | 23:00, 07:00 | Minutes after midnight, steps of 30 |
| Days | `QuietDays` | all | One bit for each day, bit 0 is Sunday |
| People and words that come through | `AllowedPeople`, `AllowedWords` | empty | Separated by commas |
| Tell how many were missed | `QuietSummary` | on | |
| **Other** | | | |
| Remember what arrived | `History` | on | Only the switch. The history itself is never saved. |
| Apps | `Apps` | empty | By the app's id: `Name`, `Popups` (on), `Sound` (on), `HideText`, `Important`, `Hidden` (all off) |
| Rules | `Rules` | empty | A list of `App`, `Words` and `Action`: `Quiet`, `Hide`, `Clear`, `Always`, `Sound` |
| Phone | `Phone` | empty | What the phone that connected last calls itself, such as "Google Pixel 9" |
| Names for phones | `PhoneNames` | empty | By what each phone calls itself: the user's name for it, up to 40 letters |
| **Updates** | | | |
| Look for updates once a day | `CheckUpdates` | none | On, off, or none: nobody has been asked yet, which counts as off |
| Last looked, last told | `UpdateChecked`, `UpdateTold` | none | When the website last answered, and the version that a pop-up has told about |
| Pairing | `ProtectedCode`, `HasPaired`, `PhoneAddress` | none | The encrypted code, whether a phone has ever connected, and where it was last time |

**The pairing code** has 16 symbols from `23456789ABCDEFGHJKLMNPQRSTUVWXYZ` (no 0, O, 1 or I). 32 symbols divide 256 evenly, so a random byte modulo 32 gives every symbol the same chance. That's 80 bits. It's saved encrypted with Windows' `CryptProtectData`, so only this Windows user can read it. Never write it to a log. It's made on the first start, or taken from the file given with `--import-code` if that has a proper code.

**Start with Windows**: the value `XNOTIX` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, with the exe's path in quotes followed by `--startup`. Up to 1.2.7 it was `--hidden`, so the widget never showed after signing in, and people thought it was broken. Save whether the widget shows (`WidgetHidden`) whenever that changes.

**The phone's name** is the user's own name for it, or else what the phone calls itself. Names belong to a phone, not to the pairing, so a second phone doesn't get the name of the first, and the first still has its name when it comes back. Spaces at both ends are left out. An empty name, or the phone's own, removes the saved one. The name stays on this PC: the phone isn't told.

**Settings from the old name** are copied once (3.22).

**Files from before 0.9** have no `PopupWidth`, because one width was for both. Take the widget's width then, so nothing looks different after the update. `Free` without a saved place means it was never dragged: that's the top right corner.

**Resetting** keeps the pairing, the names for phones, the widget's place with its distances, the list of known apps, and the answer about updates.

## 3.7 Encryption

Only what Windows has built in: `BCryptGenRandom`, SHA-256, AES-256-GCM, and `CryptProtectData`.

- Sealing returns nonce (12 new random bytes) + encrypted text + tag (16 bytes).
- Every sealed text is tied to a label that isn't sent. Opening fails if a single bit, the key or the label is different.
- Without secure random numbers nothing here is safe, so the program stops if Windows can't deliver them.

**Done when** the SHA-256 of `abc` starts with `ba7816bf`, sealed data opens again, and it doesn't open after changing one bit, the key or the label, or when it's only 5 bytes long.

## 3.8 The QR code

The widget makes the code itself, because it only needs a small part of the standard (ISO 18004):

- Byte mode, medium error correction, versions 1 to 6, up to 106 characters. The pairing link has about 57, which gives version 4 with 33 × 33 squares.
- Version *v* has `17 + 4v` squares on each side. Its bytes are split like this:

| Version | Blocks | Data bytes per block | Check bytes per block |
|---|---|---|---|
| 1 | 1 | 16 | 10 |
| 2 | 1 | 28 | 16 |
| 3 | 1 | 44 | 26 |
| 4 | 2 | 32 | 18 |
| 5 | 2 | 43 | 24 |
| 6 | 4 | 27 | 16 |

- Data: 4 bits for byte mode (`0100`), 8 bits for the length, the text, 4 zero bits, then `EC` and `11` in turn until it's full.
- Check bytes: Reed-Solomon in the number field with polynomial `0x11D`. Then the blocks are interleaved.
- The 15 format bits use the polynomial `0x537` and are mixed with `0x5412`.
- Draw all 8 masks and take the one with the lowest penalty: long runs, 2 × 2 blocks, look-alike corners, and more or less than half dark.

**Done when** a phone reads it quickly from the screen, 106 characters work and 107 don't. Better still: compare your codes square by square with those of another program. The original was compared for thousands of codes.

If you would rather use a finished crate for this, the result looks the same. Keep the size and the white border from 3.15.

## 3.9 Waiting for the phone

Part 4 says what goes over the network. How this side is built:

- One thread accepts connections, one thread for each connection reads, one writes, one answers searches. Their stacks are 256 KB instead of 2 MB.
- Port **45871**, taken exclusively (`SO_EXCLUSIVEADDRUSE`), so no other program can slip in. If it's taken, report that once and try again every 3 seconds. For searches, the same port for UDP: try again every second without saying so, because after an update the setup program can still have it for a moment.
- At most 8 connections at once. 10 seconds for the greeting, no limit after it. Lines up to 512 KB, which is enough for an icon but not enough to fill the memory.
- The newest connection wins. The phone opens a new one when it thinks the old one is dead.
- TCP keep-alive: first check after 120 seconds of silence, then every 30 seconds, 12 times. Patient on purpose, because a sleeping phone's Wi-Fi can take minutes to answer.
- Send small messages at once (`TCP_NODELAY`).
- A new pairing code closes the current connection at once.
- **A phone that rests** (4.3) isn't gone. Note that it said `rest`, then answer. What the PC wants to say from then on is kept, at most 200 messages, and goes out when the phone is back with everything it had. If the phone starts over with a full `sync`, drop them: 3.10 says again what was cleared. With more than 200, drop them too and forget the `state`, so that the phone starts over.
- Its own address is the one of the first network adapter that's up and has a router.
- Events reach the main thread through a channel plus a window message.

It has six states: waiting, connected, resting, wrong code, old app, port in use. "Wrong code" and "old app" are only reported when no phone is connected or resting, so a stranger on the network can't change what the widget says.

**Done when** these work in a test: the connection stays open while the phone is silent for longer than the greeting may take, a ping is answered, a phone that rests gets what was kept for it exactly once and only if it kept its state, one that just disappears isn't taken for resting, a caller that says nothing or has the wrong code is hung up on, a search gets the right answer, and nonsense gets none.

## 3.10 What's on the phone

The heart of the grouping. It turns messages from the phone into cards and threads.

- **A chat's messages share one Android notification.** Each message becomes its own card. Its key is the notification's key plus the time and the text, so it stays the same when the phone sends the chat again. If someone writes "ok" twice in the same second, the second key gets a `+`.
- **A chat card** has the sender as title, the message as text, and the group's name below the title, unless that's the same as the sender.
- **A thread** is one app, or one conversation, or one card, depending on "Stacks inside". Threads are sorted by their newest card, and cards inside newest first.
- **Ongoing** notifications are in a list of their own.
- **Calls that ring** are in another list of their own. They don't count as cards of the stack, and can't be cleared. A call without a text says "Incoming call".
- **A call has three moments**, and each one is reported by itself: it begins to ring, something about it changes (such as the caller's name, or that it's silenced now), and it stops. It also stops when its notification goes, or turns into one for a call that was answered. Then it doesn't pop up again.
- **A call rings on after a break**: if the phone connects in the middle of it, it shows. If the connection breaks while it rings, it goes at once, because nobody could say when it stops.
- **Cards without a title and text** never show.
- **Summaries**: Android puts a summary above bundled notifications ("3 new messages"). It repeats what they say, so it's hidden. If it comes alone, wait **700 ms** for the others, and only then show it. Clearing the last notification also clears its summary on the phone.
- **What pops up**: only something new. An update pops up only if its text changed, it isn't a chat and the app didn't ask for silence. Never for things that were already on the phone when it connected, for ongoing ones, or for ones that were silent on the phone.
- **Clearing one message of a chat** hides only that card. The phone is told when the last one is gone, because Android can only clear the whole chat.
- **Chat apps repeat old messages** with every new one, also after clearing. So remember the cleared keys, and the time up to which a chat was read.
- **If the phone missed a "clear"** it sends the notification again, with the same time. Then don't show it, but say "clear" again. With a newer time it's a new one, and shows.
- **After reconnecting** the phone says what it still has. Everything else goes.
- **"Family (3 messages)" becomes "Family"**, because the stack already shows how many there are. Only if the brackets at the end have a number of 1 to 4 digits, then a space and a word, and the number is at least 2 and at least as high as the messages that are there. So "Trip (2026)" and "Class (2 groups)" stay. This also works for digits in other scripts, such as `পরিবার (৩ টি বার্তা)`.
- **Snoozed** cards disappear here and stay on the phone. They come back with one pop-up for each conversation.
- **Open stacks** are remembered by thread. One that has shrunk to a single card closes, so it doesn't spring open later.

**Done when** each of these rules has a test of its own. Write them before the code. Most bugs in this project were here.

## 3.11 Rules, quiet time and codes

Decides for every notification: show it, pop it up, play a sound, clear it.

1. Hidden app, hidden by a rule, or ongoing while those are turned off: not in the widget at all.
2. A rule "Clear on the phone" clears it, if it can be cleared. Not while the Rules page is open, because half a typed word could match anything.
3. Quiet if "do not disturb" is on or it's within quiet hours. After midnight, quiet hours still belong to the day before. The same time for "from" and "to" means no quiet hours.
4. Comes through quiet time: a rule "Pop up, even in quiet time", an app marked Important, an allowed person in the title, an allowed word in the title or text.
5. Pops up if pop-ups are on, the app's pop-ups are on, it isn't held back and no rule says "No pop-up". The rule "Pop up, even in quiet time" wins over all of these.
6. Sound only with a pop-up, and only if sounds are on for everything and for this app. Unless a rule says "Play the sound", which works without a pop-up. Never in quiet time, if it doesn't come through.

**Calls that ring** are decided separately, because they have their own settings: shown if calls are on, the app isn't hidden and pop-ups are on for everything and for the app. "Show ongoing ones" doesn't matter. In quiet time only with the setting for it, or if the app, a rule or the caller's name lets it through. The ringtone only plays with the pop-up. What quiet time holds back isn't counted, because the missed call is. When the text is hidden, a call still says that it's one: "Incoming call", and with "Only the app" not who it is.

- Words are compared without looking at upper and lower case, anywhere in the title, group name or text.
- A rule without an app and without words does nothing, because it's still being written.

**Hiding the text in pop-ups**

| Setting | Title | Text |
|---|---|---|
| Everything | As it is | As it is |
| Only who it's from, or "Hide the text" for this app | As it is | New notification |
| Only the app | The app's name | New notification |

With hidden text, neither the code button nor the photo shows.

**One-time codes**: the text must have a word starting with one of these: code, otp, passcode, one-time, verification, verify, pin, কোড, ওটিপি, código, कोड, رمز. Then the first group of 4 to 8 digits that stands alone counts. `123 456` and `123-456` count as one.

It doesn't stand alone directly after a letter or digit (except G, for "G-482913" without its dash) or one of `$ € £ ৳ + / : . , #`, directly before a letter, digit or one of `/ : %`, or before a point or comma with another digit after it. So amounts, phone numbers, times, dates and words such as SAVE2024 don't count.

| Text | Code |
|---|---|
| Your verification code is 123456. | 123456 |
| G-482913 is your Google verification code | 482913 |
| WhatsApp code: 123-456 | 123456 |
| আপনার কোড 4821 | 4821 |
| OTP 9921 for $1500.00 | 9921 |
| Meet at 1930, opinions welcome | none |
| Use code SAVE2024 before 12/05/2026 | none |
| Call +8801712345678 to verify | none |
| Pay $1500 to verify | none |

**Done when** all rows of this table, quiet hours over midnight and each rule have a test.

## 3.12 What's on a card

| | Value |
|---|---|
| Inside margins: left, top, right, bottom | 14, 13, 16, 14 |
| Picture | 40 × 40, centered up and down |
| Space between picture and text | 12, so text starts at 66 (18 without pictures) |
| Title | 14 bold, one line |
| Time | 12, secondary color, right, 10 from the title, in the middle of the title's height |
| Group chat's name | 14 bold, under the title |
| Text | 14, line height 19, up to 4 lines |
| "2 more" | 12, secondary color, 2 below |
| Copy button | "Copy 123456", 13 bold, 7 below, text plus 28 wide and 10 high, fully round, in the control color. After a click it says "Copied" for 1.3 s, or "Try again" for 2.5 s. It keeps its width, so nothing moves. |
| Buttons of a call | 9 below, next to each other with 8 between, together as wide as the text. 14 higher than their text, 13 bold, fully round. Decline is `0xFFD70015` with white text and the icon `E778`, Silence has the control color and the icon `E74F`. The icons have size 13, in 21 of space. |
| Buttons of a call, after a click | "Declining…" and "Silencing…" until the phone has done it, then "Silenced". These can't be pressed, and have the control color and secondary text. If the phone hasn't declined after 4 s, "Try again". Without a way to decline, only Silence shows, as wide as both. |

- App icon: corners 10. Photo: a circle, with the app icon as an 18 × 18 badge, corners 5. The badge reaches 3 beyond the photo on the right and 2 below.
- No icon yet: the app's first letter, 18 bold, on a square with corners 10 in the control color.
- The card is as high as its texts or its picture plus the margins, whichever is more. So the least is 67. The texts are centered in it as one block.
- A card without a title uses the app's name instead.
- The text size setting multiplies all text sizes here except the letter. The picture stays the same.
- For screen readers it's read as app, title, group, text, time and "2 more", with commas. The title is left out if it's the app's name.

## 3.13 Placing, moving and swiping cards

Both the widget and the pop-ups use this list. Each card and heading keeps its springs for as long as it exists: sideways, up and down, shift (extra way while coming or going), height, scale, opacity and content.

| | Value |
|---|---|
| Space above the first card, and below the last | 6 |
| Between cards | 10, and 5 more after a group with a heading |
| Cards in a closed stack | 3 visible, each 9 lower and 6% smaller, opacity 1, 0.92, 0.7 |
| Headings | 28 high, corners 14, text 13 bold |
| × on a card | 22 × 22, at the top left corner, 6 outside, corners 11, icon `E711` in size 8. Shows with the pointer on the card, not on ongoing ones. |
| Pressed | 97% size |

- A stack grows from its bottom edge, so the edges peek out evenly. Pop-ups grow and shrink from their middle.
- Only the top card of a closed stack shows its content. The two below are empty panes. Cards deeper down don't exist until the stack opens.
- What's leaving is drawn below everything else.

**A thread's heading** has, from left to right:

| Part | Size |
|---|---|
| The app's name | As wide as the text plus 28, at most up to 8 before the next part |
| "Show less" | 84 wide |
| × | 28 wide, 8 further, icon size 9. Asked once, it grows to 68. From a width of 52 on, it says "Clear" instead. |

A heading without a thread, such as "Ongoing", only has the name.

**Motion**

- A new card starts 26 above its place (not above the list), at 90% size and invisible.
- A leaving card shrinks to 86% and fades.
- **When a stack opens, the cards come out of it**: they start where the stack's last visible card was (18 lower, at 88% size) with its height, invisible, and fan out. This is the effect that makes it feel right.
- When the widget opens, all cards rise: from 24 lower plus 12% of their own position (at most 80), at 94% size and invisible.
- The list grows at once but shrinks with the cards, so nothing is cut off.
- A card that comes back while it's leaving turns around on the spot.

**Swiping**

- Starts after 6 units sideways, if it's more sideways than up or down.
- The card follows the pointer, to the left and to the right. Cards that can't be cleared only give way a little: `46 × (1 - 1 / (0.012 × distance + 1))`, so never more than 46.
- On release, look where it would glide to: position + speed × 0.18 seconds. The speed is measured over the last 0.1 second.
- Further than 55% of the width to either side: cleared. It flies on to 60 beyond its own width and fades. Further than 44: it stays open at 88, with a "Clear" button in the gap. Otherwise it goes back.
- The button is on the side the card moved away from: right after a swipe left, left after a swipe right. It's glass like the card, as wide as the gap minus 10, so 78 at rest. It shows from 4 wide on and fades in over the first 50. Its text is 13 bold: "Clear", or "Clear All" for a stack.
- Dragging an open card across to the other side moves the button there too.
- After a press on "Clear", the card leaves on the side it was already moved to. × on the closed stack always opens it to the left.
- **The closed stack with everything** never clears this way, and not with × either. Both only open the "Clear All" button.
- A closed stack moves as a whole. Swiping it away, or × on its top card, clears all its cards.
- Pressing anywhere else while a card is open only closes it. That press does nothing else.
- Two fingers on a touchpad do the same. The swipe ends after 120 ms without movement.
- If a new card arrives, a swipe is cancelled, so it can't clear something nobody has seen.
- If the card is still there after clearing, it goes back to its place.

**How pop-ups come and go**

| Animation | Comes | Leaves |
|---|---|---|
| Slide | from outside the screen | back the same way |
| Pop | from 60% size, fading in | 86% and fading |
| Drop | from 70 above (below, if at the bottom), fading in | 50 and fading |
| Fade | fading in | 86% and fading |
| Off | at once | at once |

- Slide sideways starts the card's width plus twice the distance to the screen's edge (at least 20) away. Up or down, it starts its own place plus its height plus 60 away.
- If the pop-up isn't at the edge it comes from, it can't start outside the screen. Then it starts 120 sideways or 90 up or down, and fades.
- Pop-ups can be swiped to either side, also ones that can't be cleared. More than 25% of the width hides them.

**Done when** this holds for both directions: a long swipe clears, 60 units open the button at the right place, 30 do nothing, ongoing cards always come back, and the closed stack only ever opens its button.

## 3.14 What reacts, and what every window has

**Spots.** Every frame makes a list of spots: a rectangle, a name and what it is (button, switch, choice, slider or text). The same list is used for the pointer, the Tab key and screen readers, so they can never disagree. Later spots are on top of earlier ones. Only what's in view is in the list.

**What every window has**: place and size in real pixels, scaling, its surface, whether it has to be drawn again, its spots, and what's hovered, pressed and focused.

- A click counts when the pointer is released on the same spot it was pressed on.
- The focus ring shows only after using the keyboard, and goes when the pointer or another window is used. 2 wide, accent color, 3 outside.
- Screen readers get everything through AccessKit. It costs nothing while none is running. They can press buttons and move sliders by one step.

| Part | Name for screen readers |
|---|---|
| × on a card | Clear |
| Copy button | Copy 123456, then Copied or Try again |
| Buttons of a call | Decline or Try again, Silence. Not there while they can't be pressed. |
| "Show less" in both places | Show less |
| × on a heading, and once it asks | Clear these, then Clear on phone too |
| × above the list, and once it asks | Clear all, then Clear on phone too |
| The button next to a swiped card or stack | Clear this one, Clear this stack |
| The gear | Control center |

## 3.15 The widget window

A layered window without a frame, 20 wider on each side than the cards for the shadows, and as tall as the space down to the taskbar (at least 320). Its height stays the same while cards come and go. Empty parts let clicks through.

**Place**

- Nine places, 3 columns and 3 rows, on the main screen. The first one is the top right corner, with 12 between the cards and the edges of the screen. The distances come from the widget's own settings. The window itself is 20 wider on each side, so it reaches a little over the edge.
- **The top row** grows down. **The middle row** stays centered. **The bottom row** grows up: its lowest card always keeps its distance from the taskbar.
- In the middle and bottom rows the window is as tall as the screen without the taskbar, and the cards start further down in it. How far is worked out again whenever cards come, go or open: the free room minus the height of the cards, or half of that in the middle. Move it with the same spring as the cards, at the same time. Then a card that stays doesn't move at all when another one arrives.
- With more cards than fit, they start at the top and scroll, in every row. While there's room left, nothing scrolls.
- With large distances at the bottom, the window ends 20 below the lowest card, which is enough for its shadow.
- The card for an empty widget and the pairing card stand in the same place as the stack.
- A place it was dragged to is used only if a point in its middle, 40 below its top, is on one of the screens. Otherwise it goes to the top right, because that screen may be gone. There it grows down.
- **Nothing here may use a setting of the pop-ups**, and the other way around.
- Its scaling comes from the screen it's on.

**The buttons above an open stack** are 40 high with 12 below them. They slide in from 14 above and fade in, while the list moves down to make room.

| Button | Look |
|---|---|
| Show less | Left, 112 wide, arrow `E70E` in size 10, text 13 bold |
| × | 40 wide, 8 before the gear, icon `E711` in size 11. Asked once, it grows to 64, and from 52 on it says "Clear". Only there if something can be cleared. |
| Gear | Right, 40 wide, icon `E713` in size 15. It has a small dot (radius 4.5, 5 from the top and right) when the phone is neither connected nor resting: secondary color for waiting, attention color for a problem. |

**Scrolling**

- Cards fade out over 26 units at the top and bottom when there's more to scroll. The buttons stay. While they're gone, there's nothing above the cards, so their shadows may reach up there.
- The end of the list is 14 below its last card. The mouse wheel moves 0.9 units for each unit Windows reports (a notch is 120).
- When Tab reaches a card, scroll until there's 20 above it or 30 below it.

**Dragging the widget**

- Moving more than 8 units in any direction that isn't a swipe drags the widget, also when it starts on a button.
- Dropping it saves the place and changes the setting to `Free`.
- From the middle or bottom row, the window jumps down by as much as the cards were lowered, and the cards up by the same. So they stay under the pointer, and from then on they grow down.
- **With the position locked**, that movement does nothing. It also cancels the click, so a stack doesn't open by accident when someone tries to drag it. Swiping sideways still works, even after moving up or down first. The saved place doesn't change.
- Only dragging is locked. Choosing a place in the control center still moves the widget, because that's a clear choice.

**The card for an empty widget** is 88 high: title 14 bold at 23, text 13 in the secondary color at 45, both centered. It fades in once the last card is gone.

| State | Title | Text |
|---|---|---|
| Connected, or resting | You're all caught up | New notifications on {phone} show here. |
| Waiting | Waiting for your phone | It connects by itself on the same network. |
| Wrong code | Your phone used a different code | Click here to pair it again. |
| Old app | Update the app on your phone | Install XNOTIX there. It replaces Phone Notify. |
| Port taken | Close the other widget first | Only one can listen to your phone. |

The titles are also the status text in the control center and the tooltip next to the clock, except for "Connected to {phone}" and, while it rests, "Paired with {phone}". {phone} is the user's own name for it, if there is one (3.6).

**The pairing card** shows until a phone has connected for the first time, and after "Pair a phone". It's one glass card, as wide as the others. A new user first sees how to get the phone app, and only then the code for pairing:

| | Get the app | Pair it |
|---|---|---|
| Shows | At the start, while no phone was ever paired. Later with "Get the app". | After "I have the app", with "Pair a phone" in the menu, and as soon as a phone calls with a wrong code or an app that's too old |
| Title | Step 1 of 2: Get the phone app | Step 2 of 2: Pair your phone |
| Title once a phone was paired | Get the phone app | Pair your phone |
| What to do | XNOTIX needs its free app on your Android phone. Scan this with your phone's camera to get it. | See the table below |
| QR code | The app's page on the website, as a normal web address, so every camera app opens it | The pairing link (4.5) |
| Below it, small | Or open this page on your phone | Or enter these by hand |
| Then | The page's address without "https://", and "Install it, open it and turn on its steps." | "PC address" and "Pairing code" |
| Buttons | "I have the app" goes on, "Open the page" opens it on the PC | "Done", "New code", "Get the app" goes back |

If another widget holds the port, the second one shows, because only there it says so. But after a click on "Get the app", the first one always shows, whatever the phone does, until "I have the app" or until a phone connects.

Measured from the card's top, 20 from its left:

| Part | Place and look |
|---|---|
| Title | At 16, 15 bold |
| What to do | At 40, 13, secondary color, normal text color if something is wrong |
| White square with the QR code | 10 below that text, but not above 90, centered, corners 18 |
| The small line | 14 below the white square, 12, secondary color |
| The page's address | 21 below that, 16 bold. "Install it…" is 48 below the small line, 13. |
| "PC address", "Pairing code" | 24 and 48 below the small line, 13. Their values start 86 further right, 16 bold. The code is shown as `ABCD-EFGH-JKLM-NPQR`. |
| Buttons | 82 below the small line, 30 high, 8 apart, corners 15, text 13, control color. "I have the app" is 118 wide, bold and in the accent color, "Open the page" 112, "Done" 62, "New code" 84 and "Get the app" 98, so they also fit into the narrowest widget. "Done" only shows if a phone was paired before. |
| End of the card | 20 below the buttons |

The QR code is always black on white, in both themes, with 5 units for each square and a white border four squares wide. Scanners need both. The website's code is version 3 and 185 wide with its border, the pairing link's version 4 and 205. Draw dark squares next to each other as one bar, 0.2 higher than the row, so no thin lines show between them.

| State | What to do |
|---|---|
| Normal | In the XNOTIX app, tap Scan QR code and point your phone here. Both must be on the same network. |
| Wrong code | Your phone used a different code. Scan this one in the XNOTIX app. |
| Old app | The app on your phone is too old. Install XNOTIX there first. It replaces Phone Notify. |
| Port taken | Another widget is already listening to your phone. Close it first. |
| No network | The address says "Not on a network", and there's no QR code for pairing. |

The card closes by itself when the phone connects.

## 3.16 The pop-ups window

A second layered window, always on top, that never takes the keyboard from the app in use (`WS_EX_NOACTIVATE`). It's as tall as the screen without the taskbar, but only the cards are visible.

- The 9 places are 3 columns and 3 rows. The distance from the side and from the top or bottom come from the settings. The window leaves 30 beside the cards for the shadow and for swiping.
- The middle row starts at 40% of the height. The bottom row grows upwards. The middle column is centered.
- "Nearest edge" means left or right for the outer columns, and top or bottom for the middle column.
- It stays on one screen until the last pop-up is gone.
- Time runs in steps of 0.25 seconds. It stands still while somebody points at one or one is pressed. The pointer has to move for that: Windows and Linux also report one that rests where a pop-up appears. Start over with each new pop-up, unless somebody is pointing at one right then.
- A conversation replaces its own pop-up instead of adding another. Beyond the most that may show, the oldest goes.
- When a notification is cleared on the phone, its pop-up goes too.
- A call has no time, so it stays until it stops ringing. Calls come first, and never fall out because of the most that may show. Swiping one away only hides it here, and it goes on ringing on the phone.
- The button for a one-time code copies exactly the code it shows. Its pop-up then stays for 1.3 s, so that "Copied" can be read. If copying failed, it stays as long as it would have anyway.
- It's hidden, and its memory freed, once the last one has left.

## 3.17 The control center

A normal window, 880 × 660 inside, at least 640 × 580, in the middle of the screen the widget is on. Its title is "XNOTIX control center" and its title bar gets the page's color. Opening it again shows the same window.

**A page is just a list of rows.** Each row has a label, an optional note, a kind and a small function that changes the settings. After every change the page is built again. This keeps 40 settings readable, and a new setting is one more line.

- **Every change applies at once**, also while a slider moves.
- Changes on the Pop-up position page, all changes on the Animation page, and "Show" on the Pop-ups page show a test pop-up 350 ms later, and take away the last one. With a slider, only when it's released.
- Text fields are Windows' own, because typing, selecting and input methods are hard to get right. Everything else is drawn.

### Layout

| Part | Values |
|---|---|
| Left column | 212 wide, `0xFFE9E9EF` light, `0xFF252527` dark |
| An entry in it | 12 from the left, 188 wide, 36 high, every 39, starting at 18. Selected: control color, corners 9. With the pointer: half as strong. |
| Its badge and name | 24 × 24 with corners 7, at 8 and 6, a white icon of 13. The name is 13.5 (bold if selected) at 41. |
| Page | 24 at the sides. The settings are between 300 and 620 wide. |
| Page title | 26 bold, at 22 from the top, 4 further right |
| First row | 70 from the top. 30 free below the last. |
| Heading | 13 bold, secondary color, 26 high, 18 above it |
| Free-standing note | 12.5, secondary color, 8 above and below, 4 further in |
| Group | Rows between two headings share one box in the group color, corners 14, with lines of 1 between the rows that start 16 further in |
| Row | At least 46 high, 16 inside at both ends. Label 14. With a note: the label is at 8, the note (12, secondary color, up to 2 lines) right below, and the row is 40 higher than the note. |
| Focus ring | 2 wide, accent color, 2 outside |

### The kinds of rows

| Kind | Look |
|---|---|
| Switch | 46 × 26 at the right. Track corners 13: off `0xFFC9C9CF` light, `0xFF5A5A5F` dark, on `0xFF1F9A40` light, `0xFF30D158` dark. White knob, radius 11, with a shadow of radius 11.5 in `0x22000000`, 0.5 lower. It may overshoot by 5%. The whole row can be clicked. |
| Slider | 150 wide, its right end 86 before the row's inner margin. Track 4 high, the stronger control color, accent color up to the knob. White knob, radius 9 (9.5 with the pointer on it), with a shadow of radius 9.5 in `0x33000000`, 0.5 lower. It stays 9 inside both ends. The value is at the right, 13, secondary color. |
| Choice | 32 high, corners 9, control color. The selected part is 3 further in, corners 7, accent color, 12.5 bold, white on light and black on dark. 290 wide next to the label, or below the label at full width if the settings are narrower than 420 or an option plus 18 doesn't fit its part. The row is 42 higher then. |
| Menu | 236 × 30, corners 8, text 13, arrow `E70D` in size 10. Opens Windows' own menu below it. |
| Text field | 236 × 30, corners 8, `0xFFEDEDF1` light, `0xFF3D3D40` dark, a 1-unit border. Text 13.5, at most 500 characters, or 40 for the phone's name. |
| Nine places | A small screen, 264 × 150, centered, corners 12, `0xFFDCE6F5` light, `0xFF1F2A3A` dark, a 1-unit border and a taskbar (80 free at each side, 5 high, 4 from the bottom). Nine cards of 60 × 20, corners 6, 10 from the edges, 14 from the bottom. The selected one is in the accent color with a dot of radius 5 and two lines (30 and 22 wide, 3 high) in it. The others are in the secondary color, 22% visible, 55% with the pointer on them. Their names: Top left, Top center, Top right, Middle left, Center, Middle right, Bottom left, Bottom center, Bottom right. |
| Colors | Circles of 21 (23 with the pointer on them), every 38. The selected one has a ring around it, 30 across and 2 wide, in the text color. |
| Days | 7 equal parts, 32 high, corners 8, 6 apart, 12.5. On: accent color and bold. |
| Buttons | 32 high, corners 9, text 13 bold plus 28 wide, 8 apart, in a row of 48. "Install it" is in the accent color. The two that ask first are wide enough for the question from the start. |
| Link | Label, and a state in 12.5 at the right. With the pointer: 40% of the control color, corners 10. Apps also have their icon, 28 × 28 with corners 7, or their first letter, and an arrow `E76C` in size 10. The history has a one-line note and rows of 55. |
| Status | 64 high: a dot of radius 6 at 25, 24, title 15 bold at 42, 13, note 12.5 at 42, 35 |
| Progress | 74 high: the name 15 bold at 16, 14, how far it is in 12.5 at the right, and at 46 a bar 6 high, corners 3, in the accent color on the stronger control color |
| Example | 190 high, corners 16, 10 free below: the real wallpaper (`0xFF4A6A8A` without one), with a card of at most 356 in the middle. Screen readers call it "How a card looks". |

### The pages

| Page | Icon | Badge color |
|---|---|---|
| Overview | `E80F` | `0xFF0A78E6` |
| Pop-up position | `E7F4` | `0xFF5856D6` |
| Stack position | `E81E` | `0xFF8F6A3E` |
| Glass and look | `E790` | `0xFFB04BD0` |
| Animation | `E768` | `0xFFD9377E` |
| Pop-ups | `E8BD` | `0xFFD93A32` |
| Sound | `E767` | `0xFFC85A00` |
| Calls | `E717` | `0xFF248A3D` |
| Quiet time | `E708` | `0xFF4B49B8` |
| Apps | `E71D` | `0xFF23813C` |
| Rules | `E71C` | `0xFF0E7C86` |
| History | `E81C` | `0xFF6D6D72` |
| Widget and system | `E713` | `0xFF6D6D72` |
| Updates | `E895` | `0xFF2F7D4F` |

Bold names below are headings. Everything else is a row, in this order.

**Overview**

- Status: the dot is in the good color when connected or resting, secondary when waiting, attention for a problem. Note: "New notifications pop up on this PC.", "Quiet time is on, so nothing pops up." or "Pop-ups are turned off."
- Switches: Pop-ups. Do not disturb, with the note "Nothing pops up until you turn this off." Sound.
- **Try it**: buttons "Show a test pop-up" and "Show three".
- **Phone**: text field "Name" with the phone's name in it. Note: "Leave it empty for its own name, Google Pixel 9." It shows once a phone has connected, also while that phone is away. Each letter changes the status above at once, and the tooltip next to the clock when the settings are saved. If another phone connects meanwhile, the field takes over that phone's name. Below, buttons "Pair a phone" and "Show the widget", then the version: "XNOTIX 1.1.0, made in Rust." While there's a newer version, a link right below the status: "XNOTIX 1.2.4 is here", with the note "Click to see what's new."
- **An app that's too old**: if the connected phone has an app before 1.2.4, or doesn't say its version, a row with a dot in the warning color says "The phone app is too old for calls", "Install XNOTIX 1.2.4 or newer on your phone too." It stands above "Pair a phone", and as the first row of the page Calls. Both parts update separately, so without it nobody could tell why calls come without buttons.

**Pop-up position**

- A note: "This only moves the pop-ups. The stack has its own page." If both are in the same place, it says "Both are in the same place now, so pop-ups cover the stack. Move one of them." To find out, compare where the first pop-up goes (90 high) with where the closed stack is (110 high), on the screen, and only while the widget shows.
- **Where pop-ups appear**: the nine places, "Place on the screen". Menu "Screen", which only offers as many as there are. Slider "Distance from the side", not for the middle column. Slider "Distance from the top" or "Distance from the bottom", not for the middle row. Both 0 to 400 in steps of 4, shown as "20 px".
- **Size**: slider "Width of the pop-ups", 300 to 520 in steps of 4.

**Stack position**

- A note: "This only moves the stack. The pop-ups have their own page.", or the same warning as above.
- **Where the stack is**: the nine places, "Place on the screen", with no place selected while it stands where it was dragged. The note is "To put it anywhere else, drag a card up or down.", or "To drag it somewhere else, unlock it first." while it's locked, or "It's where you dragged it. Choose a place to move it there." The same two distance sliders, for the stack alone, not while it stands where it was dragged. Button "Back to where I dragged it", if it was ever dragged and is somewhere else now. Switch "Lock position", with the note "Dragging a card doesn't move the stack." Switch "Keep on top of other windows", with the note "New notifications show there then, without a pop-up."
- **Size**: slider "Width of the stack", 300 to 520 in steps of 4.

**Glass and look**

- The example: a card from "Sam" with the text "Dinner at 7? 🍕😀🎉 I found a new place near the station ❤️", app "Messages".
- **Glass**: choice "Style". For Tinted: "Color" and "Strength of the color", 5 to 80%. For all but Solid: "Blur", 0 to 100%, and "How solid it is", 35 to 100%, with the note "Below 100%, windows behind the cards shine through. Text can get harder to read."
- **Cards**: choice "Light or dark". Sliders "Round corners" 4 to 34, "Text size" 85 to 150% in steps of 5, "Lines of text" 1 to 12 with the note "Click a card to read the whole text." Switches "Color emoji", "App icons and photos", "Shadow".

The tints: Blue `0A84FF`, Indigo `5E5CE6`, Purple `BF5AF2`, Pink `FF375F`, Red `FF453A`, Orange `FF9F0A`, Yellow `FFD60A`, Green `30D158`, Teal `40C8E0`, Gray `8E8E93`.

**Animation**

- **How pop-ups arrive**: choice "Style". Choice "Come from", only for Slide.
- **How everything moves**: sliders "Speed", 40 to 250% in steps of 10, and "Bounce", 0 to 100% in steps of 5.
- Buttons "Play it again" and "Show three".
- If animations are off in Windows, a note: "Animation effects are turned off in Windows, so nothing moves. You can turn them on in Windows Settings > Accessibility > Visual effects."

**Pop-ups**

- Switch "Show pop-ups".
- **Time**: slider "Stay for", 2 to 30 seconds, and one step further "until closed". Switch "Wait while I point at one". Slider "Most at the same time", 1 to 6. Choice "Newest": First, Last.
- **Content**: menu "Show", with the note "Useful when others can see your screen." Switch "Button to copy one-time codes", with the note: For messages such as "Your code is 123456".
- **What happens**: menus "Click" and "Swipe away". Switch "Show over full-screen apps and games".

**Sound**

- Switch "Play a sound with pop-ups".
- **Sound**: menu "Sound", with the names without ".wav" and "Windows ", and the note "The sounds that come with Windows." Button "Play".
- **Many messages at once**: slider "Wait before the next sound", 0 to 120 seconds in steps of 5, where 0 is "don't wait". Note: "So a busy group chat makes one sound instead of ten."

**Calls**

- Switch "Show calls while they ring". Note: "With buttons to decline the call or to silence the phone. To answer and talk, pick up the phone." Button "Show an example".
- **Ringtone**: switch "Ring on this PC too". With it on, menu "Sound" with Windows' own ringtones and alarms, such as "Ring 05", and the note "The ringtones that come with Windows."
- **Quiet time**: switch "Show calls then too". Note: "Calls from the people on the Quiet time page always come through."
- With the first switch off, the other two groups don't show.

**Quiet time**

- Switches "Do not disturb now" and "Every day at set times". With the second one on: menus "From" and "To" with the 48 half hours of a day, and the days, "Starts on", Sunday to Saturday.
- **Who and what may still pop up**: text fields "People" (for example: Mum, Sam) and "Words" (for example: urgent, call me). Note: "You can also allow a whole app: open it on the Apps page and turn on Important."
- **Afterwards**: switch "Tell me how many I missed".

**Apps**

- Note "Each app that has sent a notification is listed here. Click one to change it." Then the apps by name, each with its state if something is different: Hidden, Important, No pop-ups or Changed. Without any: "No apps yet. They appear once your phone is connected."
- An app's own page: button "Back to all apps", then under its name the switches "Pop-ups", "Sound", "Hide the text in pop-ups", "Important" (note "Pops up even in quiet time.") and "Leave out of the widget" (note "Its notifications stay on your phone.").

**Rules**

- Note "Rules do something special with notifications from an app, or with certain words in them."
- For each, **Rule 1** and so on: menu "When it's from" (first "Any app"), text field "And says" (for example: sale, discount), menu "Then": No pop-up, Hide completely, Clear on the phone, Pop up, even in quiet time, Play the sound. Button "Remove this rule".
- For "Clear on the phone", a note: "Clears new matching notifications on your phone, once you leave this page. That can't be undone, so test the words with "No pop-up" first."
- Button "Add a rule".

**History**

- Switch "Remember what arrived", with the note "The last 200 notifications, until you quit. They're never saved on this PC."
- **Newest first. Click one to copy it.** The last 100, each with its title, "App: text" and how long ago. Button "Forget all of it".

**Widget and system**

- **The widget**: menu "Put everything in one stack": From 2, 3, 4, 5 or 10 notifications, or Never. Note: "Click the stack to open it. The buttons for clearing and settings show then too." Choice "Stacks inside". Switch "Show ongoing ones", with the note "Such as music, downloads and calls."
- **Windows**: switch "Start with Windows", with the note "The widget comes back the way you left it, showing or hidden.", or in a test copy "Not available in a test copy." Menu "Key to show or hide the widget".
- **Start over**: buttons "Reset all settings" and "Quit XNOTIX". Both ask first: the button turns to the attention color and says "Click again to confirm" for 4 seconds. Note: "Resetting keeps your phone paired, and its name."

**Updates**

- A status, which says one of the following. Below it are the buttons "Check now" and "Open the website", or "Install it" instead of the first one when there's something to install.

| When | Title and note | Dot |
|---|---|---|
| Nothing known yet | You have XNOTIX 1.1.0 / "Last checked: 2h ago" or "Nobody has looked for a newer one yet." | Secondary |
| Looking | Looking for a new version… / Asking xeroxviper.tech. | Secondary |
| Nothing newer | You have the newest version / XNOTIX 1.1.0. Last checked: now | Good |
| A newer one | XNOTIX 1.2.4 is here / You have 1.1.0. The new one is 3.8 MB. | Accent |
| Getting it | A progress row: Getting XNOTIX 1.2.4 / 36% of 3.8 MB | |
| Starting it | Starting the update… / The widget closes for a moment and comes back. | Secondary |
| A problem | That didn't work / You still have version 1.1.0. With "Try again" and the reason below (3.24). | Attention |

- **What's new**, while there's a newer version: its release notes as plain lines, 14 at most.
- **By itself**: switch "Look for updates once a day", with the note "Asks xeroxviper.tech. It sends only the version you have. You always decide whether to install something." Below: "XNOTIX only opens new versions that carry the signature of its makers."
- While there's a newer version, the page's entry in the left column has a dot of radius 4 in the accent color, 16 from its right end. Screen readers say "Updates. There's a new version."

Text fields say "Separate them with commas, such as: …" with their example as the note.

**Keys**: Tab and Shift+Tab, also out of a text field. Enter or Space. Left and right on a slider. Up and down scroll by 60, Page Up and Down by 400. Tab keeps 60 above and 30 below what it reaches.

## 3.18 Connecting the parts

This part owns the settings, store, server and windows, and handles every Windows message.

**When it's one stack**: the setting isn't 0, the stack isn't open, and there are at least that many cards, ongoing ones included. Fewer cards show one by one, newest first, with the ongoing ones under their own heading.

- The closed stack shows the newest card on top, with "8 more" under its text.
- Opening a stack with only one app opens that app's cards directly. Its "Show less" closes everything then.
- It closes by itself once fewer cards than that are left, but not while the pointer or keyboard is on it.
- Esc closes the stack. The hotkey, "Hide widget" in the menu or Alt+F4 hides the widget. It's closed when it comes back.

**When something new arrives**

1. Put it in the history (title, text, app, time), if that's on. 200 at most.
2. Clear it, if a rule says so and the Rules page isn't open.
3. Ask 3.11 what to do. Count what quiet time held back.
4. No pop-up and no sound while the user is away or presenting, or in a full-screen app if that isn't allowed.
5. Play the sound, unless the last one was less than the set time ago.
6. No pop-up if the widget is visible and kept on top, because it's already in view.

**When a call rings**

1. Ask 3.11. Nothing happens here during a presentation, or in a full-screen app if that isn't allowed. The call is still in the widget.
2. Play the ringtone again and again, if that's wanted and the user isn't away. Windows plays one sound at a time, so nothing else makes a sound meanwhile.
3. If the widget is visible and kept on top, scroll it to the top, where the call is. Otherwise show the pop-up, also while the PC is locked: the call may still ring when the user is back.
4. A click on a button goes to the phone (4.3), and the button says so at once. What it says next comes from the phone, never from a guess.
5. The ringtone ends with either button, when the pop-up is swiped away, and when the call stops ringing.
6. When a call is over, forget which button was pressed. The next call can have the same key.

A call has no menu, and clicking its card does nothing.

**Pop-ups the widget makes itself.** Clicking one opens the widget.

| When | Text | Stays |
|---|---|---|
| Test pop-ups, in turn | Messages, Sam: "Dinner at 7? 🍕😀 I found a new place near the station ❤️" | As set, or 6 s if that's "until closed" |
| | Calendar, Project review: "Today, 4:00 – 4:30 PM 📅" | |
| | Mail, Your parcel arrives tomorrow 📦: "The driver will call before delivery." | |
| Example of a call | Phone, Sam: "Incoming call", with both buttons. Decline ends it, Silence only says so. | 20 s |
| Quiet time ends | While it was quiet: "3 notifications arrived. Click to see them." or "1 notification arrived. Click to see it." With 🌙 as its picture | At least 10 s |
| There's a newer version, once for each | XNOTIX 1.2.4 is here: "Click to see what's new." With ✨ as its picture. This one opens the Updates page. It waits until quiet time, a game or a presentation is over. | At least 10 s |
| Wrong code or old app, once, if the widget isn't empty | The title from 3.15: "Open the widget's menu and choose Pair a phone." or "Install XNOTIX there. It replaces Phone Notify." | At least 10 s |

**Timers**

| Timer | Time | For |
|---|---|---|
| Regular | 30 s | New address, calling the phone, reminders, the end of quiet time, whether a day has passed since the last look for updates |
| Call the phone | 1.5 s after the start, 4 s after the PC wakes up. Every second, up to 12 times, while something waits for a phone that rests. | See 4.4 |
| Summaries | 700 ms | See 3.10 |
| Pop-up countdown | 250 ms | |
| "Clear" question | 4 s | Goes back to × |
| Button of a call | 4 s | The phone hasn't done it, so it can be pressed again |
| Save | 600 ms after the last change | |
| Test pop-up | 350 ms | |
| While a menu is open | 15 ms | Windows runs its own loop then, so this keeps things moving |

**Menu of a card**: Copy text · Remind me in 10 minutes · Remind me in 1 hour · Remind me this evening (18:00, or the next day after that) · Remind me tomorrow morning (08:00, or the same day before that) · No pop-ups from {app} · Settings for {app} · Control center · Clear (or "Clear all of these" for a stack). On the closed stack with everything, a reminder is only for the top card.

**Menu of the icon next to the clock**, and of the widget where there's no card: Hide or Show widget · Control center · Do not disturb ✓ · Keep on top ✓ · Lock position ✓ · Pair a phone · Quit. While there's a newer version, it starts with "Update to 1.2.4", which opens the Updates page.

**Tooltip of that icon**: "XNOTIX", and on the second line the status. When Explorer restarts (the message `TaskbarCreated`), add the icon again.

**Keys in the widget**: Tab and Shift+Tab. Enter or Space. Delete clears the focused card. The menu key opens its menu. Arrows scroll by 80, Page Up and Down by 500, Home and End all the way. Esc first takes back a question, then closes the stack.

**When the PC wakes up**, take a phone that rests for one that's waited for. It may have tried to connect while the PC slept.

**When Windows changes** its theme, wallpaper, taskbar or screens: apply all settings again. When the PC shuts down: save.

**When another program asks**: the hidden window answers the message `WM_APP + 3` by showing the widget, and `WM_APP + 4` by saving and quitting. To the second one it returns 1, so that the setup program knows it was understood.

## 3.19 The start and the loop

1. Say that it handles display scaling itself (per monitor, version 2).
2. If it's already running with the same port, show that one and end. A named mutex tells.
3. Make three windows: a hidden one for messages, the widget, and the pop-ups. The last two are layered and don't show in the taskbar. They are called "Phone notifications" and "Phone notification", which screen readers say.
4. Load the settings, start listening, add the icon next to the clock and show the widget, unless it was started with `--hidden`, or with `--startup` and it was hidden the last time. With `--startup` it doesn't take the keyboard.

**The loop**: handle all messages. If nothing has to be drawn, sleep until the next message. That's the 0% processor. If something moves, draw a frame and wait for the screen with `DwmFlush`. If that returns in less than 4 ms, nothing is being shown (such as on the lock screen), so wait 8 ms more. After a pause, a frame counts as at most 1/30 second, so nothing jumps ahead.

**Windows calls back while the app is busy** (for example when a window is shown). So the whole app sits in a cell that can be busy. If it is, the message gets the standard answer. Menus and quitting wait in a list of things to do later, until the app isn't busy.

**Quitting** saves the settings, removes the icon and then ends the process directly with `TerminateProcess` (see Part 8).

**Start options**

| Option | Meaning |
|---|---|
| `--hidden` | Start next to the clock, without showing the widget |
| `--startup` | The same, but only if it was hidden when it was last used. Windows starts it with this one. |
| `--import-code [file]` | Use the pairing code in this file if there's none yet |
| `--uninstall` | Remove the widget from this PC (3.21) |
| For tests: `--data [folder]` | Keep the settings here. This copy can't change "Start with Windows". |
| `--local` | Accept connections from this PC only |
| `--port [number]` | Another port, and so another copy next to the real one |
| `--theme light` or `dark` | Ignore the Windows theme |
| `--wallpaper [file]` | Show this picture through the glass |
| `--test [folder]` | This copy was installed with the setup program's own `--test`, and can update itself there |
| `--at [x,y]` | Put the windows here, even outside the screen |
| `--control` | Open the control center |

## 3.20 Build it

```powershell
cd windows
```
```powershell
cargo test
```
```powershell
cargo build --release
```

The exe is `windows\target\x86_64-pc-windows-gnullvm\release\XNOTIX.exe`. The original is 1.7 MB. If yours is much bigger, check the release settings in 2.4.

**Done when** every test under "Done when" passes and the checklist in 7.2 works with a pretend phone.

## 3.21 The setup program

One file, `XNOTIX-Setup.exe`, about 3.6 MB, with the widget and the phone app inside. It's a second program in the same project, and uses the widget's own drawing, glass, springs, spots and stage. So it looks the same and needs no installer tool.

Three more files, one job each:

| File | Job |
|---|---|
| `firewall` | Lets the phone through Windows Firewall |
| `install` | Copies, enters and removes everything. No window. |
| `setup` | The window, for installing and for removing |

The widget contains them too, because **it removes itself**: Windows' list of installed apps starts it with `--uninstall`. So no separate uninstaller is needed.

### What it installs

Everything is for the current user only, so it needs no administrator rights, except for the firewall.

| What | Where |
|---|---|
| `XNOTIX.exe` and `XNOTIX.apk` | `%LOCALAPPDATA%\Programs\XNOTIX`, or a folder the user picks. In a picked folder it makes its own `XNOTIX` folder, unless that's already its name. |
| Shortcut "XNOTIX", with the description "Your phone's notifications on your desktop" | The user's Start menu, and the desktop if wanted |
| Start with Windows, if wanted | The same entry the widget's own setting uses (3.6) |
| Entry for Windows' list of installed apps | `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\XNOTIX`, with name, version, icon, publisher "XNOTIX", folder, size in KB, the two commands for removing (with and without a window), and no "Modify" or "Repair" |
| Two firewall rules, if wanted | See below |

The settings stay in `%APPDATA%\XNOTIX`, so every update and reinstallation keeps the pairing. For somebody who has the old Phone Notify, the setup program does more, see 3.22.

### Installing, step by step

1. **Close the running widget.** Find its hidden window by its title, which contains the port. Send the message `WM_APP + 4`. The widget answers 1, saves and quits. Versions before 0.7 don't know this message and answer 0. Send them `WM_ENDSESSION`, which makes them save, then remove their icon next to the clock and post `WM_QUIT` to their thread. Wait up to 6 seconds for the process to end. Never end it by force: say that it's still running instead.
2. **Copy.** Write each file next to its final place with the ending `.new`. Only when all are written, rename them over the old ones. So a full drive or a power cut can't leave half a widget. Try a rename for 3 seconds, because virus scanners hold on to new files for a moment.
3. **If that fails**, delete the `.new` files and start the old widget again.
4. **Enter** it in the registry, and make the shortcuts. If the desktop shortcut isn't wanted, only delete one that leads to this copy.
5. **Firewall**, last, so that a "no" there doesn't stop anything else.

### The firewall

Only an administrator can change it. So the program starts itself a second time with the verb `runas`, which makes Windows ask the user. That second copy only changes the rules and ends. It refuses any program that isn't called `XNOTIX.exe`.

- Two rules called "XNOTIX", one for TCP and one for UDP: incoming, allowed, for this exe, only port 45871, only from `LocalSubnet`, for all kinds of networks (Windows calls most home networks "public"). Their description: "Lets your phone send its notifications to the XNOTIX widget."
- First remove every rule for this exe. Windows makes **blocking** rules when somebody closes its own question about the network, and those always win over allowing ones.
- Rules can only be removed by name, and the rules of another copy have the same name. So give each one a unique name first, then remove that.
- Reading the rules needs no rights. If the exe is already allowed and not blocked, don't ask again and don't show that switch.

### The window

A card of glass in the middle of the screen, without a frame. It can be dragged anywhere outside the buttons. It shows in the taskbar. It can't be opened twice.

| Part | Size |
|---|---|
| Window | 448 × 700. Smaller on a screen that's too low: everything shrinks to fit. |
| Card | 400 wide, as high as its page needs, corners 34, centered |
| Icon | 84, 36 from the top, corners 22% of its size |
| Title | 25 bold, 14 below the icon |
| Lines under it | 14, every 20, centered, secondary color |
| Box with rows | 24 from the sides, corners 18, filled with white: 10% in dark, 40% in light |
| Row | 46 high, or 41 plus the height of its note. Label 14, note 12. Lines between rows start 16 from the left. |
| Switch | The same as in the control center, 46 × 26 |
| Small button in a row | 30 high, 13 bold, its text plus 26 wide |
| Main button | 46 high, corners 23, 20 above it, 16 bold, accent color |
| Second button | 40 high, corners 20, 8 above it, 14 bold |
| × | Circle of 30, 18 from the top and right, icon `E711` in size 10 |
| Progress bar | 220 × 6, 22 below the text |
| Check mark | Green circle `#30B454` of 30 on the icon's lower right corner, icon `E73E` |

"Remove" is red: `#FF6961` with black text in dark, `#C4001D` with white text in light.

**Motion**: the card opens from 90% to 100% of its size (response 0.45). Between pages its height springs (0.5) while the old page fades out upwards by 10 and the new one comes from 14 below (0.35, no bounce). The icon stays where it is. The check mark pops in (0.45).

**The pages**

| Page | Title | Lines | Rows | Buttons |
|---|---|---|---|---|
| First time | XNOTIX | Your phone's notifications, / right on your desktop. | Start with Windows (on) · Shortcut on the desktop (off) · Let your phone connect (on): "Adds a rule to Windows Firewall for devices in your network. Windows will ask you to allow it." · Folder, with **Change** | Install |
| Older version there | Update XNOTIX | From version … to …. / Your settings stay. | The same. The switches show how it is now. The folder can't change. | Update |
| The old name there (3.22) | XNOTIX | Phone Notify has a new name. / Your settings move along. | The same. The switches show how the old one was set up. | Update |
| Same version | Install again? | Version … is already installed. / Your settings stay. | The same | Install again |
| Newer version there | Go back to …? | The newer version … is installed. / Your settings stay. | The same | Install older version |
| Only if nobody has answered it yet, after Install or Update | Look for updates? | XNOTIX can ask {website} once a day / whether there's a new version. | It sends only your version, see below | Yes, once a day · No, thanks |
| Working | Installing…, Updating… or Removing… | Closing the running widget · Copying files (or Removing files) · Updating the Start menu · Windows is asking for permission | Progress bar | None |
| Finished | All set | XNOTIX is installed. / Two steps on your phone are left. | 1. Get the app on your phone: "Copy this file to your Android phone and open it there.", with **Show file** · 2. Scan the QR code: "In the app, tap Scan QR code and point your phone at the widget." | Open XNOTIX |
| Finished, the old name was there | All set | XNOTIX is installed. / Three steps on your phone are left. | The same two, and 3. Remove the old app: "Phone Notify on your phone isn't needed anymore." | Open XNOTIX |
| Finished, phone already paired | All set | XNOTIX is installed. / Your phone is still paired. | Phone app: "To update the app on your phone.", with **Show file** | Open XNOTIX |
| Finished, started by the widget (3.24) | All set | XNOTIX is now version …. / Everything else is as you left it. | | None, it closes after 1.8 seconds |
| Firewall not changed | | | One more row on top with the warning icon `E7BA`. Your phone may not get through: "The firewall wasn't changed. If Windows asks about the network, choose Allow." | |
| Failed | That didn't work | | What went wrong, in words that say what to do | Try again · Close |
| Before removing | Remove XNOTIX? | This takes the widget off this PC. / The app on your phone stays. | Keep my settings and pairing (on): "They're back if you install it again. Turn this off to delete them." | Remove · Cancel |
| Removed | Removed | XNOTIX is off this PC. / You can delete the app on your phone too. | | Done |

The first page also says the version and the needed space at the bottom, in size 12: "Version 1.1.0 · needs 2.7 MB". The dialog behind **Change** is called "Where should XNOTIX go?"

**What it says when something goes wrong**

| When | Text |
|---|---|
| The widget doesn't end | XNOTIX is still running. Right-click its icon next to the clock, choose Quit, and then try again. |
| No right to write there, or a file is in use | Windows doesn't allow writing to {folder}. Choose another folder, or close what's using it. |
| Drive full | There isn't enough room on this drive. Make some room, or choose another folder. |
| Drive or folder gone | {folder} isn't there anymore. Choose another folder. |
| Anything else while copying | Can't write to {folder}: {what Windows says} |
| No Start menu entry | The widget is installed, but not its entry in the Start menu: {what Windows says} |
| While removing, the exe can't be deleted | {exe} is still in use. Close XNOTIX and try again. |

- The work runs on its own thread, so the window keeps moving. The bar goes to 12%, 45%, 70% and 85% with the steps. The next page waits until it has arrived at 100%. Don't add pauses to make it look busier: the whole installation takes about 0.2 seconds.
- **Show file** opens the folder with the phone app selected.
- If the widget was running before an update and the window is closed without "Open XNOTIX", start the widget again, next to the clock.
- If somebody started the setup program as administrator, let Explorer start the widget. Otherwise the widget has those rights too.
- Keys: Tab, Enter, Space, Esc. Enter presses the main button, but **not** "Remove".

### Removing

1. A running program can't delete its own file. So the widget copies itself to the temporary folder as `xnotix-uninstall-` and a number, starts that copy with the same options and ends.
2. Ask, with the page above. Close the running widget.
3. Remove the firewall rules. This has to come before the files, because the installed exe is what Windows asks about. If the user says no, go on. A rule for a program that's gone does nothing. With `--silent` nobody can answer, so don't ask: the rules only go if it already runs as administrator.
4. Delete the two files, then the folder, but only if it's empty. Never delete a folder with everything in it: it may contain the user's own files.
5. Delete the shortcuts and the "Start with Windows" entry, but only if they lead to this copy. Then the entry in the list of installed apps, and the settings if the user doesn't want to keep them.
6. As the last thing, the copy starts a hidden command line that tries once a second, up to 15 times, to delete the copy. Use only the file name there, with the temporary folder as the working folder, so nothing in a path can be misread.

**Does it lead to this copy?** Windows can write the same folder in two ways, such as `RUNNER~1` and `runneradmin`. Turn both paths into the long form before comparing them: for the shortcuts, the start with Windows, and the firewall's rules. A file that's already deleted has no long form, so use the nearest folder that still exists and add the rest.

### Options

| Option | Meaning |
|---|---|
| `--silent` | No window. Doesn't ask about the firewall. Ends with 0 if it worked, otherwise 1. |
| `--folder [path]` | Install here, if it isn't installed yet |
| `--desktop`, `--no-startup`, `--check-updates` | With `--silent`: make a desktop shortcut, don't start with Windows, look for updates once a day |
| `--update`, `--hidden` | For the widget, see 3.24: start at once without a question, and leave the new widget next to the clock. **Keep both in every later version**, because older widgets use them. |
| For the widget: `--uninstall` | Remove it. With `--silent`, the settings and the pairing go too, because the Microsoft Store wants nothing left behind. `--keep-settings` keeps them. |
| For tests: `--test [folder]` | Use this folder for everything, other registry keys and port 45999, and leave the firewall alone |
| `--theme`, `--wallpaper`, `--at` | Like the widget (3.19) |

### Building it

The widget has to be finished first, because it goes inside. A small script, `build.ps1`, does it in the right order: check that Rust has all its libraries (2.1), build the widget, copy it and the APK into a `payload` folder, build the setup program with the feature `setup`, copy it into `dist` and delete `payload`. With `-Keystore`, it also signs the result as an update (3.24).

```powershell
powershell -ExecutionPolicy Bypass -File windows\build.ps1
```

Both programs get the icon and the manifest from 3.1. The setup program's description is "XNOTIX Setup".

**Done when** the checklist in 7.5 works.

## 3.22 Coming from the old name

Until version 0.9 the project was called **Phone Notify**. Its folder, shortcuts, registry entries, firewall rules, settings folder, protocol and app id all had that name. Windows and Android see two different programs, so nothing moves along by itself. If you build it new, with nobody using the old one, leave this part out.

One file, `old_name`, knows the old places and nothing else does. Everything there can be deleted in one go later.

**On the PC**, the setup program does this when it finds the old one in the list of installed apps:

1. Its first page says what's going on, and its switches start with what the old one had: start with Windows, and the shortcut on the desktop.
2. The new one goes next to the old folder, so a folder somebody chose is respected.
3. Close the old widget, the same way as a new one. Only its window has another title.
4. Copy the settings file if there's none under the new name yet. Everything is kept, the pairing code too, except for one thing: it counts as never paired, so the widget shows the QR code for the new phone app.
5. Install as usual, and ask for the firewall. The same question to Windows also takes the old rules away, so people are only asked once.
6. As the last step, remove the old one: its two files, its folder if it's empty, the shortcuts and the start with Windows if they lead to it, its entry in the list, and its settings if the new ones are there. If its exe can't be deleted, leave its entry in the list, so it can still be removed by hand.

Until that last step, the old one is complete. If copying the new files fails, it gets started again.

A widget that's started without the setup program copies the settings too, but leaves the old program alone.

**On the phone**, Android treats an app with another id as a new app. It can't read what the old one saved, and gets none of its permissions. So people install it, turn on its steps, scan the code and remove the old one. The setup program's last page says so. If the old app calls the new widget, its first line has the old protocol's name. The widget knows that line, and says that the phone needs the new app, instead of "wrong code".

**Done when** the old setup program, run in a test folder, is replaced by the new one there, with the old settings, and nothing with the old name is left.

## 3.23 A signature for Windows

Windows warns about programs without a signature, and Smart App Control blocks them. A certificate costs money every year, but the **SignPath Foundation** signs open source programs for free. It asks for this, as of December 2026:

| It asks for | In this project |
|---|---|
| An open source license, and nothing in it that isn't open source | MIT, and the libraries in the third-party notices |
| A name that a web search finds | XNOTIX |
| A released version, and a page that says what it does | The README and the releases |
| The same product name and version in every signed file | From `Cargo.toml` and the build script (3.1) |
| Built from the source by a machine, not on somebody's PC | GitHub Actions (5.10) |
| A "Code signing policy" on the project's page, with who reviews and who approves | In the README |
| A privacy policy, or the sentence that nothing is sent without being asked for | `PRIVACY.md`, and the sentence in the README |
| Two-step sign-in for everybody on the team | A setting of each person's accounts |
| Some sign that people know and use the project | Takes time |

Only sign what comes from this source code. The widget sits inside the setup program, so the order matters: build the widget, sign it, put it into the setup program, then sign that.

## 3.24 Updates

One file, `update`, asks the website (4.6) and gets new versions. The control center shows what it finds (3.17), and the setup program does the replacing (3.21).

**Asking first.** The setup program has one page for the question. It shows once: never again after an answer, also not with a later version. A widget that nobody has asked doesn't look. "Check now" counts as a yes for that one time.

> **Look for updates?** XNOTIX can ask xeroxviper.tech once a day whether there's a new version.
> What it sends: "Only the version you have, and nothing about you or your phone. You always decide whether a new version is installed."

**When it looks**

- With the regular timer, once 24 hours have passed since the last answer. Also if the clock was set back.
- After a problem: not before 30 minutes have passed, and without a word, because nobody has asked.
- After a restart it looks once more if it has already told about a version, because it only remembers the number, not what's in it.

**The signature.** The website only says what's newest. It must not be able to decide what runs on a PC, because a website can be broken into. So each setup program carries a signature, and the key for it is never on the website. This is at the end of the file, after the program itself:

| What | Size |
|---|---|
| The version, such as 1.1.0, filled up with zeros | 16 bytes |
| The signature of everything before it: RSA with 4096 bits, PSS padding, SHA-256, salt of 32 bytes | 512 bytes |
| The letters `XNOTIXup` | 8 bytes |

Windows doesn't mind bytes at the end of a program. The key is the same one that signs the phone app (5.9), so there's only one to keep safe. The widget contains its public half, the 512 bytes of the modulus. The exponent is always 65537.

**Before it opens a new version, all of this has to be right:**

1. It came over HTTPS, also after the website sent it to another address.
2. It isn't larger than the website said, and never larger than 100 MB.
3. Its SHA-256 is the one the website said.
4. The signature fits.
5. The signed version is the one the website said, and newer than the widget's own. Otherwise somebody could offer an old version with a known weakness under a new number: that one has a good signature too.

If one of these isn't right, the file is never written to the drive.

**Installing**

1. Save the file in the temporary folder as `xnotix-update-`, the widget's process id and `.exe`.
2. Start it with `--update`, and with `--hidden` if the widget isn't showing. Use `CreateProcess` without handing on anything that's open (`bInheritHandles` off), here and for every other program that the widget or the setup program starts. Otherwise the phone stays connected to the widget that has just ended (mistake 43).
3. Allow the setup program to come to the front, because only the program in front can give that away. It opens on its working page, closes the widget, replaces it and starts it again, as in 3.21. Nobody is asked anything, because the click on "Install it" was the yes. It leaves the firewall alone, because the rule belongs to the path of the exe, and that stays the same.
4. It shows "All set" for 1.8 seconds and closes. If something went wrong, it stays open, says why and starts the old widget.
5. It deletes itself the same way as the uninstaller's copy (3.21), but only if its name starts with `xnotix-update-`. A setup program that somebody has downloaded stays.

Only the installed widget can do this. Another copy, such as one that was just built, says so and only offers the website.

**What it says when something goes wrong**

| When | Text |
|---|---|
| No answer | The website can't be reached. Check your internet connection. |
| A strange answer | The website gave an answer that XNOTIX doesn't understand. Try again later. |
| One of the five points isn't right | The file isn't a genuine version of XNOTIX, so it wasn't opened. Nothing was changed. |
| It can't be saved | The new version can't be saved. Check whether the drive is full. |
| It doesn't start | Windows didn't let the new version start. You can install it from the website instead. |

**The internet** comes from Windows too: WinHTTP, with the proxy that's set in Windows, 15 seconds to connect and 30 to wait for an answer. It calls itself `XNOTIX/` and its version. Everything runs on its own thread, so the widget keeps moving.

**Signing a release.** The script `sign-update.ps1` adds the signature, and `build.ps1` calls it when it gets a key. It refuses to sign with a key that doesn't fit the public half in `assets`, because no installed widget would take that update or any later one. For your own version, run it once with `-SaveKey`: it writes your key's public half there.

**Never lose this key and never change it.** People with an older version would have to install the next one by hand.

**A later signature from Windows (3.23)** also goes to the end of the file, so the two get in each other's way. The script refuses a file that has one. When the first signed release comes, the update's signature has to move inside of Windows' own.

**Done when** these tests pass: a signed file is accepted, and refused after changing any one byte, adding one, or with another key. The widget takes a newer version from a pretend website, and refuses one with another size, SHA-256, version or an older version that's signed properly. The request contains the version and nothing else. And the checklist in 7.6 works.

## 3.25 The version for the Microsoft Store

The Store takes setup programs only with a signature that costs money (3.23), but it signs packages in its own format, **MSIX**, for free. So the same exe also goes into such a package. It finds out by itself where it runs: Windows tells a program from a package its package's name, and any other program that it has none. XNOTIX is [in the Store](https://apps.microsoft.com/detail/9P8T60KK5GSS) since 20 December 2026, with version 1.2.11 as the first one.

| | With the setup program | From the Store |
|---|---|---|
| Installing, updating, removing | XNOTIX does it | Windows does it |
| Page **Updates** | 3.24 | "You have XNOTIX ...", "The Microsoft Store brings new versions by itself.", and the buttons **Open the Store** and **Open the website**. It never asks the website, whatever the settings say. |
| Start with Windows | An entry in the registry, with `--startup` | A startup task in the manifest, on at first. Windows tells the user about it. It can't add an option, so the widget asks Windows why it was started. |
| Firewall | A rule, after a question | A rule in the manifest, without a question. It opens the same port, but can't be limited to the own network. So the widget itself hangs up on every address that isn't in one of this PC's networks, and doesn't answer its searches. |
| Phone app | Comes along as a file | From the website. The first step of the pairing card leads there (3.15), and the **Overview** has the button **Get the app for your phone**. |
| Settings | `%APPDATA%\XNOTIX`, and the user chooses what happens to them | Windows keeps them in the package's own folder and deletes them with it. If the setup program's version has left settings, the widget goes on with those, and they stay. |

**The startup switch.** Once somebody has switched XNOTIX off in Windows' own list of startup apps, only they can switch it on again, and only there. Then the note says "You switched this off in Windows' settings. Click to open them.", and the switch opens `ms-settings:startupapps`. Asking Windows for the state takes a moment, so only do it while the page **Widget and system** shows.

**The manifest** asks for Windows 11, because nobody has tried Windows 10. It has the startup task, two firewall rules (TCP and UDP, port 45871, incoming) and the permission `runFullTrust`, which every normal desktop program in a package needs. The version's fourth number has to be 0.

**Building it.** `build-store.ps1` builds the exe, draws the pictures in all sizes from the icon, fills in the manifest, lists the pictures with `makepri` and packs everything with `makeappx`. Both tools come with the Windows SDK. The package's name and publisher come from Partner Center, after reserving the name there, through a small JSON file with `-Identity`. They have to be exactly the same, or the Store refuses the package. Without that file, the package is only good for trying it out.

```powershell
powershell -ExecutionPolicy Bypass -File windows\build-store.ps1 -Identity store-identity.json
```

**Trying it.** Windows only installs signed packages, and the Store signs last. Use Windows Sandbox: make a certificate there, trust it there, sign the package with `signtool` and install it. Everything is gone when the Sandbox closes.

**The Store's own installer.** The Store's web page hands out a small program, `XNOTIX Installer.exe`, that fetches the package. Microsoft's server makes it anew for each download: the program is always the same and signed by Microsoft, but a note about the app and an expiry time are added behind that signature, with a signature of the server. So its SHA-256 is different each time and belongs in no list. The project's website checks both signatures instead, in the browser.

**Both versions on one PC.** They share the port, the settings in `%APPDATA%\XNOTIX` and the lock that allows only one widget, so the second one only shows the first. Removing the setup program's version closes the widget, even if it's the one from the Store.

**Done when**, in the Sandbox:

- it starts from the Start menu, with the first step of the pairing card,
- a phone outside the Sandbox gets through to the port, but not when the same exe runs without the package,
- the startup switch turns off and on, and says so when Windows has switched it off,
- after a restart, a hidden widget comes back hidden,
- it goes on with the settings of the setup program's version,
- after removing it, no firewall rule is left.

---

# Part 4. How the phone and the PC talk

Both sides have to follow this exactly. The protocol's name is `xnotix-v3`. The port is **45871**, TCP for the connection and UDP for finding each other. The phone always connects to the PC, never the other way round.

## 4.1 The key

The key for AES-256-GCM is the SHA-256 of the text `xnotix-v3:` followed by the pairing code. The code is 16 upper-case symbols without dashes. On screens it's shown as `ABCD-EFGH-JKLM-NPQR`.

## 4.2 The greeting

Everything is text, one message per line, ended by a line feed.

1. The PC sends `HI `, then 16 random bytes as base64.
2. The phone answers the same way with its own random bytes.
3. The session is the PC's base64, a colon and the phone's base64.
4. From now on every line is base64 of: nonce + encrypted text + tag. The nonce is 12 new random bytes for each line, the tag 16 bytes.
5. Each line is tied to a label that isn't sent, but that both sides know:

| Lines from | Label |
|---|---|
| The phone | `xnotix-v3:phone:<session>:<number>` |
| The PC | `xnotix-v3:pc:<session>:<number>` |

The number starts at 0 and counts up separately for each direction. So nothing can be recorded and replayed, reordered or sent back.

6. The phone's first message is `hello`. If the PC can't open it, it answers with the plain line `NO` and hangs up. The phone then shows "The code doesn't match".
7. The PC answers `welcome`. Only a PC with the same code can do that, so now both sides are sure.
8. If the phone's first line doesn't start with `HI `, the widget says that the app is too old.

## 4.3 The messages

All are JSON with a `type`. Both sides ignore types and fields they don't know, so one side can be newer than the other.

**From the phone**

| Type | Fields | Meaning |
|---|---|---|
| `hello` | `device`, `version`, `test`, `state` | `device` is the phone's name, such as "Google Pixel 9". `version` is the app's version. Apps before 1.2.4 don't send it. With `test` the phone only checks the pairing and leaves. `state` is the name of the last `sync`, if the phone said goodbye after it and only has to send what's new. |
| `sync` | `keys`, `state` | Everything that's on the phone now. The widget removes the rest. Sent first, unless the PC says `resumed`. `state` is a new random name for it, 12 bytes as base64. |
| `icon` | `pkg`, `png` | An app's icon, 96 × 96, PNG as base64, once after each `sync`, before its first notification |
| `posted` | see below | A new or changed notification |
| `removed` | `key` | It's gone from the phone |
| `ping` | | The PC answers `pong` |
| `rest` | | The phone has nothing more to say and wants to sleep. The PC answers `rest`, then the phone hangs up. |

**`posted`**

| Field | Meaning |
|---|---|
| `key` | Android's key for the notification |
| `pkg`, `app` | The app's id and name |
| `title`, `text` | At most 200 and 2,000 characters |
| `time` | When it was posted, in milliseconds since 1970 |
| `group`, `summary` | The app's own group, and whether this is the summary of it |
| `ongoing`, `clearable` | |
| `alert` | It made a sound or popped up on the phone, "do not disturb" included |
| `alertOnce` | The app asked not to alert again for updates |
| `initial` | It was already there, so it isn't news |
| `messages` | Chats only: `sender`, `text`, `time` for each message, oldest first, at most 25 |
| `thread` | Chats only: the same for every notification of that conversation |
| `conversation` | Group chats: the name |
| `photo` | Chats: a picture of the person or group, 96 × 96 PNG as base64 |
| `call` | Only while a call rings: `decline`, whether the phone can decline it, and `silenced`, whether it's quiet now. These have a `photo` too, if there is one. |

**From the PC**

| Type | Fields | Meaning |
|---|---|---|
| `welcome` | `name`, `rests`, `resumed` | `name` is the PC's name, for the phone's screen. `rests` says that this widget knows phones that rest. `resumed` says that it still has everything up to the `state` from `hello`. |
| `pong` | | |
| `dismiss` | `keys`, `times` | The user cleared these, so clear them on the phone. `times` has the `time` of each. If the phone has something newer under a key, it stays. |
| `call` | `key`, `action` | `decline` or `silence` the call with this notification, if it still rings |
| `rest` | | Everything has arrived, so the phone can hang up |

**Older versions.** Both sides leave out what the other doesn't know. A widget before 1.2.12 doesn't say `rests`, so the phone stays connected to it all the time. An app before 1.2.12 never says `rest`, so the widget treats it as before.

## 4.4 Finding each other

Single UDP packets on the same port, all plain text.

- **The phone searches** when the saved address doesn't answer. It sends `xnotix-v3 FIND <random>` to everyone on the network, up to 3 times, 0.6 seconds apart. The random part is 16 bytes as base64.
- **The PC answers** `xnotix-v3 HERE <the same random text> <sealed port>`. The phone takes the sender's address, connects there and saves it.
- **The PC also calls the phone by itself**, with the word `knock` in place of the random text. It does this 1.5 seconds after it starts, 4 seconds after waking up, and every 30 seconds while it waits, at the address where the phone was last. A sleeping phone then connects at once.
- **A phone that rests is left alone** until the PC has something to say. Then the PC knocks at once and again every second. After 12 times it takes the phone for gone, says that it's waiting, and keeps the message for when the phone is back.
- The port is sealed with the pairing key and the label `xnotix-v3:here:<random text or knock>`. So another device can't pretend to be the PC.
- The PC ignores every packet that isn't a proper question.

## 4.5 The QR code

```
xnotix://pair?pc=192.168.1.20&code=ABCDEFGHJKLMNPQR
```

The port is added to the address only if it isn't 45871, with `%3A` for the colon.

## 4.6 What the website answers

All programs ask the same website, at its address followed by `/api/updates/xnotix/` and `windows`, `linux` or `android`. They add `?current=` and the version they have. Any website that answers like this will do.

| Answer | Meaning |
|---|---|
| 204, empty | There's nothing newer |
| 200, JSON | The newest version, with the values below |
| 404 | There's no version for this system |
| Anything else | A problem |

| Value | |
|---|---|
| `version` | Numbers with dots, such as 1.2.4 |
| `notes` | What's new, in Markdown. Show it as plain text: without the signs for bold and code, of links only the words, and nothing from the first table on. |
| `file` | `size` in bytes, `sha256`, and `url`, where the file is. That address may lead to another one. |
| `released`, `page` | The day, and the page about it. Neither program needs them. |

Compare versions number by number, so that 1.10 is newer than 1.9. Read at most 1 MB of the answer.

---

# Part 5. The phone app, step by step

One Kotlin file for each job. Build them in this order:

| Step | File | Job |
|---|---|---|
| 5.1 | `AndroidManifest.xml`, resources | Permissions, services, colors, icons |
| 5.2 | `PhoneNotificationService`, `ChatMessage` | Reads notifications |
| 5.3 | `LocalNetwork` | Finds the Wi-Fi network |
| 5.4 | `PcConnection`, `PcFinder`, `Pairing` | The phone's side of Part 4 |
| 5.5 | `PcLink` | Connects when there's something new, and lets the phone sleep |
| 5.6 | `HourlyCheck`, next to the notification service | Gets that service back |
| 5.7 | `MainActivity`, `Ui`, `LinkStatus` | The page |
| 5.8 | `ScanActivity` | The scanner |
| 5.11 | `Updates` | Looking for new versions, and installing them |
| 5.12 | `Calls`, `Silencer` | Calls that ring |
| 5.13 | `CallerNames`, `AddOns`, and in the add-on `CallerNameService`, `CallerWindow` | Names of unknown callers from Truecaller |

## 5.1 The manifest and resources

| Setting | Value |
|---|---|
| Package, name | `app.xnotix`, "XNOTIX" |
| Android versions | API 29 to 36 |
| Version | Name 1.2.12, code 24. **Raise the code for every version you hand out.** The add-on gets the same two (5.13). |
| Permissions | Internet, network state, wake lock, ask for no battery limit (`REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`), camera, and for updates `REQUEST_INSTALL_PACKAGES` and `POST_NOTIFICATIONS` (5.11), for calls `ANSWER_PHONE_CALLS` and `VIBRATE` (5.12). None is needed for one-time codes (5.7). |
| Camera and autofocus | Not required, because the code can be typed |
| Phone calls | `android.hardware.telephony`, not required, because tablets can use the app too |
| Companion devices | `android.software.companion_device_setup`, not required. Declares what the step for one-time codes uses. |
| `queries` | Apps with a main activity, so it can look up the names and icons of other apps |
| Backup | Off, because the pairing belongs to this phone |
| Main page | Can be opened by the launcher. It gets smaller when the keyboard opens. |
| Scanner | Only for the app itself |
| Receiver for updates | Only for the app itself and the system. Listens for `MY_PACKAGE_REPLACED`. |
| Receiver for add-ons | Only for the app itself. Gets Android's answers about adding and removing an add-on (5.13). |
| Notification service | Needs `BIND_NOTIFICATION_LISTENER_SERVICE`, so only Android can use it |
| Hourly check | Needs `BIND_JOB_SERVICE`, so only Android can use it (5.6) |

**Theme**: Android's own light and dark theme, without a title bar. The bars at the top and bottom are see-through, with dark symbols in light mode.

**Colors**

| | Light | Dark |
|---|---|---|
| Page | `#F2F2F7` | `#000000` |
| Card | `#FFFFFF` | `#1C1C1E` |
| Text | `#111113` | `#F5F5F7` |
| Secondary text | `#5F5F66` | `#A5A5AD` |
| Accent, and text on it | `#0058B8`, `#FFFFFF` | `#4DA3FF`, `#00101F` |
| Good | `#1B7F37` | `#30D158` |
| Line | `#1F3C3C43` | `#33FFFFFF` |
| Control | `#14787880` | `#3A787880` |
| While pressed | `#1F000000` | `#33FFFFFF` |

**Icons** are white line drawings on a 24 × 24 grid, 2 wide, with round ends and corners:

| Icon | Shape |
|---|---|
| PC | A screen 18 × 11 with corners 1.5, from (3, 5). A stand 3.5 high below its middle, and a foot 7 wide. |
| Bell | A dome 11 wide from (12, 4), straight sides down to 13.5, then out to a line 14.4 wide at 16.3. Below it a short arc for the clapper, 4 wide at 19.5. |
| Check | (5.5, 12.5) to (9.7, 16.7) to (18.5, 7.5) |
| Key | A ring of radius 4 around (8, 15.5). From its top right a line from (11, 12.5) to (19.5, 4), with two short teeth to the bottom right. |
| Battery | A box 15 × 8 with corners 2, from (3, 8). A line 2 high at 21, for its tip. Three lines 1 high inside, at 6.5, 10 and 13.5. |
| Call | The outline of a telephone receiver, leaning from the top left to the bottom right, from (4.5, 4.5) to (19.5, 19.5) |
| Search | A circle of radius 6 around (10.5, 10.5), and a line from (15, 15) to (19.5, 19.5) |
| Warning | A circle of radius 8.5 around (12, 12), in it a line from 7 to 13 and a dot at 17 |
| No Wi-Fi | Two arcs, 12 and 7 in radius, with a dot at (12, 18), crossed by a line from (4, 4) to (20, 20). The arcs stop where the line crosses. |
| Update | An arrow pointing down, from (12, 4) to 14.3, its head 9 wide. Below it a tray: from (5, 17) down to 20, across to 19 and up again, with a radius of 1.8. |
| Person | A circle of radius 3.75 around (12, 8.25). Below it the shoulders: a curve from (5, 19.5) up to (12, 14.8) and down again to (19, 19.5). |
| Scan | The four corners of a 16 × 16 square, each 4.5 long with a radius of 2. Inside, three 2 × 2 squares and, at the bottom right, a short slanted line. |

**The launcher icon** has two layers, on Android's 108 × 108 grid. In front is the X with its dot from 1.4, 0.128 times as large, with its middle at (52.5, 55.5), so every launcher's shape leaves it complete. Behind is the gradient of the square, without corners, because the launcher cuts them. The front layer is also the single-color icon of newer Android versions. The single parts are still told apart there, because the back card is half see-through.

The bell from the table is only used on the app's page.

## 5.2 Reading notifications

A `NotificationListenerService`. Android starts it once the user allows notification access, and calls it for every change.

- **Text**: the big text, or the lines joined with line breaks, or the short text, whichever is there first.
- **Leaves out** this app's own notifications, and the empty headers Android adds when it groups by itself (flag `0x400`). Also Android's "… is displaying over other apps", which caller ID apps such as Truecaller cause with every call. It comes from the app `android`, and its channel's id starts with `com.android.server.wm.AlertWindowNotification`, so this works in every language.
- **Use the group the app chose** (`notification.group`, together with the user and the app's id), not `sbn.groupKey`. When Android regroups by itself, `groupKey` no longer fits. Without a group, use the notification's key.
- **`alert`** is true if its importance is at least "default" and it gets through the phone's "do not disturb".
- **Chats**: read `EXTRA_MESSAGES`. For each message, the sender is the person's name, or the older "sender" text. Leave out messages without text, and your own replies. Those have no sender, or the same person as `EXTRA_MESSAGING_PERSON`. Keep the last 25.
- **`thread`** is the user plus the conversation's `shortcutId`, or the notification's key without one. Some apps use a new notification for the same conversation.
- **Photo**: the notification's large icon, or the picture of the last sender. It can belong to an app that doesn't let others read it, so be ready for an error.
- **Icons** are drawn as full squares of 96 × 96. For adaptive icons both layers are drawn larger, by a quarter on each side, because the PC rounds the corners itself.
- **If Android lets go of the service**, ask for it back with `requestRebind`.

## 5.3 The local network

Picks the Wi-Fi or cable network directly, never a VPN or mobile data, and binds the socket to it. Otherwise a VPN takes the connection and the PC can't be reached.

It also works out the address that reaches everyone, such as 192.168.1.255: the phone's own address with every bit after the network's part set to 1.

## 5.4 Connection, finder and pairing

The phone's side of Part 4.

- 5 seconds to connect and 5 seconds for each answer in the greeting. Then no time limit, because 5.5 checks whether the PC is still there. Lines up to 64 KB.
- Three kinds of failure: not on Wi-Fi, wrong code, and everything else. The page shows each differently.
- A separate thread listens for calls from the PC on UDP port 45871 the whole time.
- The pairing (address and code) is saved in the app's private storage. Codes are accepted with or without dashes, in upper or lower case.
- A QR link counts only if it starts with `xnotix://pair` and has an address and a code of 16 symbols.

**Done when** the app connects to the widget, a wrong code says so, and it finds the PC by itself after you type a wrong address with the right code.

## 5.5 Connecting only when there's something new

This is the most important part of the app. **The phone sleeps most of the time, and the app with it.** Android wakes the app for every notification by itself, so nothing has to run or stay connected in between.

| | |
|---|---|
| It connects when | a notification comes, changes or goes, the PC knocks (4.4), Wi-Fi comes back, Android starts the notification service, or somebody opens the app's page. If the last try failed, also when the screen turns on or the phone is unlocked. |
| It hangs up | after 5 quiet seconds, because messages often come in twos and threes. Not while a call rings (5.12), because the PC may still want to decline it. |
| The goodbye | It says `rest` and waits up to 10 seconds for the same answer. Then the PC has everything. |
| The next time | Only what's new goes out, if the goodbye worked and the PC still knows the `state`. Otherwise `sync` and everything that's showing, oldest first. |
| Nobody there | Three more tries, after 1, 2 and 4 seconds, then it sleeps. Without Wi-Fi it sleeps at once. The moments from the first row wake it again. |
| Wake lock | 15 seconds per action, so the phone doesn't fall asleep halfway. 0.1 seconds once there's nothing left to do. |

- One thread connects, sends and waits. A second one reads. Notifications wait in a queue between them.
- **Nothing may get lost at the edges.** What comes during the goodbye stays in the queue, and the next connection starts at once. Adding to the queue and ending the connection need the same lock.
- After any end without a goodbye, forget the `state`. Then everything goes out again.
- **Missed notifications**: those posted after the PC was last heard, and less than 10 minutes ago, are sent as news (`initial` is false), so they still pop up. Save that time at every goodbye: Android may end the app while it rests, and start it for the next notification.
- If the Wi-Fi it uses goes away, it closes the connection at once instead of waiting.
- If the saved address fails, it searches the network (4.4) and saves what it finds. But not if the user has paired with another PC in the meantime.
- `dismiss` compares the time of what's showing now with the one in the message, and leaves anything newer.

**With an older widget**, which doesn't say `rests`, the connection stays open. **Normal timers stand still while a phone sleeps**, so a connection that only uses them dies without anyone noticing. While awake, send a `ping` after 60 quiet seconds, and connect again without an answer within 10. While asleep, do the same with an alarm every 5 minutes (`setExactAndAllowWhileIdle`, or `setAndAllowWhileIdle` without permission). Use the clock that keeps counting during sleep (`elapsedRealtime`).

**Done when** all rows of the table in 7.3 work, above all the ones with a sleeping phone, and the phone's own list of apps that are active in the background doesn't have XNOTIX in it.

## 5.6 Getting the notification service back

Some phones stop the notification service to save battery and don't start it again. While the app runs, it asks for it back by itself (5.2). For the case that the whole app was ended, a job for Android's `JobScheduler` looks once an hour whether the service is there, and asks with `requestRebind` if not. That takes a moment and shows nowhere. The daily look for updates (5.11) uses it too.

**Two things that this app must not do again:**

- **An accessibility service only to stay alive.** Up to 1.2.11 there was one, because Android doesn't stop an app that has one. It did nothing else, but Android warns that such a service can control the phone, and newer versions of Android limit them more and more.
- **A foreground service.** It was tried right after that and kept the connection just as well. But the phone then lists the app as active in the background all the time, with a button to stop it, and shows a notification that never goes. For something that has nothing to do most of the time, that's wrong.

Only the add-on for Truecaller has an accessibility service, which may read windows (5.13). It isn't there to keep the app alive.

## 5.7 The page

One scrolling page, at most 560 dp wide, with 16 dp at the sides. Everything is built in code. dp are Android's units for sizes, sp the ones for text.

**From top to bottom**

1. "XNOTIX", 32 sp bold, 20 from the top.
2. **The status card**, 16 below, with 20 free inside at the sides, 6 at the top and 22 at the bottom. A 76 dp colored disc with a white icon, 19 inside, in a space 136 high. A title of 22 sp bold and 4 below it a line of 15 sp, both centered. 16 below that "Try now", while it's paired but neither connected nor resting. It tries at once and says "Trying…" for 3 seconds.
3. **The new version**, 12 below, only while there is one (5.11). Its name in 18 sp bold, a line of 14 sp in the secondary color, what's new in 14 sp 12 below, where longer lines continue under the text and not under the dot, and 16 below that the button "Update". While it loads, a progress bar takes the button's place.
4. **Setup**, 26 below. Three rows, and up to three more depending on the phone, at least 70 high, 16 free inside at the sides and 12 at the top and bottom, with a 32 dp badge (corners 9, icon 6 inside), a title of 16 sp, a note of 13 sp, and on the right "Turn on" or a green check mark of 24. The texts start 14 after the badge. Between the rows are lines that start at 62.
5. A note about restricted settings, until the first step is done: "Does Android say that a setting is restricted? Open the app's info, tap the three dots at the top and choose Allow restricted settings. Then try again." With the text button "Open app info".
6. **Your PC**, 26 below. A blue badge with the PC icon, its name and address, "Scan QR code" (or "Pair with another PC" once it's paired), and "Enter the code by hand", which folds out two fields. The scan button is the main one only until it's paired, and again if the code doesn't match.
7. The version, 22 below, centered in 13 sp, and the text button "Check for updates" (5.11).

| Part | Look |
|---|---|
| Card | Corners 22 |
| Heading | 13 sp bold, secondary color, 16 further in, 8 above its card |
| Button | At least 50 high, corners 25, text 16 sp bold, an icon of 20 before it. The main one is in the accent color, others in the control color with accent-colored text. |
| Text button | 15 sp bold, accent color, 48 high |
| "Turn on" | 14 sp bold on the accent color, corners 17 |
| Field | 16 sp, control color, corners 12, its name above it in 13 sp |
| Line spacing | 1.1 |

**The status**

| State | Icon, color | Title | Text |
|---|---|---|---|
| Not paired | PC, blue | Pair with your PC | Scan the QR code that your PC shows. |
| No access | bell, orange | One step left | Turn on Read notifications below. |
| Resting | check, green | Ready | New notifications show on {PC}. |
| Connected | check, green | Connected | Your notifications show on {PC}. |
| No Wi-Fi | Wi-Fi off, orange | Not on Wi-Fi | Your phone connects by itself when Wi-Fi is back. |
| Wrong code | warning, orange | The code doesn't match | Scan the QR code on your PC again. |
| Otherwise | search, blue | Looking for your PC | Connects by itself when the PC is on and on the same network. |

The first state that fits counts, from top to bottom. Colors: blue `0xFF0A6ED1`, green `0xFF23813C`, orange `0xFFC85A00`. The title is in the good color when connected or resting. Opening the page connects once, so "Connected" shows for 5 seconds and then "Ready". That also shows at once if the PC isn't there.

While it's looking, two rings spread from the disc: to 1.75 times its size, from 35% to invisible, 2.2 seconds each, the second 1.1 seconds later. Not if animations are off on the phone. Other changes on the page take 220 ms.

**The steps**

| Step | Badge | Note when off, then on | Opens |
|---|---|---|---|
| Read notifications | bell, `0xFFD0342C` | Needed to show them on your PC, then New notifications go to your PC | Notification access |
| Run while the phone sleeps | battery, `0xFF23813C` | Android may pause the app when the screen is off, then No battery limit | Android's question about battery limits |
| Show one-time codes | key, `0xFF0E7C86` | Android hides messages with codes from this app, then Messages with codes show on your PC | Our own explanation first, then Android's question |
| Decline calls | receiver, `0xFFC85A00` | Some phones need this before your PC can decline, then Your PC can decline a call that's ringing | Our own explanation first, then Android's question |
| Names from Truecaller | person, `0xFFC2257A` | With an add-on, your PC shows who an unknown caller is, then Unknown callers show with their name on your PC. Its button says "Get it" until the add-on is in. | Our own explanation first, then the add-on, then Accessibility (5.13) |

A few phones leave out single settings pages. Then open Settings itself.

**Our own explanation** comes first wherever Android's own question sounds alarming or doesn't say what it's for.

**One-time codes** need a step of their own. Since Android 15, a message with a code reaches apps that read notifications only as "Sensitive notification content hidden". Android makes an exception for apps that the user has linked with a companion device, such as a watch.

- Show the step only on Android 15 (API 35) and newer, and only if the phone has the companion device feature. It's optional and off at first, because it lifts a protection. The user has to decide that.
- Ask with Android's `CompanionDeviceManager` and a filter for Wi-Fi devices. Android shows a list of the Wi-Fi networks nearby and the user chooses their own. It needs no Bluetooth and no extra permission. Nothing else is done with that link.
- A link without any device (`setSelfManaged`) would fit better, because the app could show the PC's name. But only apps that come with the phone may use it.
- Android only checks what an app may see when it starts the notification service. So let go of the service after every change (`requestUnbind`) and ask for it back (5.2). Otherwise the codes stay hidden until the next restart.
- The step is on if there is a link. Saying no, going back or finding no Wi-Fi needs no message from the app, because Android's window says enough.
- The link stays after an update of the app and after a restart of the phone.

> Android hides messages with one-time codes from other apps, because a code can let somebody sign in as you.
>
> XNOTIX sends them only to your own PC, and encrypted. But anyone who can see your PC's screen can see them too.
>
> Android allows this for apps that are linked with a device. It doesn't offer PCs there, so choose your own Wi-Fi on the next screen. Nothing about your Wi-Fi changes.

Title "Show one-time codes", buttons "Continue" and "Not now". Once it's on, tapping the step says: "Messages with one-time codes show on your PC. If you turn this off, Android hides their text from XNOTIX again." with "Keep it on" and "Turn off", which removes the link. If Android refuses to ask at all: "That didn't work", "Android couldn't link the app. Check that Wi-Fi is on, then try again."

**Decline calls** only shows on devices that can make phone calls. It's optional, because many phone apps don't need it (5.12). The explanation, with "Continue" and "Not now":

> When a call comes in, your PC shows who's calling. With many apps it can also decline the call already. If the button Decline is missing on your PC, turn this on.
>
> Android calls this permission "make and manage phone calls". XNOTIX uses it only to decline a call that's ringing, and only when you press Decline. It never calls anyone and can't hear your calls.

After two times no, Android doesn't ask any more but says no by itself at once. So if the answer takes less than 0.4 s, open the app's info instead. Once it's on, tapping the step says: "When a call comes in, your PC shows it with a button to decline it. To turn this off, take the Phone permission back in the app's info." with "Keep it on" and "App info".

**Names from Truecaller** shows below Decline calls, only while Truecaller is on the phone or the add-on is in. Its texts and dialogs are in 5.13.

**The PC card**

| When | It says |
|---|---|
| No PC yet | No PC yet. On your PC, right-click the XNOTIX icon next to the clock and choose Pair a phone. |
| Fields | "PC address" (Such as 192.168.1.20), "Pairing code" (16 letters and numbers), button "Save and connect" |
| While testing | Connecting… |
| Paired | Paired. Your notifications now show on your PC. |
| Paired without access | Paired. Turn on Read notifications above to see them on your PC. |
| No address | Enter the PC address shown on your PC. |
| Code too short or long | The pairing code has 16 letters and numbers. Check it and try again. |
| Not on Wi-Fi | Connect your phone to Wi-Fi, then try again. |
| Wrong code | The PC refused the pairing code. Check it and try again. |
| Not reachable | Couldn't reach the PC. Check the address, that both are on the same network, and that Windows Firewall allows XNOTIX. |
| Camera not allowed | To scan, allow the camera for XNOTIX in its app info. You can also enter the code by hand. |

After scanning or saving, the app tests the pairing with a short connection (`hello` with `test`), so the answer comes at once. Then it connects for real.

**For screen readers**: the headings are headings, the rows and buttons are buttons, each step is read as its title, on or off, and its note, changes of the status are read out, and the disc with its rings is left out.

## 5.8 The scanner

- The camera fills the screen without stretching. Outside the scan area it's darkened by half. The area is 72% of the shorter side, centered at 43% of the height.
- Four white corners show the area: lines 5 wide with round ends, each 42% of half the area long, with a radius of 22% of that half.
- At the bottom, "Point your phone at the QR code on your PC" and "Cancel", white on black at 72%, corners 22 and 24.
- Uses Android's older camera functions on purpose: the newer ones need several times the code for the same thing.
- Picks the preview size nearest to 1280 × 720, with continuous autofocus, and checks one picture at a time. It reads the whole picture, not only the area.
- It only accepts our own link. For the code that only opens the website (3.15) it says "That code is for getting this app. On your PC, click "I have the app" and scan the next one.", and for any other one "That's a different QR code. Use the one in the widget on your PC."
- If the camera can't be opened: "The camera isn't available. Another app may be using it."

## 5.9 Building the APK

Write a small PowerShell script that calls the Android tools directly. It needs no Gradle and downloads nothing.

| Step | Tool | What it does |
|---|---|---|
| 1 | `aapt2 compile` | The resources |
| 2 | `aapt2 link` | Joins them with the manifest into a first APK, and writes the resource names as Java |
| 3 | `javac --release 17` | Those resource names |
| 4 | The Kotlin compiler in Android Studio (`plugins\Kotlin\kotlinc`) | The app, against `android.jar`, ZXing and the resource names, for JVM 17. Start its jar with Java directly, because the bundled `kotlinc.bat` can't find its own files. |
| 5 | `d8 --release --min-api 29` | Turns the app, the Kotlin library and ZXing into Android's format. It prints thousands of harmless warnings about Kotlin metadata, so send them to a log. |
| 6 | Any zip function | Puts the `classes.dex` files into the APK |
| 7 | `zipalign -f 4` | Aligns it |
| 8 | `keytool`, only the first time | Makes a signing key |
| 9 | `apksigner` | Signs it |

Java comes with Android Studio (`jbr`). `aapt2`, `d8`, `zipalign` and `apksigner` are in the SDK's build tools. Stop at the first step that fails. The script looks for Android Studio and the SDK in the usual places and in `ANDROID_HOME`, and takes other ones as options. A PC without Android Studio can give it a Java and a Kotlin compiler instead, with `-Java` and `-Kotlin`. It puts the finished `XNOTIX.apk` into `dist`.

**Add-ons.** After the app, the script builds every folder in `android\addons` as an add-on (5.13), with the same key:

1. Compile its resources, as in step 1.
2. Link them with its manifest against `android.jar` **and the app's first APK from step 2**, so it may use the app's resources. Give its resources their own number, `0x80`, because the app's have `0x7f`. Take the version code and name from the app's manifest: Android refuses an add-on with other ones.
3. Compile its Kotlin against `android.jar` and the app's compiled classes.
4. Turn only its own classes into Android's format. Give d8 the app's classes and the Kotlin library as a classpath, but not as input: the app brings them already, and twice the same class breaks the app.
5. Put the `classes.dex` into it, align it and sign it as in steps 6 to 9. It's called `XNOTIX-` plus the folder's name, with a capital first letter, plus `-addon.apk`, so `XNOTIX-Truecaller-addon.apk`.

**Keep the signing key.** Android only installs an update that's signed with the same key. With a new key, users have to uninstall the old app first, and lose the pairing. Without a key of your own, the script makes a test key, `android\debug.keystore`. For an app that you give to others, use your own one with `-Keystore` and keep it outside the project: whoever has it can make updates in your name.

## 5.10 Building on GitHub

A workflow builds everything on a clean Windows machine at GitHub, for every change and every pull request. So people can see that the programs come from this source code, and a forgotten file shows at once. It takes these steps:

1. Get the source code.
2. Get the Kotlin compiler 2.3.10 from its own release page, and stop if its SHA-256 isn't the known one. Java 21, the Android SDK and Rust's installer are already on GitHub's machine.
3. Build the phone app (5.9).
4. Switch Rust to the host from 2.1, and build the widget and the setup program (3.21).
5. Run the widget's tests. The names of failed ones also show on the build's own page, because only people who are signed in can read the whole log.
6. Keep the files from `dist` for 14 days, so anybody can look at them: the app, its add-ons and the setup program.

The workflow may only read the project. It uses GitHub's own actions and no others. There's no signing key on GitHub: the phone app from there has a test key, so it's for trying out and not for giving to others.

## 5.11 Updates

One file, `Updates`, does for the phone what 3.24 does for the PC. Android does most of the checking.

**Asking first.** The step **Look for updates** is off at first. Turning it on opens a question:

> **Look for updates.** XNOTIX can ask xeroxviper.tech once a day whether there's a new version. It sends only the version you have, and nothing about you, your phone or your notifications.
> When there is one, XNOTIX tells you. You always decide whether to install it.

The answers are "Yes, once a day" and "Not now". After the yes, Android 13 and newer ask whether the app may show notifications. With a no, the new version still shows on the page. Tapping the step again offers to turn it off.

**When it looks**: with the checks from 5.5, when the last answer is older than 24 hours, and when the page opens. After a problem, not for 30 minutes. At the end of the page is the version, and "Check for updates" for looking right now.

**A new version** shows in two places: in a notification, once for each version ("XNOTIX 1.2.4 is here", "Tap to see what's new."), and as a card below the status: its name, the two sizes and versions, what's new in at most 8 lines, and the button "Update".

**Installing**

1. Android wants the user to allow once that this app installs apps. Explain it first, then open that page of the settings. When the user comes back and it's allowed, go on by itself.
2. Open a session of Android's `PackageInstaller` with the app's own id and the size. With the id set, Android refuses any other app.
3. Write the file straight into the session while it arrives, and compute its SHA-256. If it's larger than announced or the SHA-256 is another one, throw the session away.
4. If the app has add-ons, download the one for the new version into the same session too, from the same place as in 5.13. A new version drops every add-on that it doesn't bring along, so without this an update would quietly turn the names off. If one can't be downloaded, install the app without it: the step then offers it again.
5. Hand it over. Android asks "Update this app?" in its own window. It only replaces an app with one that's signed with the same key, and never with an older one. So there's no signature to check here.
6. Android ends the app while it replaces it. That looks like a crash, so the card says before it: "Android asks you now. The app closes while it updates." Afterwards the new version shows the notification "XNOTIX is now version 1.2.4", "Your notifications keep going to your PC."

Android tells about its question and the result through a receiver that only the app itself and the system can reach. The result of a success reaches nobody, because the old app is gone by then. So the new one listens for `MY_PACKAGE_REPLACED`.

The access to notifications, the battery limit and the pairing all stay. The phone connects again within a second or two.

**What it says when something goes wrong**: the first two texts from 3.24, and

| When | Text |
|---|---|
| Another file than announced, or Android says it's another key or a broken file | The file isn't a genuine version of XNOTIX, so it wasn't installed. Nothing was changed. |
| No room | There isn't enough room on your phone. |
| Android refuses | Android didn't install it: {what Android says} |
| The session can't be used | Android doesn't allow installing it. You can get the new version from xeroxviper.tech instead. |
| The user says no to Android's question | Nothing. The card goes back to how it was. |

**Done when** the last part of 7.6 works.

---

## 5.12 Calls

**What's a call that rings?** Only its notification says so. There are two kinds:

- **Newer apps** use Android's own style for calls. It says whether the call is coming in or already going on, who's calling, and how to decline.
- **Samsung's phone app says "ongoing" while a call still comes in**, and offers only one button, "Hang up". So believe "incoming" from every app, but "ongoing" and "screening" only from apps that aren't the phone app. Google's phone app says it right, so a virtual phone never shows this mistake.
- **Other apps** only say that the notification is about a call, if anything. Then Android's sound mode tells the rest, together with where the notification comes from. "From the phone app" below means: it's ongoing, and its app is the phone's standard phone app or Samsung's separate app for calls, whose id ends in `.incallui`.

| Sound mode | It rings if |
|---|---|
| Ringtone | The notification is about a call, or comes from the phone app, or is ongoing, may cover the screen and isn't an alarm |
| Normal | Nobody has answered it yet, and: from the phone app, it's a silent call (below). From any other app, it's about a call and may cover the screen |
| In a call, in communication | Never. Remember it as answered until its notification goes, because right after a call the mode is normal again |
| Any other | Never |

**A silent call:** on vibrate or silent, Android leaves the mode at normal while the phone rings. So a notification from the phone app counts as ringing then too, but only between 1.5 s and 2 min after it first showed. The wait is needed because a call that somebody makes on the phone also begins in the normal mode, and because with sound the mode can take up to a second to change. Look again after 1.5 s and after 2 min, since nothing else may happen then. A phone app can also keep other notifications there, so it must come from Samsung's app for calls, be about a call, or have at least two buttons. During the first 1.5 s nobody can say what it is, so don't send it to the PC yet. Send it as soon as the mode changes or the time is over. Otherwise the PC shows an ordinary card first, and the ringing call only after it.

The notification doesn't always change when the ringing ends. So listen for changes of the sound mode too (Android 12 and newer), and send the notification again if the answer is different now.

**Alerts**: a call counts as one, however important its notification is, unless the phone's "do not disturb" holds it back.

**Decline**

1. Use the app's own way, if its notification has one. It needs no permission, and works for calls in other apps too.
2. Otherwise end the call with Android's `TelecomManager`, if the user allowed it (5.7). Not during another call, because Android could end that one.
3. Otherwise press the phone app's own "Hang up", if it has that instead (Samsung).
4. Otherwise say to the PC that declining isn't possible. Then there's no button.

Look first whether the call still rings. If it was answered a moment ago, "decline" must not end it.

**Silence** is harder than it looks. Only the phone app may tell Android to stop the ringtone.

- **Don't use the listener's hint** for turning off call effects. Android takes it, but the phone's own ringtone plays on.
- Mute the volume of ringtones instead. An app that reads notifications may do that. Only if the phone isn't on silent or vibrate already.
- A vibration ends when another one of the same kind begins. So begin one for a ringtone that has no strength and repeats, and end it after 0.3 s.
- Unmute 1 s after the call stops ringing, because the ringtone can end a little later than the notification.
- **The volume stays muted if the app ends.** A phone that never rings again would be the worst mistake this app could make. So save that it's muted before muting, and unmute whenever the notification service starts or stops.
- If the user changes between sound, vibrate and silent meanwhile, leave it the way they want it.
- Tell the PC "silenced" only once it's really quiet.

**Done when** the tests in 7.3 pass, also the one where the app crashes in the middle.

## 5.13 Names from Truecaller

**Why an add-on.** Truecaller shows the name it found for an unknown number in a window of its own, over the call. It doesn't put that name into a notification and doesn't share it with other apps. Reading it needs an accessibility service that may read windows, and the app promises that it can't read the screen. So reading lives in an add-on, which only exists on phones whose user asked for it.

The add-on is an Android **feature split**: an extra piece of the same app, with the same id, signature and version, which Android installs into the app. There's no second app, no second icon, and it runs in the app's own process. Google Play has strict rules for accessibility services, so app and add-on are meant to be installed directly. Its manifest says the package `app.xnotix`, the split name `truecaller`, that it's a feature split, and has one service:

| Setting | Value |
|---|---|
| Name | "XNOTIX: names from Truecaller" |
| Permission | `BIND_ACCESSIBILITY_SERVICE`, not exported |
| Events | None. It isn't told what happens on the screen and looks by itself, only when the app asks. |
| May read windows | Yes |
| Apps | Only `com.truecaller` |
| Summary | Shows on your PC who an unknown caller is |
| Description | "When a number calls that isn't in your contacts, XNOTIX reads the name from Truecaller's window and shows it on your PC." Then "It only looks while such a call rings, and only reads Truecaller's window. It can't see what you type and doesn't tap for you." and "This add-on isn't made by Truecaller." |

**The app's side** (`CallerNames`) knows whether Truecaller is on the phone and enabled, whether the add-on is in (the app's list of split names) and whether its service is on (Android's list of enabled accessibility services). When the service starts, it hands the app a small hook with three jobs: look for a number, stop looking, turn itself off. The app never names the add-on's classes, so it runs the same without it.

**When to look.** Only for a call that rings (5.12), from the phone app, whose title is a number: no letters and at least 3 digits. A caller from the contacts has a name there already and is never looked up. Stop when it doesn't ring any more or its notification goes, and forget the name then.

**How to look**

1. Only while looking, ask Android for the windows that can be used, the views' ids and the views that aren't important. Take that back afterwards, so the service sees nothing in between.
2. Look every 300 ms for the first 10 s, then once a second, for at most 2 minutes.
3. Read only windows of the system's type whose content belongs to `com.truecaller`, because that's how its window over the call shows. On Android 13 and newer, ask for fresh content each time and clear the cache, because the window fills bit by bit.
4. Read at most 400 parts of it. Of each line keep the text, the view's id, whether it's a button, where it is from the top and how big the text is. Android 11 and newer say the size. Before, take the line's height divided by 1.33.

**Which line is the name**

1. If the window shows a phone number with at least 7 digits, and no `:` or `/` in it, that isn't the one that rings, the window still belongs to the call before. Ignore it. Two numbers are the same if all their digits are, or the last 7. Count digits of every script, such as Bengali ones.
2. Of the lines that aren't buttons and have 2 to 80 characters, prefer those whose id says "name", but not app, company, brand, user, network, carrier or sim.
3. Take the biggest, and of equal ones the highest. Skip labels such as "Truecaller", "Identified by Truecaller", "Searching…", "Loading…", "Incoming call", "Unknown", "Unknown number", "Unknown caller", "Private number" and "Hidden number".
4. If it has no letters, it's the number, and there's no name yet.
5. A name only counts when two looks in a row find the same one.

**What the PC gets.** The app keeps the name for the call and sends the call's notification again: the title becomes the name, and the text "Incoming call · {number}", then a new line with "Name from Truecaller". Keep the number as the phone app wrote it: Samsung puts direction marks around it. The widget needs no change, because a ringing card changes in place. After answering, the name stays, with "Ongoing call · {number}".

**Getting the add-on** (`AddOns`)

- Its address is the release of the app's own version on GitHub: `https://github.com/{owner}/{repository}/releases/download/v{version}/XNOTIX-Truecaller-addon.apk`. So every release must carry the add-on, built in the same run as the app, or **Get it** fails for everybody with that version.
- Download it into memory first, at most 5 MB, and check that it's as long as announced. Then open a session of Android's `PackageInstaller` that keeps what's installed (inherit existing), with the app's own id. On Android 14 and newer, ask Android not to end the app. Write the file into it and hand it over. Android asks "Update this app?", the same as for updates.
- Before that, the app needs the permission to install apps, explained as in 5.11 with the title "Allow add-ons".
- **Removing** is a session of the same kind that removes the split `truecaller`.

**Texts**

The step's note: "With an add-on, your PC shows who an unknown caller is" with the button "Get it", "Getting the add-on…" while it loads, "Turn on the add-on to see who an unknown caller is" once it's in, and with a check mark "Unknown callers show with their name on your PC".

| Tapping the step | Dialog "Names from Truecaller" | Buttons |
|---|---|---|
| Without the add-on | If you use Truecaller, your PC can show who an unknown caller is, with the name that Truecaller finds. For that, XNOTIX adds a small add-on to itself, from the project's releases on GitHub. Android asks you first. You can remove it again here. | "Add it", "Not now" |
| Add-on in, service off. Also opens by itself right after adding. | The add-on reads the name from Truecaller's window, because Truecaller doesn't share names with other apps. It uses an accessibility service for that. It only looks while a number rings that isn't in your contacts, and only reads Truecaller's window. The name goes to your PC and nowhere else. On the next screen, open "XNOTIX: names from Truecaller" and turn it on. Samsung phones list it under Installed apps. | "Continue" (accessibility settings), "Not now", "Remove add-on" |
| Service on | When a number calls that isn't in your contacts, your PC shows the name that Truecaller finds for it. | "Keep it on", "Turn off" (the service turns itself off), "Remove add-on" |

| When | The step's note says |
|---|---|
| No internet, or no add-on in the release | The add-on can't be downloaded. Check your internet connection and try again. |
| The session can't be used | Android doesn't allow it. |
| No room | There isn't enough room on your phone. |
| Another version or another key | The add-on doesn't fit this version of XNOTIX. Check for updates, then try again. |
| Android refuses otherwise | Android didn't install it: {what Android says} |
| The user says no to Android's question | Nothing. |

**Done when** the checks in 7.7 pass.

---

# Part 6. Installing and first start

## 6.1 On the PC

**With the setup program** (3.21):

1. Start `XNOTIX-Setup.exe`. On another PC, Windows may say it doesn't know the program, because it isn't signed (Part 9): choose **More info**, then **Run anyway**.
2. Click **Install**, and say whether it may look for updates (3.24). Windows asks once for permission, for the firewall.
3. Click **Open XNOTIX**.

To update, click **Install it** on the Updates page of the control center, or start the newer setup program. Versions before 1.1.0 can only do the second. To remove it, use Windows' own list: Settings, Apps, Installed apps.

**Without installing**, such as while building it:

1. Copy the exe from 3.20 into a folder where it can stay.
2. Start it.
3. Windows asks about the network. Allow it. If your network is set to "Public" in Windows, allow public networks too. Otherwise the phone can't reach the PC.
4. **Always keep the exe at the same path.** The firewall's permission belongs to the path.
5. Optional: turn on "Start with Windows" under "Widget and system".

## 6.2 On the phone

1. Copy the APK to the phone and open it. Allow installing from that source if Android asks.
2. On the PC, click **I have the app** in the widget. On the phone, open XNOTIX, tap **Scan QR code** and point it at the widget.
3. Turn on the setup steps. **Show one-time codes** is there on Android 15 and newer, and is up to you, like **Decline calls** and **Look for updates**.
4. If Android says a setting is **restricted** (Android 13 and newer, for apps that aren't from a store): open the app's info, tap the three dots at the top, choose **Allow restricted settings**, and try again.
5. On Samsung, Xiaomi, Oppo and similar phones, also allow it to run in the background in their own battery settings.

After **Force stop**, Android 17 starts the notification service again by itself within seconds. If nothing arrives on an older version, open the app once. The add-on for Truecaller has to be turned on again by hand, because Android turns its accessibility service off.

---

# Part 7. Testing

## 7.1 Without a phone

**Make a pretend phone**: a small script in any language with encryption built in, such as Node.js or Python. It follows Part 4 from the phone's side, and takes commands while it runs, for example over a local web address. A simple one, for trying things out, is in `tools\demo-phone.js`. The one used for the tests can do more:

| Command | What it does |
|---|---|
| Connect | Greets, sends `sync`, icons and everything that's showing. Also with a wrong code, with only `test`, or like an old app that doesn't say `HI `. |
| Post | Sends one notification with any fields |
| Say | Adds a message to a chat and sends the whole chat again, like real chat apps do |
| Remove | Takes a notification away, as if it was cleared on the phone |
| Drop | Loses the connection without saying goodbye |
| Call | Lets the phone ring. Answer picks up there, Miss ends it. |
| Showing | Says what's left, to check that clearing arrived |

It answers every `dismiss` with `removed`, and can be told not to, to try out a missed "clear".

**Only use made-up notifications.** These cover most rules:

- Three messages from one app, plus its summary "3 new messages"
- Two chats and a group chat in one app, with photos and the name "Family (4 messages)"
- A long text, a text without a title, and one in another script with emoji
- Music that's ongoing and can't be cleared
- One without any title and text, which must never show
- An app whose icon can't be read, so its first letter shows

**Use a test copy of the widget** with its own port and settings, so it can't disturb a real one:

```powershell
Set-Content code.txt ABCDEFGHJKLMNPQR -NoNewline
```
```powershell
$test = Start-Process windows\target\x86_64-pc-windows-gnullvm\release\XNOTIX.exe "--local --port 45999 --data test-data --import-code code.txt" -PassThru
```

Stop it by its process id, or with Quit in the menu of its own icon next to the clock:

```powershell
Stop-Process -Id $test.Id
```

**Never stop it by name.** The installed widget has the same name, so that also ends the one somebody is using, and every other test that's running.

**To test without seeing it**, for example while somebody uses the PC:

- Add `--at -1400,0`, which puts the windows outside the screen.
- Build that copy with the feature `snapshots` from 2.4. Let the widget answer the window message `WM_APP + 30` by writing two files into its `--data` folder: what that window shows, as pixels, and how long each frame took.
- The names and places of everything on screen can be read with Windows UI Automation, like a screen reader does.
- Clicks and swipes can be sent to the window as messages, so they never touch the real pointer.

## 7.2 Checklist for the widget

Check everything in light and in dark.

- [ ] 1 or 2 notifications: separate cards. 3: one stack with "2 more".
- [ ] Never paired: the widget shows how to get the phone app. A phone's camera opens the page. "I have the app" shows the pairing code, "Get the app" goes back, and "Pair a phone" in the menu goes straight to the pairing code.
- [ ] Click the stack: it fans out, one stack per app, and the three buttons slide in. Esc folds it.
- [ ] No header and no buttons while the stack is closed.
- [ ] Click an app's stack: its cards fan out under a heading. "Show less" closes it.
- [ ] Two chats in one app, grouped by conversation: two stacks.
- [ ] "3 new messages" from the app never shows next to the messages themselves.
- [ ] Swipe a card far left: gone here and on the phone. The same to the right.
- [ ] A short swipe shows "Clear", on the right after a swipe left and on the left after a swipe right. Pressing it clears the card.
- [ ] A quick flick and two fingers on a touchpad clear in both directions too.
- [ ] Swipe the closed stack to either side, or click ×: only offers "Clear All".
- [ ] A music notification can't be swiped away to either side.
- [ ] Clear all needs two clicks, and goes back to × after 4 seconds.
- [ ] Clear something while the phone is away. When it's back, it's cleared there too.
- [ ] Drag a card up or down: the widget moves, and is there again after a restart.
- [ ] Turn on "Lock position": dragging a card or a button doesn't move the widget and doesn't open the stack. Clicking and swiping still work. It's still locked after a restart, and the menu of the icon next to the clock can unlock it.
- [ ] Two new messages from one person: one pop-up with the newer one.
- [ ] Pop-ups wait under the pointer, and leave after 6 seconds without it, also when it only rests where one appears.
- [ ] A video in full screen: pop-ups show over it, and not any more once that's switched off.
- [ ] Click through all pages of the control center without moving the mouse in between, also from Overview and Quiet time, which have a text field: each page shows at once.
- [ ] Sign out and in with the widget showing, and once more with it hidden: it's the way it was.
- [ ] A code message has a "Copy 123456" button. It copies and says "Copied", in a pop-up, in a closed stack and in an open one.
- [ ] Another program holds the clipboard: for a moment, the button still copies. For longer, it says "Try again", and works once the clipboard is free.
- [ ] Give the phone a name: the status, the empty widget and the tooltip next to the clock use it, also after a restart and after "Reset all settings". Empty the field: the phone's own name is back. Connect another phone: it has its own name.
- [ ] Put the pop-ups in all nine places, with other distances and another width: the stack doesn't move by a pixel. Then the same with the stack: the pop-up doesn't move.
- [ ] Stack in the bottom row: it opens upwards, and its lowest card stays where it is. In the middle row it stays centered. With more cards than fit, it scrolls.
- [ ] Drag the stack from the bottom row: it stays under the pointer, and is there again after a restart.
- [ ] A call: a pop-up with both buttons that stays until it stops ringing, also when other notifications arrive. Decline and Silence reach the phone.
- [ ] Decline one call, then get another: its button says "Decline", not "Try again".
- [ ] A phone that doesn't react to Decline: "Declining…", and after 4 seconds "Try again".
- [ ] Answer on the phone: the pop-up goes, and the call is under "Ongoing".
- [ ] A call with the widget kept on top: it's the first card there, and there's no pop-up. With a closed stack, it's above it.
- [ ] Lose the connection while it rings: the call goes. Connect again: it's back, if it still rings.
- [ ] All 14 control center pages open, and each change shows at once.
- [ ] Everything works with the keyboard alone.
- [ ] Windows' animation effects off: nothing moves, everything still works.
- [ ] Quit: the process is gone at once and there's no error in Windows' event log.

## 7.3 Checklist for the connection

Measured on a virtual Android 17 phone (API 37). The times are what to aim for.

| Test | Result |
|---|---|
| Widget starts | connected after 1 to 3 s, also when the phone sleeps |
| A notification arrives while the phone rests | on the PC after 0.3 to 1.3 s, also in deep sleep |
| Nothing new for 5 s | the connection ends. No connection, no wake lock and no foreground service are left. |
| Three notifications within 3 s | one connection |
| 12 minutes of deep sleep with 2 notifications | connected twice, about 700 bytes each |
| Cleared on the PC while the phone sleeps | gone on the phone after 1 to 1.3 s |
| Cleared on the PC, but the phone has something newer there | the newer one stays |
| Cleared on the PC while the phone is away | gone on the phone 6 s after its Wi-Fi is back |
| A call rings for 14 s | the connection stays, Decline works, and it ends 5 s after the call |
| PC off, and a notification comes | four tries, then the phone sleeps. When the PC is back and knocks, it arrives after 3 s and pops up. |
| Posted while Wi-Fi was off | arrives 6 s after Wi-Fi is back, and pops up |
| Android ends the app while it rests, then a notification comes | on the PC after 1.7 s, and pops up |
| Phone restarts | connected 15 to 18 s after Android answers again, without opening the app |
| Update from a version with the accessibility service | connected after 1.4 s, and that service is gone |
| Android's own Stop button for background apps | nothing to press, the app isn't in that list |
| PC has a new address | found and connected after 2.5 s |
| An older widget, or an older app | stays connected all the time, as before |

**One-time codes on Android 15 and newer.** Use a real text message, which a virtual phone can receive with `adb emu sms send`. A test notification made with `adb` isn't hidden, so it proves nothing.

| What | Expected |
|---|---|
| Step is off, or Android's question was answered with no | "Sensitive notification content hidden", no button |
| Step is on | The code and its button |
| After an update of the app, and after a restart of the phone | Still the code and its button |
| Step turned off again | Hidden again |

This was tried on a virtual phone with Android 17.

**Calls.** A virtual phone can be called with `adb emu gsm call` and a number, and `adb emu gsm cancel` ends it. Start it with `-no-audio`, or it rings through your speakers. `dumpsys audio` says whether ringtones are muted, and `dumpsys vibrator_manager` whether it vibrates.

| What | Expected |
|---|---|
| It rings | Shows on the PC with both buttons, with the step **Decline calls** off |
| Silence | Ringtones are muted, the vibration ends, and the call goes on |
| The silenced call ends | 1 s later ringtones are as loud as before |
| The app crashes while it's silenced | Ringtones are back at once, and the PC offers Silence again |
| Decline | The call ends on the phone |
| Answer on the phone | Gone from the top, now under "Ongoing" |
| Phone on vibrate, then Silence | The vibration ends, and the phone is still on vibrate after the call |
| A phone app without the newer style, step off | Only Silence. For this test, let a copy of the app overlook what the notification says about the call. |
| The same with the step on | Both buttons, and both work |

This was tried on a virtual phone with Android 17.

**Forcing deep sleep** for a test:

```powershell
adb shell dumpsys deviceidle force-idle
```

## 7.4 Targets for speed

Memory 27 to 29 MB (up to about 41 MB with the control center open), frames of about 2 ms and never above 16 ms, 0% processor at rest, quitting below 0.1 s. The setup program opens in about 0.2 s and installs in about 0.2 s.

## 7.5 Checklist for the setup program

Use `--test [folder]`, so it never touches a real installation. Test the rest of 3.21 without a window too, with files of a few letters instead of the real ones.

- [ ] Install, open, install again over the running widget, remove. In light and in dark.
- [ ] Everything from the table "What it installs" is there, and the copied files are the same as the built ones.
- [ ] An older version is running: it saves, ends and is replaced. Its settings are still there.
- [ ] The old Phone Notify is installed (3.22): it's gone afterwards, with its shortcuts and entries, and its settings are in the new folder.
- [ ] Close the window after an update without opening the widget: it runs again by itself.
- [ ] Update from the control center while the phone is connected: it connects to the new widget within seconds, without touching the phone.
- [ ] Another program holds on to one of the files: the window says so, no `.new` files are left, the old widget runs again, and "Try again" works once the file is free.
- [ ] A folder with spaces, `&`, `%` and letters of another script in its name.
- [ ] A folder where it can't write: a clear message, and nothing is entered.
- [ ] A file of the user in the folder, and a shortcut with the same name to another program: both stay after removing.
- [ ] Removing leaves nothing in the temporary folder after a few seconds.
- [ ] Enter doesn't press "Remove".
- [ ] A screen reader reads every page, and the switches say whether they're on.
- [ ] The firewall: with the real places, choose Yes when Windows asks. Two rules are there, and the phone connects. Then remove it: both rules are gone. Once more with No: the window warns, and everything else works.
- [ ] Scan the finished file with a virus scanner. Programs that aren't signed are suspected more easily.

The firewall point needs a person, because only a person can answer Windows' question. In the original, Yes was tried on a real PC: both rules were there and the phone connected. No, and removing the rules again, were still open when this was written.

## 7.6 Checklist for updates

You need two versions, the second one with a higher number, both signed with a **test key** that you make only for this. Never sign a higher test version with the real key: installed widgets would accept it.

The website is a small script that answers as in 4.6 and can be told to answer wrongly. A test copy of the widget, built with the feature `snapshots`, reads the website's address and the test key's public half from its `--data` folder. No other build does that. For the phone, put the script's address into a test build. A virtual phone reaches the PC at `10.0.2.2`.

**On the PC**, installed with `--test`:

- [ ] The setup program asks once. After the answer, it never asks again, also not with the next version.
- [ ] Say no, and watch the script: nobody asks it anything. "Check now" asks once.
- [ ] Say yes: it asks about 30 seconds after the start, with only the version in it.
- [ ] A pop-up tells about the new version, once. Clicking it opens the Updates page.
- [ ] Install it: the bar moves, the widget closes and comes back, and the window closes by itself. The new version is in the exe and in Windows' list of installed apps, the settings are the same, and nothing is left in the temporary folder.
- [ ] The same while the widget is hidden: it stays hidden.
- [ ] A file with one changed byte: "The file isn't a genuine version", and the old widget keeps running.
- [ ] No website, a wrong answer, and nothing newer: the three texts from 3.17 and 3.24.
- [ ] A copy that isn't installed only offers the website.

**On the phone:**

- [ ] Nothing is asked before the yes.
- [ ] It looks by itself while the page is closed, and shows the notification.
- [ ] Without the permission to install, it explains, opens the settings, and goes on when you come back.
- [ ] Say "Cancel" to Android's question: the button is back.
- [ ] Say "Update": the notification about the new version comes, all steps are still on, and the phone is connected again.
- [ ] The same app signed with another key is refused, with the right text.
- [ ] A changed file never gets to Android's question.

## 7.7 Checklist for the add-on

A virtual phone has no Truecaller, so write a small app with the id `com.truecaller` that shows a window over everything when the shell tells it to: with a name and number in it, after a delay of your choice, with or without view ids, and with a big button. Make the virtual phone behave like Samsung's phone app (5.12) in a test build, and let it log what goes to the PC. A test copy of the app gets the add-on from a small script on the PC instead of GitHub, and needs plain HTTP allowed for that. Build two versions with the same test key, the second one higher.

- [ ] Without Truecaller and without the add-on, the step isn't there.
- [ ] **Get it**, without the permission to install apps: it explains, opens the settings, and goes on when you come back. Android asks "Update this app?". After "Update", the app keeps running, the explanation opens by itself, and the service is listed in the accessibility settings.
- [ ] A name that shows 1.5 s after the call: the card on the PC changes from the number to the name.
- [ ] A number that Truecaller doesn't know, a window still open from the call before, and no window at all: the number stays.
- [ ] A caller from the contacts: the add-on never looks.
- [ ] On vibrate, with the window there before the call: the name comes.
- [ ] Answer the call: the name stays. Nothing is read while no call rings.
- [ ] Update to the higher version: the add-on comes along, stays on, and names still come.
- [ ] An update whose add-on isn't in the release: it installs without it, and **Get it** then says the add-on can't be downloaded.
- [ ] An add-on of another version: Android refuses it before asking, and the step says it doesn't fit.
- [ ] **Turn off** and **Remove add-on**: the service is gone, the step says "Get it" again, and calls still reach the PC with the number.
- [ ] On a real phone with Truecaller: the name shows on the PC.

---

# Part 8. Mistakes to avoid

Each of these really happened while building it, or was found while testing.

**Windows and Rust**

1. **Drawing with the graphics card** costs more memory than everything else together. Use Direct2D in software.
2. **A normal exit crashed or took 4 seconds**, because Windows waits for screen readers. Save, then end the process with `TerminateProcess`.
3. **The widget hung up on a silent phone after 10 seconds.** On Windows a read time limit belongs to each copy of a socket, not to the connection. Remove it on the same copy that reads.
4. **Tinted glass made text unreadable** on some wallpapers. Check the contrast with a test that tries every combination, not by eye.
5. **Windows calls your window while you're still handling something.** Never open a menu in the middle of a change. Put it in the list for later (3.19).
6. **Menus stop the animation**, because Windows runs its own loop. A 15 ms timer keeps drawing.
7. **A mouse wheel that tilts looks like a touchpad swipe.** Whole steps of 120 are a wheel. Ignore them.

**Notifications**

8. **Sending only a chat's newest message** loses the others. Send all of them, and make one card per message.
9. **Summaries that arrive first** pop up for a moment. Wait 700 ms.
10. **Chat apps repeat old messages** after you cleared them. Remember the time up to which a chat was read.
11. **A message that arrives during a swipe** could be cleared unseen. Cancel the swipe.
12. **A rule "Clear on the phone" acted on half-typed words.** Rules wait while their page is open.

**Android**

13. **Normal timers stop while the phone sleeps.** This was the likely reason for the lost connections. Only alarms keep going.
14. **Doze and battery limits** delay alarms. Ask for "Run while the phone sleeps".
15. **Phones stop the notification service** and don't start it again. Ask for it back with `requestRebind` when it goes, and once an hour (5.6).
16. **`sbn.groupKey` changes** when Android regroups notifications. Use the app's own group.
17. **A VPN or mobile data takes the connection.** Bind the socket to the Wi-Fi network.
18. **Real one-time codes never arrived** on Android 15 and newer, although test notifications with codes did. Android hides them from apps that aren't linked with a device (5.7).

**Testing**

19. **Posting test notifications as root** doesn't work on a virtual phone. Use `adb unroot` first.
20. **A forgotten test copy of the widget** keeps running, and new copies close themselves. Check this first when a test behaves strangely.
21. **Test next to someone's real widget** only with `--port`, `--data` and `--at`. Never clear or read real notifications in a test.
22. **Two people or tools building this on one PC** end each other's widgets if they stop programs by name. Their tests then fail for no visible reason. Stop only your own copy, by its process id, and give each one its own `--port`.

**Installing**

23. **"Delete when it ends" doesn't work for a running program.** The uninstaller's copy stayed in the temporary folder. A hidden command line that waits for the end works.
24. **Tests that click by position** missed buttons twice, because the card is centered and every page has its own height. Look at a picture of the page first, or press the buttons by name.

25. **A new name is more than a search and replace.** The program and the phone app had different file names before and the same one afterwards, only with another ending. Both were then written to the same temporary file. The test that installs into an empty folder found it.

26. **The published project couldn't be built by anybody else.** One part of Rust had been added by hand long before, so it always worked on the PC where it was written, and nowhere else. Build once on a clean machine, or with a copy of the tools that has nothing extra.
27. **The setup program didn't know its own shortcut** when the folder was written in its short form. It would have stayed behind after removing. The first build on GitHub's machine found it, because its temporary folder has a short name.

**Updates**

28. **An update that works looks like a crash on the phone.** Android ends the app without a word and shows the home screen. Say it before, and let the new version say that it's there.

**Copying**

29. **A button without an answer looks broken.** The code was copied, but nothing on the card said so. And when another program was using the clipboard, nothing was copied and nothing said that either.
30. **Tests of the clipboard** overwrite what the user has copied. Run them in a window station of their own, which has its own clipboard.

**Calls**

31. **Android said yes, and the phone rang on.** The hint for turning off call effects was accepted and showed in every status, but it only reaches the ringtones of other apps. Check what should have stopped, not whether the request was accepted.
32. **The second call began with "Try again"**, because the widget still knew about the button pressed for the first one. Both had the same key. Test everything twice in a row.

**The add-on**

33. **A second app was too much.** The names began inside the app, then moved into an app of their own. Users didn't want either: one more permission for everybody, or one more icon. An add-on inside the app was what they wanted.
34. **The add-on built the Kotlin library in a second time.** d8 must only get the add-on's own classes, and the rest only as a classpath.
35. **No name while Android asks something.** Android hides other apps' windows over its own questions, also Truecaller's. Don't test names with an install question still open.
36. **Force stop turns the service off.** Android does that with every accessibility service of an app that was force-stopped. Turn it on again before the next test.

**Full screen**

37. **"No pop-ups in full screen" looked like a bug.** Up to 1.2.7 they stayed away from videos and games, and nobody knew why. Now they show there, and who doesn't want that can switch it off.
38. **A pop-up stayed for a whole film.** The pointer rested where it appeared, and that counted as pointing at it. It has to move first.

**What an audit found**

39. **All settings could be lost.** A file that was locked or had one wrong value counted as "no settings yet", and the next save replaced it.
40. **The flag against fake libraries wasn't enough.** It only covers those that the program itself asks for. Look at which files the running program has really loaded, with copies of all of them next to it.
41. **One digit too many in the port closed the phone app.** Java doesn't accept a port above 65535. Take the usual one then.
42. **Some tabs of the control center seemed stuck** until the mouse moved. When a text field disappears, Windows asks to paint only that spot. The widget drew the whole new page, but only that spot reached the screen. If a page is new, ask for all of it (`InvalidateRect`) before `BeginPaint`. Tests outside the screen can't find this, because nothing gets painted there.
43. **After an update from the control center, the phone took minutes to connect again.** Rust's `Command` hands on everything that may be inherited, and copies of a connection (`try_clone`) may be. So the setup program got the old widget's connection, and handed it on to the new widget. It stayed open after the old one had ended, so the phone believed that all was well. The port for searches stayed taken too, so the new widget couldn't call the phone. `Get-NetTCPConnection` shows such a connection with the number of a process that doesn't exist any more. Test an update with a phone connected, not only with an empty widget.

**The phone that sleeps**

44. **A foreground service was too much.** It kept the connection well and passed every test. But the first thing its user saw was the phone's list of active apps, with XNOTIX in it for as long as the phone was on. Ask what the phone will say about the app, not only whether it works.
45. **Clearing could have hit a newer message.** A "clear" that waits for a sleeping phone may arrive when the chat already has a new message under the same key. So it says the time of what was cleared.

---

# Part 9. What isn't built yet

- Answering messages from the PC.
- Answering calls on the PC, with its microphone and speakers. Android doesn't allow that to normal apps, so it's planned as a separate, experimental version.
- Tests of calls on real phones of different makers, and with calling apps other than the phone app.
- Tests of the add-on for Truecaller on more phones and with more versions of Truecaller, whose window can change at any time.
- A test of a real update through the Microsoft Store (3.25). That needs a second version there.
- A signed setup program. Until then, Windows warns on other PCs before it starts. What's needed for a free signature is in 3.23.
- Updates of the phone app without Android's question. Only apps from a store can do that everywhere.
- Tests of the step for one-time codes on real phones of different makers.
- Tests with several screens, high contrast, a real touchpad, a real screen reader and Windows 10.
- More than one phone at a time.
- For Linux, see 10.8.

**What differs in every copy, on purpose:** the pairing code, the phone app's signing key, and the glass, because it shows your own wallpaper.

---

# Part 10. The widget for Linux

Since 16 December 2026 there's a widget for Linux too, with the version 1.2.7. It's a program of its own in the folder `linux`. It shares no code with the one for Windows, so work on one can't break the other. Only the public half of the signing key is used by both.

**The goal was the same widget, not a similar one.** So everything in Parts 3 and 4 applies: sizes, colors, springs, texts, rules, pages, the protocol and the port. This part only has what's different. Build the Windows one first, or at least read Part 3.

## 10.1 Fixed decisions

- **One file that runs everywhere.** Rust's target `x86_64-unknown-linux-musl`, fully static, linked with `rust-lld`. Every library is written in Rust, so there's nothing to install next to it, and it can also be built on Windows. The file has about 13.8 MB, because it brings its own drawing, encryption and letters.
- **X11, also on Wayland.** Wayland doesn't let a program choose where its windows are, and a widget at the edge of the screen can't do without that. On Wayland it runs through XWayland, which practically every desktop brings along.
- **No toolkit.** GTK and Qt look different on every system, and neither is written in Rust.
- **Drawing without the graphics card**, as on Windows.

## 10.2 What takes the place of Windows

| On Windows | On Linux |
|---|---|
| Direct2D | `tiny-skia` for shapes, drawn into memory |
| DirectWrite, Segoe UI | `cosmic-text`. Segoe UI if it's installed, otherwise Selawik, which is inside the program. Microsoft made it with the same widths, so all lines break in the same places. License: SIL Open Font License 1.1. |
| The icon font | The same icons, drawn as shapes. Windows' font may not be given away. |
| Color emoji | The system's emoji font, as pictures or as shapes, depending on the font |
| Windows and input | `x11rb`, with windows that can be see-through |
| Menus and text fields | Drawn by the widget, after the ones of Windows 11 |
| The icon next to the clock | `ksni`, which speaks the StatusNotifierItem protocol |
| Screen readers | `accesskit_unix` |
| Encryption | `aes-gcm`, `sha2`, `rsa`, and `rustls` with `graviola` for the website |
| Windows' sounds | Ten sounds that the widget makes itself, and the ones of the desktop. They're played by `pw-play`, `paplay` or `aplay`, whichever is there first. |
| The encrypted pairing code | In `settings.json`, which only the user may open. Linux has no encryption for this on every desktop. Say so in the README and the privacy policy. |
| Start with Windows | A file in `~/.config/autostart`. The widget renews one from 1.2.7 or older, which still says `--hidden`. |
| The setup program | The packages from 10.5, and the options `--install` and `--uninstall`. In a terminal, `--uninstall` asks whether to keep the settings (yes at first). Without one, they stay. |

## 10.3 Asking the desktop

Every desktop keeps its theme and wallpaper somewhere else. Ask in this order, and look again when one of the files changes:

- **Light or dark:** the settings portal. If it doesn't answer: on KDE Plasma whether the window color in its own file is dark, everywhere else `gsettings`, where also a theme with "dark" in its name counts.
- **The wallpaper for the glass:** GNOME, Cinnamon and MATE say it through `gsettings`, Plasma, Xfce and LXQt in their own files. If there's no picture, use the desktop's background color.
- **Whether the screen is locked:** the session of `systemd`, and on KDE Plasma, Xfce, MATE and Cinnamon also their own lock program, because theirs don't tell `systemd`, or only newer ones do. All four answer `GetActive`, under the names `org.freedesktop.ScreenSaver`, `org.xfce.ScreenSaver`, `org.mate.ScreenSaver` and `org.cinnamon.ScreenSaver`. Ask only the one of the running desktop, and without starting it. Don't wait longer than 0.4 seconds for the answer.

## 10.4 What was hard

These cost the most time. Check each of them on GNOME and on KDE Plasma, on Wayland and on X11.

- **Menus on Wayland stay open when you click somewhere else**, because nobody hears about clicks on other programs. Put a window that can't be seen behind the menu, one pixel smaller than all screens together. If it covers everything, GNOME takes it for a program in full screen and hides its bar.
- **GNOME says "is ready" instead of opening a window.** Desktops compare the time of the last click with the one the window gives. Ask the screen's server for its time first, and send that question off right away, or the widget waits forever.
- **The icon's menu must have its entries from the start.** GNOME never asks again for a menu that was empty once.
- **Pop-ups must not take the keyboard.** Type into another program while one slides in.
- **The key that shows the widget** works everywhere on X11. Wayland only lets the desktop do that. So there's the option `--toggle`, which people can put on a key in their desktop's settings.
- **Full screen** is only known for programs on X11 and XWayland. Nothing tells whether somebody is presenting.
- **"Keep on top" isn't enough in full screen.** KDE Plasma and MATE put a program in full screen in front of such windows, GNOME, Cinnamon and Xfce don't. So while something is in full screen, new notifications also get a pop-up, and the note in the control center says so: "New notifications show there then, without a pop-up unless something is in full screen."
- **The program's own path** ends in "(deleted)" after an update has replaced the file. Take that off before you start it again.

## 10.5 Packages

A script packs the finished program twice, with the same program in both:

| File | For | Updates |
|---|---|---|
| `XNOTIX-Linux.deb` | Debian, Ubuntu and their relatives, for the whole PC | Install the new one over the old one. The widget can't replace a file that belongs to the system. |
| `XNOTIX-Linux.tar.gz` | Every other Linux, for one user, with `--install` | One click in the control center |

Both have the program, an entry for the desktop's menu, the icon, the license and the notices. The names have no version in them, so a link to the newest release always works. The script needs Debian's or Ubuntu's own tools, and also runs in WSL. It refuses a program with the feature `snapshots`, and one whose version or signature doesn't fit the source code.

**Signed updates.** The signature from 3.24 goes to the end of the program, before it's packed. Linux doesn't mind the extra bytes. `sign-update.ps1` does this as well, and gets the version as an option, because a program for Linux doesn't say its own. The website offers the `.tar.gz` to the widget, which then:

1. Compares the SHA-256 of the file with the one the website gave.
2. Takes the program out of it, in memory only and never more than 100 MB.
3. Checks the signature, the version inside of it, and that this version is newer.
4. Puts it in the place of the old one in a single step, and starts again.

The widget only looks for updates after somebody has switched that on, or clicks **Check now**.

## 10.6 Building on GitHub

A second workflow builds it on GitHub's Ubuntu 24.04, with the tests first, and keeps both packages for 14 days. They have no signature, so they're for trying out. It's separate from the one in 5.10, so one can fail without stopping the other.

## 10.7 Testing

The unit tests run on Linux only, also in WSL and without a screen. For everything else you need real desktops. The pretend phone from 7.1 works here too.

- [ ] GNOME and KDE Plasma on Wayland, KDE Plasma and Xfce on X11: the place, the glass, opening the stack, swiping, menus, the icon and its menu, the control center, dark mode.
- [ ] A program in full screen with "Keep on top" on: new notifications and calls get a pop-up.
- [ ] The screen locked on GNOME, KDE Plasma, Xfce, MATE and Cinnamon: no pop-up and no sound.
- [ ] The scale at 150%, and two screens.
- [ ] Record the sound instead of listening to it: the chime plays once, the ringtone repeats.
- [ ] Install both packages, start from the desktop's menu, sign out and in, and remove them again.
- [ ] 7.6 with a test key: a genuine update goes in. One with another key, an old version under a new number and a file that isn't packed are refused, and nothing changes.

In WSL, Linux may share Windows' network address. Give a test copy its own port there, or it meets the installed widget. The tests of both widgets use the same ports too, so run them one after the other, with a few minutes in between.

## 10.8 What isn't built yet

- Typing Chinese, Japanese or Korean in the control center. Showing it works.
- The key that shows the widget, through the desktop's own question on Wayland.
- Programs for ARM.
- Tests with Fedora, Arch and others, with a real screen reader, and with several real screens.
