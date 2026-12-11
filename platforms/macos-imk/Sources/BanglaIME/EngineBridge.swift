import Foundation
import BanglaCBridge

/// Snapshot of one synchronous `bangla-ffi` engine call.
struct EngineResult {
    let consume: Bool
    let preedit: String
    let commit: String
    let candidates: [String]
    let selectedCandidate: Int
    let cursorChars: Int
}

/// Strictly `@MainActor` RAII wrapper owning a `BanglaEngine*` FFI handle.
///
/// Invariant: Never accepts or stores `IMKInputController`, `IMKTextInput`,
/// `NSEvent`, or `NSPanel` pointers inside Rust.
@MainActor
final class EngineBridge {
    private var handle: OpaquePointer?

    init() {
        if let fstPath = Bundle.main.path(forResource: "bn_seed", ofType: "fst") {
            self.handle = fstPath.withCString { cPath in
                bangla_engine_new_with_dict_path(cPath)
            }
        }
        if self.handle == nil {
            self.handle = bangla_engine_new()
        }
        if let engine = self.handle {
            _ = bangla_engine_sync_startup_mode(engine)
        }
    }

    deinit {
        if let engine = handle {
            bangla_engine_free(engine)
        }
    }

    func setLayout(_ layout: BanglaLayout) {
        guard let engine = handle else { return }
        _ = bangla_engine_set_layout(engine, UInt8(layout.rawValue))
    }

    func layout() -> BanglaLayout {
        guard let engine = handle else { return BANGLA_LAYOUT_PHONETIC }
        let raw = bangla_engine_get_layout(engine)
        return raw >= 0 ? BanglaLayout(UInt32(raw)) : BANGLA_LAYOUT_PHONETIC
    }

    func banglaMode() -> Bool {
        guard let engine = handle else { return false }
        return bangla_engine_get_bangla_mode(engine) == 1
    }

    func setBanglaMode(_ active: Bool) {
        guard let engine = handle else { return }
        _ = bangla_engine_set_bangla_mode(engine, active ? 1 : 0)
    }

    func reloadDefaultConfig() {
        guard let engine = handle else { return }
        _ = bangla_engine_reload_default_config(engine)
    }

    func applyConfigIni(_ ini: String) {
        guard let engine = handle else { return }
        let bytes = Array(ini.utf8)
        bytes.withUnsafeBufferPointer { buf in
            if let base = buf.baseAddress {
                _ = bangla_engine_apply_config_ini_utf8(engine, base, buf.count)
            }
        }
    }

    func processKey(_ event: BanglaKeyEvent) -> EngineResult? {
        guard let engine = handle else { return nil }
        let out = bangla_engine_process_key(engine, event)
        return materialize(out, engine: engine)
    }

    func commitPreedit() -> EngineResult? {
        guard let engine = handle else { return nil }
        let out = bangla_engine_commit_preedit(engine)
        return materialize(out, engine: engine)
    }

    func reset() -> EngineResult? {
        guard let engine = handle else { return nil }
        let out = bangla_engine_reset(engine)
        return materialize(out, engine: engine)
    }

    func matchHostCommand(_ event: BanglaKeyEvent) -> Int32 {
        guard let engine = handle else { return Int32(BANGLA_CMD_NONE.rawValue) }
        return bangla_engine_match_host_command(engine, event)
    }

    func selectCandidate(at index: Int) -> EngineResult? {
        guard let engine = handle, index >= 0 else { return nil }
        let out = bangla_engine_select_candidate(engine, index)
        return materialize(out, engine: engine)
    }

    private func materialize(_ out: BanglaOutput, engine: OpaquePointer) -> EngineResult? {
        guard out.status == BANGLA_OK.rawValue else {
            return nil
        }

        let preedit = decodeUTF8(ptr: out.preedit_utf8, len: out.preedit_len)
        let commit = decodeUTF8(ptr: out.commit_utf8, len: out.commit_len)

        var cands: [String] = []
        cands.reserveCapacity(out.candidate_count)
        for i in 0..<out.candidate_count {
            var cLen: Int = 0
            if let cPtr = bangla_engine_get_candidate(engine, i, &cLen), cLen > 0 {
                cands.append(decodeUTF8(ptr: cPtr, len: cLen))
            }
        }

        return EngineResult(
            consume: out.consume != 0,
            preedit: preedit,
            commit: commit,
            candidates: cands,
            selectedCandidate: out.selected_candidate,
            cursorChars: out.cursor_chars
        )
    }

    private func decodeUTF8(ptr: UnsafePointer<UInt8>?, len: Int) -> String {
        guard let ptr, len > 0 else { return "" }
        let buf = UnsafeBufferPointer(start: ptr, count: len)
        return String(decoding: buf, as: UTF8.self)
    }
}

/// Snapshot of one Voice IPC event polled from `BanglaVoiceClient*`.
struct VoiceEvent {
    let op: UInt8
    let utteranceId: UInt64
    let confidenceBps: UInt16
    let text: String
}

/// Strictly `@MainActor` RAII wrapper owning a `BanglaVoiceClient*` FFI handle.
@MainActor
final class VoiceBridge {
    private var handle: OpaquePointer?

    init() {
        self.handle = bangla_voice_client_new()
    }

    deinit {
        if let client = handle {
            bangla_voice_client_free(client)
        }
    }

    func syncBaseline() {
        guard let client = handle else { return }
        _ = bangla_voice_client_sync_baseline(client)
    }

    func requestToggle() {
        guard let client = handle else { return }
        _ = bangla_voice_client_request_toggle(client)
    }

    func sendCommand(_ cmd: Int32) {
        guard let client = handle, cmd > 0 else { return }
        _ = bangla_voice_client_send_command(client, UInt8(cmd))
    }

    func poll() -> VoiceEvent? {
        guard let client = handle else { return nil }
        var raw = BanglaVoiceEvent()
        let rc = bangla_voice_client_poll(client, &raw)
        guard rc == 1, raw.status == BANGLA_OK.rawValue else {
            return nil
        }
        let txt: String
        if let ptr = raw.text_utf8, raw.text_len > 0 {
            let buf = UnsafeBufferPointer(start: ptr, count: raw.text_len)
            txt = String(decoding: buf, as: UTF8.self)
        } else {
            txt = ""
        }
        return VoiceEvent(
            op: raw.op,
            utteranceId: raw.utterance_id,
            confidenceBps: raw.confidence_bps,
            text: txt
        )
    }
}
