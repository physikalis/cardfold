// Kamera (QR-Code, Strichcode, Ausweiszeile) und Mitteilungen für iPhone und iPad: das Gegenstück zu
// ScanActivity.kt und Faellig.kt. Die Kamera liefert nur Helligkeitsbilder, gelesen wird im Rust-Kern
// (android/rust/src/einlesen.rs, `Suche`). Kein Bild wird gespeichert.
#import <AVFoundation/AVFoundation.h>
#import <UIKit/UIKit.h>
#import <UserNotifications/UserNotifications.h>
#import <stdatomic.h>
#import <stdbool.h>

// Aus bruecke.m
extern UIViewController *CFOben(void);
// Rückrufe nach Rust
extern bool cardfold_ios_kamerabild(const uint8_t *y, size_t laenge, int32_t breite, int32_t hoehe, int32_t zeile);
extern void cardfold_ios_kamera_ende(const char *fehler);
extern void cardfold_ios_mitteilungen_aus(void);

static NSString *KText(const char *s) { return s ? ([NSString stringWithUTF8String:s] ?: @"") : @""; }

@interface CFKamera : UIViewController <AVCaptureVideoDataOutputSampleBufferDelegate>
@property(nonatomic) bool mrz;
@property(nonatomic, copy) NSString *hinweis;
@property(nonatomic, copy) NSString *abbrechen;
@property(nonatomic, copy) NSString *fehlt;      // Text, wenn die Kamera nicht verfügbar ist
@property(atomic) bool ende;
@property(nonatomic, strong) AVCaptureSession *sitzung;
@property(nonatomic, strong) AVCaptureVideoPreviewLayer *vorschau;
@property(nonatomic, strong) UIView *rahmen;
@property(nonatomic, strong) dispatch_queue_t faden;
@end

@implementation CFKamera

- (void)viewDidLoad {
    [super viewDidLoad];
    UIApplication.sharedApplication.idleTimerDisabled = YES;  // Bildschirm bleibt an, solange die Kamera sucht
    self.view.backgroundColor = UIColor.blackColor;
    self.faden = dispatch_queue_create("de.physikalis.cardfold.kamera", DISPATCH_QUEUE_SERIAL);
    self.sitzung = [AVCaptureSession new];
    self.vorschau = [AVCaptureVideoPreviewLayer layerWithSession:self.sitzung];
    self.vorschau.videoGravity = AVLayerVideoGravityResizeAspectFill;
    [self.view.layer addSublayer:self.vorschau];

    self.rahmen = [UIView new];
    self.rahmen.layer.borderColor = UIColor.whiteColor.CGColor;
    self.rahmen.layer.borderWidth = 2;
    self.rahmen.layer.cornerRadius = 8;
    self.rahmen.userInteractionEnabled = NO;
    [self.view addSubview:self.rahmen];

    UIView *unten = [UIView new];
    unten.backgroundColor = [UIColor colorWithWhite:0 alpha:0.6];
    unten.translatesAutoresizingMaskIntoConstraints = NO;
    [self.view addSubview:unten];
    UILabel *text = [UILabel new];
    text.text = self.hinweis;
    text.textColor = UIColor.whiteColor;
    text.font = [UIFont preferredFontForTextStyle:UIFontTextStyleBody];
    text.adjustsFontForContentSizeCategory = YES;
    text.textAlignment = NSTextAlignmentCenter;
    text.numberOfLines = 0;
    text.translatesAutoresizingMaskIntoConstraints = NO;
    [unten addSubview:text];

    UIButton *knopf = [UIButton buttonWithType:UIButtonTypeSystem];
    [knopf setTitle:self.abbrechen forState:UIControlStateNormal];
    [knopf setTitleColor:UIColor.whiteColor forState:UIControlStateNormal];
    knopf.titleLabel.font = [UIFont preferredFontForTextStyle:UIFontTextStyleHeadline];
    knopf.backgroundColor = [UIColor colorWithWhite:0 alpha:0.6];
    knopf.layer.cornerRadius = 22;
    knopf.translatesAutoresizingMaskIntoConstraints = NO;
    [knopf addTarget:self action:@selector(abgebrochen) forControlEvents:UIControlEventTouchUpInside];
    [self.view addSubview:knopf];

    UILayoutGuide *s = self.view.safeAreaLayoutGuide;
    [NSLayoutConstraint activateConstraints:@[
        [unten.leadingAnchor constraintEqualToAnchor:self.view.leadingAnchor],
        [unten.trailingAnchor constraintEqualToAnchor:self.view.trailingAnchor],
        [unten.bottomAnchor constraintEqualToAnchor:self.view.bottomAnchor],
        [text.topAnchor constraintEqualToAnchor:unten.topAnchor constant:16],
        [text.leadingAnchor constraintEqualToAnchor:s.leadingAnchor constant:24],
        [text.trailingAnchor constraintEqualToAnchor:s.trailingAnchor constant:-24],
        [text.bottomAnchor constraintEqualToAnchor:s.bottomAnchor constant:-16],
        [knopf.topAnchor constraintEqualToAnchor:s.topAnchor constant:12],
        [knopf.leadingAnchor constraintEqualToAnchor:s.leadingAnchor constant:16],
        [knopf.heightAnchor constraintEqualToConstant:44],
        [knopf.widthAnchor constraintGreaterThanOrEqualToConstant:120],
    ]];

    NSNotificationCenter *n = NSNotificationCenter.defaultCenter;
    // Beim Verlassen der App schließen: Sonst läge die Kamera nach der Rückkehr über dem Sperrbildschirm.
    [n addObserver:self selector:@selector(verlassen) name:UIApplicationDidEnterBackgroundNotification object:nil];
    [n addObserver:self selector:@selector(unterbrochen:) name:AVCaptureSessionWasInterruptedNotification object:self.sitzung];
    [n addObserver:self selector:@selector(gestoert) name:AVCaptureSessionRuntimeErrorNotification object:self.sitzung];
    dispatch_async(self.faden, ^{ [self einrichten]; });
}

