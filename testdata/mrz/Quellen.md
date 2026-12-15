# Musterbilder für die MRZ-Erkennung

Nur amtliche Muster („Erika Mustermann“, „Leon Mustermann“) des Bundesministeriums des Innern bzw. der
Bundesdruckerei. Keine echten Personendaten. Alle Bilder stehen auf Wikimedia Commons als gemeinfrei
(amtliche Werke, „Public domain“), geladen am 14.12.2026. Wo das Original wegen Zugriffsbegrenzung nicht
abrufbar war, wurde die Commons-Vorschau in der angegebenen Breite verwendet.

Zu jedem Bild `X.jpg` gehört `X.jpg.txt` mit den erwarteten MRZ-Zeilen; `-` heißt: Bild ohne MRZ, es darf
kein Treffer kommen. Der Test `musterbilder` in `tests/mrz_lesen.rs` liest alle Paare.

| Datei | Dokument | Format | Quelle (Commons-Datei) | Urheber laut Commons | Breite |
|---|---|---|---|---|---|
| Mustermann Reisepass 1988.jpg | Reisepass 1988 (Daten noch TTMMJJ) | TD3 | File:Mustermann Reisepass 1988.jpg | BMI | Vorschau 960 px |
| Mustermann Reisepass 2000.jpg | Reisepass 2000 | TD3 | File:Mustermann Reisepass 2000.jpg | BMI | Original |
| Mustermann Reisepass 2001.jpg | Reisepass 2001 (Typ PD) | TD3 | File:Mustermann Reisepass 2001.jpg | BMI (Hochladen M. Schindler) | Vorschau 1280 px |
| Mustermann Reisepass 2005.jpg | Reisepass 2005 | TD3 | File:Mustermann Reisepass 2005.jpg | BMI | Vorschau 960 px |
| Mustermann Reisepass 2007.jpg | Reisepass 2007 | TD3 | File:Mustermann Reisepass 2007.jpg | BMI | Vorschau 500 px |
| Mustermann Reisepass 2017.jpg | Reisepass 2017 | TD3 | File:Mustermann Reisepass 2017.jpg | BMI | Vorschau 500 px |
| Reisepass Specimen.jpg | Specimen Bundesdruckerei (Staat „BDR“) | TD3 | File:Reisepass Specimen.jpg | Bundesdruckerei | Vorschau 500 px |
| Mustermann Kinderpass.jpg | Kinderreisepass (Typ PC) | TD3 | File:Mustermann Kinderpass.jpg | BMI | Original (412 px) |
| Mustermann Kinderpass 2013.jpg | Kinderreisepass 2013 | TD3 | File:Mustermann Kinderpass 2013.jpg | BMI | Vorschau 1280 px |
| Mustermann vorlaeufiger Reisepass 2013.jpg | Vorläufiger Reisepass 2013 | TD3 | File:Mustermann vorlaeufiger Reisepass 2013.jpg | BMI | Vorschau 1280 px |
| Mustermann 1987.jpg | Personalausweis 1987, Zeilen nur 35 Zeichen (vor der ICAO-Norm 2 × 36) – kein Treffer erwartet | – | File:Mustermann 1987.jpg | BMI | Original |
| Mustermann Deutscher Personalausweis (2010) Rückseite.jpg | Personalausweis 2010, Rückseite | TD1 | File:Mustermann Deutscher Personalausweis (2010) Rückseite.jpg | BMI | Vorschau 960 px |
| Neuer deutscher Personalausweis ab 1. November 2010, Vorder- und Rückseite (Muster).jpg | Personalausweis 2010, beide Seiten mit Beschriftung | TD1 | gleichnamige Datei | BMI | Vorschau 1920 px |
| Personalausweis (2021).png | Personalausweis 2021, beide Seiten | TD1 | File:Personalausweis (2021).png | Bundesrepublik Deutschland | Vorschau 500 px |
| Deutscher Personalausweis (2010 Version).jpg | Vorderseite ohne MRZ | – | gleichnamige Datei | BMI | Original |
| Deutscher Personalausweis (2019 Version).jpg | Vorderseite ohne MRZ | – | gleichnamige Datei | BMI | Original |
| Mustermann PA 2007 RS.jpg | Rückseite ohne MRZ | – | File:Mustermann PA 2007 RS.jpg | BMI | Original |

Commons-Adresse jeweils: `https://commons.wikimedia.org/wiki/<Commons-Datei>`.
