import Carbon
import Cocoa
import InputMethodKit
import BanglaCBridge

/// Main `IMKInputController` entry point declared in `Info.plist`
/// (`InputMethodServerControllerClass = BanglaInputController`).
///
/// The whole controller is isolated to `@MainActor`, keeping Objective-C objects,
/// `IMKTextInput` proxies, and `NSPanel` calls on the UI actor.
@objc(BanglaInputController)
@MainActor
final class BanglaInputController: IMKInputController {
    override func recognizedEvents(_ sender: Any!) -> Int {
        Int(NSEvent.EventTypeMask.keyDown.rawValue)
    }

    override func activateServer(_ sender: Any!) {
        let session = BanglaSessionPool.shared.adopt(controller: self, client: resolvedClient(sender))
        BanglaSessionPool.shared.syncConfig(session: session)
        BanglaSessionPool.shared.syncVoiceBaseline(controller: self)
    }

    override func deactivateServer(_ sender: Any!) {
        self.flushPendingComposition(client: resolvedClient(sender))
        BanglaSessionPool.shared.retire(controller: self)
    }

    override func commitComposition(_ sender: Any!) {
        self.flushPendingComposition(client: resolvedClient(sender))
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event else { return false }
        // Never intercept keystrokes while macOS Secure Event Input (passwords / sudo) is active.
        if IsSecureEventInputEnabled() {
            return false
        }
        guard let banglaEvent = KeyTranslator.translate(event: event) else {
            if KeyTranslator.isVoiceToggleHotkey(event: event) {
                BanglaSessionPool.shared.toggleVoiceListening()
                return true
            }
            return false
        }

        let resolvedClient = resolvedClient(sender)
        let session = BanglaSessionPool.shared.adopt(controller: self, client: resolvedClient)
        BanglaSessionPool.shared.syncConfigThrottled(session: session)

        let hostCmd = session.bridge.matchHostCommand(banglaEvent)
        if hostCmd != Int32(BANGLA_CMD_NONE.rawValue) {
            BanglaSessionPool.shared.sendHostCommand(hostCmd)
            return true
        }
        session.lastVoiceText = ""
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

    override func menu() -> NSMenu! {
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

        let sylheti = NSMenuItem(
            title: "Shadhin Sylheti Phonetic",
            action: #selector(selectSylhetiPhonetic(_:)),
            keyEquivalent: ""
        )
        sylheti.target = self
        sylheti.state = current == BANGLA_LAYOUT_SYLHETI_PHONETIC ? .on : .off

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
        menu.addItem(sylheti)
        menu.addItem(probhat)
        menu.addItem(jatiya)
        return menu
    }

    private func resolvedClient(_ sender: Any!) -> Any? {
        if let sender = sender as Any? {
            return sender
        }
        return self.client()
    }

    @objc private func toggleBanglaMode(_ sender: Any?) {
        let next = !BanglaSessionPool.shared.activeBanglaMode()
        BanglaSessionPool.shared.setBanglaMode(next)
    }

    @objc private func selectPhonetic(_ sender: Any?) {
        BanglaSessionPool.shared.setLayout(BANGLA_LAYOUT_PHONETIC)
    }

    @objc private func selectSylhetiPhonetic(_ sender: Any?) {
        BanglaSessionPool.shared.setLayout(BANGLA_LAYOUT_SYLHETI_PHONETIC)
    }

    @objc private func selectProbhat(_ sender: Any?) {
        BanglaSessionPool.shared.setLayout(BANGLA_LAYOUT_PROBHAT)
    }

    @objc private func selectJatiya(_ sender: Any?) {
        BanglaSessionPool.shared.setLayout(BANGLA_LAYOUT_JATIYA)
    }

    func applyVoiceEvent(_ ev: VoiceEvent) {
        let resolvedClient: Any? = self.client()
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
                session.lastVoiceText = ev.text
            }
        } else if ev.op == UInt8(BANGLA_VOICE_UNDO_LAST.rawValue) {
            let n = session.lastVoiceText.utf16.count
            session.lastVoiceText = ""
            self.deleteVoiceSuffix(utf16Count: n, textInput: textInput)
        } else if ev.op == UInt8(BANGLA_VOICE_DELETE_PREV_WORD.rawValue) {
            textInput.setMarkedText(
                "",
                selectionRange: NSRange(location: 0, length: 0),
                replacementRange: NSRange(location: NSNotFound, length: 0)
            )
            let text = session.lastVoiceText
            if !text.isEmpty {
                var endIdx = text.endIndex
                while endIdx > text.startIndex {
                    let prev = text.index(before: endIdx)
                    if text[prev] == " " {
                        endIdx = prev
                    } else {
                        break
                    }
                }
                let cutIdx = text[..<endIdx]
                    .lastIndex(where: { $0 == " " || $0 == "\t" || $0.isNewline })
                    .map { text.index(after: $0) } ?? text.startIndex
                let delUtf16 = text[cutIdx...].utf16.count
                session.lastVoiceText = String(text[..<cutIdx])
                self.deleteVoiceSuffix(utf16Count: delUtf16, textInput: textInput)
            }
        } else if ev.op == UInt8(BANGLA_VOICE_DELETE_LINE.rawValue) {
            textInput.setMarkedText(
                "",
                selectionRange: NSRange(location: 0, length: 0),
                replacementRange: NSRange(location: NSNotFound, length: 0)
            )
            let text = session.lastVoiceText
            if !text.isEmpty {
                let cutIdx = text
                    .lastIndex(where: { $0.isNewline })
                    .map { text.index(after: $0) } ?? text.startIndex
                let delUtf16 = text[cutIdx...].utf16.count
                session.lastVoiceText = String(text[..<cutIdx])
                self.deleteVoiceSuffix(utf16Count: delUtf16, textInput: textInput)
            }
        }
    }

    private func deleteVoiceSuffix(utf16Count: Int, textInput: IMKTextInput) {
        guard utf16Count > 0 else { return }
        let sel = textInput.selectedRange()
        if sel.location != NSNotFound && sel.location >= utf16Count {
            let undoRange = NSRange(location: sel.location - utf16Count, length: utf16Count)
            textInput.insertText("", replacementRange: undoRange)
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
