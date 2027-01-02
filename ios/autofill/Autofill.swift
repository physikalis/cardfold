// AutoFill-Erweiterung: iOS ruft sie über der Tastatur und in „Passwörter“ auf. Sie kennt den Tresor nicht, sondern nur die
// verschlüsselte Ablage der App (AutofillAblage.swift), und öffnet sie jedes Mal neu mit Touch ID, Face ID oder dem Hauptpasswort.
import AuthenticationServices
import LocalAuthentication
import UIKit

private func t(_ k: String) -> String { NSLocalizedString(k, comment: "") }

final class AutofillController: ASCredentialProviderViewController, UITableViewDataSource, UITableViewDelegate, UISearchBarDelegate, UITextFieldDelegate {
    private enum Ziel { case passwort, code }

    private var ziel = Ziel.passwort
    private var seiten: [String] = []
    /// Von iOS schon gewählter Eintrag: nach dem Entsperren sofort ausfüllen.
    private var gewaehlt: String?
    private var nurHinweis = false
    private var gefragt = false
    private var rechnet = false

    private var alle: [AutofillKern.Anmeldung] = []
    private var gruppen: [(String, [AutofillKern.Anmeldung])] = []

    private let meldung = UILabel()
    private let feld = UITextField()
    private let oeffnen = UIButton(type: .system)
    private let bio = UIButton(type: .system)
    private let sperre = UIStackView()
    private let suche = UISearchBar()
    private let tabelle = UITableView(frame: .zero, style: .insetGrouped)

    // MARK: Aufrufe von iOS

    override func prepareCredentialList(for serviceIdentifiers: [ASCredentialServiceIdentifier]) {
        ziel = .passwort
        seiten = serviceIdentifiers.map { AutofillKern.rechner($0.identifier) }.filter { !$0.isEmpty }
    }

    @available(iOS 18.0, *)
    override func prepareOneTimeCodeCredentialList(for serviceIdentifiers: [ASCredentialServiceIdentifier]) {
        ziel = .code
        seiten = serviceIdentifiers.map { AutofillKern.rechner($0.identifier) }.filter { !$0.isEmpty }
    }

    /// Ohne Entsperren gibt Cardfold nie etwas heraus.
    override func provideCredentialWithoutUserInteraction(for credentialRequest: any ASCredentialRequest) { abbrechen(.userInteractionRequired) }

    override func prepareInterfaceToProvideCredential(for credentialRequest: any ASCredentialRequest) {
        if #available(iOS 18.0, *), credentialRequest.type == .oneTimeCode { ziel = .code } else { ziel = .passwort }
        gewaehlt = credentialRequest.credentialIdentity.recordIdentifier
        seiten = [AutofillKern.rechner(credentialRequest.credentialIdentity.serviceIdentifier.identifier)]
    }

    override func prepareInterfaceForExtensionConfiguration() { nurHinweis = true }

    #if compiler(>=6.2.3)
    // Neue Anmeldungen (ab iOS 26.2): verschlüsselt vormerken; gespeichert wird erst nach Rückfrage in Cardfold.
    @available(iOS 26.2, *)
    override func performWithoutUserInteractionIfPossible(savePasswordRequest: ASSavePasswordRequest) { vormerken(savePasswordRequest) }

    @available(iOS 26.2, *)
    override func prepareInterface(for savePasswordRequest: ASSavePasswordRequest) { vormerken(savePasswordRequest) }

    @available(iOS 26.2, *)
    private func vormerken(_ a: ASSavePasswordRequest) {
        let ok = Eingang.ablegen(seite: AutofillKern.rechner(a.serviceIdentifier.identifier), user: a.credential.user, pass: a.credential.password)
        if ok { extensionContext.completeSavePasswordRequest(completionHandler: nil) } else { abbrechen(.failed) }
    }
    #endif

    private func abbrechen(_ c: ASExtensionError.Code) {
        extensionContext.cancelRequest(withError: NSError(domain: ASExtensionErrorDomain, code: c.rawValue))
    }

    // MARK: Aufbau

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemGroupedBackground
        view.tintColor = UIColor { $0.userInterfaceStyle == .dark ? UIColor(red: 0.50, green: 0.84, blue: 0.86, alpha: 1) : UIColor(red: 0, green: 0.41, blue: 0.43, alpha: 1) }

        let leiste = UINavigationBar()
        let titel = UINavigationItem(title: Bundle.main.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String ?? "Cardfold")
        titel.leftBarButtonItem = UIBarButtonItem(systemItem: .cancel, primaryAction: UIAction { [weak self] _ in self?.schliessen() })
        leiste.items = [titel]

