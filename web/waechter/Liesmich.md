# Cardfold Reader

View KeePass vaults (`.kdbx`) in your browser, **read only**. A stopgap until there is an app.

**Open:** <https://cardfold.physikalis.de/> or <https://physikalis.github.io/cardfold-reader/> (two identical copies) ·
iPhone: open in Safari, wait for “Verified”, tap “Share”, then “Add to Home Screen”.

**Read this first:** the page is loaded from a server. Whoever takes over that server or account can deliver a
modified version that reads your master password. You would not notice while using it. Use at your own risk, without
warranty and, as far as permitted by law, without liability.

**Safer are programs installed on your device:** [KeePassium](https://keepassium.com) (iPhone),
[KeePassDX](https://www.keepassdx.com) (Android), [KeePassXC](https://keepassxc.org) (PC).

Every day two independent checks (GitHub and netcup) compare all files of both copies with the signed list
`SHA256SUMS.txt`. They raise an alarm, they do not protect. Check yourself: `gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt`, fingerprint
`3A88 7E05 9FE0 9E32 06DB  1B23 E02A 8900 8AA8 2FD2`.
The verified `index.html` also runs from your own disk.

Before it installs itself or a new version, the reader downloads the other copy completely, compares both file by file
and recomputes all checksums. Only if everything matches can it be installed or updated. If the copies differ, it warns
and does not open a vault; if the other copy lags behind or cannot be reached, nothing is installed and an installed
reader keeps its version. Limit: the comparing code comes from the site you install from. Whoever controls that site can
remove it; then only the daily checks notice. Starting offline checks nothing.

### Check code

For a quick check without GnuPG, compare six emojis. Code of `index.html`, version __VERSION__:

__CODE_EN__

[Download `index.html`](https://github.com/physikalis/cardfold-reader/raw/main/index.html), then drop it on a
[check page](https://physikalis.github.io/cardfold-reader/pruefen.html). The file stays on your device. Use the page of
the site you did **not** get the file from (GitHub or physikalis.de). The code adds to checksum and signature, it does
not replace them: if both sites are taken over at once, only the signature helps. The reader itself never shows a code.

---

## Deutsch

Zeigt KeePass-Tresore im Browser, **nur lesend**. Übergangslösung, bis es eine App gibt. Es gibt zwei gleiche
Kopien, <https://cardfold.physikalis.de/> und <https://physikalis.github.io/cardfold-reader/>. Installieren und
aktualisieren lässt sich der Reader nur, wenn beide Datei für Datei gleich sind und alle Prüfsummen stimmen. Grenze: Wer
den Server übernimmt, von dem du installierst, kann diese Prüfung entfernen und eine veränderte Fassung ausliefern, die das Hauptpasswort mitliest.
Nutzung auf eigene Gefahr. Sicherer sind fest installierte Programme (siehe oben). Die tägliche Prüfung ist ein
Alarm, kein Schutz.

**Prüfcode** von `index.html`, Fassung __VERSION__:

__CODE_DE__

`index.html` herunterladen und auf der [Prüfseite](https://physikalis.github.io/cardfold-reader/pruefen.html) ablegen,
am besten auf der Seite, von der du die Datei **nicht** hast (GitHub oder physikalis.de). Der Code ergänzt Prüfsumme
und Signatur, er ersetzt sie nicht.

License: GPL-3.0-or-later (see `LIZENZEN.txt`)
