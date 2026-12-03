// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "BanglaIME",
    platforms: [
        .macOS(.v13),
    ],
    products: [
        .executable(name: "BanglaIME", targets: ["BanglaIME"]),
    ],
    targets: [
        .target(
            name: "BanglaCBridge",
            path: "Sources/BanglaCBridge",
            publicHeadersPath: "include",
            cSettings: [
                .unsafeFlags(["-fno-objc-arc"]),
            ]
        ),
        .executableTarget(
            name: "BanglaIME",
            dependencies: ["BanglaCBridge"],
            path: "Sources/BanglaIME",
            swiftSettings: [
                .enableExperimentalFeature("StrictConcurrency"),
            ],
            linkerSettings: [
                .linkedFramework("Cocoa"),
                .linkedFramework("InputMethodKit"),
                .unsafeFlags(["-L../../target/universal-apple-darwin", "-lbangla_ffi"]),
            ]
        ),
    ]
)
