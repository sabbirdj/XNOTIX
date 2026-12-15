#!/bin/bash
# Packs the finished program as a .deb for Debian and Ubuntu, and as a .tar.gz for every other Linux. Installed
# widgets also get their updates from the .tar.gz.
# Both end up in the folder dist. Needs nothing that Debian and Ubuntu don't bring along, also in WSL.
#
#   bash package.sh [program]
#
#   program   the program that cargo has built. Without it, the one in cargo's usual place.

set -euo pipefail
cd "$(dirname "$0")"

program=${1:-${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-musl/release/XNOTIX}
[ -f "$program" ] || { echo "There's no program at $program. Build it first: cargo build --release --locked" >&2; exit 1; }
if grep -q 'snapshot-panel' "$program"; then
  echo "This program was built with the feature for tests. Build it again without it." >&2
  exit 1
fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

# Not next to the source code: a Windows drive doesn't know who may run or change a file.
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
install -m 755 "$program" "$work/xnotix"
said=$("$work/xnotix" --version)
case $said in *"$version"*) ;; *) echo "The program says '$said', but this is the source code of $version." >&2; exit 1 ;; esac

# Only a program with the project's signature can be an update. Its version, 16 bytes long, comes before the
# signature (512 bytes) and the mark (8 bytes).
if [ "$(tail -c 8 "$program")" = XNOTIXup ]; then
  signed=$(tail -c 536 "$program" | head -c 16 | tr -d '\0')
  [ "$signed" = "$version" ] || { echo "The signature is for version $signed, but this is $version." >&2; exit 1; }
else
  echo "Without the signature that updates need, so this is only for trying out."
fi

# The program has its own icon inside, and puts it where desktops look for it.
"$work/xnotix" --test "$work/installed" --port 45999 --install > /dev/null
icon=icons/hicolor/256x256/apps/xnotix.png

# The .deb
root=$work/deb
install -D -m 755 "$work/xnotix" "$root/usr/bin/xnotix"
install -D -m 644 assets/xnotix.desktop "$root/usr/share/applications/xnotix.desktop"
install -D -m 644 "$work/installed/share/$icon" "$root/usr/share/$icon"
install -D -m 644 ../LICENSE "$root/usr/share/doc/xnotix/copyright"
install -D -m 644 THIRD-PARTY-NOTICES.md "$root/usr/share/doc/xnotix/THIRD-PARTY-NOTICES.md"
mkdir -p "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<END
Package: xnotix
Version: $version
Architecture: amd64
Maintainer: sabbirdj <25466276+sabbirdj@users.noreply.github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Recommends: pipewire-bin | pulseaudio-utils | alsa-utils, libglib2.0-bin, fonts-noto-color-emoji
Suggests: gnome-shell-extension-appindicator
Section: utils
Priority: optional
Homepage: https://xeroxviper.tech
Description: Notifications of an Android phone on the desktop
 XNOTIX shows the notifications of your Android phone as glass cards on
 the desktop. They come straight over your own Wi-Fi, encrypted, and
 never over the internet. Needs the XNOTIX app on the phone.
END
find "$root" -type d -exec chmod 755 {} +
chmod 644 "$root/DEBIAN/control"
mkdir -p dist
deb=XNOTIX-Linux.deb
dpkg-deb --root-owner-group -Zxz --build "$root" "$work/$deb" > /dev/null
install -m 644 "$work/$deb" "dist/$deb"

# The .tar.gz
tar=XNOTIX-Linux.tar.gz
name=xnotix-$version-linux-x86_64
install -D -m 755 "$work/xnotix" "$work/$name/xnotix"
install -m 644 README.md ../LICENSE THIRD-PARTY-NOTICES.md "$work/$name/"
tar -C "$work" --owner=0 --group=0 --numeric-owner --sort=name -czf "$work/$name.tar.gz" "$name"
install -m 644 "$work/$name.tar.gz" "dist/$tar"

(cd dist && sha256sum "$deb" "$tar")
