// Datenpakete, Logos und eigene Bankdateien zum Importieren wählen, ebenso die Sammeldatei mit eigenen Wappen: das
// Gegenstück zu `pickDataFiles` und `pickEmblemFile` in MainActivity.kt. Die Kopien heißen „<Nummer>-<Dateiname>“, Rust (android/rust/src/daten.rs) liest und löscht sie.
#import <UIKit/UIKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <stdint.h>

extern void cardfold_ios_daten(const char *pfade);
extern void cardfold_ios_wappen(const char *pfad);
extern UIViewController *CFOben(void);   // bruecke.m

static const unsigned long long Hoechstens = 201ull * 1024 * 1024;

@interface CFDaten : NSObject <UIDocumentPickerDelegate>
@property BOOL wappen;
@end

static CFDaten *Empfaenger = nil;  // hält den Empfänger am Leben, solange die Auswahl offen ist

@implementation CFDaten

- (void)documentPicker:(UIDocumentPickerViewController *)p didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    Empfaenger = nil;
    if (!urls.count) return;
    NSString *caches = NSSearchPathForDirectoriesInDomains(NSCachesDirectory, NSUserDomainMask, YES).firstObject;
    NSString *ordner = [caches stringByAppendingPathComponent:self.wappen ? @"wappen-import" : @"daten-import"];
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
    NSString *liste = [pfade componentsJoinedByString:@"\n"];
    if (self.wappen) cardfold_ios_wappen(liste.UTF8String); else cardfold_ios_daten(liste.UTF8String);
}

// Abbrechen: Rust wartet auf nichts.
- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)p { Empfaenger = nil; }

@end

/// `asCopy`: iOS legt eigene Kopien an und lädt Dateien aus der iCloud dabei selbst.
static void Waehlen(BOOL wappen) {
    dispatch_async(dispatch_get_main_queue(), ^{
        UIDocumentPickerViewController *p = [[UIDocumentPickerViewController alloc] initForOpeningContentTypes:@[UTTypeItem] asCopy:YES];
        p.allowsMultipleSelection = !wappen;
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

/// Eine Sammeldatei mit Wappen wählen.
void cf_wappen_waehlen(void) { Waehlen(YES); }
