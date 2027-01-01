// Prüft am Mac, dass der Zeitgeber aus android/rust/vendor/winit nach einer langen Pause nicht verpasste Takte nachzählt.
// Aufruf: zeitgeber <Takt in Sekunden>. Der alte Takt (0,1 µs) läuft zum Vergleich mit.
#include <CoreFoundation/CoreFoundation.h>
#include <mach/mach_time.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

static void leer(CFRunLoopTimerRef t, void *i) { (void)t; (void)i; }

// Zeit in ms, die der erste Durchlauf braucht, nachdem der Hauptfaden `pause` Sekunden stand.
static double stillstand(double takt, unsigned pause) {
    CFRunLoopTimerRef t = CFRunLoopTimerCreate(NULL, CFAbsoluteTimeGetCurrent() + 0.01, takt, 0, 0, leer, NULL);
    CFRunLoopAddTimer(CFRunLoopGetCurrent(), t, kCFRunLoopCommonModes);
    sleep(pause);
    mach_timebase_info_data_t b; mach_timebase_info(&b);
    uint64_t a = mach_absolute_time();
    CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0, true);
    double ms = (double)(mach_absolute_time() - a) * b.numer / b.denom / 1e6;
    CFRunLoopTimerInvalidate(t); CFRelease(t);
    return ms;
}

int main(int n, char **v) {
    double takt = n > 1 ? atof(v[1]) : 0;
    if (takt <= 0) { fprintf(stderr, "Takt fehlt\n"); return 2; }
    for (unsigned p = 2; p <= 8; p *= 2) printf("Pause %u s: alter Takt %.2f ms, Takt %g s: %.2f ms\n", p, stillstand(1e-7, p), takt, stillstand(takt, p));
    double je_s = stillstand(takt, 8) / 8;
    printf("hochgerechnet auf 24 h: %.0f ms\n", je_s * 86400);
    return stillstand(takt, 4) < 20 ? 0 : 1;
}
