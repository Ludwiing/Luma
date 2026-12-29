import SwiftUI
import UIKit
import QuartzCore

/// La capa conserva el último cuadro al girar la ventana. Los píxeles se
/// presentan al ritmo de CADisplayLink sin reconstruir SwiftUI en cada cuadro.
struct VideoSurface: UIViewRepresentable {
    let session: Session

    func makeUIView(context: Context) -> UIView {
        let view = UIView()
        view.backgroundColor = .black
        view.contentMode = .scaleAspectFit
        view.layer.contentsGravity = .resizeAspect
        view.layer.magnificationFilter = .linear
        view.layer.minificationFilter = .linear
        session.surface = view
        return view
    }

    func updateUIView(_ view: UIView, context: Context) {}
}

@MainActor
final class Session: NSObject, ObservableObject {
    enum Phase: Equatable {
        case starting, waiting, connecting, playing
        case failed(String)
    }

    @Published private(set) var phase = Phase.starting
    @Published private(set) var information = ""
    weak var surface: UIView?
    private var server: USBReceiver?
    private var generation = UUID()
    private var link: CADisplayLink?
    private var frames = [(image: CGImage, ack: () -> Void)]()
    private var frameCount = 0
    private var lastSample = 0.0
    private var hertz = 60

    func open(panel: Panel) {
        hertz = panel.hertz
        if let server {
            server.update(panel)
            return
        }
        let id = UUID()
        generation = id
        let receiver = USBReceiver(panel: panel) { [weak self] event in
            guard let self, self.generation == id else { return }
            self.handle(event)
        }
        server = receiver
        receiver.start()
    }

    func disconnect() { server?.disconnect() }

    func stop() {
        generation = UUID()
        server?.stop()
        server = nil
        reset(.starting)
    }

    private func reset(_ state: Phase) {
        link?.invalidate()
        link = nil
        frames.removeAll()
        frameCount = 0
        surface?.layer.contents = nil
        information = ""
        phase = state
        UIApplication.shared.isIdleTimerDisabled = state == .connecting
    }

    private func handle(_ event: USBReceiver.Event) {
        switch event {
        case .listening:
            reset(.waiting)
        case .connecting:
            reset(.connecting)
        case .failed(let message):
            reset(.failed(message))
        case .frame(let image, let ack):
            frames.append((image, ack))
            guard link == nil else { return }
            UIApplication.shared.isIdleTimerDisabled = true
            phase = .playing
            information = "\(image.width) × \(image.height)"
            let displayLink = CADisplayLink(target: self, selector: #selector(present(_:)))
            let ceiling = Float(hertz)
            displayLink.preferredFrameRateRange = CAFrameRateRange(
                minimum: min(30, ceiling), maximum: ceiling, preferred: ceiling
            )
            displayLink.add(to: .main, forMode: .common)
            link = displayLink
            lastSample = CACurrentMediaTime()
        }
    }

    @objc private func present(_ displayLink: CADisplayLink) {
        guard !frames.isEmpty else { return }
        let frame = frames.removeFirst()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        surface?.layer.contents = frame.image
        CATransaction.commit()
        frame.ack()
        frameCount += 1
        let elapsed = displayLink.timestamp - lastSample
        if elapsed >= 1 {
            let fps = Int((Double(frameCount) / elapsed).rounded())
            information = "\(frame.image.width) × \(frame.image.height)   ·   \(fps) FPS"
            lastSample = displayLink.timestamp
            frameCount = 0
        }
    }
}
