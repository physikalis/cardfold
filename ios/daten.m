// Datenpakete, Logos und eigene Bankdateien zum Importieren wählen, ebenso die Sammeldatei mit eigenen Wappen: das
// Gegenstück zu `pickDataFiles` und `pickEmblemFile` in MainActivity.kt. Die Kopien heißen „<Nummer>-<Dateiname>“, Rust (android/rust/src/daten.rs) liest und löscht sie.
#import <UIKit/UIKit.h>
#import <objc/runtime.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <stdint.h>

extern void cardfold_ios_daten(const char *pfade);
extern void cardfold_ios_wappen(const char *pfad);
extern void cardfold_ios_geoeffnet(const char *pfade);
extern UIViewController *CFOben(void);   // bruecke.m

static const unsigned long long Hoechstens = 201ull * 1024 * 1024;

/// Dateien unter „<Nummer>-<Dateiname>“ in einen leeren Cache-Ordner kopieren; Pfade zeilenweise.
static NSString *Kopieren(NSArray<NSURL *> *urls, NSString *unterordner) {
    NSString *caches = NSSearchPathForDirectoriesInDomains(NSCachesDirectory, NSUserDomainMask, YES).firstObject;
    NSString *ordner = [caches stringByAppendingPathComponent:unterordner];
    NSFileManager *fm = NSFileManager.defaultManager;
    [fm removeItemAtPath:ordner error:nil];
    [fm createDirectoryAtPath:ordner withIntermediateDirectories:YES attributes:nil error:nil];
    NSMutableArray<NSString *> *pfade = [NSMutableArray new];
    for (NSUInteger k = 0; k < urls.count; k++) {
        NSURL *u = urls[k];
        // Ein Zeilenumbruch im Namen würde die Liste an Rust zerteilen.
        NSString *name = [[u.lastPathComponent componentsSeparatedByCharactersInSet:NSCharacterSet.newlineCharacterSet] componentsJoinedByString:@"_"];
        NSString *ziel = [ordner stringByAppendingPathComponent:[NSString stringWithFormat:@"%lu-%@", (unsigned long)k, name]];
        BOOL z = [u startAccessingSecurityScopedResource];
        NSNumber *groesse = nil;
        [u getResourceValue:&groesse forKey:NSURLFileSizeKey error:nil];
        // Zu groß oder nicht lesbar: Die Kopie fehlt dann, und Rust meldet die Datei mit Namen.
        if (groesse.unsignedLongLongValue <= Hoechstens) [fm copyItemAtURL:u toURL:[NSURL fileURLWithPath:ziel] error:nil];
        if (z) [u stopAccessingSecurityScopedResource];
        [pfade addObject:ziel];
    }
    return [pfade componentsJoinedByString:@"\n"];
}

@interface CFDaten : NSObject <UIDocumentPickerDelegate>
@property BOOL wappen;
@end

static CFDaten *Empfaenger = nil;  // hält den Empfänger am Leben, solange die Auswahl offen ist

@implementation CFDaten

- (void)documentPicker:(UIDocumentPickerViewController *)p didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    Empfaenger = nil;
    if (!urls.count) return;
    NSString *liste = Kopieren(urls, self.wappen ? @"wappen-import" : @"daten-import");
    if (self.wappen) cardfold_ios_wappen(liste.UTF8String); else cardfold_ios_daten(liste.UTF8String);
}

/// Abbrechen: Rust merkt sich, wofür die Auswahl war, und muss es vergessen.
- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)p {
    if (!self.wappen) cardfold_ios_daten(NULL);
    Empfaenger = nil;
}

@end

/// `asCopy`: iOS legt eigene Kopien an und lädt Dateien aus der iCloud dabei selbst.
static void Waehlen(BOOL wappen) {
    dispatch_async(dispatch_get_main_queue(), ^{
        UIDocumentPickerViewController *p = [[UIDocumentPickerViewController alloc] initForOpeningContentTypes:@[UTTypeItem] asCopy:YES];
        p.allowsMultipleSelection = YES;
        UIViewController *oben = CFOben();
        if (!oben) return;
        Empfaenger = [CFDaten new];
        Empfaenger.wappen = wappen;
        p.delegate = Empfaenger;
        [oben presentViewController:p animated:YES completion:nil];
    });
}

/// Mehrere Dateien wählen.
void cf_daten_waehlen(void) { Waehlen(NO); }

/// Wappendateien wählen.
void cf_wappen_waehlen(void) { Waehlen(YES); }

// ---- „Teilen“ und „Öffnen mit“ (CFBundleDocumentTypes in project.yml) ---------------------------
// Die Szene gehört Slint (SlintWindowSceneDelegate, zur Laufzeit angelegt); ihr Delegat bekommt hier die beiden
// Methoden dazu, über die iOS geöffnete Dateien übergibt.

static void Geoeffnet(NSSet<UIOpenURLContext *> *k) {
    NSLog(@"Cardfold: %lu Dateien übergeben", (unsigned long)k.count);
    NSMutableArray<NSURL *> *urls = [NSMutableArray new];
    for (UIOpenURLContext *c in k) if (c.URL.isFileURL) [urls addObject:c.URL];
    if (!urls.count) return;
    NSString *liste = Kopieren(urls, @"geoeffnet");
    // iOS legt eine eigene Kopie in Documents/Inbox ab; sie wird nicht mehr gebraucht. Andere Orte bleiben unberührt.
    for (NSURL *u in urls) if ([u.URLByDeletingLastPathComponent.lastPathComponent isEqualToString:@"Inbox"]) [NSFileManager.defaultManager removeItemAtURL:u error:nil];
    cardfold_ios_geoeffnet(liste.UTF8String);
}

static void SzeneOeffnet(id selbst, SEL _cmd, UIScene *szene, NSSet<UIOpenURLContext *> *k) { Geoeffnet(k); }

/// Kaltstart: Die Dateien stehen in den Verbindungsdaten. Die Ereignisschleife läuft erst danach.
static void SzeneVerbindet(id selbst, SEL _cmd, UIScene *szene, UISceneSession *s, UISceneConnectionOptions *o) {
    NSSet<UIOpenURLContext *> *k = o.URLContexts;
    NSLog(@"Cardfold: Szene verbunden, %lu Dateien", (unsigned long)k.count);
    if (k.count) dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC / 2), dispatch_get_main_queue(), ^{ Geoeffnet(k); });
}

/// Nach dem Anlegen des Fensters und vor der Ereignisschleife aufrufen.
void cf_oeffnen_einrichten(void) {
    Class k = NSClassFromString(@"SlintWindowSceneDelegate");
    if (!k) { NSLog(@"Cardfold: Szenen-Delegat fehlt, Dateien lassen sich nicht öffnen"); return; }
    BOOL a = class_addMethod(k, @selector(scene:openURLContexts:), (IMP)SzeneOeffnet, "v@:@@");
    BOOL b = class_addMethod(k, @selector(scene:willConnectToSession:options:), (IMP)SzeneVerbindet, "v@:@@@");
    NSLog(@"Cardfold: Dateien öffnen eingerichtet %d %d", a, b);
}
