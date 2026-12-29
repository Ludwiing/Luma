// swift-tools-version: 5.7
import PackageDescription
import AppleProductTypes

let package = Package(
    name: "Luma",
    platforms: [.iOS("16.0")],
    products: [
        .iOSApplication(
            name: "Luma",
            targets: ["AppModule"],
            bundleIdentifier: "dev.luma.visor.ipad",
            displayVersion: "0.1.0",
            bundleVersion: "1",
            appIcon: .asset("AppIcon"),
            accentColor: .presetColor(.green),
            supportedDeviceFamilies: [.pad],
            supportedInterfaceOrientations: [
                .portrait, .landscapeRight, .landscapeLeft,
                .portraitUpsideDown(.when(deviceFamilies: [.pad]))
            ],
            capabilities: [.incomingNetworkConnections()]
        )
    ],
    targets: [
        .executableTarget(name: "AppModule", path: ".")
    ],
    swiftLanguageVersions: [.v5]
)
