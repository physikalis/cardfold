// Brücke zwischen Rust (android/rust/src/ios.rs) und iOS: das Gegenstück zu MainActivity.kt.
// Zwischenablage, Sperre beim Verlassen, Sichtschutz im App-Umschalter, Datei- und Bildauswahl, Links, Helligkeit.
// Alle Texte sind UTF-8; Speicher aus cf_* gibt Rust mit cf_frei zurück.
#import <WebKit/WebKit.h>
#import <UIKit/UIKit.h>
#import <LocalAuthentication/LocalAuthentication.h>
#import <PhotosUI/PhotosUI.h>
#import <Security/Security.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <arpa/inet.h>
#import <stdatomic.h>
#import <stdbool.h>
#import <stdlib.h>
#import <string.h>
#import <time.h>

// ---- Rückrufe nach Rust --------------------------------------------------------------------------
extern void cardfold_ios_sperren(void);
extern void cardfold_ios_hintergrund(void);
extern void cardfold_ios_ort(const char *modus, const char *uri, const char *anzeige);
extern void cardfold_ios_bild(const uint8_t *daten, size_t laenge, const char *name);
extern void cardfold_ios_sprache(const uint8_t *daten, size_t laenge);
extern void cardfold_ios_vorlage(bool ok, const char *anzeige);
extern void cardfold_ios_bio(int32_t ergebnis, const char *passwort);
extern void cardfold_ios_hinweis(const char *schluessel);
extern void cardfold_ios_zurueck(void);
extern void cardfold_ios_nachbar(const char *ip, int32_t port);

static NSString *Text(const char *s) { return s ? ([NSString stringWithUTF8String:s] ?: @"") : @""; }
static char *Kopie(NSString *s) { return strdup(s.UTF8String ?: ""); }
void cf_frei(void *p) { free(p); }

static UIWindow *Fenster(void) {
    UIWindow *erstes = nil;
    for (UIScene *s in UIApplication.sharedApplication.connectedScenes) {
        if (![s isKindOfClass:UIWindowScene.class]) continue;
        for (UIWindow *w in ((UIWindowScene *)s).windows) {
            if (w.isKeyWindow) return w;
            if (!erstes) erstes = w;
        }
    }
    return erstes;
}

static UIViewController *Oben(void) {
    UIViewController *c = Fenster().rootViewController;
    while (c.presentedViewController) c = c.presentedViewController;
    return c;
}

/// Für kamera.m und widget/AppSeite.swift
UIViewController *CFOben(void) { return Oben(); }

// Ersatz für widget/AppSeite.swift, falls die App ohne Widget gebaut ist
__attribute__((weak)) char *cf_widget_ordner(void) { return NULL; }
__attribute__((weak)) void cf_widgets_neu(void) {}
__attribute__((weak)) bool cf_schritt_da(void) { return false; }
__attribute__((weak)) bool cf_schritt_ablegen(const char *json) { return false; }
__attribute__((weak)) bool cf_safari_da(void) { return false; }
__attribute__((weak)) bool cf_safari_ablegen(const char *json) { return false; }
__attribute__((weak)) char *cf_eingang_lesen(void) { return NULL; }
__attribute__((weak)) void cf_eingang_weg(const char *id) {}
__attribute__((weak)) int32_t cf_autofill_stand(void) { return 0; }
__attribute__((weak)) void cf_autofill_ablegen(const char *json, const char *passwort, bool bio, const char *tresor) {}
__attribute__((weak)) void cf_autofill_weg(void) {}
__attribute__((weak)) void cf_autofill_einstellungen(void) {}
__attribute__((weak)) bool cf_code_offen(void) { return false; }

static void Haupt(dispatch_block_t b) {
    if (NSThread.isMainThread) b(); else dispatch_async(dispatch_get_main_queue(), b);
}

// ---- Zwischenablage, Links, Gerät ----------------------------------------------------------------

