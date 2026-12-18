<div align="center">

# XNOTIX for Linux

**Your Android phone's notifications on the Linux desktop, as glass cards with smooth motion. Straight over your own Wi-Fi.**

<img src="https://github.com/sabbirdj/XNOTIX/raw/main/docs/images/linux.png" alt="The widget on KDE Plasma: cards from four apps at the top right, and the control center with the page for the position of the stack.">

</div>

This is the [XNOTIX](https://github.com/sabbirdj/XNOTIX) widget for Linux. It looks and works like the one for Windows, uses the same app on the phone, and has the same control center. Everything that README says about the cards, pop-ups, calls, quiet time and rules also applies here. This page only has what's different.

> [!NOTE]
> This version is new. It runs on a real PC with Ubuntu, and was tested on virtual desktops with Ubuntu 24.04: GNOME and KDE Plasma on Wayland, KDE Plasma and Xfce on X11. If something looks wrong on yours, please [report it](https://github.com/sabbirdj/XNOTIX/issues).

## Install

You need a PC with a 64-bit processor from Intel or AMD, a desktop on X11 or Wayland, and a phone with Android 10 or newer in the same network. On Wayland, the widget runs through XWayland, which practically every desktop brings along.

### 1. On the PC

**Debian, Ubuntu, Linux Mint and their relatives:** install [**XNOTIX-Linux.deb**](https://github.com/sabbirdj/XNOTIX/releases/latest/download/XNOTIX-Linux.deb). A double click does it on most desktops, or this in the folder with the file:

```bash
sudo apt install ./XNOTIX-Linux.deb
```

At the end, `apt` may show a notice about `_apt` and "Permission denied". It only means that the file is in your own folder, and XNOTIX is installed anyway.

Then open XNOTIX from your programs. To start it whenever you sign in, switch that on in the control center under **Widget and system**.

**Every other Linux:** unpack [**XNOTIX-Linux.tar.gz**](https://github.com/sabbirdj/XNOTIX/releases/latest/download/XNOTIX-Linux.tar.gz) and run this in its folder. It installs for your user only and needs no administrator rights:

```bash
./xnotix --install
```

The widget opens right away. From then on it also starts whenever you sign in, and it can [update itself](#update) with one click.

### 2. Let the phone through the firewall

Ubuntu and many others have no active firewall, so there's nothing to do. Fedora, openSUSE and others do have one. XNOTIX uses port 45871, TCP and UDP.

With `firewalld`:

```bash
sudo firewall-cmd --permanent --add-port=45871/tcp --add-port=45871/udp && sudo firewall-cmd --reload
```

With `ufw`:

```bash
sudo ufw allow 45871
```

### 3. On the phone

Get [**XNOTIX.apk**](https://github.com/sabbirdj/XNOTIX/releases/latest/download/XNOTIX.apk), click **I have the app** in the widget, tap **Scan QR code** on the phone, point it at the widget, and turn on the steps under **Setup**. The [main page](https://github.com/sabbirdj/XNOTIX#2-on-the-phone) explains each of them. One phone app works with both, Windows and Linux.

### The icon next to the clock

KDE Plasma, Xfce, Cinnamon, MATE and Ubuntu show it right away. GNOME on other systems needs the extension [AppIndicator and KStatusNotifierItem Support](https://extensions.gnome.org/extension/615/appindicator-support/) for that. Without it, right-click a card to get the same menu.

On GNOME, one click on the icon opens its menu and a double click shows the widget. That's how GNOME does it for all programs.

### Update

XNOTIX only looks for new versions if you switch that on in the control center under **Updates**, or click **Check now** there. With the `.tar.gz`, **Install it** does the rest. With the `.deb`, download the new one and install it over the old one. Your settings and the pairing stay in both cases.

### Remove

- **The `.deb`:** remove it like any other program, or with `sudo apt remove xnotix`.
- **The `.tar.gz`:** run `~/.local/bin/xnotix --uninstall` in a terminal. It asks whether to keep your settings.

The `.deb` can't ask, so your settings stay in `~/.config/XNOTIX`. Delete that folder if you don't want them any more.

## What's different from Windows

| | Windows | Linux |
|---|---|---|
| **Letters** | Segoe UI | Segoe UI, if you have installed it, otherwise Selawik, which Microsoft made with the same widths. Bold text looks a little heavier. |
| **Emoji** | Windows' own | The ones of your system |
| **Menus and text fields** | Windows' own | Drawn by XNOTIX, so that they look the same on every desktop |
| **Sounds** | Windows' own | Ten made by XNOTIX, and the ones of your desktop |
| **Glass** | Blurs your wallpaper | The same. On desktops where XNOTIX can't find the picture, it uses the background color. |
| **A key that shows the widget** | Everywhere | Everywhere on X11. Wayland only lets desktops do that, so add a key in your desktop's settings that runs `xnotix --toggle`. |
| **Keeping pop-ups away from full-screen programs**, if you switch off that they show there | Everywhere | Everywhere on X11. On Wayland only for programs that run through XWayland, such as many games. |
| **Keep on top** | The widget shows what's new, so there's no pop-up | The same, but pop-ups come while something is in full screen, because some desktops put that in front of the widget. On KDE Plasma with Wayland, XNOTIX only notices programs that run through XWayland. If you miss notifications there, switch **Keep on top** off. |
| **Writing Chinese, Japanese or Korean in the control center** | Yes | Not yet. Showing it works. |
| **The pairing code** | Encrypted by Windows | In `settings.json`, which only your user may read. Linux has no such encryption on every desktop. |
| **Updates** | One click | One click with the `.tar.gz`. With the `.deb`, install the new one over the old one. |

## Options

```text
xnotix --toggle      show or hide the widget that's already running
xnotix --hidden      start without showing the widget
xnotix --startup     the same, but only if it was hidden when you last used it
xnotix --quit        close the widget that's already running
xnotix --install     install it for your user, and start it
xnotix --uninstall   take it out again, asks whether to keep the settings
xnotix --version     say which version this is
```

## Something doesn't work?

| Problem | Try this |
|---|---|
| The phone says **Looking for your PC** | Are both in the same network? Is the [firewall](#2-let-the-phone-through-the-firewall) open? |
| It's silent | Install one of `pipewire-bin`, `pulseaudio-utils` or `alsa-utils`. XNOTIX plays its sounds with them. |
| Emoji are empty boxes | Install a font with color emoji, such as `fonts-noto-color-emoji`. |
| The cards have hard edges and no shadow | Your desktop's compositor is off. Xfce, for example, has it under **Window Manager Tweaks**. |
| The widget is behind other windows | Right-click a card and choose **Keep on top**. |

## Build it yourself

The source code is in the folder `linux` of [the project](https://github.com/sabbirdj/XNOTIX). You need [Rust](https://rustup.rs) and nothing else. Every library is written in Rust, so the finished program is one file without any dependencies. That's why Windows can build it too.

```bash
cd linux
```

```bash
cargo build --release --locked
```

The program is then in `target/x86_64-unknown-linux-musl/release`. This makes the `.deb` and the `.tar.gz` from it, in the folder `dist`. On Windows, run it in WSL:

```bash
bash package.sh
```

The tests only run on Linux:

```bash
cargo test --locked
```

After changing a library, `python tools/notices.py` writes the [list of their licenses](THIRD-PARTY-NOTICES.md) again. GitHub makes the same build [for every change](https://github.com/sabbirdj/XNOTIX/actions/workflows/linux.yml).

**Updates.** The widget asks the project's website for a version for `linux`, and only takes a `.tar.gz` with a program that's signed with the key in `windows/assets/update-key.bin`. For your own version, put your key there as the [main page](https://github.com/sabbirdj/XNOTIX#build-it-yourself) says, change the address in `src/update.rs`, and sign the program with `windows\sign-update.ps1` before you run `package.sh`. The signature needs a Windows PC.

## License

[MIT](https://github.com/sabbirdj/XNOTIX/blob/main/LICENSE), like XNOTIX itself. The font Selawik has the SIL Open Font License, and the libraries have [their own free licenses](THIRD-PARTY-NOTICES.md).
