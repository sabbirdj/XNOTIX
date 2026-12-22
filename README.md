<div align="center">

<img src="docs/images/icon.png" width="104" alt="">

# XNOTIX

**Your Android phone's notifications on Windows and Linux, as glass cards with smooth motion. Straight over your own Wi-Fi.**

![Windows 11](https://img.shields.io/badge/Windows-11-0a78e6)
![Linux](https://img.shields.io/badge/Linux-X11%20%7C%20Wayland-e8710a)
![Android 10+](https://img.shields.io/badge/Android-10%2B-23813c)
![Rust](https://img.shields.io/badge/widget-Rust-b7410e)
![Kotlin](https://img.shields.io/badge/app-Kotlin-7f52ff)
![MIT license](https://img.shields.io/badge/license-MIT-ff7a3d)

[Microsoft Store](https://apps.microsoft.com/detail/9P8T60KK5GSS) · [Download](https://github.com/sabbirdj/XNOTIX/releases/latest) · [Install](#install) · [How to use it](#how-to-use-it) · [Privacy](#privacy-and-security) · [Code signing](#code-signing-policy) · [Build it yourself](#build-it-yourself)

<img src="docs/images/hero.png" alt="The phone app says it's ready. Next to it, the widget: new notifications pop up, then wait in one stack, and a click opens it.">

</div>

XNOTIX has two parts: a small widget for Windows or [Linux](linux/README.md) and an app for Android. They talk to each other **directly over your own Wi-Fi**, encrypted. There's no account and no Bluetooth, and your notifications never go over the internet.

## See it move

<img src="docs/images/motion.webp" alt="Two notifications pop up, the stack opens, two cards are swiped away, and the messages open.">

## What it does

**On your desktop**

- Shows every notification from your phone, newest first, with the app's icon or the sender's photo.
- Puts three or more into **one stack**. A click opens it, grouped by app. One more click opens an app.
- **Swipe left or right to clear** a notification on the PC and on the phone.
- Shows each chat message as its own card, with the group's name and the sender.
- Adds a **Copy** button to messages with a one-time code. Newer phones need [one more step](#2-on-the-phone) for that.
- Shows **who's calling** while your phone rings, with buttons to **decline** the call or to **silence** the phone. To talk, you still pick up the phone.
- With an optional [add-on for Truecaller](#names-from-truecaller), also shows the name of a caller who isn't in your contacts.
- Keeps music, downloads and calls you're in apart, under **Ongoing**.
- Stands in one of nine places, or wherever you drag it. The pop-ups have their own place, so moving one never moves the other.

**As pop-ups**

- New notifications slide in, wait while you point at them, and leave by themselves.
- They show over full-screen videos and games too, unless you switch that off. So turn on **Do not disturb** before you present something. While the PC is locked, they stay away.
- Quiet hours, with people and words that may still come through.

**In the background**

- Uses about 28 MB of memory on Windows, and no processor time while nothing moves.
- **Lets your phone sleep.** The app connects only when there's something new, and hangs up again a few seconds later. It isn't in your phone's list of apps that are active in the background.
- **Finds your PC again by itself** after Wi-Fi was gone, the PC slept, or your router gave it another address.
- Delivers what you missed during a short gap.
- **Updates itself with one click**, if you want that. It only installs versions with the project's own signature.

<img src="docs/images/widget.png" alt="Three steps: one stack, the stack opened and grouped by app, and one app opened with all of its messages.">

<img src="docs/images/popups.png" alt="Pop-ups from two people, and one with a button that copies a one-time code.">

<img src="docs/images/calls.png" alt="A call pops up above a message, with buttons to decline it and to silence the phone. After Silence, the call waits above the stack.">

## Install

You need a PC with Windows 11 or Linux and a phone with Android 10 or newer, both in the same network. The PC can also be connected by cable. Windows 10 should work, but nobody has tested it yet.

### 1. On the PC

**Linux:** download [**XNOTIX-Linux.deb**](https://github.com/sabbirdj/XNOTIX/releases/latest/download/XNOTIX-Linux.deb) for Debian, Ubuntu, Linux Mint and their relatives, or [**XNOTIX-Linux.tar.gz**](https://github.com/sabbirdj/XNOTIX/releases/latest/download/XNOTIX-Linux.tar.gz) for every other system. The [page about Linux](linux/README.md) has the steps, and what's different there. Then go on [with the phone](#2-on-the-phone).

**Windows, from the Microsoft Store:** get [**XNOTIX in the Microsoft Store**](https://apps.microsoft.com/detail/9P8T60KK5GSS) and open it. It's signed by Microsoft, so Windows doesn't warn about it, and Windows keeps it up to date. The widget shows how to get the phone app, and then how to pair it. Go on [with the phone](#2-on-the-phone).

**Windows, with the setup program:**

1. Download [**XNOTIX-Setup.exe**](https://github.com/sabbirdj/XNOTIX/releases/latest/download/XNOTIX-Setup.exe) and open it. Everything else is on the [release page](https://github.com/sabbirdj/XNOTIX/releases/latest).
2. Click **Install**. XNOTIX asks whether it may look for new versions once a day. You can change that at any time.
3. Windows asks once for permission, so that your phone can get through the firewall. Choose **Yes**.
4. Click **Open XNOTIX**. The widget shows how to get the phone app, and then how to pair it.

> [!NOTE]
> Windows may say "Windows protected your PC", because the setup program doesn't have a Windows signature yet. Choose **More info**, then **Run anyway**. If **Smart App Control** is on, Windows may block the program completely. The version from the Microsoft Store has neither problem. You can also [build it yourself](#build-it-yourself).

<img src="docs/images/installer.png" alt="The setup program: the first page with its choices, the question about updates, and the last page with the two steps on the phone.">

### 2. On the phone

1. Scan the widget's first QR code with your phone's camera. It opens the page where you get the app. Or download [**XNOTIX.apk**](https://github.com/sabbirdj/XNOTIX/releases/latest/download/XNOTIX.apk) with your phone, or copy it there from the PC: **Show file** in the setup program shows you where it is. Open it, and allow installing from that source if Android asks.
2. On the PC, click **I have the app**. On the phone, open XNOTIX, tap **Scan QR code** and point the phone at the widget.
3. Turn on the steps under **Setup**:

| Step | Why |
|---|---|
| **Read notifications** | Without it, the app has nothing to show on your PC. |
| **Run while the phone sleeps** | Takes away the battery limit, so notifications arrive with the screen off. |
| **Show one-time codes** | Only if you want it, and only on Android 15 and newer, which hide messages with codes from other apps. Android asks you to link the app with a device. It doesn't offer PCs there, so choose your own Wi-Fi. |
| **Decline calls** | Only if the button **Decline** is missing on your PC while your phone rings, or doesn't work. Many phones don't need this. |
| **Names from Truecaller** | Only if you use Truecaller and want it, see [below](#names-from-truecaller). The step only shows up when Truecaller is on the phone. |
| **Look for updates** | Only if you want it. The app asks the project's website once a day whether there's a new version. |

<img src="docs/images/phone-app.png" alt="The phone app: not paired yet, ready, and ready in dark mode.">

**Android says a setting is restricted?** This happens with apps that aren't from a store. Open the app's info, tap the three dots at the top, choose **Allow restricted settings**, and try again.

**A phone from Samsung, Xiaomi, Oppo or similar?** Allow the app to run in the background in the phone's own battery settings too.

### Names from Truecaller

Truecaller shows a name for many numbers that aren't in your contacts, but it doesn't share that name with other apps. A small add-on lets XNOTIX read it from Truecaller's window and show it on your PC while the phone rings.

1. In the phone app, tap **Get it** next to **Names from Truecaller**, then **Add it**. XNOTIX downloads the add-on from its own release on GitHub and adds it to itself, so there's no second app. Android asks you before it installs, the first time also whether XNOTIX may install apps.
2. Switch on **XNOTIX: names from Truecaller** in Android's accessibility settings, where XNOTIX takes you next. Samsung lists it under **Installed apps**.

The add-on only looks while a number rings that isn't in your contacts, only at Truecaller's own window, and only for the name. Updates bring it along. Tap the step again to turn it off or to **Remove add-on**. The add-on isn't made by Truecaller, and XNOTIX never talks to Truecaller's servers.

### Check your downloads

The release page shows the SHA-256 of each file. This shows the one of your file, and both must be the same:

```powershell
Get-FileHash "$HOME\Downloads\XNOTIX-Setup.exe"
```

On Linux:

```bash
sha256sum ~/Downloads/XNOTIX-Linux.deb
```

The installer that you get on the Microsoft Store's web page is made anew for each download, so there's no SHA-256 to compare it with. [Check a file](https://xeroxviper.tech/#check) on the project's website recognizes it by Microsoft's signature, and your file stays on your PC.

The setup program, the program for Linux, the app and its add-on are signed with the project's own key. Android only installs an update or an add-on of the app that has the same signature, and the widget checks the same before it installs a new version.

### Update and remove

This is about Windows and the phone. The [page about Linux](linux/README.md#update) has its own steps.

- **Update:** from version 1.1.0 on, XNOTIX tells you when there's a new one, if you allowed it to look. On the PC, click **Install it** under **Updates** in the control center. On the phone, tap **Update** in the app. Your settings and the pairing stay, and so does the add-on for Truecaller if you have it. You can also open the newer setup program or APK yourself, as before.
- **From the Microsoft Store:** Windows updates the widget by itself. The phone app still updates as above.
- **Changing to the version from the Microsoft Store:** get it there first. Then remove the other one under **Settings > Apps > Installed apps**, and leave **Keep my settings and pairing** on. That closes the widget, so open XNOTIX again from the Start menu.
- **From 1.0.0:** that version can't look for new ones yet, so install 1.1.0 by hand once, on the PC and on the phone.
- **Remove:** in Windows, go to **Settings > Apps > Installed apps** and remove XNOTIX. It asks whether to keep your settings.
- **What's on your PC:** the setup program installs for your user only. It adds a folder with the widget and the phone app, a shortcut in the Start menu, and an entry under Installed apps. The start with Windows, a shortcut on the desktop and the firewall rule are up to you. Removing it takes all of that away again.

**Coming from Phone Notify?** That was the name of this project before version 1.0. Open the new setup program: it replaces the old widget and keeps your settings. For your phone it's a new app, so install it, turn on its steps, scan the QR code once more, and then remove the old app.

## How to use it

| Do this | And this happens |
|---|---|
| Click the stack | It opens, grouped by app |
| Click an app's stack | Its notifications open |
| Click one notification | It shows its whole text |
| Swipe a card far left or right | It's cleared on the PC and the phone |
| Swipe it a little | A **Clear** button appears |
| Drag a card up or down | The whole widget moves |
| Right-click a card | Copy it, get a reminder later, or change this app |
| Point at a pop-up | It waits |
| Click the icon next to the clock | The widget shows |
| Right-click that icon | Control center, Do not disturb, Lock position, Pair a phone, Quit |

Everything also works with the keyboard: Tab, Enter, Delete to clear, Esc to close. Everything has a name for screen readers.

## The control center

Open the stack and click the gear, or right-click the icon next to the clock. Every change works at once.

<img src="docs/images/control-center.png" alt="The control center with the pages Glass and look, and Stack position.">

| Page | What you can change |
|---|---|
| **Overview** | See the connection, give your phone a name, pair a phone, try a pop-up |
| **Pop-up position** | Nine places for the pop-ups, which screen, distances from the edges, their width |
| **Stack position** | The same for the stack alone, plus lock it there and keep it on top |
| **Glass and look** | Frosted, clear, tinted or solid glass, blur, color, light or dark, corners, text size, color emoji, shadow |
| **Animation** | Slide, pop, drop, fade or none, where pop-ups come from, speed and bounce |
| **Pop-ups** | How long they stay, how many at once, how much they show, what a click and a swipe do |
| **Sound** | Which sound, and how long to wait before the next one |
| **Calls** | Show calls while they ring, ring on this PC too, show calls during quiet time, try an example |
| **Quiet time** | Now or at set times, and who or what still comes through |
| **Apps** | For each app: pop-ups, sound, hidden text, important, or leave it out |
| **Rules** | Do something special with notifications that contain certain words |
| **History** | The last 200 notifications, until you quit |
| **Widget and system** | When things become a stack, start with Windows (the widget comes back showing or hidden, the way you left it), a key that shows the widget, reset |
| **Updates** | See what's new and install it, look for updates now or once a day |

<img src="docs/images/control-center-pages.png" alt="The pages Pop-ups, Calls, Quiet time and Apps.">

## Privacy and security

Notifications are private, so here is exactly what happens with them.

- **They only go from your phone to your PC**, never to a server. There are no ads, no account and no statistics about you.
- **They're encrypted on the way** with AES-256-GCM. The key comes from a random pairing code with 80 bits, which your PC makes and your phone scans. Recorded messages can't be replayed, changed or put in another order.
- **They're never saved on the PC.** The history is only kept in memory, and you can turn it off.
- **The pairing code is saved encrypted** on the PC, so only your Windows account can read it. On Linux it's in a file that only your user may open, but not encrypted. On the phone it's in the app's own private storage.
- **The firewall rule is narrow:** one port, for this program, and only for devices in your own network.
- **One-time codes stay hidden until you decide otherwise.** Android 15 and newer hide messages with codes from apps like this one. **Show one-time codes** in the phone app changes that, and turns it off again too. Then everyone who can see your PC's screen can also see the codes.
- **It only looks for updates if you say yes.** Then both parts ask xeroxviper.tech once a day whether there's a newer version, and send nothing but the version you have. Before the widget opens a new version, it checks the project's signature and that the version is really newer. So even somebody who takes over the website can't give you another program.
- **The app can't read your screen.** That needs the add-on for Truecaller, and you turning it on. With it, its accessibility service reads Truecaller's window while a number rings that isn't in your contacts, and nothing else, as [its code](android/addons/truecaller/kotlin/app/xnotix/truecaller/CallerNameService.kt) shows. The name only goes to your PC, with the call.

The [privacy policy](PRIVACY.md) has the same in full, with everything that's saved and every permission.

Good to know: anyone who has your pairing code and is in your network could pair too. If somebody else may have seen it, choose **Pair a phone** on the PC, then **New code**, and scan it again. The encryption has no forward secrecy, so someone who recorded your network traffic and gets the code later could read it. No outside security experts have checked the program yet.

## Code signing policy

The setup program and the widget in it aren't signed yet. Only the version in the [Microsoft Store](https://apps.microsoft.com/detail/9P8T60KK5GSS) is, by Microsoft. XNOTIX is applying to the [SignPath Foundation](https://signpath.org), which signs open source programs for free. From the first signed release on, this applies:

> Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- **What gets signed:** only the widget and the setup program, built by [GitHub Actions](.github/workflows/build.yml) from the source code in this repository.
- **Committers and reviewers:** [the owner of this repository](https://github.com/sabbirdj)
- **Approvers:** [the owner of this repository](https://github.com/sabbirdj). Each release needs their approval before it's signed.
- **Privacy:** this program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. What it sends from your phone to your PC, and how it looks for updates if you allow that, is in the [privacy policy](PRIVACY.md).

Found a program that's signed in this project's name but doesn't belong to it, or does something it shouldn't? Please [report it](https://github.com/sabbirdj/XNOTIX/issues).

## Something doesn't work?

For the widget on Linux, also look [on its own page](linux/README.md#something-doesnt-work).

| Problem | Try this |
|---|---|
| The phone says **Looking for your PC** | Are both in the same network? A guest Wi-Fi often keeps devices apart. |
| It still doesn't find the PC | Open the setup program again, so it can repair the firewall rule. |
| **The code doesn't match** | Choose **Pair a phone** on the PC and scan the code again. |
| Notifications come late or not at all while the phone sleeps | Turn on **Run while the phone sleeps** in the app, and check the phone's own battery settings. |
| The app always says **Connected**, and never **Ready** | XNOTIX on the PC is older than 1.2.12. Update it, and the phone can sleep. |
| It stopped after **Force stop** | Open XNOTIX on the phone once. If you have the add-on for Truecaller, turn its service on again. |
| No pop-ups | Is Do not disturb on? In a full-screen app, is **Show over full-screen apps and games** on, under **Pop-ups**? |
| An update says **That didn't work** | Try again later, or download the newest version from the [release page](https://github.com/sabbirdj/XNOTIX/releases/latest). Your settings stay. |
| A call has no **Decline** button, or it says **Try again** | Turn on **Decline calls** in the phone app. |
| A call comes as a normal notification, without any buttons | The app on the phone is older than 1.2.4. Install the newest one there too. |
| **Get it** says the add-on can't be downloaded | Check the phone's internet connection. The add-on comes from GitHub. |
| **The add-on doesn't fit this version** | Update the app, then tap **Get it** again. Apps that you built yourself need [their own add-on](#build-it-yourself). |
| An unknown caller shows without a name | Is **Names from Truecaller** checked in the app? Truecaller has to know the number and show its window while the phone rings. |
| **Sensitive notification content hidden** | Android hides a one-time code. Turn on **Show one-time codes** in the phone app. |

## How it works

```mermaid
flowchart LR
  subgraph phone [Android phone]
    A[Any app] -->|notification| B[XNOTIX app]
  end
  subgraph pc [Your PC]
    C[XNOTIX widget] --> D[Cards and pop-ups]
  end
  B <-->|"Your Wi-Fi, encrypted<br>port 45871"| C
```

- The **phone app** sleeps until Android hands it a notification. Then it connects to the PC, sends what's new, waits five seconds for more and hangs up. While a call rings, it stays connected. If the PC has a new address, it asks for it in the network. Only a PC with the same pairing code can give a valid answer.
- The **widget** waits for the phone, groups what arrives, applies your rules and draws everything. When you clear something, it wakes the phone and tells it.
- The **add-on for Truecaller** is an extra piece of the phone app, an Android feature split. Its accessibility service reads the name in Truecaller's window while a number rings that isn't in your contacts, and the app sends it with the call.
- The **setup program** for Windows is one file with both parts inside. It installs for your user only. An update is the same file: the widget gets it, checks its signature and starts it.

The widget for Windows uses Windows' own functions directly, without a web view or a UI framework. The one for Linux is a program of its own with the same look and rules, and draws everything itself. All motion comes from springs, so it can be interrupted at any time. The [full build guide](docs/full_build.md) describes every part in words: the protocol, all sizes and colors, the rules, the tests, and the mistakes made along the way.

## Build it yourself

This is about the widget for Windows and the phone app. The one for Linux only needs Rust, see [its own page](linux/README.md#build-it-yourself).

You need a Windows PC and these tools. The phone app doesn't need Gradle, because its script calls the Android tools directly.

| For | You need |
|---|---|
| The widget | [Rust](https://rustup.rs) with the host `x86_64-pc-windows-gnu`, which you can choose when you install it. If you already have Rust for Visual Studio, run `rustup set default-host x86_64-pc-windows-gnu` first. The script gets everything else by itself, and Visual Studio isn't needed. |
| The phone app | [Android Studio](https://developer.android.com/studio), with **Android SDK Platform 36** and **Build-Tools 36** from its SDK Manager |

**Get the source code** with [Git](https://git-scm.com), or with **Code > Download ZIP** on GitHub:

```powershell
git clone https://github.com/sabbirdj/XNOTIX.git
```

**Build both** in the project's folder, the phone app first, because it goes into the setup program:

```powershell
powershell -ExecutionPolicy Bypass -File android\build.ps1
```

```powershell
powershell -ExecutionPolicy Bypass -File windows\build.ps1
```

The setup program, the app and its add-on are then in the folder `dist`. GitHub makes the same build [for every change](https://github.com/sabbirdj/XNOTIX/actions/workflows/build.yml), with the tests before it. If Android Studio or its SDK isn't in the usual place, add `-Studio "D:\Android Studio" -Sdk "D:\Sdk"` to the first command.

**Signing.** Without a key, the script makes a test key. Android only installs an update that's signed with the same key as the app before it. If you already have the app from the release page, uninstall it before you install your own build. For an app that you give to others, use your own key, keep a copy of it, and never put it on GitHub. Set its password in `XNOTIX_KEY_PASSWORD`, then:

```powershell
powershell -ExecutionPolicy Bypass -File android\build.ps1 -Keystore C:\keys\my.keystore -Alias my-key
```

**The add-on for your own build.** **Get it** downloads the add-on from this project's release, and Android refuses it for an app with another key. Add your own over a USB cable instead, or change its address in [AddOns.kt](android/app/src/main/kotlin/app/xnotix/AddOns.kt):

```powershell
adb install-multiple -p app.xnotix dist\XNOTIX-Truecaller-addon.apk
```

**Updates for your own version.** The widget only takes updates that are signed with the key in `windows/assets/update-key.bin`. To use your own RSA key, put its public half there with `windows\sign-update.ps1 -SaveKey`, change the website's address in [update.rs](windows/src/update.rs) and [Updates.kt](android/app/src/main/kotlin/app/xnotix/Updates.kt), and build the setup program with the key:

```powershell
powershell -ExecutionPolicy Bypass -File windows\build.ps1 -Keystore C:\keys\my.keystore
```

**Run the tests** in the folder `windows`, after you've built it once:

```powershell
cargo test
```

### Try the widget without a phone

[demo-phone.js](tools/demo-phone.js) pretends to be a phone with made-up notifications. It needs [Node.js](https://nodejs.org) 22 or newer. The pictures on this page were made with it. Run this in the folder `windows`, one line after the other:

```powershell
cargo build --release
```

```powershell
Set-Content code.txt ABCDEFGHJKLMNPQR -NoNewline
```

```powershell
.\target\x86_64-pc-windows-gnullvm\release\XNOTIX.exe --local --port 45999 --data test-data --import-code code.txt
```

```powershell
node ..\tools\demo-phone.js ABCDEFGHJKLMNPQR
```

This copy has its own port and settings, so it doesn't touch an installed widget. Type `new` for another notification, `code` for a one-time code, `call` for a phone call and `quit` to end it. To end the widget, right-click its icon next to the clock and choose **Quit**.

## What's in here

```
android/               the phone app
  build.ps1            makes dist/XNOTIX.apk and its add-ons
  app/src/main/        manifest, Kotlin and resources
  addons/truecaller/   the add-on that reads names from Truecaller
  libs/                ZXing, which reads QR codes
windows/               the widget and the setup program
  build.ps1            makes dist/XNOTIX-Setup.exe
  build-store.ps1      makes dist/XNOTIX-Store.msix, the package for the Microsoft Store
  sign-update.ps1      signs the setup program, so that older versions accept it as an update. The program for Linux too.
  src/                 one file for each job
    phone.rs           the connection to the phone
    store.rs           which notifications there are, and how they're grouped
    policy.rs          quiet time, apps and rules
    card.rs list.rs    the cards and stacks
    panel.rs popups.rs the widget and the pop-ups
    control.rs         the control center
    glass.rs spring.rs the glass and the motion
    update.rs          looking for new versions, and checking them
    package.rs         what's different in the version for the Microsoft Store
    setup.rs install.rs firewall.rs   the setup program
linux/                 the widget for Linux, with the same files for the same jobs
  package.sh           makes dist/XNOTIX-Linux.deb and dist/XNOTIX-Linux.tar.gz
.github/workflows/     builds and tests every change on GitHub
docs/
  full_build.md        how everything is made, in words
  images/              the pictures on this page
tools/demo-phone.js    a pretend phone for trying things out
```

## Not there yet

- Answering messages from the PC
- A Windows signature for the setup program, see the [code signing policy](#code-signing-policy)
- More than one phone at a time
- iPhones, because iOS doesn't let an app read the notifications of other apps
- Tests on Windows 10, with several screens, and with high contrast
- On Linux: typing Chinese, Japanese or Korean in the control center, and tests with Fedora, Arch and others

Ideas, problems and pull requests are welcome. Please don't post your pairing code or pictures with real notifications.

## License

XNOTIX is open source under the [MIT license](LICENSE). It uses other open source software, listed with its licenses in the [third-party notices](THIRD-PARTY-NOTICES.md).

The look is inspired by Apple's notifications. This project isn't connected to or approved by Apple, Google or Microsoft. All people, messages and codes in the pictures are made up.
