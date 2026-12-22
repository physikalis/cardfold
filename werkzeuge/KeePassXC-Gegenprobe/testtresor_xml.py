# Erzeugt einen KeePass-2-XML-Testtresor (nur erfundene Testdaten) für die KeePassXC-Gegenprobe (gegenprobe.sh).
import base64, sys
def u(b): return base64.b64encode(bytes([b]*16)).decode()
def s(k, v, p=False):
    from xml.sax.saxutils import escape
    pa = ' ProtectInMemory="True"' if p else ''
    return f'<String><Key>{escape(k)}</Key><Value{pa}>{escape(v)}</Value></String>'
T = '<Times><CreationTime>2025-01-02T03:04:05Z</CreationTime><LastModificationTime>2025-01-02T03:04:05Z</LastModificationTime><LastAccessTime>2025-01-02T03:04:05Z</LastAccessTime><ExpiryTime>2025-01-02T03:04:05Z</ExpiryTime><Expires>False</Expires><UsageCount>0</UsageCount><LocationChanged>2025-01-02T03:04:05Z</LocationChanged></Times>'
def entry(n, felder, extra='', tags='', hist=''):
    return f'<Entry><UUID>{u(n)}</UUID><IconID>0</IconID><ForegroundColor></ForegroundColor><BackgroundColor></BackgroundColor><OverrideURL></OverrideURL><Tags>{tags}</Tags>{T}' + ''.join(s(*f) for f in felder) + extra + f'<AutoType><Enabled>True</Enabled><DataTransferObfuscation>0</DataTransferObfuscation></AutoType>{hist}</Entry>'
haupt_felder = [("Title","Hauptkonto"),("UserName","erika.musterfrau"),("Password","Muster-Kennwort-1",True),("URL","https://bank.example"),("Notes","Testnotiz Hauptkonto"),
                ("Kundennummer","K-4711"),("Online-PIN","2468",True),("Leer",""),("Sicherheitsfrage","Lieblingsfarbe: blau",True)]
haupt_alt = [("Title","Hauptkonto"),("UserName","erika.musterfrau"),("Password","Altes-Kennwort-0",True),("URL","https://bank.example"),("Notes","")]
haupt = entry(0x11, haupt_felder,
    extra='<Binary><Key>vertrag.txt</Key><Value Ref="0"/></Binary>',
    tags='Bank;Privat',
    hist='<History>' + entry(0x11, haupt_alt).replace('<Entry>','<Entry>',1) + '</History>')
haupt = haupt.replace('<ForegroundColor></ForegroundColor><BackgroundColor></BackgroundColor><OverrideURL></OverrideURL>',
                      '<ForegroundColor>#CC0000</ForegroundColor><BackgroundColor>#FFFFCC</BackgroundColor><OverrideURL>cmd://firefox {URL}</OverrideURL>', 1)
haupt = haupt.replace('<AutoType><Enabled>True</Enabled><DataTransferObfuscation>0</DataTransferObfuscation></AutoType><History>',
                      '<AutoType><Enabled>True</Enabled><DataTransferObfuscation>0</DataTransferObfuscation><DefaultSequence>{USERNAME}{TAB}{TAB}{PASSWORD}{ENTER}</DefaultSequence><Association><Window>Testbank*</Window><KeystrokeSequence>{PASSWORD}{ENTER}</KeystrokeSequence></Association></AutoType><History>', 1)
zweit = entry(0x22, [("Title","Zweitzugang"),("UserName","{REF:U@I:11111111111111111111111111111111}"),("Password","{REF:P@T:Hauptkonto}",True),
                     ("URL","{REF:A@T:Hauptkonto}"),("Notes","Kunde {S:Kundennummer}, angemeldet als {USERNAME}"),("Kundennummer","{REF:N@I:11111111111111111111111111111111}"),
                     ("Geheimzahl","{S:Online-PIN}",True)])
kette = entry(0x33, [("Title","Kette"),("UserName","{REF:U@T:Zweitzugang}"),("Password","{REF:P@T:Zweitzugang}",True),("URL",""),("Notes","")])
kaputt = entry(0x44, [("Title","Ohne Ziel"),("UserName","max"),("Password","{REF:P@T:Gibt es nicht}",True),("URL",""),("Notes","")])
platz = entry(0x55, [("Title","Platzhalter"),("UserName","max.mustermann"),("Password","Platz-Kennwort-5",True),("URL","https://{USERNAME}.example"),("Notes","{TITLE} unter {URL}")])
passkey = entry(0x66, [("Title","Beispiel-Shop"),("UserName","erika"),("Password",""),("URL","https://shop.example"),("Notes",""),
                       ("KPEX_PASSKEY_CREDENTIAL_ID","dGVzdC1jcmVkZW50aWFsLWlk"),
                       ("KPEX_PASSKEY_PRIVATE_KEY_PEM","-----BEGIN PRIVATE KEY-----\nTUVTVC1TQ0hMVUVTU0VMLU5VUi1aVU0tVEVTVEVO\n-----END PRIVATE KEY-----",True),
                       ("KPEX_PASSKEY_RELYING_PARTY","shop.example"),("KPEX_PASSKEY_USERNAME","erika"),("KPEX_PASSKEY_USER_HANDLE","dXNlci1oYW5kbGU",True)],
                  tags='Passkey')
zyklus_a = entry(0x77, [("Title","Zyklus A"),("UserName",""),("Password","{REF:P@T:Zyklus B}",True),("URL",""),("Notes","")])
zyklus_b = entry(0x78, [("Title","Zyklus B"),("UserName",""),("Password","{REF:P@T:Zyklus A}",True),("URL",""),("Notes","")])
def group(n, name, inhalt):
    return f'<Group><UUID>{u(n)}</UUID><Name>{name}</Name><Notes></Notes><IconID>48</IconID>{T}<IsExpanded>True</IsExpanded><DefaultAutoTypeSequence></DefaultAutoTypeSequence><EnableAutoType>null</EnableAutoType><EnableSearching>null</EnableSearching><LastTopVisibleEntry>AAAAAAAAAAAAAAAAAAAAAA==</LastTopVisibleEntry>{inhalt}</Group>'
bin0 = base64.b64encode("Vertragstext (Testdaten)".encode()).decode()
xml = f'''<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<KeePassFile><Meta><Generator>Handgeschrieben</Generator><DatabaseName>Gegenprobe</DatabaseName><DatabaseNameChanged>2025-01-02T03:04:05Z</DatabaseNameChanged>
<MemoryProtection><ProtectTitle>False</ProtectTitle><ProtectUserName>False</ProtectUserName><ProtectPassword>True</ProtectPassword><ProtectURL>False</ProtectURL><ProtectNotes>False</ProtectNotes></MemoryProtection>
<RecycleBinEnabled>True</RecycleBinEnabled><HistoryMaxItems>10</HistoryMaxItems><HistoryMaxSize>6291456</HistoryMaxSize>
<Binaries><Binary ID="0" Compressed="False">{bin0}</Binary></Binaries></Meta>
<Root>{group(1, "Gegenprobe", group(2, "Banken", haupt + zweit + kette) + group(3, "Web", kaputt + platz + passkey + zyklus_a + zyklus_b))}<DeletedObjects/></Root></KeePassFile>'''
open(sys.argv[1], "w", encoding="utf-8").write(xml)
