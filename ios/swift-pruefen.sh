#!/bin/bash
# Kern des AutoFill rechnen lassen, dann App-Seite und Erweiterungen übersetzen (nur auf einem Mac, aus dem Hauptordner).
xcodebuild -version
swiftc -o "$RUNNER_TEMP/kern" ios/widget/Gruppe.swift ios/safari/Eingang.swift ios/autofill/Kern.swift ios/autofill/probe/main.swift && "$RUNNER_TEMP/kern" || exit 1
F=0; SDK=$(xcrun --sdk iphoneos --show-sdk-path)
T=(xcrun --sdk iphoneos swiftc -typecheck -swift-version 5 -sdk "$SDK")
"${T[@]}" -target arm64-apple-ios17.0 -application-extension -module-name CardfoldAutofill \
  ios/widget/Gruppe.swift ios/safari/Eingang.swift ios/autofill/{Kern,AutofillAblage,Autofill}.swift || F=1
"${T[@]}" -target arm64-apple-ios15.4 -application-extension -module-name CardfoldSafari ios/widget/Gruppe.swift ios/safari/{Ablage,Eingang,Erweiterung}.swift || F=1
"${T[@]}" -target arm64-apple-ios15.0 -module-name Cardfold -D CARDFOLD_APP -import-objc-header ios/widget/Cardfold-Bridging.h ios/widget/{Gemeinsam,Gruppe,AppSeite}.swift \
  ios/tastatur/{Freigabe,TastaturAppSeite}.swift ios/safari/{Ablage,Eingang,SafariAppSeite}.swift ios/autofill/{Kern,AutofillAblage,AutofillAppSeite}.swift || F=1
exit $F
