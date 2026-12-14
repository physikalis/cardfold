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

---

## Deutsch

Zeigt KeePass-Tresore im Browser, **nur lesend**. Übergangslösung, bis es eine App gibt. Die Seite kommt von GitHub:
Wer das Konto oder GitHub übernimmt, kann eine veränderte Fassung ausliefern, die das Hauptpasswort mitliest.
Nutzung auf eigene Gefahr. Sicherer sind fest installierte Programme (siehe oben). Die tägliche Prüfung ist ein
Alarm, kein Schutz.

License: GPL-3.0-or-later (see `LIZENZEN.txt`)
