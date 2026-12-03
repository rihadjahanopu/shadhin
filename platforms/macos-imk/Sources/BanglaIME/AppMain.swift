import Cocoa
import InputMethodKit

/// `@MainActor` entry point registering the `IMKServer` Mach connection declared in `Info.plist`.
@main
@MainActor
final class BanglaAppMain: NSObject, NSApplicationDelegate {
    private static var imkServer: IMKServer?

    static func main() {
        let app = NSApplication.shared
        let bundle = Bundle.main
        let bundleId = bundle.bundleIdentifier ?? "dev.bangla.inputmethod.Bangla"
        let connectionName = (bundle.object(forInfoDictionaryKey: "InputMethodConnectionName") as? String)
            ?? "\(bundleId)_Connection"

        // Ensure `BanglaInputController` Objective-C class metadata stays linked cleanly.
        _ = BanglaInputController.self

        imkServer = IMKServer(name: connectionName, bundleIdentifier: bundleId)

        let delegate = BanglaAppMain()
        app.delegate = delegate
        app.run()
    }
}
