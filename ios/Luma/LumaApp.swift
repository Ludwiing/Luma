import SwiftUI
import UIKit

@main
struct LumaApp: App {
    var body: some Scene {
        WindowGroup { ReceiverView() }
    }
}

private let lime = Color(red: 196 / 255, green: 248 / 255, blue: 106 / 255)
private let charcoal = Color(red: 18 / 255, green: 22 / 255, blue: 17 / 255)

@MainActor
private struct ReceiverView: View {
    @StateObject private var session = Session()
    @Environment(\.scenePhase) private var lifecycle
    @Environment(\.displayScale) private var scale
    @State private var controls = false

    var body: some View {
        GeometryReader { geometry in
            let panel = metrics(for: geometry.size)
            ZStack {
                VideoSurface(session: session)
                    .contentShape(Rectangle())
                    .onTapGesture { controls.toggle() }
                    .accessibilityLabel("Pantalla del ordenador")
                    .accessibilityHint("Toca para mostrar u ocultar los controles")
                if session.phase != .playing {
                    Welcome(phase: session.phase, panel: panel, compact: geometry.size.height < 450) {
                        session.stop()
                        session.open(panel: panel)
                    }
                } else if controls {
                    VStack {
                        Spacer()
                        HStack(spacing: 16) {
                            Text(session.information)
                                .font(.footnote.monospacedDigit())
                                .lineLimit(1)
                                .minimumScaleFactor(0.7)
                            Button(action: session.disconnect) {
                                Label("Desconectar", systemImage: "xmark.circle.fill")
                                    .font(.subheadline.bold())
                                    .foregroundStyle(lime)
                                    .frame(minHeight: 44)
                            }
                        }
                        .padding(.horizontal, 20)
                        .background(.black.opacity(0.9), in: Capsule())
                        .padding(.horizontal, 12)
                        .padding(.bottom, 32)
                    }
                    .task {
                        try? await Task.sleep(nanoseconds: 4_000_000_000)
                        if !Task.isCancelled { controls = false }
                    }
                }
                if lifecycle != .active { Color.black }
            }
            .onAppear {
                if lifecycle == .active { session.open(panel: panel) }
            }
            .onChange(of: lifecycle) { state in
                if state == .active { session.open(panel: panel) }
                if state == .background { session.stop() }
            }
            .onChange(of: geometry.size) { size in
                if lifecycle == .active { session.open(panel: metrics(for: size)) }
            }
            .onChange(of: session.phase) { _ in controls = false }
            .onDisappear { session.stop() }
        }
        .ignoresSafeArea()
        .foregroundStyle(Color.white)
        .preferredColorScheme(.dark)
        .statusBarHidden()
        .persistentSystemOverlays(.hidden)
    }

    private func metrics(for size: CGSize) -> Panel {
        let screen = session.surface?.window?.windowScene?.screen
            ?? UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first?.screen
        let ratio = screen?.nativeScale ?? scale
        return Panel(
            width: max(1, Int((size.width * ratio).rounded())),
            height: max(1, Int((size.height * ratio).rounded())),
            hertz: screen?.maximumFramesPerSecond ?? 60
        )
    }
}

private struct Welcome: View {
    let phase: Session.Phase
    let panel: Panel
    let compact: Bool
    let retry: () -> Void

    var body: some View {
        ZStack {
            charcoal
            RadialGradient(
                colors: [lime.opacity(0.09), .clear], center: .init(x: 0.5, y: 0.3),
                startRadius: 0, endRadius: compact ? 220 : 440
            )
            VStack(spacing: compact ? 18 : 32) {
                HStack(spacing: 12) {
                    Image("Mark")
                        .resizable()
                        .frame(width: compact ? 36 : 52, height: compact ? 36 : 52)
                        .clipShape(RoundedRectangle(cornerRadius: compact ? 10 : 14, style: .continuous))
                        .accessibilityHidden(true)
                    Text("Luma")
                        .font(.system(size: compact ? 32 : 44, weight: .bold, design: .rounded))
                        .tracking(-1)
                }
                VStack(spacing: 10) {
                    switch phase {
                    case .failed(let message):
                        Text(message).font(.headline)
                        Button("Reintentar", action: retry)
                            .buttonStyle(.borderedProminent)
                            .tint(lime)
                            .foregroundStyle(charcoal)
                    case .waiting:
                        Text("Listo para conectar")
                            .font(.title2.weight(.semibold))
                            .foregroundStyle(lime)
                        Text("Usa un cable USB de datos y pulsa **Conectar** en Luma desde el ordenador.")
                            .font(.body)
                            .foregroundStyle(.white.opacity(0.75))
                    default:
                        ProgressView().tint(lime)
                        Text(phase == .connecting ? "Preparando la pantalla…" : "Iniciando…")
                    }
                }
                .multilineTextAlignment(.center)
                .frame(maxWidth: 360)
                HStack(spacing: 9) {
                    Image(systemName: "cable.connector")
                    Text("USB   ·   " + String(panel.width) + " × " + String(panel.height)
                        + "   ·   " + String(panel.hertz) + " Hz")
                        .font(.footnote.monospacedDigit())
                }
                .foregroundStyle(.white.opacity(0.78))
                .padding(.vertical, 9)
                .padding(.horizontal, 15)
                .background(.white.opacity(0.06), in: Capsule())
            }
            .padding(24)
        }
    }
}
