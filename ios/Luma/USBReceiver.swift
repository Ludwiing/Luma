import Foundation
import Network
import CoreGraphics
import ImageIO

/// Dimensiones en píxeles, ya orientadas según la ventana al iniciar la sesión.
struct Panel: Equatable {
    let width: Int
    let height: Int
    let hertz: Int

    var greeting: Data {
        Data("LUMA/1 \(width) \(height) \(hertz)\n".utf8)
    }
}

/// Una sola cola se encarga de TCP, de la decodificación y del control de flujo.
/// El hilo principal únicamente recibe cambios de estado e imágenes preparadas.
final class USBReceiver {
    enum Event {
        case listening
        case connecting
        case frame(CGImage, acknowledge: () -> Void)
        case failed(String)
    }

    private let queue = DispatchQueue(label: "luma.usb", qos: .userInteractive)
    private let emit: @MainActor (Event) -> Void
    private var panel: Panel
    private var listener: NWListener?
    private var peer: NWConnection?
    private var outstanding = 0
    private var awaitingFirstFrame = false

    init(panel: Panel, emit: @escaping @MainActor (Event) -> Void) {
        self.panel = panel
        self.emit = emit
    }

    func update(_ panel: Panel) {
        queue.async { self.panel = panel }
    }

    func start() {
        queue.async {
            do {
                let tcp = NWProtocolTCP.Options()
                tcp.noDelay = true
                let params = NWParameters(tls: nil, tcp: tcp)
                // iproxy llega a la interfaz de bucle local del dispositivo.
                // Bind explícito a IPv4 local, sin escucha en Wi-Fi ni Bonjour.
                params.requiredLocalEndpoint = .hostPort(host: .ipv4(.loopback), port: 39391)
                let listener = try NWListener(using: params)
                self.listener = listener
                listener.stateUpdateHandler = { [weak self, weak listener] state in
                    guard let self, let listener, self.listener === listener else { return }
                    switch state {
                    case .ready:
                        if self.peer == nil { self.post(.listening) }
                    case .failed, .waiting:
                        self.shutdown()
                        self.post(.failed("No se pudo abrir el puerto USB local."))
                    default:
                        break
                    }
                }
                listener.newConnectionHandler = { [weak self, weak listener] connection in
                    guard let self, let listener, self.listener === listener, self.peer == nil else {
                        connection.cancel()
                        return
                    }
                    self.accept(connection)
                }
                listener.start(queue: self.queue)
            } catch {
                self.post(.failed("No se pudo preparar la conexión USB."))
            }
        }
    }

    func disconnect() {
        queue.async {
            if let peer = self.peer { self.end(peer) }
        }
    }

    func stop() {
        queue.async { self.shutdown() }
    }

    private func post(_ event: Event) {
        DispatchQueue.main.async { [emit] in emit(event) }
    }

    private func shutdown() {
        listener?.cancel()
        listener = nil
        peer?.cancel()
        peer = nil
    }

    private func end(_ connection: NWConnection) {
        guard peer === connection else { return }
        peer = nil
        connection.cancel()
        post(.listening)
    }

    private func accept(_ connection: NWConnection) {
        peer = connection
        outstanding = 0
        awaitingFirstFrame = true
        post(.connecting)
        connection.stateUpdateHandler = { [weak self, weak connection] state in
            guard let self, let connection, self.peer === connection else { return }
            switch state {
            case .ready:
                self.send(self.panel.greeting, to: connection)
                self.readHeader(connection)
            case .failed, .cancelled, .waiting:
                self.end(connection)
            default:
                break
            }
        }
        connection.start(queue: queue)
        queue.asyncAfter(deadline: .now() + 110) { [weak self, weak connection] in
            guard let self, let connection, self.awaitingFirstFrame else { return }
            self.end(connection)
        }
    }

    private func send(_ data: Data, to connection: NWConnection) {
        connection.send(content: data, completion: .contentProcessed { [weak self, weak connection] error in
            if error != nil, let connection { self?.end(connection) }
        })
    }

    private func readHeader(_ connection: NWConnection) {
        // Solicitar mínimo y máximo iguales evita basar el framing en paquetes TCP.
        connection.receive(minimumIncompleteLength: 4, maximumLength: 4) {
            [weak self, weak connection] data, _, final, error in
            guard let self, let connection, self.peer === connection else { return }
            guard !final, error == nil, let data, data.count == 4 else {
                return self.end(connection)
            }
            let length = data.reduce(0) { ($0 << 8) | Int($1) }
            guard (4...16_777_216).contains(length) else { return self.end(connection) }
            self.readImage(length: length, from: connection)
        }
    }

    private func readImage(length: Int, from connection: NWConnection) {
        connection.receive(minimumIncompleteLength: length, maximumLength: length) {
            [weak self, weak connection] data, _, _, error in
            guard let self, let connection, self.peer === connection else { return }
            guard error == nil, let data, data.count == length,
                  let image = autoreleasepool(invoking: { Self.decode(data) }) else {
                return self.end(connection)
            }
            self.awaitingFirstFrame = false
            self.outstanding += 1
            self.post(.frame(image, acknowledge: { [weak self, weak connection] in
                guard let self, let connection else { return }
                self.queue.async {
                    guard self.peer === connection else { return }
                    self.outstanding -= 1
                    self.send(Data([1]), to: connection)
                    if self.outstanding == 1 { self.readHeader(connection) }
                }
            }))
            // Nunca acumulamos más de dos cuadros pendientes de presentar.
            if self.outstanding < 2 { self.readHeader(connection) }
        }
    }

    private static func decode(_ data: Data) -> CGImage? {
        guard data.starts(with: [0xff, 0xd8]),
              let source = CGImageSourceCreateWithData(data as CFData, nil),
              let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = info[kCGImagePropertyPixelWidth] as? Int,
              let height = info[kCGImagePropertyPixelHeight] as? Int,
              (1...8192).contains(width), (1...8192).contains(height),
              width * height <= 16_777_216 else { return nil }
        let options = [kCGImageSourceShouldCacheImmediately: true] as CFDictionary
        guard let image = CGImageSourceCreateImageAtIndex(source, 0, options),
              let srgb = CGColorSpace(name: CGColorSpace.sRGB) else { return nil }
        // El host envía el escritorio SDR en sRGB, también para paneles Display P3.
        return image.copy(colorSpace: srgb) ?? image
    }
}