- (UIInterfaceOrientationMask)supportedInterfaceOrientations {
    return UIDevice.currentDevice.userInterfaceIdiom == UIUserInterfaceIdiomPad ? UIInterfaceOrientationMaskAll : UIInterfaceOrientationMaskPortrait;
}

- (void)viewDidLayoutSubviews {
    [super viewDidLayoutSubviews];
    CGRect r = self.view.bounds;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    self.vorschau.frame = r;
    [CATransaction commit];
    CGFloat b = MIN(r.size.width, r.size.height) * (self.mrz ? 0.9 : 0.7), h = self.mrz ? b * 0.22 : b;
    self.rahmen.frame = CGRectMake((r.size.width - b) / 2, (r.size.height - h) / 2, b, h);
    [self ausrichten];
}

/// Vorschau nach der Lage des Fensters drehen (iPad). Die Bilder für Rust bleiben, wie der Sensor sie liefert;
/// der Kern sucht in allen vier Lagen.
- (void)ausrichten {
    AVCaptureConnection *c = self.vorschau.connection;
    UIInterfaceOrientation lage = self.view.window.windowScene.interfaceOrientation;
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    if (!c || !c.isVideoOrientationSupported) return;
    switch (lage) {
        case UIInterfaceOrientationLandscapeLeft: c.videoOrientation = AVCaptureVideoOrientationLandscapeLeft; break;
        case UIInterfaceOrientationLandscapeRight: c.videoOrientation = AVCaptureVideoOrientationLandscapeRight; break;
        case UIInterfaceOrientationPortraitUpsideDown: c.videoOrientation = AVCaptureVideoOrientationPortraitUpsideDown; break;
        default: c.videoOrientation = AVCaptureVideoOrientationPortrait; break;
    }
#pragma clang diagnostic pop
}