/// Kopieren: nur auf diesem Gerät (kein Handoff); iOS löscht nach `sekunden` selbst, auch wenn die App beendet ist (0 = nie).
void cf_kopieren(const char *text, int32_t sekunden) {
    NSString *t = Text(text);
    Haupt(^{
        NSMutableDictionary *o = [@{UIPasteboardOptionLocalOnly: @YES} mutableCopy];
        if (sekunden > 0) o[UIPasteboardOptionExpirationDate] = [NSDate dateWithTimeIntervalSinceNow:sekunden];
        [UIPasteboard.generalPasteboard setItems:@[@{UTTypeUTF8PlainText.identifier: t}] options:o];
    });
}

/// Adresse, E-Mail oder Telefonnummer mit der passenden App öffnen; `false` bei ungültiger Adresse.
bool cf_url(const char *adresse) {
    NSURL *u = [NSURL URLWithString:Text(adresse)];
    if (!u.scheme.length) return false;
    Haupt(^{
        [UIApplication.sharedApplication openURL:u options:@{} completionHandler:^(BOOL gut) { if (!gut) cardfold_ios_hinweis("openFailed"); }];
    });
    return true;
}

char *cf_geraet(void) { return Kopie(UIDevice.currentDevice.name); }
/// Bevorzugte Sprache des Geräts, z. B. „en-PE“.
// Abgleich: das Gerät meldet sich als _cardfold._tcp und sucht andere (Bonjour braucht kein Sonderrecht).
// Der Dienstname ist zufällig und verrät nichts über Gerät oder Tresor; wer antwortet, prüft erst der Abgleich selbst.
@interface Nachbarn : NSObject <NSNetServiceBrowserDelegate, NSNetServiceDelegate>
@property NSNetService *dienst; @property NSNetServiceBrowser *suche; @property NSMutableSet<NSNetService *> *offen;
@end
@implementation Nachbarn
- (void)netServiceBrowser:(NSNetServiceBrowser *)b didFindService:(NSNetService *)s moreComing:(BOOL)m {
    if ([s.name isEqualToString:self.dienst.name]) return;
    [self.offen addObject:s]; s.delegate = self; [s resolveWithTimeout:5];
}
- (void)netServiceDidResolveAddress:(NSNetService *)s {
    for (NSData *d in s.addresses) {
        const struct sockaddr_in *a = d.bytes; char t[INET_ADDRSTRLEN];
        if (d.length >= sizeof *a && a->sin_family == AF_INET && inet_ntop(AF_INET, &a->sin_addr, t, sizeof t)) cardfold_ios_nachbar(t, (int32_t)s.port);
    }
    [s stop]; [self.offen removeObject:s];
}
- (void)netService:(NSNetService *)s didNotResolve:(NSDictionary *)f { [self.offen removeObject:s]; }
@end
static Nachbarn *Nachbar;
void cf_nachbarn(int32_t port) {
    dispatch_async(dispatch_get_main_queue(), ^{
        [Nachbar.dienst stop]; [Nachbar.suche stop];
        Nachbar = [Nachbarn new]; Nachbar.offen = [NSMutableSet set];
        NSString *name = [NSUUID.UUID.UUIDString substringToIndex:8];
        Nachbar.dienst = [[NSNetService alloc] initWithDomain:@"local." type:@"_cardfold._tcp." name:name port:port];
        Nachbar.dienst.delegate = Nachbar; [Nachbar.dienst publish];
        Nachbar.suche = [NSNetServiceBrowser new]; Nachbar.suche.delegate = Nachbar;
        [Nachbar.suche searchForServicesOfType:@"_cardfold._tcp." inDomain:@"local."];
    });
}

char *cf_sprache(void) { return Kopie(NSLocale.preferredLanguages.firstObject); }
char *cf_land(void) { return Kopie([NSLocale.currentLocale objectForKey:NSLocaleCountryCode]); }

/// Sichere Ränder des Fensters (Statusleiste bzw. Kamera-Aussparung oben, Home-Balken unten) in Punkten.
void cf_raender(float *oben, float *unten) {
    UIEdgeInsets i = Fenster().safeAreaInsets;
    *oben = i.top; *unten = i.bottom;
}

