// Speicherfrage, Hinweise und Menüs in allen Sprachen und Fensterbreiten: Kein Text und kein Knopf darf abgeschnitten,
// verdeckt oder außerhalb des Fensters sein.   node browser/pruefung/sprachen.mjs <firefox.exe> <Arbeitsordner> [Sprache,…]
import { spawnSync } from "node:child_process";
import { readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
const [firefox, arbeit, nur] = process.argv.slice(2), hier = n => fileURLToPath(new URL(n, import.meta.url));
let schlecht = 0;
for (const s of nur ? nur.split(",") : readdirSync(hier("../ausgabe/firefox/_locales"))) {
  console.log(`== ${s}`);
  schlecht += spawnSync(process.execPath, [hier("lauf.mjs"), firefox, join(arbeit, s), "kaesten"], { stdio: "inherit", env: { ...process.env, SPRACHE: s } }).status !== 0;
}
console.log(schlecht ? `${schlecht} Sprachen mit Fehlern` : "alle Sprachen in Ordnung");
process.exit(schlecht ? 1 : 0);