/// Auf dem Kamerafaden: Rückkamera, 1280 × 720, Helligkeitsebene.
- (void)einrichten {
    AVCaptureDevice *g = [AVCaptureDevice defaultDeviceWithDeviceType:AVCaptureDeviceTypeBuiltInWideAngleCamera mediaType:AVMediaTypeVideo position:AVCaptureDevicePositionBack];
    if (!g) g = [AVCaptureDevice defaultDeviceWithMediaType:AVMediaTypeVideo];
    AVCaptureDeviceInput *ein = g ? [AVCaptureDeviceInput deviceInputWithDevice:g error:nil] : nil;
    AVCaptureVideoDataOutput *aus = [AVCaptureVideoDataOutput new];
    aus.videoSettings = @{(__bridge NSString *)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange)};
    aus.alwaysDiscardsLateVideoFrames = YES;
    [aus setSampleBufferDelegate:self queue:self.faden];
    AVCaptureSession *s = self.sitzung;
    if (!ein || ![s canAddInput:ein] || ![s canAddOutput:aus]) { [self gestoert]; return; }
    [s beginConfiguration];
    [s addInput:ein];
    [s addOutput:aus];
    if ([s canSetSessionPreset:AVCaptureSessionPreset1280x720]) s.sessionPreset = AVCaptureSessionPreset1280x720;
    // iPad mit mehreren Fenstern: ohne diese Angabe sperrt iOS dort die Kamera.
    if (@available(iOS 16.0, *)) { if (s.isMultitaskingCameraAccessSupported) s.multitaskingCameraAccessEnabled = YES; }
    [s commitConfiguration];
    if ([g lockForConfiguration:nil]) {
        if ([g isFocusModeSupported:AVCaptureFocusModeContinuousAutoFocus]) g.focusMode = AVCaptureFocusModeContinuousAutoFocus;
        // Neuere iPhones stellen erst ab etwa 15 cm scharf: Ausweiszeile etwas vergrößern, damit man Abstand hält.
        if (self.mrz && g.minimumFocusDistance >= 120 && g.activeFormat.videoMaxZoomFactor >= 1.5) g.videoZoomFactor = 1.5;
        [g unlockForConfiguration];
    }
    if (!self.ende) [s startRunning];
    dispatch_async(dispatch_get_main_queue(), ^{ [self ausrichten]; });
}

- (void)captureOutput:(AVCaptureOutput *)o didOutputSampleBuffer:(CMSampleBufferRef)b fromConnection:(AVCaptureConnection *)c {
    if (self.ende) return;
    CVPixelBufferRef p = CMSampleBufferGetImageBuffer(b);
    if (!p || CVPixelBufferLockBaseAddress(p, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess) return;
    const uint8_t *y = CVPixelBufferGetBaseAddressOfPlane(p, 0);
    size_t w = CVPixelBufferGetWidthOfPlane(p, 0), h = CVPixelBufferGetHeightOfPlane(p, 0), z = CVPixelBufferGetBytesPerRowOfPlane(p, 0);
    bool da = y && cardfold_ios_kamerabild(y, z * h, (int32_t)w, (int32_t)h, (int32_t)z);
    CVPixelBufferUnlockBaseAddress(p, kCVPixelBufferLock_ReadOnly);
    if (da) [self schliessen:nil];
}

- (void)abgebrochen { [self schliessen:nil]; }
- (void)verlassen { [self schliessen:nil]; }
- (void)gestoert { [self schliessen:self.fehlt]; }

- (void)unterbrochen:(NSNotification *)x {
    NSInteger grund = [x.userInfo[AVCaptureSessionInterruptionReasonKey] integerValue];
    if (grund != AVCaptureSessionInterruptionReasonVideoDeviceNotAvailableInBackground) [self gestoert];
}

/// Einmal: Kamera anhalten, Ansicht schließen, danach Rust Bescheid geben. Erst nach dem Schließen, weil Rust
/// bei mehrteiligen Codes gleich die nächste Suche öffnet.
- (void)schliessen:(NSString *)fehler {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (self.ende) return;
        if (self.isBeingPresented) {  // noch beim Öffnen: Schließen würde jetzt ins Leere gehen
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 300 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{ [self schliessen:fehler]; });
            return;
        }
        self.ende = true;
        UIApplication.sharedApplication.idleTimerDisabled = NO;
        [NSNotificationCenter.defaultCenter removeObserver:self];
        AVCaptureSession *s = self.sitzung;
        dispatch_async(self.faden, ^{ if (s.isRunning) [s stopRunning]; });
        bool vorn = UIApplication.sharedApplication.applicationState == UIApplicationStateActive;
        UIViewController *eltern = self.presentingViewController;
        void (^fertig)(void) = ^{ cardfold_ios_kamera_ende(fehler.length ? fehler.UTF8String : NULL); };
        if (eltern) [eltern dismissViewControllerAnimated:vorn completion:fertig]; else fertig();
    });
}
@end