        meldung.numberOfLines = 0
        meldung.font = .preferredFont(forTextStyle: .body)
        meldung.adjustsFontForContentSizeCategory = true
        feld.isSecureTextEntry = true
        feld.borderStyle = .roundedRect
        feld.placeholder = t("hauptpasswort")
        feld.textContentType = .password
        feld.autocapitalizationType = .none
        feld.autocorrectionType = .no
        feld.returnKeyType = .go
        feld.delegate = self
        feld.heightAnchor.constraint(greaterThanOrEqualToConstant: 44).isActive = true
        var a = UIButton.Configuration.filled(), b = UIButton.Configuration.tinted()
        a.title = t("oeffnen"); b.title = t("biometrie")
        a.buttonSize = .large; b.buttonSize = .large
        oeffnen.configuration = a
        bio.configuration = b
        oeffnen.addAction(UIAction { [weak self] _ in self?.mitPasswort() }, for: .touchUpInside)
        bio.addAction(UIAction { [weak self] _ in self?.mitBiometrie() }, for: .touchUpInside)
        sperre.axis = .vertical
        sperre.spacing = 14
        for v in [meldung, feld, oeffnen, bio] { sperre.addArrangedSubview(v) }

        suche.placeholder = t("suchen")
        suche.searchBarStyle = .minimal
        suche.autocapitalizationType = .none
        suche.delegate = self
        tabelle.dataSource = self
        tabelle.delegate = self
        tabelle.keyboardDismissMode = .onDrag
        for v in [leiste, sperre, suche, tabelle] { v.translatesAutoresizingMaskIntoConstraints = false; view.addSubview(v) }
        let s = view.safeAreaLayoutGuide, l = view.readableContentGuide
        NSLayoutConstraint.activate([
            leiste.topAnchor.constraint(equalTo: s.topAnchor), leiste.leadingAnchor.constraint(equalTo: view.leadingAnchor), leiste.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            sperre.topAnchor.constraint(equalTo: leiste.bottomAnchor, constant: 24), sperre.leadingAnchor.constraint(equalTo: l.leadingAnchor), sperre.trailingAnchor.constraint(equalTo: l.trailingAnchor),
            suche.topAnchor.constraint(equalTo: leiste.bottomAnchor), suche.leadingAnchor.constraint(equalTo: view.leadingAnchor), suche.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            tabelle.topAnchor.constraint(equalTo: suche.bottomAnchor), tabelle.leadingAnchor.constraint(equalTo: view.leadingAnchor), tabelle.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            tabelle.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        zeigen(liste: false)
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        let da = AutofillAblage.vorhanden
        let tresor = AutofillAblage.tresor
        let entsperren = tresor.isEmpty ? t("entsperren") : String(format: t("entsperrenTresor"), tresor)
        meldung.text = nurHinweis ? t("eingerichtet") : da ? entsperren : t("leer")
        feld.isHidden = nurHinweis || !da
        oeffnen.isHidden = feld.isHidden
        bio.isHidden = feld.isHidden || !AutofillAblage.mitBiometrie
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        guard !gefragt, !feld.isHidden else { return }
        gefragt = true
        let k = LAContext()
        _ = k.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil)
        // Wie in der App: Face ID fragt nie von selbst, sonst genügte es, jemandem das Gerät vors Gesicht zu halten.
        if !bio.isHidden && k.biometryType == .touchID { mitBiometrie() } else if bio.isHidden { feld.becomeFirstResponder() }
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        alle = []; gruppen = []
        feld.text = ""
        tabelle.reloadData()
    }

    private func zeigen(liste: Bool) {
        sperre.isHidden = liste
        suche.isHidden = !liste
        tabelle.isHidden = !liste
    }

    private func schliessen() {
        if nurHinweis { extensionContext.completeExtensionConfigurationRequest() } else { abbrechen(.userCanceled) }
    }

    // MARK: Entsperren

    func textFieldShouldReturn(_ textField: UITextField) -> Bool { mitPasswort(); return false }

