# Cardfold Leser (Online-Fassung)

Zeigt KeePass-Tresore (`.kdbx`) im Browser, nur lesend. Übergangslösung, bis es eine App gibt.

**Bitte zuerst lesen:** Diese Seite wird bei GitHub abgeholt. Wer das Konto oder GitHub selbst übernimmt, kann eine
veränderte Fassung ausliefern, die das Hauptpasswort mitliest. Das merkt man beim Benutzen nicht. Nutzung auf eigene
Gefahr, ohne Gewähr und, soweit gesetzlich zulässig, ohne Haftung.

**Sicherer sind Programme, die fest auf dem Gerät installiert sind:**

- iPhone: [KeePassium](https://keepassium.com)
- Android: [KeePassDX](https://www.keepassdx.com)
- PC: [KeePassXC](https://keepassxc.org)

## Wächter

Täglich vergleicht GitHub die ausgelieferten Dateien mit der signierten Liste `SHA256SUMS.txt` und meldet
Abweichungen. Das ist ein Alarm, kein Schutz.

Selbst prüfen: `gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt`, Fingerabdruck
`3A88 7E05 9FE0 9E32 06DB  1B23 E02A 8900 8AA8 2FD2`.

Quelltext: <https://github.com/physikalis/cardfold-rs> · Lizenz: GPL-3.0-or-later (siehe `LIZENZEN.txt`)
