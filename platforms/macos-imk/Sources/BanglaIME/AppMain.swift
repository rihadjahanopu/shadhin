import Carbon
import Cocoa
import InputMethodKit

/// `@MainActor` entry point registering the `IMKServer` Mach connection declared in `Info.plist`
/// and self-registering with Carbon Text Input Sources for zero-setup activation.
@main
@MainActor
final class BanglaAppMain: NSObject, NSApplicationDelegate {
    private static var imkServer: IMKServer?
    private static var wakeObserver: NSObjectProtocol?
    private static var sourcesObserver: NSObjectProtocol?

    static func main() {
        let bundle = Bundle.main
        let bundleId = bundle.bundleIdentifier ?? "dev.shadhin.inputmethod.Shadhin"

        if CommandLine.arguments.contains("--register-only")
            || CommandLine.arguments.contains("--register")
        {
            registerEnableAndSelectAsync(
                bundleURL: bundle.bundleURL,
                bundleId: bundleId,
                selectNow: true,
                remainingAttempts: 8,
                exitWhenDone: true
            )
            RunLoop.main.run()
            return
        }

        let app = NSApplication.shared
        let connectionName = (bundle.object(forInfoDictionaryKey: "InputMethodConnectionName") as? String)
            ?? "\(bundleId)_Connection"

        // Ensure `BanglaInputController` Objective-C class metadata stays linked cleanly.
        _ = BanglaInputController.self

        imkServer = IMKServer(name: connectionName, bundleIdentifier: bundleId)

        let delegate = BanglaAppMain()
        app.delegate = delegate

        // Non-blocking main-queue registration (replaces blocking usleep) + Tier 2 wake/source reconciliation.
        registerEnableAndSelectAsync(
            bundleURL: bundle.bundleURL,
            bundleId: bundleId,
            selectNow: false,
            remainingAttempts: 3,
            exitWhenDone: false
        )
        wakeObserver = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didWakeNotification,
            object: nil,
            queue: .main
        ) { _ in
            Task { @MainActor in
                registerEnableAndSelectAsync(
                    bundleURL: bundle.bundleURL,
                    bundleId: bundleId,
                    selectNow: false,
                    remainingAttempts: 2,
                    exitWhenDone: false
                )
            }
        }
        sourcesObserver = DistributedNotificationCenter.default().addObserver(
            forName: Notification.Name(kTISNotifyEnabledKeyboardInputSourcesChanged as String),
            object: nil,
            queue: .main
        ) { _ in
            Task { @MainActor in
                registerEnableAndSelectAsync(
                    bundleURL: bundle.bundleURL,
                    bundleId: bundleId,
                    selectNow: false,
                    remainingAttempts: 1,
                    exitWhenDone: false
                )
            }
        }
        app.run()
    }

    /// Registers `Shadhin.app` with `HIToolbox` (`TISRegisterInputSource`) asynchronously on the
    /// main queue with bounded backoff so launch never blocks on `usleep`.
    private static func registerEnableAndSelectAsync(
        bundleURL: URL,
        bundleId: String,
        selectNow: Bool,
        remainingAttempts: Int,
        exitWhenDone: Bool
    ) {
        let regStatus = TISRegisterInputSource(bundleURL as CFURL)
        let filter = [kTISPropertyBundleID as String: bundleId] as CFDictionary

        if let list = TISCreateInputSourceList(filter, true)?.takeRetainedValue(),
           CFArrayGetCount(list) > 0
        {
            let count = CFArrayGetCount(list)
            for idx in 0..<count {
                guard let ptr = CFArrayGetValueAtIndex(list, idx) else { continue }
                let src = unsafeBitCast(ptr, to: TISInputSource.self)
                if boolProperty(src, key: kTISPropertyInputSourceIsEnableCapable, default: true) {
                    _ = TISEnableInputSource(src)
                }
                if selectNow && boolProperty(src, key: kTISPropertyInputSourceIsSelectCapable, default: true) {
                    let selStatus = TISSelectInputSource(src)
                    if selStatus != noErr {
                        NSLog("Shadhin IMK: TISSelectInputSource returned OSStatus %d", selStatus)
                    }
                }
            }
            if exitWhenDone { exit(0) }
            return
        }

        if regStatus != noErr {
            NSLog("Shadhin IMK: TISRegisterInputSource returned OSStatus %d", regStatus)
        }
        if remainingAttempts > 1 {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) {
                registerEnableAndSelectAsync(
                    bundleURL: bundleURL,
                    bundleId: bundleId,
                    selectNow: selectNow,
                    remainingAttempts: remainingAttempts - 1,
                    exitWhenDone: exitWhenDone
                )
            }
        } else if exitWhenDone {
            exit(1)
        }
    }

    private static func boolProperty(
        _ source: TISInputSource,
        key: CFString,
        default fallback: Bool
    ) -> Bool {
        guard let raw = TISGetInputSourceProperty(source, key) else {
            return fallback
        }
        return CFBooleanGetValue(unsafeBitCast(raw, to: CFBoolean.self))
    }
}