/// Volle Helligkeit für große Codes; danach zurück auf den vorherigen Wert.
void cf_hell(bool voll) {
    static CGFloat vorher = -1;
    Haupt(^{
        UIScreen *s = Fenster().windowScene.screen;
        if (voll) { if (vorher < 0) vorher = s.brightness; s.brightness = 1; }
        else if (vorher >= 0) { s.brightness = vorher; vorher = -1; }
    });
}

// ---- Sperre und Sichtschutz ----------------------------------------------------------------------

static atomic_int SperrSekunden = 0;     // nach dem Verlassen der App; -1 = nie
static atomic_bool SperreBildschirm = true;
static atomic_bool Sichtschutz = true;
static UIView *Decke = nil;
static double Verlassen = 0;
static bool BioLaeuft = false;   // Face-ID-/Touch-ID-Abfrage offen: App ist kurz inaktiv, aber nicht verlassen
static bool Zurueck = false;

// Läuft auch weiter, während das Gerät schläft (anders als CACurrentMediaTime).
static double Uhr(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }

void cf_sperrregel(int32_t sekunden, bool bildschirm) { SperrSekunden = sekunden; SperreBildschirm = bildschirm; }
void cf_sichtschutz(bool an) { Sichtschutz = an; }

/// Sperren bzw. Eingaben sichern und der Ereignisschleife kurz Zeit geben, bevor iOS die App anhält.
static void VorDemAnhalten(void (*was)(void)) {
    UIApplication *app = UIApplication.sharedApplication;
    __block UIBackgroundTaskIdentifier aufgabe = [app beginBackgroundTaskWithExpirationHandler:^{
        [app endBackgroundTask:aufgabe]; aufgabe = UIBackgroundTaskInvalid;
    }];
    was();
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 2 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        if (aufgabe != UIBackgroundTaskInvalid) { [app endBackgroundTask:aufgabe]; aufgabe = UIBackgroundTaskInvalid; }
    });
}

static void Sperren(void) { VorDemAnhalten(cardfold_ios_sperren); }

/// Beim Ausschalten des Bildschirms meldet iOS die Gerätesperre erst einige Sekunden später.
/// So lange wach bleiben, sonst hält iOS die App vorher an und der Tresor bliebe offen.
static UIBackgroundTaskIdentifier Warten;
static bool Wartet = false;
static void WartenEnde(void) {
    if (!Wartet) return;
    Wartet = false;
    [UIApplication.sharedApplication endBackgroundTask:Warten];
}
static void WartenAufSperre(void) {
    WartenEnde();
    static int nummer = 0;
    int n = ++nummer;
    Warten = [UIApplication.sharedApplication beginBackgroundTaskWithExpirationHandler:^{ WartenEnde(); }];
    Wartet = Warten != UIBackgroundTaskInvalid;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 25 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{ if (n == nummer) WartenEnde(); });
}

static void Zudecken(void) {
    UIWindow *w = Fenster();
    if (!Sichtschutz || Decke || !w) return;
    Decke = [[UIView alloc] initWithFrame:w.bounds];
    Decke.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
    Decke.backgroundColor = UIColor.systemBackgroundColor;
    UIImageView *schloss = [[UIImageView alloc] initWithImage:[UIImage systemImageNamed:@"lock.fill"]];
    schloss.contentMode = UIViewContentModeScaleAspectFit;
    schloss.tintColor = [UIColor colorWithRed:0 green:0.41 blue:0.43 alpha:1];
    schloss.frame = CGRectMake(w.bounds.size.width / 2 - 32, w.bounds.size.height / 2 - 32, 64, 64);
    schloss.autoresizingMask = UIViewAutoresizingFlexibleTopMargin | UIViewAutoresizingFlexibleBottomMargin
                             | UIViewAutoresizingFlexibleLeftMargin | UIViewAutoresizingFlexibleRightMargin;
    [Decke addSubview:schloss];
    [w addSubview:Decke];
}

