// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "Shadhin",
    platforms: [
        .macOS(.v13),
    ],
    products: [
        .executable(name: "Shadhin", targets: ["BanglaIME"]),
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
        .testTarget(
            name: "BanglaIMETests",
            dependencies: ["BanglaIME", "BanglaCBridge"],
            path: "Tests/BanglaIMETests"
        ),
    ]
)
