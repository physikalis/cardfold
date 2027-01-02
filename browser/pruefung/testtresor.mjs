// KeePass-XML mit erfundenen Einträgen für echt.mjs: node testtresor.mjs <Datei.xml>
import { writeFileSync } from "node:fs";
const eintraege = [
  { Title: "Beispielkonto", UserName: "erika", Password: "geheim-1", URL: "http://127.0.0.1:18199", otp: "otpauth://totp/Beispiel?secret=JBSWY3DPEHPK3PXP&period=30&digits=6" },
  { Title: "Anbieterkonto", UserName: "erika@example.com", Password: "anbieter-1", URL: "http://konto.beispiel.localhost:18199" },
  { Title: "Testkarte", "Card Number": "4111111111111111", Expiry: "08/2029", CVV: "123", Cardholder: "ERIKA MUSTER" },
  { Title: "Router", UserName: "admin", Password: "router-1", URL: "http://fritz.box" },
  { Title: "Forum", UserName: "erika", Password: "forum-1", URL: "http://forum.example" },
  { Title: "Nur https", UserName: "erika", Password: "nie-http-1", URL: "https://forum.example" },
  { Title: "Vorab angelegt", UserName: "vorab@example.com", Password: "vorab-1" },
];
const GEHEIM = ["Password", "CVV", "Card Number", "otp"], id = n => Buffer.alloc(16, n).toString("base64"), xml = t => t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
const felder = e => Object.entries(e).map(([k, v]) => `<String><Key>${k}</Key><Value${GEHEIM.includes(k) ? ' ProtectInMemory="True"' : ""}>${xml(v)}</Value></String>`).join("");
writeFileSync(process.argv[2], `<?xml version="1.0" encoding="utf-8"?>
<KeePassFile><Meta><DatabaseName>Testtresor</DatabaseName></Meta><Root><Group><UUID>${id(1)}</UUID><Name>Testtresor</Name>
${eintraege.map((e, i) => `<Entry><UUID>${id(16 + i)}</UUID>${felder(e)}</Entry>`).join("\n")}
</Group></Root></KeePassFile>
`);