/// Einmal beim Start: Beobachter anmelden.
void cf_start(void) {
    static dispatch_once_t einmal;
    dispatch_once(&einmal, ^{
        NSNotificationCenter *n = NSNotificationCenter.defaultCenter;
        NSOperationQueue *q = NSOperationQueue.mainQueue;
        // Schon beim Öffnen der App-Übersicht zudecken, nicht erst nach dem Wechsel.
        [n addObserverForName:UIApplicationWillResignActiveNotification object:nil queue:q usingBlock:^(NSNotification *x) { if (!BioLaeuft) Zudecken(); }];
        [n addObserverForName:UIApplicationDidEnterBackgroundNotification object:nil queue:q usingBlock:^(NSNotification *x) {
            Verlassen = Uhr();
            Zudecken();
            if (SperrSekunden == 0) { Sperren(); return; }
            VorDemAnhalten(cardfold_ios_hintergrund);
            if (SperreBildschirm) WartenAufSperre();
        }];
        [n addObserverForName:UIApplicationWillEnterForegroundNotification object:nil queue:q usingBlock:^(NSNotification *x) {
            if (Verlassen > 0 && SperrSekunden > 0 && Uhr() - Verlassen > SperrSekunden) cardfold_ios_sperren();
            Verlassen = 0;
            Zurueck = true;
            WartenEnde();
        }];
        [n addObserverForName:UIApplicationDidBecomeActiveNotification object:nil queue:q usingBlock:^(NSNotification *x) {
            // Erst aufdecken, wenn der Sperrbildschirm gezeichnet ist.
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 200 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
                if (UIApplication.sharedApplication.applicationState != UIApplicationStateActive) return;
                [Decke removeFromSuperview]; Decke = nil;
                if (Zurueck) { Zurueck = false; cardfold_ios_zurueck(); }
            });
        }];
        // Gerät gesperrt (nur mit Gerätecode): entspricht „Beim Ausschalten des Bildschirms“.
        [n addObserverForName:UIApplicationProtectedDataWillBecomeUnavailable object:nil queue:q usingBlock:^(NSNotification *x) {
            if (SperreBildschirm) Sperren();
            WartenEnde();
        }];
    });
}

// ---- Face ID / Touch ID --------------------------------------------------------------------------
// Das Hauptpasswort liegt im Schlüsselbund: nur auf diesem Gerät, nur mit Gerätecode, und iOS gibt es erst nach
// erkanntem Gesicht oder Finger heraus. Kommt ein Finger oder Gesicht dazu, macht iOS den Eintrag ungültig.
// Jeder Tresor hat ein eigenes Konto; welches, merkt sich ios.rs.

/// Eintrag eines Kontos; ohne Konto alle Einträge von Cardfold.
static NSMutableDictionary *BioEintrag(NSString *konto) {
    NSMutableDictionary *e = [@{ (id)kSecClass: (id)kSecClassGenericPassword, (id)kSecAttrService: @"de.physikalis.cardfold.tresor" } mutableCopy];
    if (konto) e[(id)kSecAttrAccount] = konto;
    return e;
}

/// 0 = nicht verfügbar, 1 = Touch ID, 2 = Face ID.
int32_t cf_bio_art(void) {
    LAContext *k = [LAContext new];
    NSError *f = nil;
    // Nach zu vielen Fehlversuchen gesperrt gilt weiter als vorhanden: Die Abfrage meldet dann den Grund.
    if (![k canEvaluatePolicy:LAPolicyDeviceOwnerAuthenticationWithBiometrics error:&f] && f.code != LAErrorBiometryLockout) return 0;
    return k.biometryType == LABiometryTypeFaceID ? 2 : k.biometryType == LABiometryTypeTouchID ? 1 : 0;
}

/// Eingerichtet? Fragt nur nach, ob der Eintrag da ist, ohne Abfrage auf dem Bildschirm.
bool cf_bio_da(const char *konto) {
    LAContext *k = [LAContext new];
    k.interactionNotAllowed = YES;
    NSMutableDictionary *e = BioEintrag(Text(konto));
    e[(id)kSecUseAuthenticationContext] = k;
    OSStatus s = SecItemCopyMatching((__bridge CFDictionaryRef)e, NULL);
    return s == errSecSuccess || s == errSecInteractionNotAllowed;
}

/// Konto löschen; NULL = alle.
void cf_bio_weg(const char *konto) { SecItemDelete((__bridge CFDictionaryRef)BioEintrag(konto ? Text(konto) : nil)); }