/// Kamera öffnen; beim ersten Mal fragt iOS nach der Erlaubnis. Antwort immer über cardfold_ios_kamera_ende.
void cf_kamera(const char *modus, const char *hinweis, const char *abbrechen, const char *verboten, const char *fehlt) {
    NSString *m = KText(modus), *h = KText(hinweis), *a = KText(abbrechen), *v = KText(verboten), *f = KText(fehlt);
    dispatch_block_t auf = ^{
        UIViewController *oben = CFOben();
        if (!oben) { cardfold_ios_kamera_ende(f.UTF8String); return; }
        CFKamera *k = [CFKamera new];
        k.mrz = [m isEqualToString:@"mrz"];
        k.hinweis = h; k.abbrechen = a; k.fehlt = f;
        k.modalPresentationStyle = UIModalPresentationFullScreen;
        [oben presentViewController:k animated:YES completion:nil];
    };
    dispatch_async(dispatch_get_main_queue(), ^{
        switch ([AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeVideo]) {
            case AVAuthorizationStatusAuthorized: { auf(); break; }
            case AVAuthorizationStatusNotDetermined: {
                [AVCaptureDevice requestAccessForMediaType:AVMediaTypeVideo completionHandler:^(BOOL ja) {
                    dispatch_async(dispatch_get_main_queue(), ^{ if (ja) auf(); else cardfold_ios_kamera_ende(v.UTF8String); });
                }];
                break;
            }
            default: { cardfold_ios_kamera_ende(v.UTF8String); break; }
        }
    });
}

// ---- Mitteilungen --------------------------------------------------------------------------------
// iOS lässt eine App nicht täglich nachsehen wie Android. Deshalb werden die Hinweise im Voraus geplant und bei
// jeder Änderung im Tresor neu gesetzt. Den Plan rechnet Rust (ablauf.rs, `meldeplan`).

/// Erlaubnis einholen; ist sie schon abgelehnt, nennt Rust den Weg in die iOS-Einstellungen.
void cf_mitteilungen_erlauben(void) {
    UNUserNotificationCenter *z = UNUserNotificationCenter.currentNotificationCenter;
    [z requestAuthorizationWithOptions:UNAuthorizationOptionAlert | UNAuthorizationOptionSound completionHandler:^(BOOL ja, NSError *e) {
        if (!ja) cardfold_ios_mitteilungen_aus();
    }];
}

/// `json`: [{"tag":"2027-01-10","titel":…,"text":…}, …], höchstens 60. Ersetzt alle bisher geplanten Hinweise.
void cf_mitteilungen_planen(const char *json) {
    static atomic_int nummer = 0;
    int n = atomic_fetch_add(&nummer, 1) + 1;
    NSArray *plan = [NSJSONSerialization JSONObjectWithData:[KText(json) dataUsingEncoding:NSUTF8StringEncoding] options:0 error:nil];
    if (![plan isKindOfClass:NSArray.class]) return;
    UNUserNotificationCenter *z = UNUserNotificationCenter.currentNotificationCenter;
    [z removeAllPendingNotificationRequests];
    if (!plan.count) return;
    void (^setzen)(void) = ^{
        if (atomic_load(&nummer) != n) return;  // inzwischen gibt es einen neueren Plan
        [plan enumerateObjectsUsingBlock:^(NSDictionary *e, NSUInteger i, BOOL *halt) {
            NSArray<NSString *> *t = [e[@"tag"] componentsSeparatedByString:@"-"];
            if (t.count != 3) return;
            NSDateComponents *d = [NSDateComponents new];
            d.year = t[0].integerValue; d.month = t[1].integerValue; d.day = t[2].integerValue; d.hour = 9; d.minute = 0;
            UNMutableNotificationContent *c = [UNMutableNotificationContent new];
            c.title = e[@"titel"]; c.body = e[@"text"]; c.sound = UNNotificationSound.defaultSound;
            c.threadIdentifier = @"ablauf";
            UNCalendarNotificationTrigger *a = [UNCalendarNotificationTrigger triggerWithDateMatchingComponents:d repeats:NO];
            NSString *kennung = [NSString stringWithFormat:@"ablauf-%lu", (unsigned long)i];
            [z addNotificationRequest:[UNNotificationRequest requestWithIdentifier:kennung content:c trigger:a] withCompletionHandler:nil];
        }];
    };
    [z getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *s) {
        if (s.authorizationStatus == UNAuthorizationStatusDenied) return;
        if (s.authorizationStatus != UNAuthorizationStatusNotDetermined) { setzen(); return; }
        // Erst fragen, wenn es wirklich etwas zu melden gibt.
        [z requestAuthorizationWithOptions:UNAuthorizationOptionAlert | UNAuthorizationOptionSound completionHandler:^(BOOL ja, NSError *f) {
            if (ja) setzen();
        }];
    }];
}
