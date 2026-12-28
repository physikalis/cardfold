# Cardfold Reader

View KeePass vaults (`.kdbx`) in your browser, **read only**. A stopgap until there is an app.

**Open:** <https://physikalis.github.io/cardfold-reader/> · iPhone: open in Safari, tap “Share”, then “Add to Home Screen”.

**Read this first:** this page is loaded from GitHub. Whoever takes over the account, or GitHub itself, can deliver a
modified version that reads your master password. You would not notice while using it. Use at your own risk, without
warranty and, as far as permitted by law, without liability.

**Safer are programs installed on your device:** [KeePassium](https://keepassium.com) (iPhone),
[KeePassDX](https://www.keepassdx.com) (Android), [KeePassXC](https://keepassxc.org) (PC).

A daily check compares the delivered files with the signed list `SHA256SUMS.txt`. It raises an alarm, it does not
protect. Check yourself: `gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt`, fingerprint
`3A88 7E05 9FE0 9E32 06DB  1B23 E02A 8900 8AA8 2FD2`.
The verified `index.html` also runs from your own disk.

Before it offers a new version, the installed reader compares the checksums on GitHub with those on physikalis.de
(`fassung.json`). If physikalis.de lags behind or cannot be reached, you keep the previous version; if the checksums
differ, you get a warning. This catches swapped files and upload mistakes. It does not stop someone who controls the
GitHub account, and it does not protect the first installation. Starting offline checks nothing.

### Check code

For a quick check without GnuPG, compare six emojis. Code of `index.html`, version __VERSION__:

__CODE_EN__

[Download `index.html`](https://github.com/physikalis/cardfold-reader/raw/main/index.html), then drop it on a
[check page](https://physikalis.github.io/cardfold-reader/pruefen.html). The file stays on your device. Use the page of
the site you did **not** get the file from (GitHub or physikalis.de). The code adds to checksum and signature, it does
not replace them: if both sites are taken over at once, only the signature helps. The reader itself never shows a code.

---

## Deutsch

Zeigt KeePass-Tresore im Browser, **nur lesend**. Übergangslösung, bis es eine App gibt. Die Seite kommt von GitHub:
Wer das Konto oder GitHub übernimmt, kann eine veränderte Fassung ausliefern, die das Hauptpasswort mitliest.
Nutzung auf eigene Gefahr. Sicherer sind fest installierte Programme (siehe oben). Die tägliche Prüfung ist ein
Alarm, kein Schutz.

**Prüfcode** von `index.html`, Fassung __VERSION__:

__CODE_DE__

`index.html` herunterladen und auf der [Prüfseite](https://physikalis.github.io/cardfold-reader/pruefen.html) ablegen,
am besten auf der Seite, von der du die Datei **nicht** hast (GitHub oder physikalis.de). Der Code ergänzt Prüfsumme
und Signatur, er ersetzt sie nicht.

License: GPL-3.0-or-later (see `LIZENZEN.txt`)
