import XCTest

private typealias Roles = [String: [String]]

private struct Occurrence: Decodable {
    let role: String
    let label: String
    let index: Int

    func matches(_ node: Node) -> Bool {
        node.role == role && node.label == label
    }
}

// Some list buttons expose a generic label and the actual row name as a
// separate attribute. Compare the task's exact name here on the device.
private struct NamedControl: Decodable {
    let role: String
    let label: String
    let name: String

    @MainActor
    func matches(_ item: any XCUIElementSnapshot) -> Bool {
        guard item.label == label else { return false }
        let names = [item.title, item.identifier, item.value as? String ?? ""]
        return names.contains(name) || item.children.contains {
            $0.elementType == .staticText && $0.label == name
        }
    }
}

private struct Scope: Decodable {
    let allow: Roles
    let observe: Roles
    let occurrence: Occurrence?
    let named: NamedControl?

    func includes(_ node: Node, in roles: Roles) -> Bool {
        guard let labels = roles[node.role] else { return false }
        return labels.contains(node.label) || labels.contains("*")
    }
}

private struct Node: Equatable, Encodable {
    let role: String
    let label: String
    var states: [String] = []
}

private struct Command: Decodable {
    enum Operation: String, Decodable { case observe, tap, fill, screenshot, close }
    let op: Operation
    let target: Int?
    let input: String?
}

private enum Failure: String, Error {
    case foreground, alert, stale, blocked, field, tooMany, snapshot, unavailable, moved, editing
}

private struct Response: Encodable {
    var error: String?
    var nodes: [Node] = []
    var points: [[Int]?]?
}

// Identifiers stay in the runner. References expire on each read.
private struct Control: Equatable {
    let node: Node
    let sourceLabel: String
    let type: XCUIElement.ElementType
    let identifier: String
    let frame: CGRect

    // The direct element query can round fractional points differently
    // from the tree snapshot. Two consecutive tree reads must still agree.
    func sameBounds(_ bounds: CGRect) -> Bool {
        abs(frame.minX - bounds.minX) < 0.5 && abs(frame.minY - bounds.minY) < 0.5 &&
        abs(frame.maxX - bounds.maxX) < 0.5 && abs(frame.maxY - bounds.maxY) < 0.5
    }
}

@MainActor
private struct Explorer {
    let app: XCUIApplication
    let scope: Scope
    private let system = XCUIApplication(bundleIdentifier: "com.apple.springboard")
    private var controls: [Control] = []

    init(app: XCUIApplication, scope: Scope) {
        self.app = app
        self.scope = scope
    }

    private func foreground() throws {
        guard app.state == .runningForeground else { throw Failure.foreground }
        guard !system.alerts.firstMatch.exists else { throw Failure.alert }
    }

    private func role(_ type: XCUIElement.ElementType, tabs: Bool, navigation: Bool) -> String? {
        switch type {
        case .button: tabs ? "tab" : "button"
        case .tab: "tab"
        case .popUpButton, .menuButton, .toolbarButton: "button"
        case .menuItem: "menuitem"
        case .link: "link"
        case .checkBox: "checkbox"
        case .radioButton: "radio"
        case .switch, .toggle: "switch"
        case .cell: "option"
        case .textField: "textbox"
        case .searchField: "searchbox"
        case .staticText: navigation ? "heading" : "text"
        case .navigationBar: "heading"
        case .dialog: "dialog"
        default: nil
        }
    }

    private func snapshot(forCapture: Bool = false) throws -> [Control] {
        try foreground()
        let root = try app.snapshot()
        var result: [Control] = []
        func visit(_ item: any XCUIElementSnapshot, tabs: Bool, navigation: Bool) throws {
            let type = item.elementType
            if type == .alert { throw Failure.alert }
            let field = [.secureTextField, .searchField, .textField, .textView].contains(type)
            if forCapture, field || type == .keyboard,
               !item.frame.isEmpty, item.frame.intersects(root.frame) {
                throw Failure.editing
            }
            if [.secureTextField, .keyboard, .statusBar].contains(type) { return }
            if let role = role(type, tabs: tabs, navigation: navigation),
               scope.allow[role] != nil || scope.observe[role] != nil,
               !item.frame.isEmpty, item.frame.intersects(root.frame) {
                var label = item.label
                if let named = scope.named, named.role == role,
                   label == named.label || label == named.name {
                    label = named.matches(item) ? named.name : ""
                }
                var node = Node(role: role, label: label)
                if !label.isEmpty, label.utf8.count <= 240,
                   !label.contains("@"), !label.contains("://"),
                   label.rangeOfCharacter(from: .controlCharacters) == nil,
                   scope.includes(node, in: scope.allow) || scope.includes(node, in: scope.observe) {
                    if item.isSelected { node.states.append("selected") }
                    if !item.isEnabled { node.states.append("disabled") }
                    if ["switch", "checkbox"].contains(role), item.value as? String == "1" {
                        node.states.append("checked")
                    }
                    result.append(Control(node: node, sourceLabel: item.label, type: type,
                                          identifier: item.identifier, frame: item.frame))
                    guard result.count <= 128 else { throw Failure.tooMany }
                }
            }
            // A field's static text children can contain the current edit.
            if field { return }
            for child in item.children {
                try visit(child, tabs: tabs || [.tabBar, .tabGroup, .segmentedControl].contains(type),
                          navigation: navigation || type == .navigationBar)
            }
        }
        try visit(root, tabs: false, navigation: false)
        if let pick = scope.occurrence {
            // Count visible matches in accessibility order. The model cannot
            // change this position or request a different occurrence later.
            var seen = 0
            result.removeAll { control in
                guard pick.matches(control.node) else { return false }
                seen += 1
                return seen != pick.index
            }
        }
        try foreground()
        return result
    }

