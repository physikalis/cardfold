// Ausweis-Chip per NFC (Core NFC): das Gegenstück zum Modus „chip“ in ScanActivity.kt. Gelesen wird im Rust-Kern
// (src/pass_chip.rs); hier gehen nur die einzelnen Befehle an die Karte.
//
// Apple gibt die Berechtigung „NFC Tag Reading“ nur bezahlten Entwicklerkonten. Ohne sie (und auf jedem iPad) meldet
// cf_nfc_da() „nein“, und Cardfold lässt den Chip von einem gekoppelten Handy lesen. Beim Signieren braucht die App
//   com.apple.developer.nfc.readersession.formats = [TAG, PACE]
#import <CoreNFC/CoreNFC.h>
#import <UIKit/UIKit.h>
#import <stdbool.h>
#import <stdlib.h>
#import <string.h>

// Rückrufe nach Rust
extern bool cardfold_ios_chip_lesen(void *karte, const char *zugang);
extern void cardfold_ios_chip_ende(bool verbindung);

static NSString *NText(const char *s) { return s ? ([NSString stringWithUTF8String:s] ?: @"") : @""; }

@interface CFChip : NSObject <NFCTagReaderSessionDelegate>
@property(nonatomic, copy) NSString *liest;
@property(nonatomic, copy) NSString *zugang;
@property(nonatomic, strong) NFCTagReaderSession *sitzung;
@property(atomic) bool fertig;   // Rust hat seine Antwort
@property(atomic) bool belegt;   // eine Karte wird gerade gelesen
@end

static CFChip *gLauf;  // nur auf dem Hauptfaden

@implementation CFChip

- (void)tagReaderSessionDidBecomeActive:(NFCTagReaderSession *)s {}

- (void)tagReaderSession:(NFCTagReaderSession *)s didDetectTags:(NSArray<__kindof id<NFCTag>> *)karten {
    id<NFCTag> karte = karten.firstObject;
    if (self.belegt || self.fertig) return;
    if (karte.type != NFCTagTypeISO7816Compatible) { [s restartPolling]; return; }
    self.belegt = true;
    s.alertMessage = self.liest;
    [s connectToTag:karte completionHandler:^(NSError *fehler) {
        if (fehler) { self.belegt = false; [s restartPolling]; return; }
        id<NFCISO7816Tag> iso = [karte asNFCISO7816Tag];
        // Eigener Faden: Rust wartet je Befehl auf die Antwort, und die kommt auf dem Faden der Sitzung.
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            if (self.fertig) return;
            self.fertig = true;
            cardfold_ios_chip_lesen((__bridge void *)iso, self.zugang.UTF8String);
            [s invalidateSession];
        });
    }];
}

- (void)tagReaderSession:(NFCTagReaderSession *)s didInvalidateWithError:(NSError *)fehler {
    if (!self.fertig) {
        self.fertig = true;
        cardfold_ios_chip_ende(fehler.code != NFCReaderSessionInvalidationErrorUserCanceled);
    }
    dispatch_async(dispatch_get_main_queue(), ^{ if (gLauf == self) gLauf = nil; });
}
@end

bool cf_nfc_da(void) { return NFCTagReaderSession.readingAvailable; }

/// `pace`: Karte, die ihre Anwendung erst nach PACE öffnet (Personalausweis). iOS 16 sucht sie eigens; davor geht
/// nur die gewöhnliche Suche.
void cf_chip(bool pace, const char *hinweis, const char *liest, const char *zugang) {
    NSString *h = NText(hinweis), *l = NText(liest), *z = NText(zugang);
    dispatch_async(dispatch_get_main_queue(), ^{
        CFChip *c = [CFChip new];
        c.liest = l; c.zugang = z;
        NFCPollingOption art = NFCPollingISO14443;
        if (@available(iOS 16.0, *)) { if (pace) art = NFCPollingPACE; }
        c.sitzung = [[NFCTagReaderSession alloc] initWithPollingOption:art delegate:c queue:nil];
        if (!c.sitzung) { cardfold_ios_chip_ende(true); return; }
        c.sitzung.alertMessage = h;
        gLauf = c;
        [c.sitzung beginSession];
    });
}

/// Der PC hat abgebrochen: ohne weitere Antwort schließen.
void cf_chip_stop(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        CFChip *c = gLauf;
        if (!c) return;
        c.fertig = true;
        [c.sitzung invalidateSession];
    });
}

/// Ein Befehl an die Karte; Antwort samt Statuswort, mit cf_frei freizugeben. NULL = Verbindung verloren.
uint8_t *cf_chip_apdu(void *karte, const uint8_t *apdu, size_t laenge, size_t *antwort) {
    id<NFCISO7816Tag> iso = (__bridge id<NFCISO7816Tag>)karte;
    *antwort = 0;
    NFCISO7816APDU *b = [[NFCISO7816APDU alloc] initWithData:[NSData dataWithBytes:apdu length:laenge]];
    if (!b) return NULL;
    dispatch_semaphore_t warten = dispatch_semaphore_create(0);
    __block NSMutableData *aus = nil;
    [iso sendCommandAPDU:b completionHandler:^(NSData *daten, uint8_t sw1, uint8_t sw2, NSError *fehler) {
        if (!fehler) {
            NSMutableData *d = [NSMutableData dataWithData:daten];
            uint8_t sw[2] = {sw1, sw2};
            [d appendBytes:sw length:2];
            aus = d;
        }
        dispatch_semaphore_signal(warten);
    }];
    if (dispatch_semaphore_wait(warten, dispatch_time(DISPATCH_TIME_NOW, 10 * (int64_t)NSEC_PER_SEC)) != 0 || !aus) return NULL;
    uint8_t *p = malloc(aus.length);
    if (!p) return NULL;
    memcpy(p, aus.bytes, aus.length);
    *antwort = aus.length;
    return p;
}
