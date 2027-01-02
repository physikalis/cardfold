// Musterseiten für beide Prüfstände (lauf.mjs, echt.mjs), nur erfundene Werte
export const PORT = 18199, SEITE = `http://127.0.0.1:${PORT}`, ANBIETER = `http://konto.beispiel.localhost:${PORT}`;
const knopf = "<button>Weiter</button>";
export const S = {
  anmeldung: `<form action=/danach><input name=username autocomplete=username><input type=password name=password>${knopf}</form>`,
  netcup: `<form method=post><input type=text name="tan" placeholder="TAN" autocomplete="off" class="form-control">${knopf}</form>`,
  kaestchen: `<form>${[1, 2, 3, 4, 5, 6].map(i => `<input type=tel maxlength=1 name=c${i} style="width:40px">`).join("")}${knopf}</form>`,
  karte: `<form><input autocomplete=cc-number name=n><input name=ablauf placeholder="MM/JJ"><input name=cvc placeholder=CVC maxlength=4><input autocomplete=cc-name name=inhaber>${knopf}</form>`,
  gruppen: `<form>${[1, 2, 3, 4].map(i => `<input type=tel maxlength=4 name=cardnumber${i} style="width:60px">`).join("")}<input name=m placeholder=MM maxlength=2><input name=j placeholder=JJ maxlength=2><input name=cvv maxlength=4>${knopf}</form>`,
  auswahl: `<form><input autocomplete=cc-number name=n><select autocomplete=cc-exp-month name=m><option value="">-<option value=1>01<option value=8>08</select><select autocomplete=cc-exp-year name=j><option value="">-<option>2028<option>2029</select>${knopf}</form>`,
  mitglied: `<form><input name=vorname placeholder=Vorname><input name=mitgliedsnummer placeholder="Mitgliedsnummer">${knopf}</form>`,
  kph: `<form><input name=username><input name=filiale placeholder=Filiale><input type=password name=password>${knopf}</form>`,
  spaet: `<div id=z></div><script>setTimeout(()=>{z.innerHTML='<form><input name=tan placeholder=TAN><button>OK</button></form>'},900)</script>`,
  dialog: `<dialog id=d><form><input name=username autocomplete=username><input type=password name=password></form></dialog><script>d.showModal()</script>`,
  schatten: `<div id=w></div><script>w.attachShadow({mode:"open"}).innerHTML='<form><input name=username autocomplete=username><input type=password name=password></form>'</script>`,
  zwei: `<form id=neu><input name=email type=email placeholder="Newsletter"><button>Ja</button></form><form id=konto><input name=username autocomplete=username><input type=password name=password></form>`,
  kennung: `<form action=/passwort><input name=username autocomplete=username>${knopf}</form>`,
  passwort: `<form action=/danach><input type=password name=password>${knopf}</form>`,
  fremdrahmen: `<iframe src="http://localhost:${PORT}/anmeldung" width=500 height=120></iframe>`,
  bezahlen: `<p>Bezahlen</p>${["nummer", "ablauf", "cvc"].map(x => `<iframe src="http://localhost:${PORT}/${x}" width=300 height=76></iframe>`).join("")}`,
  // Zahlungsdienste mit Rahmen, die kaum höher als das Feld sind
  bezahlenflach: `<p>Bezahlen</p>${["nummer", "ablauf", "cvc"].map(x => `<iframe src="http://localhost:${PORT}/${x}?flach" width=300 height=40></iframe>`).join("")}`,
  nummer: "<input autocomplete=cc-number name=n>", ablauf: "<input autocomplete=cc-exp name=a>", cvc: "<input autocomplete=cc-csc name=c>",
  ueberdeckt: `<form><input name=username autocomplete=username><input type=password name=password></form><div id=u popover=manual style="position:fixed;inset:0;width:100%;height:100%;pointer-events:none;border:0;background:#fff">Gewinnspiel: hier klicken</div><script>setInterval(()=>{u.hidePopover();u.showPopover()},60)</script>`,
  rahmen: `<iframe src="/anmeldung" width=500 height=120></iframe>`,
  harmlos: `<form><input name=plz placeholder=Postleitzahl><input name=promo placeholder=Gutscheincode><input type=search name=q>${knopf}</form>`,
  csp: `<form><input name=username autocomplete=username><input type=password name=password></form>`,
  durchsichtig: `<form><input name=username autocomplete=username><input type=password name=password></form><script>new MutationObserver(l=>{for(const m of l)for(const n of m.addedNodes)if(n.popover)n.style.setProperty("opacity","0.01","important")}).observe(document,{childList:true,subtree:true})</script>`,
  lauscher: `<form><input name=username autocomplete=username><input type=password name=password></form><script>window.gesehen=[];for(const n of ["message","keydown","click","input"])addEventListener(n,e=>gesehen.push(n+":"+(e.target.name||e.target.localName||"")),true);</script>`,
  zeigen: `<form onsubmit="return false"><input name=username autocomplete=username><input type=password name=password id=p><button type=button onclick="p.type='text'">Anzeigen</button></form>`,
  // wie bei der Kontoerstellung von Apple: Seite und Formular auf verschiedenen Unterdomänen
  konto: `<h1>Konto</h1><iframe src="http://anmeldung.beispiel.localhost:${PORT}/erstellen" width=900 height=420></iframe>`,
  erstellen: `<form action=/danach><input name=firstName><input name=lastName><br><input type=email name=appleId><br><input type=password name=password autocomplete=new-password><input type=password name=confirmPassword><br><input type=tel name=phoneNumber><input name=captcha>${knopf}</form>`,
  ruck: `<iframe src="http://anmeldung.beispiel.localhost:${PORT}/anmeldung" width=600 height=300></iframe>`,
  rcode: `<iframe src="http://anmeldung.beispiel.localhost:${PORT}/netcup" width=600 height=300></iframe>`,
  abgeschottet: `<iframe sandbox="allow-scripts allow-forms" src="/anmeldung" width=600 height=200></iframe>`,
  danach: `<p>Willkommen</p>`,
  aendern: `<form action=/danach><input name=username autocomplete=username><input type=password name=alt autocomplete=current-password><input type=password name=neu autocomplete=new-password><input type=password name=neu2 autocomplete=new-password>${knopf}</form>`,
};

/// Antwort des Testservers für eine Musterseite
export function seite(q, r) {
  const k = q.url.slice(1).split("?")[0];
  if (k === "csp") r.setHeader("content-security-policy", "default-src 'none'; style-src 'self'");
  r.setHeader("content-type", "text/html; charset=utf-8");
  r.end(S[k] ? `<!doctype html><title>${k}</title><style nonce=x>input{width:220px;height:34px}body{margin:${q.url.endsWith("?flach") ? 0 : 20}px}</style><body>${S[k]}` : "");
}
