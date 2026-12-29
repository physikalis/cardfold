// Code einer Karte (QR oder Strichcode) auf dem Home-Bildschirm. Welche Karte es ist, wählt man beim Bearbeiten des
// Widgets; angeboten wird, was in Cardfold mit „Als Widget“ freigegeben wurde.
import AppIntents
import SwiftUI
import WidgetKit

struct Karte: AppEntity {
    let id: String
    let name: String

    static var typeDisplayRepresentation: TypeDisplayRepresentation = "Karte"
    static var defaultQuery = KartenSuche()
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(name)") }
}

struct KartenSuche: EntityQuery {
    private func karten() -> [Karte] { Ablage.alle().map { Karte(id: $0.token, name: $0.name) } }
    func entities(for identifiers: [String]) async throws -> [Karte] { karten().filter { identifiers.contains($0.id) } }
    func suggestedEntities() async throws -> [Karte] { karten() }
    func defaultResult() async -> Karte? { karten().first }
}

struct KarteWaehlen: WidgetConfigurationIntent {
    static var title: LocalizedStringResource = "Code einer Karte"
    static var description = IntentDescription("Zeigt den QR- oder Strichcode einer Karte.")

    @Parameter(title: "Karte") var karte: Karte?
}

struct Stand: TimelineEntry {
    let date: Date
    let karte: CodeKarte?
}

struct Quelle: AppIntentTimelineProvider {
    func placeholder(in context: Context) -> Stand { Stand(date: Date(), karte: nil) }
    func snapshot(for configuration: KarteWaehlen, in context: Context) async -> Stand { stand(configuration) }
    /// Neu gezeichnet wird nur, wenn die App es verlangt (cf_widgets_neu).
    func timeline(for configuration: KarteWaehlen, in context: Context) async -> Timeline<Stand> {
        Timeline(entries: [stand(configuration)], policy: .never)
    }
    /// Ohne Auswahl (Widget angelegt, bevor eine Karte freigegeben war) gilt die einzige freigegebene Karte.
    private func stand(_ c: KarteWaehlen) -> Stand {
        if let gewaehlt = c.karte { return Stand(date: Date(), karte: Ablage.karte(gewaehlt.id)) }
        let alle = Ablage.alle()
        return Stand(date: Date(), karte: alle.count == 1 ? alle.first : nil)
    }
}

struct CodeBild: View {
    let stand: Stand

    var body: some View {
        inhalt.containerBackground(Color.white, for: .widget)
    }

    @ViewBuilder private var inhalt: some View {
        if let k = stand.karte, let b = k.bild {
            Button(intent: CodeZeigen(token: k.token)) {
                VStack(spacing: 4) {
                    bild(b).accessibilityLabel(Text(verbatim: k.name))
                    Text(verbatim: k.name).font(.caption2).lineLimit(1).foregroundStyle(Color.black)
                }
                // Das Bild bringt die Ruhezone des Codes schon mit, deshalb genügt ein schmaler Rand.
                .padding(6)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            .buttonStyle(.plain)
            .privacySensitive()
        } else {
            Text("Karte in Cardfold öffnen, Code groß zeigen und dort als Widget freigeben. Danach hier lange drücken und die Karte wählen.")
                .font(.caption2)
                .minimumScaleFactor(0.6)
                .multilineTextAlignment(.center)
                .foregroundStyle(Color.black)
                .padding(16)
        }
    }

    /// In echten Farben, auch wenn der Home-Bildschirm eingefärbt ist: sonst kann kein Lesegerät den Code lesen.
    @ViewBuilder private func bild(_ b: UIImage) -> some View {
        let i = Image(uiImage: b).resizable().interpolation(.high)
        if #available(iOS 18.0, *) {
            i.widgetAccentedRenderingMode(.fullColor).scaledToFit()
        } else {
            i.scaledToFit()
        }
    }
}

@main
struct CodeWidget: Widget {
    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: "code", intent: KarteWaehlen.self, provider: Quelle()) { CodeBild(stand: $0) }
            .configurationDisplayName("Code einer Karte")
            .description("Zeigt den QR- oder Strichcode einer Karte.")
            .supportedFamilies([.systemSmall, .systemMedium, .systemLarge])
            .containerBackgroundRemovable(false)
            .contentMarginsDisabled()
    }
}
