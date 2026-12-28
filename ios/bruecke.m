// Brücke zwischen Rust (android/rust/src/ios.rs) und iOS: das Gegenstück zu MainActivity.kt.
// Zwischenablage, Sperre beim Verlassen, Sichtschutz im App-Umschalter, Datei- und Bildauswahl, Links, Helligkeit.
// Alle Texte sind UTF-8; Speicher aus cf_* gibt Rust mit cf_frei zurück.
#import <UIKit/UIKit.h>
#import <PhotosUI/PhotosUI.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <stdatomic.h>
#import <stdbool.h>
#import <stdlib.h>
#import <string.h>
#import <time.h>

// ---- Rückrufe nach Rust --------------------------------------------------------------------------
extern void cardfold_ios_sperren(void);
extern void cardfold_ios_ort(const char *modus, const char *uri, const char *anzeige);
extern void cardfold_ios_bild(const uint8_t *daten, size_t laenge, const char *name);
extern void cardfold_ios_sprache(const uint8_t *daten, size_t laenge);
extern void cardfold_ios_vorlage(bool ok, const char *anzeige);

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
    Haupt(^{ [UIApplication.sharedApplication openURL:u options:@{} completionHandler:nil]; });
    return true;
}

char *cf_geraet(void) { return Kopie(UIDevice.currentDevice.name); }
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

// Läuft auch weiter, während das Gerät schläft (anders als CACurrentMediaTime).
static double Uhr(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }

void cf_sperrregel(int32_t sekunden, bool bildschirm) { SperrSekunden = sekunden; SperreBildschirm = bildschirm; }
void cf_sichtschutz(bool an) { Sichtschutz = an; }

/// Sperren und der Ereignisschleife kurz Zeit geben, bevor iOS die App anhält.
static void Sperren(void) {
    UIApplication *app = UIApplication.sharedApplication;
    __block UIBackgroundTaskIdentifier aufgabe = [app beginBackgroundTaskWithExpirationHandler:^{
        [app endBackgroundTask:aufgabe]; aufgabe = UIBackgroundTaskInvalid;
    }];
    cardfold_ios_sperren();
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 2 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        if (aufgabe != UIBackgroundTaskInvalid) { [app endBackgroundTask:aufgabe]; aufgabe = UIBackgroundTaskInvalid; }
    });
}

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
        [n addObserverForName:UIApplicationWillResignActiveNotification object:nil queue:q usingBlock:^(NSNotification *x) { Zudecken(); }];
        [n addObserverForName:UIApplicationDidEnterBackgroundNotification object:nil queue:q usingBlock:^(NSNotification *x) {
            Verlassen = Uhr();
            Zudecken();
            if (SperrSekunden == 0) Sperren();
            else if (SperreBildschirm) WartenAufSperre();
        }];
        [n addObserverForName:UIApplicationWillEnterForegroundNotification object:nil queue:q usingBlock:^(NSNotification *x) {
            if (Verlassen > 0 && SperrSekunden > 0 && Uhr() - Verlassen > SperrSekunden) cardfold_ios_sperren();
            Verlassen = 0;
            WartenEnde();
        }];
        [n addObserverForName:UIApplicationDidBecomeActiveNotification object:nil queue:q usingBlock:^(NSNotification *x) {
            // Erst aufdecken, wenn der Sperrbildschirm gezeichnet ist.
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 200 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
                if (UIApplication.sharedApplication.applicationState != UIApplicationStateActive) return;
                [Decke removeFromSuperview]; Decke = nil;
            });
        }];
        // Gerät gesperrt (nur mit Gerätecode): entspricht „Beim Ausschalten des Bildschirms“.
        [n addObserverForName:UIApplicationProtectedDataWillBecomeUnavailable object:nil queue:q usingBlock:^(NSNotification *x) {
            if (SperreBildschirm) Sperren();
            WartenEnde();
        }];
    });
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
        cardfold_ios_sprache(d ? (d.length ? d.bytes : (const void *)"") : NULL, d.length);
    } else if ([self.art isEqualToString:@"vorlage"]) {
        cardfold_ios_vorlage(u != nil, name.UTF8String);
    } else {
        NSString *l = u ? Lesezeichen(u) : nil;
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
    if (![q canLoadObjectOfClass:UIImage.class]) { cardfold_ios_bild(NULL, 0, ""); [self fertig]; return; }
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
        if (!u && ![m isEqualToString:@"oeffnen"]) { cardfold_ios_ort(m.UTF8String, NULL, ""); return; }
        Zeigen(m, u);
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
