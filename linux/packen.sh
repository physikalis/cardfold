#!/bin/bash
# Baut aus den fertigen Programmen ein .deb (Debian, Ubuntu, Mint) und ein .tar.gz. Aufruf: linux/packen.sh <Programmordner> <Zielordner>
set -euo pipefail
prog=$1; ziel=$2; mkdir -p "$ziel"
fassung=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); bau=$(git rev-list --count HEAD)
w=$(mktemp -d); r=$w/cardfold_${fassung}-${bau}_amd64
install -Dm755 "$prog/Cardfold" "$r/usr/bin/Cardfold"
install -Dm755 "$prog/cardfold-browser" "$r/usr/bin/cardfold-browser"
install -Dm644 linux/de.physikalis.cardfold.desktop -t "$r/usr/share/applications"
install -Dm644 linux/de.physikalis.cardfold.metainfo.xml -t "$r/usr/share/metainfo"
install -Dm644 linux/de.physikalis.cardfold.png -t "$r/usr/share/icons/hicolor/256x256/apps"
install -Dm644 LICENSE "$r/usr/share/doc/cardfold/copyright"
mkdir -p "$r/DEBIAN"
cat > "$r/DEBIAN/control" <<E
Package: cardfold
Version: ${fassung}-${bau}
Architecture: amd64
Maintainer: physikalis <cardfold@physikalis.local>
Installed-Size: $(du -sk "$r/usr" | cut -f1)
Depends: libc6, libfontconfig1, libxkbcommon0
Recommends: xdg-desktop-portal
Section: utils
Priority: optional
Homepage: https://github.com/physikalis/cardfold
Description: Offline password manager and card wallet
 Passwords, bank, loyalty and identity cards in a KeePass compatible vault
 (KDBX). Never connects to the internet; encrypted sync on the local network.
E
dpkg-deb --root-owner-group --build "$r" "$ziel/Cardfold ${fassung} Build ${bau} Linux.deb"
tar -C "$r" --owner=0 --group=0 -czf "$ziel/Cardfold ${fassung} Build ${bau} Linux.tar.gz" usr
rm -rf "${w:?}"
