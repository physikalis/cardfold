// Cardfold-Tastatur: zeigt nur Knöpfe mit den Feldnamen des freigegebenen Eintrags, nie die Werte. Ein Tipp setzt ein.
// Ohne „Vollen Zugriff“: kein Netz, keine Zwischenablage, die gemeinsame Ablage nur zum Lesen.
import UIKit

final class TastaturController: UIInputViewController {
    private var freigabe: Freigabe?
    private var benutzt: Set<Int> = []
    private var uhr: Timer?
    private var spalten = 0

    private let titel = UILabel()
    private let rest = UILabel()
    private let hinweis = UILabel()
    private let felder = UIStackView()
    private let rolle = UIScrollView()
    private let welt = UIButton(type: .system)

    override func viewDidLoad() {
        super.viewDidLoad()
        aufbauen()
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        laden()
        uhr?.invalidate()
        uhr = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in self?.takt() }
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        uhr?.invalidate()
        uhr = nil
        freigabe = nil
        zeigen()
    }

    override func viewWillLayoutSubviews() {
        super.viewWillLayoutSubviews()
        welt.isHidden = !needsInputModeSwitchKey
        let n = view.bounds.width > 560 ? 4 : 2
        if n != spalten { spalten = n; zeigen() }
    }

    override func textDidChange(_ textInput: UITextInput?) {
        super.textDidChange(textInput)
        // Dunkle Tastatur, wenn die App sie verlangt; sonst wie das System.
        overrideUserInterfaceStyle = textDocumentProxy.keyboardAppearance == .dark ? .dark : .unspecified
    }

    // MARK: Inhalt

    private func laden() {
        freigabe = Freigabe.lesen()
        benutzt = []
        zeigen()
    }

    private func takt() {
        guard let f = freigabe else {
            if Freigabe.lesen() != nil { laden() }
            return
        }
        if f.bis <= Date().timeIntervalSince1970 { laden() } else { restzeit(f) }
    }

    private func restzeit(_ f: Freigabe) {
        let s = max(0, Int(f.bis - Date().timeIntervalSince1970))
        rest.text = String(format: "%d:%02d", s / 60, s % 60)
    }

    private func zeigen() {
        guard isViewLoaded else { return }
        felder.arrangedSubviews.forEach { $0.removeFromSuperview() }
        guard let f = freigabe else {
            titel.text = "Cardfold"
            rest.text = ""
            hinweis.text = NSLocalizedString("leer", comment: "")
            hinweis.isHidden = false
            return
        }
        titel.text = f.titel
        restzeit(f)
        hinweis.text = f.passwort ? NSLocalizedString("passwort", comment: "") : nil
        hinweis.isHidden = !f.passwort
        let n = max(spalten, 1)
        for anfang in stride(from: 0, to: f.felder.count, by: n) {
            let zeile = UIStackView()
            zeile.spacing = 6
            zeile.distribution = .fillEqually
            for i in anfang..<(anfang + n) { zeile.addArrangedSubview(i < f.felder.count ? feldknopf(i, f.felder[i].name) : UIView()) }
            felder.addArrangedSubview(zeile)
        }
    }

    private func feldknopf(_ i: Int, _ name: String) -> UIButton {
        let b = taste()
        b.tag = i
        b.setTitle(benutzt.contains(i) ? "✓ " + name : name, for: .normal)
        b.accessibilityLabel = name
        b.titleLabel?.numberOfLines = 2
        b.titleLabel?.textAlignment = .center
        b.heightAnchor.constraint(greaterThanOrEqualToConstant: 44).isActive = true
        b.addTarget(self, action: #selector(einsetzen(_:)), for: .touchUpInside)
        return b
    }

    // MARK: Tasten

    @objc private func einsetzen(_ b: UIButton) {
        let t = Date().timeIntervalSince1970
        guard let f = freigabe, f.bis > t, f.felder.indices.contains(b.tag), let wert = f.felder[b.tag].jetzt(t) else { laden(); return }
        textDocumentProxy.insertText(wert)
        benutzt.insert(b.tag)
        b.setTitle("✓ " + f.felder[b.tag].name, for: .normal)
    }

    @objc private func loeschen() { textDocumentProxy.deleteBackward() }
    @objc private func leer() { textDocumentProxy.insertText(" ") }
    @objc private func weiter() { textDocumentProxy.insertText("\n") }

    // MARK: Aufbau

    private func taste() -> UIButton {
        let b = UIButton(type: .system)
        b.backgroundColor = .secondarySystemGroupedBackground
        b.setTitleColor(.label, for: .normal)
        b.tintColor = .label
        b.titleLabel?.font = .preferredFont(forTextStyle: .callout)
        b.titleLabel?.adjustsFontForContentSizeCategory = true
        b.titleLabel?.adjustsFontSizeToFitWidth = true
        b.titleLabel?.minimumScaleFactor = 0.7
        b.layer.cornerRadius = 8
        return b
    }

    private func symbol(_ b: UIButton, _ name: String, _ text: String, _ aktion: Selector?) {
        b.setImage(UIImage(systemName: name), for: .normal)
        b.accessibilityLabel = NSLocalizedString(text, comment: "")
        if let a = aktion { b.addTarget(self, action: a, for: .touchUpInside) }
    }

    private func aufbauen() {
        titel.font = .preferredFont(forTextStyle: .headline)
        rest.font = .monospacedDigitSystemFont(ofSize: 14, weight: .regular)
        rest.textColor = .secondaryLabel
        rest.setContentHuggingPriority(.required, for: .horizontal)
        rest.setContentCompressionResistancePriority(.required, for: .horizontal)
        hinweis.font = .preferredFont(forTextStyle: .footnote)
        hinweis.textColor = .secondaryLabel
        hinweis.numberOfLines = 0
        let kopf = UIStackView(arrangedSubviews: [titel, rest])
        kopf.spacing = 8

        felder.axis = .vertical
        felder.spacing = 6
        felder.translatesAutoresizingMaskIntoConstraints = false
        rolle.addSubview(felder)

        welt.backgroundColor = .secondarySystemGroupedBackground
        welt.tintColor = .label
        welt.layer.cornerRadius = 8
        symbol(welt, "globe", "naechste", nil)
        welt.addTarget(self, action: #selector(handleInputModeList(from:with:)), for: .allTouchEvents)
        let leertaste = taste(), zurueck = taste(), eingabe = taste()
        leertaste.setTitle(NSLocalizedString("leertaste", comment: ""), for: .normal)
        leertaste.addTarget(self, action: #selector(leer), for: .touchUpInside)
        symbol(zurueck, "delete.left", "loeschen", #selector(loeschen))
        symbol(eingabe, "return", "eingabe", #selector(weiter))
        let unten = UIStackView(arrangedSubviews: [welt, leertaste, zurueck, eingabe])
        unten.spacing = 6
        for b in [welt, zurueck, eingabe] { b.widthAnchor.constraint(equalToConstant: 52).isActive = true }

        let alles = UIStackView(arrangedSubviews: [kopf, hinweis, rolle, unten])
        alles.axis = .vertical
        alles.spacing = 8
        alles.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(alles)
        let s = view.safeAreaLayoutGuide
        // Etwas nachgiebig: Beim Einblenden gibt iOS kurz eine eigene Höhe vor.
        let hoehe = view.heightAnchor.constraint(equalToConstant: 270)
        hoehe.priority = UILayoutPriority(999)
        NSLayoutConstraint.activate([
            hoehe,
            alles.topAnchor.constraint(equalTo: s.topAnchor, constant: 8),
            alles.bottomAnchor.constraint(equalTo: s.bottomAnchor, constant: -6),
            alles.leadingAnchor.constraint(equalTo: s.leadingAnchor, constant: 8),
            alles.trailingAnchor.constraint(equalTo: s.trailingAnchor, constant: -8),
            unten.heightAnchor.constraint(equalToConstant: 44),
            felder.topAnchor.constraint(equalTo: rolle.contentLayoutGuide.topAnchor),
            felder.bottomAnchor.constraint(equalTo: rolle.contentLayoutGuide.bottomAnchor),
            felder.leadingAnchor.constraint(equalTo: rolle.contentLayoutGuide.leadingAnchor),
            felder.trailingAnchor.constraint(equalTo: rolle.contentLayoutGuide.trailingAnchor),
            felder.widthAnchor.constraint(equalTo: rolle.frameLayoutGuide.widthAnchor),
        ])
    }
}
