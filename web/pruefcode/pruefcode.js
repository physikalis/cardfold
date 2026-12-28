// Emoji-Prüfcode des Cardfold Readers, Verfahren 1. Lizenz: GPL-3.0-or-later (Physikalis)
//
// SHA-256 der Datei → PBKDF2-HMAC-SHA-256 (Salt und Runden unten) → die ersten 6 Byte wählen je eines von 256 Emojis.
// Die Runden bremsen absichtlich: Ohne sie ließe sich zu einem Code von 48 Bit schnell eine Fälschung mit denselben
// Emojis suchen. Der Code ergänzt Prüfsumme und Signatur, er ersetzt sie nicht.
//
// WICHTIG: Jede Änderung an Liste, Reihenfolge, Salt oder Runden ändert alle Codes. Dann VERFAHREN und SALT erhöhen.
// bauen.py und waechter/pruefen.py lesen Liste, Salt und Runden aus dieser Datei; es gibt sie nur hier.
"use strict";
const CardfoldPruefcode = (() => {
  const VERFAHREN = 1;
  const SALT = "cardfold-pruefcode-1";
  const RUNDEN = 1000000;
  // [Emoji, deutsch, englisch, spanisch]
  const LISTE = /*LISTE*/[
["🐶","Hund","dog","perro"],["🐱","Katze","cat","gato"],["🐭","Maus","mouse","ratón"],["🐰","Hase","rabbit","conejo"],
["🦊","Fuchs","fox","zorro"],["🐻","Bär","bear","oso"],["🐼","Panda","panda","panda"],["🐨","Koala","koala","koala"],
["🐯","Tiger","tiger","tigre"],["🦁","Löwe","lion","león"],["🐮","Kuh","cow","vaca"],["🐷","Schwein","pig","cerdo"],
["🐸","Frosch","frog","rana"],["🐵","Affe","monkey","mono"],["🐔","Huhn","chicken","gallina"],["🐧","Pinguin","penguin","pingüino"],
["🐦","Vogel","bird","pájaro"],["🦆","Ente","duck","pato"],["🦅","Adler","eagle","águila"],["🦉","Eule","owl","búho"],
["🦇","Fledermaus","bat","murciélago"],["🦄","Einhorn","unicorn","unicornio"],["🐝","Biene","bee","abeja"],["🐛","Raupe","caterpillar","oruga"],
["🦋","Schmetterling","butterfly","mariposa"],["🐌","Schnecke","snail","caracol"],["🐞","Marienkäfer","ladybird","mariquita"],["🐜","Ameise","ant","hormiga"],
["🦂","Skorpion","scorpion","escorpión"],["🐢","Schildkröte","turtle","tortuga"],["🐍","Schlange","snake","serpiente"],["🦎","Eidechse","lizard","lagarto"],
["🐙","Krake","octopus","pulpo"],["🦀","Krabbe","crab","cangrejo"],["🐡","Kugelfisch","pufferfish","pez globo"],["🐠","Fisch","fish","pez"],
["🐬","Delfin","dolphin","delfín"],["🐳","Wal","whale","ballena"],["🐊","Krokodil","crocodile","cocodrilo"],["🐘","Elefant","elephant","elefante"],
["🐫","Kamel","camel","camello"],["🦒","Giraffe","giraffe","jirafa"],["🐑","Schaf","sheep","oveja"],["🦌","Hirsch","deer","ciervo"],
["🦃","Truthahn","turkey","pavo"],["🦔","Igel","hedgehog","erizo"],["🐾","Pfoten","paw prints","huellas"],["🐚","Muschel","shell","concha"],
["🌵","Kaktus","cactus","cactus"],["🎄","Weihnachtsbaum","Christmas tree","árbol de Navidad"],["🌳","Baum","tree","árbol"],["🌴","Palme","palm tree","palmera"],
["🍀","Kleeblatt","clover","trébol"],["🍄","Pilz","mushroom","hongo"],["🌻","Sonnenblume","sunflower","girasol"],["🌹","Rose","rose","rosa"],
["🌷","Tulpe","tulip","tulipán"],["🍁","Ahornblatt","maple leaf","hoja de arce"],["🌾","Getreide","grain","trigo"],["💐","Blumenstrauß","bouquet","ramo de flores"],
["🌍","Erde","Earth","Tierra"],["🌙","Mond","moon","luna"],["⭐","Stern","star","estrella"],["🌞","Sonne","sun","sol"],
["🌈","Regenbogen","rainbow","arcoíris"],["⛄","Schneemann","snowman","muñeco de nieve"],["⚡","Blitz","lightning","rayo"],["🔥","Feuer","fire","fuego"],
["💧","Tropfen","drop","gota"],["🌊","Welle","wave","ola"],["🌋","Vulkan","volcano","volcán"],["☔","Regenschirm","umbrella","paraguas"],
["⛅","Wolke","cloud","nube"],["🗻","Berg","mountain","montaña"],["🍎","Apfel","apple","manzana"],["🍐","Birne","pear","pera"],
["🍊","Orange","orange","naranja"],["🍋","Zitrone","lemon","limón"],["🍌","Banane","banana","plátano"],["🍉","Wassermelone","watermelon","sandía"],
["🍇","Trauben","grapes","uvas"],["🍓","Erdbeere","strawberry","fresa"],["🍒","Kirschen","cherries","cerezas"],["🍍","Ananas","pineapple","piña"],
["🥝","Kiwi","kiwi","kiwi"],["🥑","Avocado","avocado","aguacate"],["🍆","Aubergine","aubergine","berenjena"],["🥕","Karotte","carrot","zanahoria"],
["🌽","Mais","corn","maíz"],["🥒","Gurke","cucumber","pepino"],["🥜","Erdnuss","peanut","maní"],["🌰","Kastanie","chestnut","castaña"],
["🍞","Brot","bread","pan"],["🥐","Croissant","croissant","cruasán"],["🥨","Brezel","pretzel","pretzel"],["🧀","Käse","cheese","queso"],
["🥚","Ei","egg","huevo"],["🍳","Spiegelei","fried egg","huevo frito"],["🍔","Hamburger","hamburger","hamburguesa"],["🍟","Pommes","fries","papas fritas"],
["🍕","Pizza","pizza","pizza"],["🌭","Hotdog","hot dog","hot dog"],["🌮","Taco","taco","taco"],["🍝","Spaghetti","spaghetti","espaguetis"],
["🍣","Sushi","sushi","sushi"],["🥗","Salat","salad","ensalada"],["🥞","Pfannkuchen","pancakes","panqueques"],["🍦","Eis","ice cream","helado"],
["🍩","Donut","doughnut","dona"],["🍪","Keks","cookie","galleta"],["🎂","Torte","cake","torta"],["🍫","Schokolade","chocolate","chocolate"],
["🍬","Bonbon","sweet","caramelo"],["🍭","Lutscher","lollipop","chupetín"],["🍿","Popcorn","popcorn","palomitas"],["🍯","Honig","honey","miel"],
["🍼","Babyflasche","baby bottle","biberón"],["☕","Kaffee","coffee","café"],["🍷","Wein","wine","vino"],["🍺","Bier","beer","cerveza"],
["🍹","Cocktail","cocktail","cóctel"],["🍴","Besteck","cutlery","cubiertos"],["🥄","Löffel","spoon","cuchara"],["🚗","Auto","car","auto"],
["🚌","Bus","bus","autobús"],["🚒","Feuerwehrauto","fire engine","camión de bomberos"],["🚑","Krankenwagen","ambulance","ambulancia"],["🚜","Traktor","tractor","tractor"],
["🚲","Fahrrad","bicycle","bicicleta"],["🛵","Motorroller","scooter","motoneta"],["🚂","Lokomotive","locomotive","locomotora"],["🚁","Hubschrauber","helicopter","helicóptero"],
["🛫","Flugzeug","airplane","avión"],["🚀","Rakete","rocket","cohete"],["🛸","Ufo","UFO","ovni"],["⛵","Segelboot","sailboat","velero"],
["🚢","Schiff","ship","barco"],["⚓","Anker","anchor","ancla"],["🚦","Ampel","traffic light","semáforo"],["🚧","Absperrung","barrier","barrera"],
["⛽","Zapfsäule","fuel pump","surtidor"],["🎡","Riesenrad","Ferris wheel","rueda de la fortuna"],["🎢","Achterbahn","roller coaster","montaña rusa"],["🎠","Karussell","carousel","carrusel"],
["🎪","Zirkus","circus","circo"],["⛺","Zelt","tent","carpa"],["🏠","Haus","house","casa"],["🏰","Burg","castle","castillo"],
["⛪","Kirche","church","iglesia"],["🗼","Turm","tower","torre"],["🗽","Freiheitsstatue","Statue of Liberty","Estatua de la Libertad"],["🗿","Steinkopf","stone head","moái"],
["🌉","Brücke","bridge","puente"],["⛲","Springbrunnen","fountain","fuente"],["🏭","Fabrik","factory","fábrica"],["⌚","Armbanduhr","watch","reloj de pulsera"],
["⏰","Wecker","alarm clock","despertador"],["⏳","Sanduhr","hourglass","reloj de arena"],["📱","Handy","phone","teléfono"],["💻","Laptop","laptop","laptop"],
["📷","Kamera","camera","cámara"],["📺","Fernseher","television","televisor"],["📻","Radio","radio","radio"],["🔋","Batterie","battery","batería"],
["💡","Glühbirne","light bulb","foco"],["🔦","Taschenlampe","torch","linterna"],["🔌","Stecker","plug","enchufe"],["💾","Diskette","floppy disk","disquete"],
["💿","CD","CD","CD"],["📚","Bücher","books","libros"],["📰","Zeitung","newspaper","periódico"],["📫","Briefkasten","mailbox","buzón"],
["📦","Paket","parcel","paquete"],["📎","Büroklammer","paper clip","clip"],["📌","Reißzwecke","drawing pin","chinche"],["📏","Lineal","ruler","regla"],
["🔍","Lupe","magnifying glass","lupa"],["🔑","Schlüssel","key","llave"],["🔒","Schloss","padlock","candado"],["🔨","Hammer","hammer","martillo"],
["🔧","Schraubenschlüssel","spanner","llave inglesa"],["🔩","Schraube","bolt","perno"],["🔬","Mikroskop","microscope","microscopio"],["🔭","Teleskop","telescope","telescopio"],
["📡","Satellitenschüssel","satellite dish","antena parabólica"],["💊","Pille","pill","pastilla"],["💉","Spritze","syringe","jeringa"],["🚪","Tür","door","puerta"],
["🚽","Toilette","toilet","inodoro"],["🚿","Dusche","shower","ducha"],["🛁","Badewanne","bathtub","bañera"],["🛒","Einkaufswagen","shopping cart","carrito"],
["🎁","Geschenk","present","regalo"],["🎈","Luftballon","balloon","globo"],["🎃","Kürbis","pumpkin","calabaza"],["🎀","Schleife","bow","lazo"],
["🎩","Zylinder","top hat","sombrero de copa"],["👑","Krone","crown","corona"],["💎","Diamant","diamond","diamante"],["💍","Ring","ring","anillo"],
["👓","Brille","glasses","lentes"],["👕","T-Shirt","T-shirt","camiseta"],["👖","Hose","trousers","pantalón"],["👗","Kleid","dress","vestido"],
["👟","Turnschuh","trainer","zapatilla"],["👠","Stöckelschuh","high heel","tacón"],["🎒","Rucksack","backpack","mochila"],["👜","Handtasche","handbag","cartera"],
["💼","Aktentasche","briefcase","maletín"],["💰","Geldsack","money bag","bolsa de dinero"],["🔔","Glocke","bell","campana"],["📣","Megafon","megaphone","megáfono"],
["🏺","Amphore","amphora","ánfora"],["💺","Sitz","seat","asiento"],["🧦","Socken","socks","medias"],["🧤","Handschuhe","gloves","guantes"],
["⚽","Fußball","football","pelota de fútbol"],["🏀","Basketball","basketball","baloncesto"],["🏈","American Football","American football","fútbol americano"],["⚾","Baseball","baseball","béisbol"],
["🎾","Tennis","tennis","tenis"],["🎱","Billardkugel","billiard ball","bola de billar"],["🏓","Tischtennis","table tennis","ping-pong"],["🎳","Bowling","bowling","bolos"],
["🎣","Angel","fishing rod","caña de pescar"],["🥊","Boxhandschuh","boxing glove","guante de boxeo"],["🎿","Ski","skis","esquís"],["⛳","Golf","golf","golf"],
["🏆","Pokal","trophy","trofeo"],["🥇","Goldmedaille","gold medal","medalla de oro"],["🎯","Zielscheibe","target","diana"],["🎲","Würfel","die","dado"],
["🎮","Gamepad","game controller","mando"],["🎨","Farbpalette","palette","paleta"],["🎬","Filmklappe","clapperboard","claqueta"],["🎭","Masken","masks","máscaras"],
["🎤","Mikrofon","microphone","micrófono"],["🎧","Kopfhörer","headphones","audífonos"],["🎸","Gitarre","guitar","guitarra"],["🎹","Klavier","piano","piano"],
["🎺","Trompete","trumpet","trompeta"],["🎻","Geige","violin","violín"],["🥁","Trommel","drum","tambor"],["👻","Gespenst","ghost","fantasma"],
["👽","Außerirdischer","alien","extraterrestre"],["🤖","Roboter","robot","robot"],["💀","Totenkopf","skull","calavera"],["👀","Augen","eyes","ojos"],
["👄","Mund","mouth","boca"],["💙","blaues Herz","blue heart","corazón azul"],["❓","Fragezeichen","question mark","signo de pregunta"],["🤡","Clown","clown","payaso"],
["🧠","Gehirn","brain","cerebro"],["🔱","Dreizack","trident","tridente"],["🏮","Lampion","paper lantern","farolito"],["🎓","Doktorhut","graduation cap","birrete"]
]/*ENDE*/;

  const hex = puffer => Array.from(new Uint8Array(puffer), b => b.toString(16).padStart(2, "0")).join("");
  const bytes = text => Uint8Array.from(text.match(/../g), b => parseInt(b, 16));

  // Code zu einer SHA-256-Prüfsumme (64 Hexziffern): sechs Einträge { emoji, de, en, es }
  async function ausSumme(summe) {
    if (!/^[0-9a-f]{64}$/i.test(summe)) throw new Error("keine SHA-256-Prüfsumme");
    const schluessel = await crypto.subtle.importKey("raw", bytes(summe.toLowerCase()), "PBKDF2", false, ["deriveBits"]);
    const roh = await crypto.subtle.deriveBits({ name: "PBKDF2", hash: "SHA-256", salt: new TextEncoder().encode(SALT), iterations: RUNDEN }, schluessel, 256);
    return Array.from(new Uint8Array(roh, 0, 6), i => ({ emoji: LISTE[i][0], de: LISTE[i][1], en: LISTE[i][2], es: LISTE[i][3] }));
  }

  // Prüfsumme einer Datei (File oder Blob), nur im Browser gerechnet
  async function summe(datei) { return hex(await crypto.subtle.digest("SHA-256", await datei.arrayBuffer())); }

  return Object.freeze({ VERFAHREN, SALT, RUNDEN, LISTE, summe, ausSumme });
})();
if (typeof module !== "undefined") module.exports = CardfoldPruefcode;
