import Cocoa
import InputMethodKit
import BanglaCBridge

/// Main `IMKInputController` entry point declared in `Info.plist`
/// (`InputMethodServerControllerClass = BanglaInputController`).
///
/// All AppKit/IMK callbacks bounce safely through `MainActor.assumeIsolated`,
/// keeping every Objective-C object, `IMKTextInput` proxy, and `NSPanel` call
/// strictly on `@MainActor`.
@objc(BanglaInputController)
final class BanglaInputController: IMKInputController {
    override func recognizedEvents(_ sender: Any!) -> Int {
        Int(NSEvent.EventTypeMask.keyDown.rawValue)
    }

    override func activateServer(_ sender: Any!) {
        MainActor.assumeIsolated {
            let session = BanglaSessionPool.shared.adopt(controller: self, client: sender ?? self.client())
            BanglaSessionPool.shared.syncConfig(session: session)
            BanglaSessionPool.shared.syncVoiceBaseline(controller: self)
        }
    }

    override func deactivateServer(_ sender: Any!) {
        MainActor.assumeIsolated {
            self.flushPendingComposition(client: sender ?? self.client())
            BanglaSessionPool.shared.retire(controller: self)
        }
    }

    override func commitComposition(_ sender: Any!) {
        MainActor.assumeIsolated {
            self.flushPendingComposition(client: sender ?? self.client())
        }
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event else { return false }
        return MainActor.assumeIsolated {
            guard let banglaEvent = KeyTranslator.translate(event: event) else {
                if KeyTranslator.isVoiceToggleHotkey(event: event) {
                    BanglaSessionPool.shared.toggleVoiceListening()
                    return true
                }
                return false
            }

            let resolvedClient = sender ?? self.client()
            let session = BanglaSessionPool.shared.adopt(controller: self, client: resolvedClient)
            BanglaSessionPool.shared.syncLiveOverrides(session: session)

            let hostCmd = session.bridge.matchHostCommand(banglaEvent)
            if hostCmd != BANGLA_CMD_NONE.rawValue {
                BanglaSessionPool.shared.sendHostCommand(hostCmd)
                return true
            }
            session.lastVoiceUtf16Len = 0
            guard let result = session.bridge.processKey(banglaEvent) else {
                return false
            }

            guard result.consume else {
                if let textInput = resolvedClient as? IMKTextInput {
                    self.updateCandidatePanel(result, textInput: textInput)
                } else {
                    CandidatePanel.shared.hide()
                }
                return false
            }

            BanglaSessionPool.shared.syncLayoutFromBridge(session.bridge)
            self.applyEngineResult(result, session: session, client: resolvedClient)
            return true
        }
    }

    override func menu() -> NSMenu! {
        MainActor.assumeIsolated {
            let menu = NSMenu(title: "Shadhin")
            let isBangla = BanglaSessionPool.shared.activeBanglaMode()
            let current = BanglaSessionPool.shared.activeLayout()

            let modeToggle = NSMenuItem(
                title: isBangla ? "Bangla Mode Active (F12 -> EN)" : "English Pass-Through (F12 -> বাংলা)",
                action: #selector(toggleBanglaMode(_:)),
                keyEquivalent: ""
            )
            modeToggle.target = self
            modeToggle.state = isBangla ? .on : .off
            menu.addItem(modeToggle)
            menu.addItem(NSMenuItem.separator())

            let phonetic = NSMenuItem(
                title: "Shadhin Phonetic",
                action: #selector(selectPhonetic(_:)),
                keyEquivalent: ""
            )
            phonetic.target = self
            phonetic.state = current == BANGLA_LAYOUT_PHONETIC ? .on : .off

            let probhat = NSMenuItem(
                title: "Shadhin Probhat",
                action: #selector(selectProbhat(_:)),
                keyEquivalent: ""
            )
            probhat.target = self
            probhat.state = current == BANGLA_LAYOUT_PROBHAT ? .on : .off

            let jatiya = NSMenuItem(
                title: "Shadhin Jatiya",
                action: #selector(selectJatiya(_:)),
                keyEquivalent: ""
            )
            jatiya.target = self
            jatiya.state = current == BANGLA_LAYOUT_JATIYA ? .on : .off

            menu.addItem(phonetic)
            menu.addItem(probhat)
            menu.addItem(jatiya)
            return menu
        }
    }

    @objc private func toggleBanglaMode(_ sender: Any?) {
        MainActor.assumeIsolated {
            let next = !BanglaSessionPool.shared.activeBanglaMode()
            BanglaSessionPool.shared.setBanglaMode(next)
        }
    }

    @objc private func selectPhonetic(_ sender: Any?) {
        MainActor.assumeIsolated {
            BanglaSessionPool.shared.setLayout(BANGLA_LAYOUT_PHONETIC)
        }
    }

    @objc private func selectProbhat(_ sender: Any?) {
        MainActor.assumeIsolated {
            BanglaSessionPool.shared.setLayout(BANGLA_LAYOUT_PROBHAT)
        }
    }

    @objc private func selectJatiya(_ sender: Any?) {
        MainActor.assumeIsolated {
            BanglaSessionPool.shared.setLayout(BANGLA_LAYOUT_JATIYA)
        }
    }