/// Ergebnis für Rust: 0 = gut, 1 = abgebrochen, 2 = nicht erkannt, 3 = nach zu vielen Versuchen gesperrt,
/// 4 = Eintrag fehlt oder ungültig, 5 = nicht verfügbar.
static int32_t BioFehler(NSError *f) {
    switch (f.code) {
        case LAErrorUserCancel: case LAErrorAppCancel: case LAErrorSystemCancel: case LAErrorUserFallback: return 1;
        case LAErrorAuthenticationFailed: return 2;
        case LAErrorBiometryLockout: return 3;
        default: return 5;
    }
}

static void BioFertig(int32_t ergebnis, NSData *passwort) {
    Haupt(^{
        BioLaeuft = false;
        if (!passwort) { cardfold_ios_bio(ergebnis, NULL); return; }
        NSMutableData *m = [NSMutableData dataWithLength:passwort.length + 1];
        memcpy(m.mutableBytes, passwort.bytes, passwort.length);
        cardfold_ios_bio(ergebnis, m.bytes);
        [m resetBytesInRange:NSMakeRange(0, m.length)];
    });
}

/// Gesicht bzw. Finger abfragen, danach das Passwort hinterlegen (`merken`) oder lesen (`merken` = NULL).
static void Bio(NSString *konto, NSString *grund, NSString *abbrechen, NSData *merken) {
    if (BioLaeuft) return;
    LAContext *k = [LAContext new];
    k.localizedFallbackTitle = @"";
    k.localizedCancelTitle = abbrechen;
    BioLaeuft = true;
    [k evaluatePolicy:LAPolicyDeviceOwnerAuthenticationWithBiometrics localizedReason:grund reply:^(BOOL gut, NSError *f) {
        if (!gut) { BioFertig(BioFehler(f), nil); return; }
        if (merken) {
            SecAccessControlRef z = SecAccessControlCreateWithFlags(NULL, kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly,
                                                                    kSecAccessControlBiometryCurrentSet, NULL);
            if (!z) { BioFertig(5, nil); return; }
            NSMutableDictionary *e = BioEintrag(konto);
            e[(id)kSecAttrAccessControl] = (__bridge_transfer id)z;
            e[(id)kSecUseAuthenticationContext] = k;
            e[(id)kSecValueData] = merken;
            BioFertig(SecItemAdd((__bridge CFDictionaryRef)e, NULL) == errSecSuccess ? 0 : 5, nil);
        } else {
            NSMutableDictionary *e = BioEintrag(konto);
            e[(id)kSecUseAuthenticationContext] = k;   // eben bestätigt: keine zweite Abfrage
            e[(id)kSecReturnData] = @YES;
            CFTypeRef r = NULL;
            OSStatus s = SecItemCopyMatching((__bridge CFDictionaryRef)e, &r);
            NSData *p = (__bridge_transfer NSData *)r;
            BioFertig(s == errSecSuccess && p.length ? 0 : 4, s == errSecSuccess && p.length ? p : nil);
        }
    }];
}

void cf_bio_merken(const char *konto, const char *passwort, const char *grund, const char *abbrechen) {
    NSData *p = [NSData dataWithBytes:passwort length:strlen(passwort)];
    NSString *n = Text(konto), *g = Text(grund), *a = Text(abbrechen);
    Haupt(^{ Bio(n, g, a, p); });
}

void cf_bio_lesen(const char *konto, const char *grund, const char *abbrechen) {
    NSString *n = Text(konto), *g = Text(grund), *a = Text(abbrechen);
    Haupt(^{ Bio(n, g, a, nil); });
}

// ---- Dateien -------------------------------------------------------------------------------------

/// Lesezeichen (dauerhafter Zugriff, auch nach einem Neustart) als „ios:“ + Base64.
static NSString *Lesezeichen(NSURL *u) {
    BOOL z = [u startAccessingSecurityScopedResource];
    NSData *d = [u bookmarkDataWithOptions:0 includingResourceValuesForKeys:nil relativeToURL:nil error:nil];
    if (z) [u stopAccessingSecurityScopedResource];
    return d ? [@"ios:" stringByAppendingString:[d base64EncodedStringWithOptions:0]] : nil;
}

