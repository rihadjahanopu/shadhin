import Foundation
import InputMethodKit
import BanglaCBridge

/// Per-controller IME session kept strictly in `@MainActor` Swift memory.
@MainActor
final class BanglaSession {
    let bridge = EngineBridge()
    var lastClientAddress: UInt = 0
    var activePreedit: String = ""
    var lastVoiceUtf16Len: Int = 0
}

/// Address-keyed `@MainActor` session pool mitigating `IMKServer` controller reuse leaks.
///
/// Across macOS Caps Lock presses and rapid focus transitions, `IMKServer` may reuse
/// or swap `IMKInputController` instances and pass updated `IMKTextInput` client proxies
/// without issuing timely `sessionFinished:`. Keying by controller memory address and
/// performing per-event `adopt(controller:client:)` checks keeps composition state
/// isolated from stale clients.
@MainActor
final class BanglaSessionPool {
    static let shared = BanglaSessionPool()

    private var sessions: [UInt: BanglaSession] = [:]
    private var currentLayout: BanglaLayout = BANGLA_LAYOUT_PHONETIC
    private var hasUserLayoutOverride = false
    private var lastAppliedSuiteIni: String = ""
    private var lastAppliedLiveSeq: Int = 0
    private var lastConfigSyncTime: CFAbsoluteTime = 0
    private let voiceBridge = VoiceBridge()
    private weak var activeController: BanglaInputController?
    private var voiceTimer: Timer?