    @MainActor
    func applyVoiceEvent(_ ev: VoiceEvent) {
        let resolvedClient = self.client()
        guard let textInput = resolvedClient as? IMKTextInput else { return }
        let session = BanglaSessionPool.shared.adopt(controller: self, client: resolvedClient)
        if ev.op == UInt8(BANGLA_VOICE_PREEDIT.rawValue) {
            let utf16Len = ev.text.utf16.count
            textInput.setMarkedText(
                ev.text,
                selectionRange: NSRange(location: utf16Len, length: 0),
                replacementRange: NSRange(location: NSNotFound, length: 0)
            )
        } else if ev.op == UInt8(BANGLA_VOICE_CLEAR_PREEDIT.rawValue) {
            textInput.setMarkedText(
                "",
                selectionRange: NSRange(location: 0, length: 0),
                replacementRange: NSRange(location: NSNotFound, length: 0)
            )
        } else if ev.op == UInt8(BANGLA_VOICE_COMMIT.rawValue) {
            textInput.setMarkedText(
                "",
                selectionRange: NSRange(location: 0, length: 0),
                replacementRange: NSRange(location: NSNotFound, length: 0)
            )
            if !ev.text.isEmpty {
                textInput.insertText(ev.text, replacementRange: NSRange(location: NSNotFound, length: 0))
                session.lastVoiceUtf16Len = ev.text.utf16.count
            }
        } else if ev.op == UInt8(BANGLA_VOICE_UNDO_LAST.rawValue) {
            let n = session.lastVoiceUtf16Len
            session.lastVoiceUtf16Len = 0
            if n > 0 {
                let sel = textInput.selectedRange()
                if sel.location != NSNotFound && sel.location >= n {
                    let undoRange = NSRange(location: sel.location - n, length: n)
                    textInput.insertText("", replacementRange: undoRange)
                }
            }
        }
    }

    @MainActor
    private func flushPendingComposition(client rawClient: Any?) {
        let session = BanglaSessionPool.shared.adopt(controller: self, client: rawClient)
        if let result = session.bridge.commitPreedit(), !result.commit.isEmpty {
            applyEngineResult(result, session: session, client: rawClient)
        } else {
            _ = session.bridge.reset()
            session.activePreedit = ""
            if let textInput = rawClient as? IMKTextInput {
                textInput.setMarkedText(
                    "",
                    selectionRange: NSRange(location: 0, length: 0),
                    replacementRange: NSRange(location: NSNotFound, length: 0)
                )
            }
            CandidatePanel.shared.hide()
        }
    }

    @MainActor
    private func applyEngineResult(_ result: EngineResult, session: BanglaSession, client rawClient: Any?) {
        guard let textInput = rawClient as? IMKTextInput else {
            CandidatePanel.shared.hide()
            return
        }

        let hadMarkedText = !session.activePreedit.isEmpty
        if !result.commit.isEmpty {
            if hadMarkedText {
                // Clear marked range before committing so Chromium/Electron/AppKit never retain
                // orphaned preedit attributes around newly committed text.
                textInput.setMarkedText(
                    "",
                    selectionRange: NSRange(location: 0, length: 0),
                    replacementRange: NSRange(location: NSNotFound, length: 0)
                )
            }
            textInput.insertText(
                result.commit,
                replacementRange: NSRange(location: NSNotFound, length: 0)
            )
        }

        session.activePreedit = result.preedit
        if !result.preedit.isEmpty {
            let utf16Len = result.preedit.prefix(max(0, result.cursorChars)).utf16.count
            let selRange = NSRange(location: utf16Len, length: 0)
            textInput.setMarkedText(
                result.preedit,
                selectionRange: selRange,
                replacementRange: NSRange(location: NSNotFound, length: 0)
            )
        } else if hadMarkedText && result.commit.isEmpty {
            textInput.setMarkedText(
                "",
                selectionRange: NSRange(location: 0, length: 0),
                replacementRange: NSRange(location: NSNotFound, length: 0)
            )
        }

        if let textInput = rawClient as? IMKTextInput {
            self.updateCandidatePanel(result, textInput: textInput)
        } else {
            CandidatePanel.shared.hide()
        }
    }

    @MainActor
    private func updateCandidatePanel(_ result: EngineResult, textInput: IMKTextInput) {
        if result.candidates.isEmpty {
            CandidatePanel.shared.hide()
            return
        }
        var lineRect = NSRect(x: 120, y: 400, width: 10, height: 22)
        _ = textInput.attributes(forCharacterIndex: 0, lineHeightRectangle: &lineRect)
        CandidatePanel.shared.update(
            candidates: result.candidates,
            selected: result.selectedCandidate,
            anchorRect: lineRect
        ) { [weak self] clickedIdx in
            guard let self else { return }
            let clientObj = self.client()
            let s = BanglaSessionPool.shared.adopt(controller: self, client: clientObj)
            if let pick = s.bridge.selectCandidate(at: clickedIdx) {
                self.applyEngineResult(pick, session: s, client: clientObj)
            }
        }
    }
}