    // A missing points list means this visit was withheld. No attachment is
    // added to the XCTest result. The app image stays on the paired channel.
    func screenshot() throws -> (Response, Data?) {
        do {
            let items = try snapshot(forCapture: true)
            let bounds = app.frame
            guard !bounds.isEmpty else { throw Failure.snapshot }
            let points: [[Int]?] = items.map { item in
                let center = CGPoint(x: item.frame.midX, y: item.frame.midY)
                guard bounds.contains(center), scope.includes(item.node, in: scope.allow) else { return nil }
                return [Int(((center.x - bounds.minX) / bounds.width * 10000).rounded()),
                        Int(((center.y - bounds.minY) / bounds.height * 10000).rounded())]
            }
            try foreground()
            let data = app.screenshot().pngRepresentation
            // An editor can appear while the image is being taken even when
            // it falls outside the task's observation filters.
            _ = try snapshot(forCapture: true)
            return (Response(points: points), data)
        } catch Failure.editing {
            return (Response(), nil)
        }
    }

    mutating func handle(_ command: Command) throws -> Response {
        if command.op == .observe {
            controls = try snapshot()
            return Response(nodes: controls.map(\.node))
        }
        let previous = controls
        controls = []
        guard let index = command.target, index > 0, index <= previous.count,
              try snapshot() == previous else { throw Failure.stale }
        let target = previous[index - 1]
        let node = target.node
        guard scope.includes(node, in: scope.allow),
              previous.filter({ $0.node.role == node.role && $0.node.label == node.label }).count == 1
        else { throw Failure.blocked }

        let query = app.descendants(matching: target.type)
            .matching(NSPredicate(format: "label == %@", target.sourceLabel))
        let element: XCUIElement
        let named = scope.named.flatMap { $0.role == node.role && $0.name == node.label ? $0 : nil }
        if scope.occurrence?.matches(node) == true || named != nil {
            guard ["button", "option", "link"].contains(node.role),
                  scope.allow[node.role]?.contains(node.label) == true,
                  query.count <= 128 else { throw Failure.blocked }
            let matches = query.allElementsBoundByIndex.filter {
                target.sameBounds($0.frame) && $0.identifier == target.identifier
            }
            guard matches.count == 1, try snapshot() == previous else { throw Failure.stale }
            element = matches[0]
        } else {
            guard query.count == 1 else { throw Failure.stale }
            element = query.element
        }
        guard element.label == target.sourceLabel, element.identifier == target.identifier,
              element.isSelected == node.states.contains("selected") else { throw Failure.stale }
        guard target.sameBounds(element.frame) else { throw Failure.moved }
        guard element.isEnabled, element.isHittable else { throw Failure.unavailable }
        try foreground()
        if let named, try !named.matches(element.snapshot()) { throw Failure.stale }
        let field = node.role == "textbox" || node.role == "searchbox"
        if command.op == .tap, !field, command.input == nil {
            element.tap()
        } else if command.op == .fill, field, let text = command.input, !text.isEmpty,
                  text.rangeOfCharacter(from: .controlCharacters) == nil, text.utf8.count <= 1024 {
            // Never clear previous user text or synthesize Return.
            let value = element.value as? String
            guard value == nil || value == "" || value == element.placeholderValue else { throw Failure.field }
            element.tap()
            try foreground()
            guard query.count == 1, element.isHittable, element.isEnabled,
                  element.identifier == target.identifier, element.value as? String == value,
                  app.keyboards.firstMatch.exists else { throw Failure.field }
            element.typeText(text)
        } else {
            throw Failure.blocked
        }
        try foreground()
        return Response()
    }
}

final class ExplorerUITests: XCTestCase {
    @MainActor
    func testSession() async throws {
        continueAfterFailure = false
        executionTimeAllowance = 3600
        guard let bundle = ProcessInfo.processInfo.environment["EXPLORER_BUNDLE"], !bundle.isEmpty else {
            throw Channel.Failure.configuration
        }
        let channel = try await Task.detached { try Channel.open() }.value
        let decoder = JSONDecoder()
        let encoder = JSONEncoder()
        let scope = try decoder.decode(Scope.self, from: channel.read())
        let app = XCUIApplication(bundleIdentifier: bundle)
        var explorer = Explorer(app: app, scope: scope)
        if app.state != .runningForeground { app.activate() }
        try channel.write(encoder.encode(Response()))
        while true {
            let bytes = try await Task.detached { try channel.read() }.value
            let command = try decoder.decode(Command.self, from: bytes)
            if command.op == .close { return }
            do {
                if command.op == .screenshot {
                    let (response, image) = try explorer.screenshot()
                    try channel.write(encoder.encode(response))
                    if let image { try channel.writePNG(image) }
                } else {
                    try channel.write(encoder.encode(explorer.handle(command)))
                }
            } catch {
                let reason = (error as? Failure) ?? .snapshot
                try channel.write(encoder.encode(Response(error: reason.rawValue)))
                return
            }
        }
    }
}