static NSURL *Aufloesen(const char *uri) {
    NSString *s = Text(uri);
    if (![s hasPrefix:@"ios:"]) return nil;
    NSData *d = [[NSData alloc] initWithBase64EncodedString:[s substringFromIndex:4] options:0];
    return d ? [NSURL URLByResolvingBookmarkData:d options:0 relativeToURL:nil bookmarkDataIsStale:NULL error:nil] : nil;
}

/// Datei über den Koordinator lesen (lädt iCloud- und Cloud-Dateien bei Bedarf); höchstens `max` Byte.
static NSData *Lesen(NSURL *u, NSUInteger max) {
    if (!u) return nil;
    BOOL z = [u startAccessingSecurityScopedResource];
    __block NSData *d = nil;
    [[[NSFileCoordinator alloc] initWithFilePresenter:nil] coordinateReadingItemAtURL:u options:0 error:nil byAccessor:^(NSURL *n) {
        NSNumber *g = nil;
        [n getResourceValue:&g forKey:NSURLFileSizeKey error:nil];
        if (g.unsignedIntegerValue <= max) d = [NSData dataWithContentsOfURL:n];
    }];
    if (z) [u stopAccessingSecurityScopedResource];
    return d.length <= max ? d : nil;
}

static bool Schreiben(NSURL *u, NSData *d) {
    if (!u) return false;
    BOOL z = [u startAccessingSecurityScopedResource];
    __block BOOL ok = NO;
    [[[NSFileCoordinator alloc] initWithFilePresenter:nil] coordinateWritingItemAtURL:u options:NSFileCoordinatorWritingForReplacing error:nil byAccessor:^(NSURL *n) {
        // Ohne NSDataWritingAtomic: im Ordner eines Anbieters darf die App keine Nachbardatei anlegen.
        ok = [d writeToURL:n options:0 error:nil];
    }];
    if (z) [u stopAccessingSecurityScopedResource];
    return ok;
}

/// Ganze Datei lesen; NULL, wenn nicht erreichbar. Nicht auf dem Hauptfaden aufrufen (kann aus dem Netz laden).
uint8_t *cf_ort_lesen(const char *uri, size_t *laenge) {
    @autoreleasepool {
        NSData *d = Lesen(Aufloesen(uri), 200u * 1024 * 1024);
        if (!d) return NULL;
        uint8_t *p = malloc(MAX(d.length, 1));
        if (p) { memcpy(p, d.bytes, d.length); *laenge = d.length; }
        return p;
    }
}

bool cf_ort_schreiben(const char *uri, const uint8_t *daten, size_t laenge) {
    @autoreleasepool { return Schreiben(Aufloesen(uri), [NSData dataWithBytes:daten length:laenge]); }
}

@interface CFAuswahl : NSObject <UIDocumentPickerDelegate, PHPickerViewControllerDelegate>
@property(nonatomic, copy) NSString *art;   // oeffnen, ort, kopie, sprache, vorlage
@property(nonatomic, strong) NSURL *vorlaeufig;
@end

static CFAuswahl *Auswahl = nil;  // hält den Empfänger am Leben, solange die Auswahl offen ist

@implementation CFAuswahl

- (void)fertig {
    if (self.vorlaeufig) [NSFileManager.defaultManager removeItemAtURL:self.vorlaeufig.URLByDeletingLastPathComponent error:nil];
    if (Auswahl == self) Auswahl = nil;
}

- (void)documentPicker:(UIDocumentPickerViewController *)p didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    NSURL *u = urls.firstObject;
    NSString *name = u.lastPathComponent ?: @"";
    if ([self.art isEqualToString:@"sprache"]) {
        NSData *d = Lesen(u, 2 * 1024 * 1024);
        // Leer = nicht lesbar; NULL hieße abgebrochen.
        cardfold_ios_sprache(d.length ? d.bytes : (const void *)"", d.length);
    } else if ([self.art isEqualToString:@"vorlage"]) {
        cardfold_ios_vorlage(u != nil, name.UTF8String);
    } else {
        NSString *l = u ? Lesezeichen(u) : nil;
        if (u && !l) cardfold_ios_hinweis("andFileUnreadable");
        cardfold_ios_ort(self.art.UTF8String, l.UTF8String, name.UTF8String);
    }
    [self fertig];
}

- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)p {
    if ([self.art isEqualToString:@"sprache"]) cardfold_ios_sprache(NULL, 0);
    else if ([self.art isEqualToString:@"vorlage"]) cardfold_ios_vorlage(false, "");
    else cardfold_ios_ort(self.art.UTF8String, NULL, "");
    [self fertig];
}

/// Foto: aufrecht zeichnen und als PNG bzw. JPEG weitergeben (Rust liest kein HEIC und keine Drehangabe).
- (void)picker:(PHPickerViewController *)p didFinishPicking:(NSArray<PHPickerResult *> *)r {
    [p dismissViewControllerAnimated:YES completion:nil];
    NSItemProvider *q = r.firstObject.itemProvider;
    // Ohne Namen = abgebrochen, mit Namen und ohne Inhalt = nicht lesbar
    if (![q canLoadObjectOfClass:UIImage.class]) { cardfold_ios_bild(NULL, 0, r.count ? "bild" : ""); [self fertig]; return; }
    bool png = [q hasItemConformingToTypeIdentifier:UTTypePNG.identifier];
    [q loadObjectOfClass:UIImage.class completionHandler:^(id<NSItemProviderReading> o, NSError *e) {
        UIImage *b = (UIImage *)o;
        NSData *d = nil;
        if (b && b.size.width > 0) {
            CGFloat w = b.size.width * b.scale, h = b.size.height * b.scale, f = MIN(1, 4096 / MAX(w, h));
            UIGraphicsImageRendererFormat *g = [UIGraphicsImageRendererFormat preferredFormat];
            g.scale = 1; g.opaque = !png;
            CGSize s = CGSizeMake(MAX(1, round(w * f)), MAX(1, round(h * f)));
            UIImage *n = [[[UIGraphicsImageRenderer alloc] initWithSize:s format:g] imageWithActions:^(UIGraphicsImageRendererContext *c) {
                [b drawInRect:CGRectMake(0, 0, s.width, s.height)];
            }];
            d = png ? UIImagePNGRepresentation(n) : UIImageJPEGRepresentation(n, 0.92);
        }
        cardfold_ios_bild(d.bytes, d.length, png ? "bild.png" : "bild.jpg");
        Haupt(^{ [self fertig]; });
    }];
}
@end

/// Vorläufige Datei zum Ausliefern über „Sichern unter“ (eigener Ordner, damit der Name stimmt).
static NSURL *Vorlaeufig(NSString *name, NSData *inhalt) {
    NSString *rein = [[name componentsSeparatedByCharactersInSet:[NSCharacterSet characterSetWithCharactersInString:@"/:\\"]] componentsJoinedByString:@"_"];
    NSURL *o = [[NSURL fileURLWithPath:NSTemporaryDirectory()] URLByAppendingPathComponent:NSUUID.UUID.UUIDString isDirectory:YES];
    if (![NSFileManager.defaultManager createDirectoryAtURL:o withIntermediateDirectories:YES attributes:nil error:nil]) return nil;
    NSURL *u = [o URLByAppendingPathComponent:rein.length ? rein : @"Datei"];
    return [inhalt writeToURL:u options:NSDataWritingFileProtectionComplete error:nil] ? u : nil;
}

static void Zeigen(NSString *art, NSURL *ausgabe) {
    CFAuswahl *a = [CFAuswahl new];
    a.art = art; a.vorlaeufig = ausgabe;
    UIDocumentPickerViewController *p = ausgabe
        ? [[UIDocumentPickerViewController alloc] initForExportingURLs:@[ausgabe] asCopy:YES]
        : [[UIDocumentPickerViewController alloc] initForOpeningContentTypes:@[UTTypeItem] asCopy:NO];
    p.delegate = a;
    UIViewController *oben = Oben();
    if (!oben) { [a documentPickerWasCancelled:p]; return; }
    Auswahl = a;
    [oben presentViewController:p animated:YES completion:nil];
}

