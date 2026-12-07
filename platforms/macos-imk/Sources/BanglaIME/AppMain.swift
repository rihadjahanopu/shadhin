import Carbon
import Cocoa
import InputMethodKit

/// `@MainActor` entry point registering the `IMKServer` Mach connection declared in `Info.plist`
/// and self-registering with Carbon Text Input Sources for zero-setup activation.
@main
@MainActor
final class BanglaAppMain: NSObject, NSApplicationDelegate {
    private static var imkServer: IMKServer?

    static func main() {
        let bundle = Bundle.main
        let bundleId = bundle.bundleIdentifier ?? "dev.shadhin.inputmethod.Shadhin"

        if CommandLine.arguments.contains("--register-only")
            || CommandLine.arguments.contains("--register")
        {
            registerEnableAndSelect(
                bundleURL: bundle.bundleURL,
                bundleId: bundleId,
                selectNow: true
            )
            return
        }

        registerEnableAndSelect(
            bundleURL: bundle.bundleURL,
            bundleId: bundleId,
            selectNow: false
        )

        let app = NSApplication.shared
        let connectionName = (bundle.object(forInfoDictionaryKey: "InputMethodConnectionName") as? String)
            ?? "\(bundleId)_Connection"

        // Ensure `BanglaInputController` Objective-C class metadata stays linked cleanly.
        _ = BanglaInputController.self

        imkServer = IMKServer(name: connectionName, bundleIdentifier: bundleId)

        let delegate = BanglaAppMain()
        app.delegate = delegate
        app.run()
    }

    /// Registers `BanglaIME.app` with `HIToolbox` (`TISRegisterInputSource`), enables it for the
    /// current user session, and optionally selects it as the active input source.
    private static func registerEnableAndSelect(
        bundleURL: URL,
        bundleId: String,
        selectNow: Bool
    ) {
        _ = TISRegisterInputSource(bundleURL as CFURL)
        let filter = [kTISPropertyBundleID as String: bundleId] as CFDictionary
        guard let rawList = TISCreateInputSourceList(filter, true)?.takeRetainedValue() else {
            return
        }
        let count = CFArrayGetCount(rawList)
        for idx in 0..<count {
            guard let ptr = CFArrayGetValueAtIndex(rawList, idx) else { continue }
            let src = unsafeBitCast(ptr, to: TISInputSource.self)
            _ = TISEnableInputSource(src)
            if selectNow {
                _ = TISSelectInputSource(src)
            }
        }
    }
}
