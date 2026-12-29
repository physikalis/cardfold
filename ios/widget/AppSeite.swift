// App-Seite des Widgets: Funktionen für Rust (android/rust/src/ios.rs) und der große Code nach dem Antippen,
// Gegenstück zu CodeWidgetActivity in CodeWidget.kt. Ohne diese Datei gelten die Ersatzfunktionen in bruecke.m.
import UIKit
import WidgetKit

private var codeOffen = false

/// Gemeinsamer Ordner für die Bilder; NULL, wenn dieses Gerät das Widget nicht kann. Freigabe mit cf_frei.
@_cdecl("cf_widget_ordner")
public func cfWidgetOrdner() -> UnsafeMutablePointer<CChar>? {
    guard #available(iOS 17.0, *), let g = Ablage.gruppe else { return nil }
    return strdup(g.path)
}

@_cdecl("cf_widgets_neu")
public func cfWidgetsNeu() { WidgetCenter.shared.reloadAllTimelines() }

@_cdecl("cf_code_offen")
public func cfCodeOffen() -> Bool { codeOffen }

/// Code groß auf weißem Grund, volle Helligkeit, Bildschirm bleibt an. Antippen schließt. Der Tresor bleibt gesperrt.
final class CodeAnsicht: UIViewController {
    private let karte: CodeKarte

    private init(_ k: CodeKarte) {
        karte = k
        super.init(nibName: nil, bundle: nil)
        modalPresentationStyle = .fullScreen
    }

    required init?(coder: NSCoder) { return nil }

    /// Beim Start der App steht das Fenster noch nicht: bis zu sechs Sekunden lang erneut versuchen.
    static func zeigen(_ token: String, versuch: Int = 0) {
        guard let k = Ablage.karte(token), k.bild != nil else { return }
        guard UIApplication.shared.applicationState == .active, let oben = CFOben(), oben.view.window != nil,
              !oben.isBeingPresented, !oben.isBeingDismissed else {
            if versuch < 40 {
                Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 150_000_000)
                    CodeAnsicht.zeigen(token, versuch: versuch + 1)
                }
            }
            return
        }
        if let alt = oben as? CodeAnsicht {
            alt.dismiss(animated: false) { CodeAnsicht.zeigen(token, versuch: versuch + 1) }
            return
        }
        codeOffen = true
        oben.present(CodeAnsicht(k), animated: true)
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .white
        let name = UILabel()
        name.text = karte.name
        name.font = .preferredFont(forTextStyle: .title2)
        name.adjustsFontForContentSizeCategory = true
        name.textColor = .black
        name.textAlignment = .center
        name.numberOfLines = 0
        let bild = UIImageView(image: karte.bild)
        bild.contentMode = .scaleAspectFit
        bild.isAccessibilityElement = true
        bild.accessibilityLabel = karte.name
        let stapel = UIStackView(arrangedSubviews: [name, bild])
        stapel.axis = .vertical
        stapel.spacing = 20
        stapel.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(stapel)
        let s = view.safeAreaLayoutGuide
        let groesse = karte.bild?.size ?? CGSize(width: 1, height: 1)
        let breite = stapel.widthAnchor.constraint(equalTo: s.widthAnchor, constant: -40)
        breite.priority = .defaultHigh  // quer auf dem iPad begrenzt die Höhe
        NSLayoutConstraint.activate([
            stapel.centerXAnchor.constraint(equalTo: s.centerXAnchor),
            stapel.centerYAnchor.constraint(equalTo: s.centerYAnchor),
            stapel.widthAnchor.constraint(lessThanOrEqualTo: s.widthAnchor, constant: -40),
            stapel.heightAnchor.constraint(lessThanOrEqualTo: s.heightAnchor, constant: -40),
            bild.heightAnchor.constraint(equalTo: bild.widthAnchor, multiplier: groesse.height / max(groesse.width, 1)),
            breite,
        ])
        view.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(schliessen)))
        NotificationCenter.default.addObserver(self, selector: #selector(schliessen), name: UIApplication.didEnterBackgroundNotification, object: nil)
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        cf_hell(true)
        UIApplication.shared.isIdleTimerDisabled = true
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        cf_hell(false)
        UIApplication.shared.isIdleTimerDisabled = false
        codeOffen = false
    }

    @objc private func schliessen() { dismiss(animated: UIApplication.shared.applicationState == .active) }
}