/// „oeffnen“: vorhandene Tresordatei; „ort“ und „kopie“: neue Datei anlegen, `daten` = Inhalt des Tresors.
void cf_ort_waehlen(const char *modus, const char *name, const uint8_t *daten, size_t laenge) {
    NSString *m = Text(modus), *n = Text(name);
    NSData *d = [NSData dataWithBytes:daten length:laenge];
    Haupt(^{
        NSURL *u = [m isEqualToString:@"oeffnen"] ? nil : Vorlaeufig(n, d);
        if (!u && ![m isEqualToString:@"oeffnen"]) { cardfold_ios_ort(m.UTF8String, NULL, ""); cardfold_ios_hinweis("andDeviceSaveFailed"); return; }
        Zeigen(m, u);
    });
}

/// Druckt eine HTML-Seite über den Druckdialog; WebKit setzt sie unsichtbar und ohne JavaScript.
@interface CFDruck : NSObject <WKNavigationDelegate>
@property (nonatomic, strong) WKWebView *seite;
@property (nonatomic, copy) NSString *name;
@end
static CFDruck *Druck;
@implementation CFDruck
- (void)webView:(WKWebView *)w didFinishNavigation:(WKNavigation *)n {
    UIPrintInteractionController *p = UIPrintInteractionController.sharedPrintController;
    UIPrintInfo *i = UIPrintInfo.printInfo;
    i.jobName = self.name;
    p.printInfo = i;
    p.printFormatter = w.viewPrintFormatter;
    void (^fertig)(UIPrintInteractionController *, BOOL, NSError *) = ^(UIPrintInteractionController *c, BOOL ok, NSError *e) { [self.seite removeFromSuperview]; c.printFormatter = nil; Druck = nil; };
    UIView *v = Oben().view;
    if (UIDevice.currentDevice.userInterfaceIdiom == UIUserInterfaceIdiomPad) [p presentFromRect:CGRectMake(CGRectGetMidX(v.bounds), CGRectGetMidY(v.bounds), 1, 1) inView:v animated:YES completionHandler:fertig];
    else [p presentAnimated:YES completionHandler:fertig];
}
@end

void cf_drucken(const char *name, const char *html) {
    NSString *n = Text(name), *h = Text(html);
    Haupt(^{
        UIView *v = Oben().view;
        if (!v) return;
        WKWebViewConfiguration *k = [WKWebViewConfiguration new];
        k.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
        k.defaultWebpagePreferences.allowsContentJavaScript = NO;
        [Druck.seite removeFromSuperview];
        Druck = [CFDruck new];
        Druck.name = n;
        // Außerhalb des Bildschirms: WebKit setzt die Seite nur, wenn sie in einem Fenster hängt.
        Druck.seite = [[WKWebView alloc] initWithFrame:CGRectMake(-2000, 0, 800, 1100) configuration:k];
        Druck.seite.navigationDelegate = Druck;
        [v addSubview:Druck.seite];
        [Druck.seite loadHTMLString:h baseURL:nil];
    });
}

void cf_sprachdatei(void) { Haupt(^{ Zeigen(@"sprache", nil); }); }

void cf_vorlage(const char *name, const char *text) {
    NSString *n = Text(name);
    NSData *d = [Text(text) dataUsingEncoding:NSUTF8StringEncoding];
    Haupt(^{
        NSURL *u = Vorlaeufig(n, d);
        if (u) Zeigen(@"vorlage", u); else cardfold_ios_vorlage(false, n.UTF8String);
    });
}

/// Bild aus der Fotomediathek (eigener Prozess von iOS, keine Berechtigung nötig).
void cf_bild(void) {
    Haupt(^{
        PHPickerConfiguration *k = [PHPickerConfiguration new];
        k.filter = PHPickerFilter.imagesFilter; k.selectionLimit = 1;
        PHPickerViewController *p = [[PHPickerViewController alloc] initWithConfiguration:k];
        CFAuswahl *a = [CFAuswahl new];
        p.delegate = a;
        UIViewController *oben = Oben();
        if (!oben) { cardfold_ios_bild(NULL, 0, ""); return; }
        Auswahl = a;
        [oben presentViewController:p animated:YES completion:nil];
    });
}