    private func rechne(_ was: @escaping () throws -> [AutofillKern.Anmeldung]) {
        rechnet = true
        oeffnen.isEnabled = false
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let r = Result { try was() }
            DispatchQueue.main.async {
                guard let self else { return }
                self.rechnet = false
                self.oeffnen.isEnabled = true
                switch r {
                case .success(let l): self.entsperrt(l)
                case .failure(AutofillKern.Fehler.passwort): self.feld.text = ""; self.meldung.text = t("falsch"); self.feld.becomeFirstResponder()
                case .failure: self.meldung.text = t("defekt")
                }
            }
        }
    }

    private func mitPasswort() {
        guard !rechnet, let p = feld.text, !p.isEmpty else { return }
        rechne { try AutofillAblage.oeffnen(passwort: p) }
    }

    private func mitBiometrie() {
        guard !rechnet else { return }
        let k = LAContext()
        k.localizedFallbackTitle = ""
        k.evaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, localizedReason: t("grund")) { [weak self] ok, _ in
            DispatchQueue.main.async {
                guard let self else { return }
                if ok { self.rechne { try AutofillAblage.oeffnen(kontext: k) } } else { self.feld.becomeFirstResponder() }
            }
        }
    }

    private func entsperrt(_ l: [AutofillKern.Anmeldung]) {
        feld.text = ""
        feld.resignFirstResponder()
        alle = l.filter { ziel == .code ? $0.otp != nil : !$0.pass.isEmpty }
        if let id = gewaehlt, let a = alle.first(where: { $0.id == id }) { liefern(a); return }
        filtern()
        zeigen(liste: true)
    }

    // MARK: Liste

    private func guete(_ a: AutofillKern.Anmeldung) -> Int { seiten.map { a.guete($0) }.max() ?? 0 }

    private func filtern() {
        let q = (suche.text ?? "").trimmingCharacters(in: .whitespaces).lowercased()
        let treffer = alle.filter { a in q.isEmpty || ([a.titel, a.user] + a.rechner).contains { $0.lowercased().contains(q) } }
            .sorted { $0.titel.localizedCaseInsensitiveCompare($1.titel) == .orderedAscending }
        let passend = treffer.filter { guete($0) > 0 }.sorted { guete($0) > guete($1) }
        gruppen = [(t("passend"), passend), (t("weitere"), treffer.filter { guete($0) == 0 })].filter { !$0.1.isEmpty }
        tabelle.reloadData()
    }

    func searchBar(_ searchBar: UISearchBar, textDidChange searchText: String) { filtern() }
    func searchBarSearchButtonClicked(_ searchBar: UISearchBar) { searchBar.resignFirstResponder() }
    func numberOfSections(in tableView: UITableView) -> Int { gruppen.count }
    func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int { gruppen[section].1.count }
    func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? { gruppen[section].0 }

    func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let z = tableView.dequeueReusableCell(withIdentifier: "z") ?? UITableViewCell(style: .subtitle, reuseIdentifier: "z")
        let a = gruppen[indexPath.section].1[indexPath.row]
        var c = z.defaultContentConfiguration()
        c.text = a.titel.isEmpty ? a.host : a.titel
        c.secondaryText = [a.user, a.host].filter { !$0.isEmpty }.joined(separator: " · ")
        c.secondaryTextProperties.color = .secondaryLabel
        z.contentConfiguration = c
        return z
    }

    func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        let a = gruppen[indexPath.section].1[indexPath.row]
        guard let seite = seiten.first, guete(a) == 0 else { liefern(a); return }
        // Schutz vor nachgemachten Seiten: Eintrag einer anderen Adresse nur nach Rückfrage.
        let f = UIAlertController(title: t("fremdTitel"), message: String(format: t("fremdText"), a.host.isEmpty ? "–" : a.host, seite), preferredStyle: .alert)
        f.addAction(UIAlertAction(title: t("abbrechen"), style: .cancel))
        f.addAction(UIAlertAction(title: t("trotzdem"), style: .destructive) { [weak self] _ in self?.liefern(a) })
        // Wie die Browser-Erweiterung am PC: Cardfold fragt beim nächsten Öffnen nach und fügt die Adresse dann hinzu.
        if Eingang.bereit {
            f.addAction(UIAlertAction(title: t("trotzdemAdresse"), style: .default) { [weak self] _ in
                _ = Eingang.ablegen(seite: seite, user: a.user, pass: "", eintrag: a.id)
                self?.liefern(a)
            })
        }
        present(f, animated: true)
    }

    private func liefern(_ a: AutofillKern.Anmeldung) {
        if ziel == .passwort {
            extensionContext.completeRequest(withSelectedCredential: ASPasswordCredential(user: a.user, password: a.pass), completionHandler: nil)
        } else if #available(iOS 18.0, *), let o = a.otp, let c = AutofillKern.code(o, zeit: Date().timeIntervalSince1970) {
            extensionContext.completeOneTimeCodeRequest(using: ASOneTimeCodeCredential(code: c), completionHandler: nil)
        } else { abbrechen(.credentialIdentityNotFound) }
    }
}