    private init() {
        voiceTimer = Timer.scheduledTimer(withTimeInterval: 0.04, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.pumpVoiceEvents()
            }
        }
    }

    func controllerKey(_ controller: IMKInputController) -> UInt {
        UInt(bitPattern: Unmanaged.passUnretained(controller).toOpaque())
    }

    /// Returns the session for `controller`, resetting any leftover composition if the
    /// underlying `IMKTextInput` client proxy identity changed unexpectedly.
    func adopt(controller: BanglaInputController, client: Any?) -> BanglaSession {
        let key = controllerKey(controller)
        let session: BanglaSession
        if let existing = sessions[key] {
            session = existing
        } else {
            let fresh = BanglaSession()
            if hasUserLayoutOverride {
                fresh.bridge.setLayout(currentLayout)
            } else {
                currentLayout = fresh.bridge.layout()
            }
            sessions[key] = fresh
            session = fresh
        }

        let newClientAddr: UInt
        if let obj = client as AnyObject? {
            newClientAddr = UInt(bitPattern: Unmanaged.passUnretained(obj).toOpaque())
        } else {
            newClientAddr = 0
        }

        if newClientAddr != 0 && session.lastClientAddress != 0 && session.lastClientAddress != newClientAddr {
            // Client proxy switched unexpectedly without commit/deactivate: discard stale preedit cleanly.
            _ = session.bridge.reset()
            session.activePreedit = ""
            session.lastVoiceUtf16Len = 0
            CandidatePanel.shared.hide()
        }
        if newClientAddr != 0 {
            session.lastClientAddress = newClientAddr
        }
        activeController = controller
        return session
    }

    func syncVoiceBaseline(controller: BanglaInputController) {
        activeController = controller
        voiceBridge.syncBaseline()
    }

    func toggleVoiceListening() {
        voiceBridge.requestToggle()
    }

    func sendHostCommand(_ cmd: Int32) {
        voiceBridge.sendCommand(cmd)
    }

    private func pumpVoiceEvents() {
        guard let controller = activeController else { return }
        while let ev = voiceBridge.poll() {
            controller.applyVoiceEvent(ev)
        }
    }

    func setLayout(_ layout: BanglaLayout) {
        hasUserLayoutOverride = true
        currentLayout = layout
        for session in sessions.values {
            session.bridge.setLayout(layout)
            session.activePreedit = ""
        }
        CandidatePanel.shared.hide()
        publishToSharedDefaults(mode: activeBanglaMode(), layout: layout)
    }

    func syncLayoutFromBridge(_ bridge: EngineBridge) {
        currentLayout = bridge.layout()
    }

    func activeBanglaMode() -> Bool {
        if let controller = activeController, let s = sessions[controllerKey(controller)] {
            return s.bridge.banglaMode()
        }
        return sessions.values.first?.bridge.banglaMode() ?? false
    }

    func setBanglaMode(_ active: Bool) {
        for session in sessions.values {
            session.bridge.setBanglaMode(active)
            session.activePreedit = ""
        }
        CandidatePanel.shared.hide()
        publishToSharedDefaults(mode: active, layout: currentLayout)
    }

    private func publishToSharedDefaults(mode: Bool, layout: BanglaLayout) {
        let bundleId = Bundle.main.bundleIdentifier ?? "dev.shadhin.inputmethod.Shadhin"
        guard let store = UserDefaults(suiteName: bundleId) else { return }
        let nextSeq = max(lastAppliedLiveSeq, store.integer(forKey: "ShadhinLiveSeq")) + 1
        lastAppliedLiveSeq = nextSeq
        store.set(mode, forKey: "ShadhinLiveMode")
        store.set(Int(layout.rawValue), forKey: "ShadhinLiveLayout")
        store.set(nextSeq, forKey: "ShadhinLiveSeq")
    }

    func activeLayout() -> BanglaLayout {
        currentLayout
    }

    func syncConfigThrottled(session: BanglaSession) {
        if !session.activePreedit.isEmpty {
            syncLiveOverrides(session: session)
            return
        }
        let now = CFAbsoluteTimeGetCurrent()
        if now - lastConfigSyncTime >= 0.25 {
            syncConfig(session: session)
        } else {
            syncLiveOverrides(session: session)
        }
    }

    func syncConfig(session: BanglaSession) {
        lastConfigSyncTime = CFAbsoluteTimeGetCurrent()
        session.bridge.reloadDefaultConfig()
        let bundleId = Bundle.main.bundleIdentifier ?? "dev.shadhin.inputmethod.Shadhin"
        if let defaults = UserDefaults(suiteName: bundleId) {
            if let ini = defaults.string(forKey: "ShadhinConfigINI") ?? defaults.string(forKey: "BanglaIMEConfigINI"),
               !ini.isEmpty,
               ini != lastAppliedSuiteIni
            {
                lastAppliedSuiteIni = ini
                session.bridge.applyConfigIni(ini)
            }
            syncLiveOverrides(session: session, defaults: defaults)
        }
    }

    func syncLiveOverrides(session: BanglaSession, defaults: UserDefaults? = nil) {
        let bundleId = Bundle.main.bundleIdentifier ?? "dev.shadhin.inputmethod.Shadhin"
        guard let store = defaults ?? UserDefaults(suiteName: bundleId) else { return }
        let seq = store.integer(forKey: "ShadhinLiveSeq")
        guard seq > lastAppliedLiveSeq else { return }
        lastAppliedLiveSeq = seq
        if store.object(forKey: "ShadhinLiveMode") != nil {
            let mode = store.bool(forKey: "ShadhinLiveMode")
            session.bridge.setBanglaMode(mode)
            if !mode {
                session.activePreedit = ""
                CandidatePanel.shared.hide()
            }
        }
        if store.object(forKey: "ShadhinLiveLayout") != nil {
            let rawLayout = UInt32(max(0, store.integer(forKey: "ShadhinLiveLayout")))
            let layout = BanglaLayout(rawLayout)
            currentLayout = layout
            session.bridge.setLayout(layout)
            session.activePreedit = ""
        }
    }

    func retire(controller: IMKInputController) {
        let key = controllerKey(controller)
        if let removed = sessions.removeValue(forKey: key) {
            _ = removed.bridge.reset()
            removed.activePreedit = ""
        }
        CandidatePanel.shared.hide()

        if let server = controller.server() {
            let rawServer = Unmanaged.passUnretained(server).toOpaque()
            _ = BanglaPruneIMKControllerByKey(rawServer, key)
        }
    }
}
