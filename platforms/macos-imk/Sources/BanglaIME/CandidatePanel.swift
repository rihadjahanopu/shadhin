import Cocoa

/// Single shared `@MainActor` non-activating floating candidate `NSPanel`.
///
/// Architectural invariant: Never instantiates `IMKCandidates` (which leaks/hangs
/// on modern macOS IME sandboxes and steals focus across Spaces).
@MainActor
final class CandidatePanel {
    static let shared = CandidatePanel()

    private let panel: NSPanel
    private let stackView: NSStackView
    private var rowViews: [NSTextField] = []
    private var onSelectCallback: (@MainActor (Int) -> Void)?

    private init() {
        let initialRect = NSRect(x: 0, y: 0, width: 240, height: 40)
        let panel = NSPanel(
            contentRect: initialRect,
            styleMask: [.nonactivatingPanel, .borderless],
            backing: .buffered,
            defer: false
        )
        panel.level = .floating
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        panel.isFloatingPanel = true
        panel.hidesOnDeactivate = false
        panel.hasShadow = true
        panel.isOpaque = false
        panel.backgroundColor = .clear

        let container = NSVisualEffectView(frame: initialRect)
        container.material = .popover
        container.state = .active
        container.wantsLayer = true
        container.layer?.cornerRadius = 8
        container.layer?.masksToBounds = true
        panel.contentView = container

        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 4
        stack.edgeInsets = NSEdgeInsets(top: 6, left: 8, bottom: 6, right: 8)
        stack.translatesAutoresizingMaskIntoConstraints = false
        container.addSubview(stack)

        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: container.topAnchor),
            stack.bottomAnchor.constraint(equalTo: container.bottomAnchor),
            stack.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: container.trailingAnchor),
        ])

        self.panel = panel
        self.stackView = stack
    }

    func update(
        candidates: [String],
        selected: Int,
        anchorRect: NSRect,
        onSelect: @escaping @MainActor (Int) -> Void
    ) {
        self.onSelectCallback = onSelect
        if candidates.isEmpty {
            hide()
            return
        }

        ensureRowCount(candidates.count)
        for (idx, field) in rowViews.enumerated() {
            if idx < candidates.count {
                field.isHidden = false
                field.stringValue = "\(idx + 1). \(candidates[idx])"
                if idx == selected {
                    field.drawsBackground = true
                    field.backgroundColor = NSColor(calibratedRed: 0.0, green: 0.42, blue: 0.31, alpha: 0.92)
                    field.textColor = .white
                } else {
                    field.drawsBackground = false
                    field.textColor = .labelColor
                }
            } else {
                field.isHidden = true
            }
        }

        panel.contentView?.layoutSubtreeIfNeeded()
        let fitted = stackView.fittingSize
        let width = max(fitted.width, 180)
        let height = max(fitted.height, 28)

        let origin = clampedOrigin(anchor: anchorRect, size: NSSize(width: width, height: height))
        panel.setFrame(NSRect(origin: origin, size: NSSize(width: width, height: height)), display: true)
        panel.orderFrontRegardless()
    }

    func hide() {
        onSelectCallback = nil
        panel.orderOut(nil)
    }

    private func ensureRowCount(_ count: Int) {
        while rowViews.count < count {
            let label = NSTextField(labelWithString: "")
            label.font = NSFont.systemFont(ofSize: 15)
            label.lineBreakMode = .byTruncatingTail
            label.wantsLayer = true
            label.layer?.cornerRadius = 4
            label.translatesAutoresizingMaskIntoConstraints = false
            label.widthAnchor.constraint(greaterThanOrEqualToConstant: 164).isActive = true

            let idx = rowViews.count
            let click = NSClickGestureRecognizer(target: self, action: #selector(handleRowClick(_:)))
            label.tag = idx
            label.addGestureRecognizer(click)

            rowViews.append(label)
            stackView.addArrangedSubview(label)
        }
    }

    @objc private func handleRowClick(_ sender: NSClickGestureRecognizer) {
        guard let label = sender.view as? NSTextField else { return }
        onSelectCallback?(label.tag)
    }

    private func clampedOrigin(anchor: NSRect, size: NSSize) -> NSPoint {
        let screen = NSScreen.screens.first(where: { $0.frame.contains(anchor.origin) }) ?? NSScreen.main
        let bounds = screen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1280, height: 800)

        var x = anchor.origin.x
        if x + size.width > bounds.maxX {
            x = bounds.maxX - size.width - 8
        }
        x = max(bounds.minX + 8, x)

        // Position below cursor line by default; flip above if near bottom edge.
        var y = anchor.origin.y - size.height - 6
        if y < bounds.minY {
            y = anchor.maxY + 6
        }
        if y + size.height > bounds.maxY {
            y = bounds.maxY - size.height - 8
        }
        return NSPoint(x: x, y: y)
    }
}
