// Exercise the packaged player's macOS accessibility interface in an isolated profile.
// This checks AXPress and element lifetime. VoiceOver speech still needs a listener.
import AppKit
import ApplicationServices

struct Failure: Error, CustomStringConvertible {
    let description: String
    init(_ message: String) { description = message }
}

func attribute(_ node: AXUIElement, _ key: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(node, key as CFString, &value) == .success else { return nil }
    return value
}

func children(_ node: AXUIElement, _ key: String = kAXChildrenAttribute) -> [AXUIElement] {
    attribute(node, key) as? [AXUIElement] ?? []
}

func title(_ node: AXUIElement) -> String? {
    attribute(node, kAXTitleAttribute) as? String
}

func press(_ button: AXUIElement) throws {
    let result = AXUIElementPerformAction(button, kAXPressAction as CFString)
    guard result == .success else { throw Failure("AXPress failed (\(result.rawValue))") }
}

struct Player {
    let process: Process
    let app: AXUIElement

    // Inspect the game's content group only. Window controls belong to macOS.
    func controls() throws -> [String: AXUIElement] {
        var buttons = [String: AXUIElement]()
        guard let window = children(app, kAXWindowsAttribute).first else { return buttons }
        for group in children(window) where attribute(group, kAXRoleAttribute) as? String == kAXGroupRole {
            for node in children(group) {
                switch attribute(node, kAXRoleAttribute) as? String {
                case kAXButtonRole:
                    guard let name = title(node), !name.isEmpty, buttons[name] == nil else {
                        throw Failure("Unnamed, stale or duplicate game button")
                    }
                    buttons[name] = node
                case kAXImageRole:
                    throw Failure("Exposed icon in game controls")
                default:
                    continue
                }
            }
        }
        return buttons
    }

    // Poll for a rendered state, including startup and level loads, without retrying a press.
    @discardableResult
    func wait(_ name: String, exact: Set<String>? = nil, same: AXUIElement? = nil) throws -> AXUIElement {
        let deadline = ProcessInfo.processInfo.systemUptime + 30
        var last = "no controls"
        repeat {
            guard process.isRunning else { throw Failure("Player exited before \(name)") }
            let buttons = try controls()
            if let button = buttons[name] {
                if let exact, Set(buttons.keys) != exact {
                    throw Failure("Unexpected controls at \(name): \(buttons.keys.sorted())")
                }
                if let same, !CFEqual(button, same) || title(same) != name {
                    throw Failure("Replaced control at \(name)")
                }
                return button
            }
            last = buttons.keys.sorted().joined(separator: ", ")
            Thread.sleep(forTimeInterval: 0.1)
        } while ProcessInfo.processInfo.systemUptime < deadline
        throw Failure("Timed out waiting for \(name). Found \(last)")
    }

    func test() throws {
        let levels: Set<String> = ["Music up, 0 of 10", "Music down, 0 of 10",
            "Voice up, 0 of 10", "Voice down, 0 of 10", "Effects up, 0 of 10",
            "Effects down, 0 of 10", "Turn off Reduce motion"]
        let menu = levels.union(["Play Ochre Flats", "Difficulty Regular, selected",
            "Difficulty Conscript", "Difficulty Veteran", "About Skarnfall", "Quit"])
        let play = try wait("Play Ochre Flats", exact: menu)
        let motion = try wait("Turn off Reduce motion")
        try press(motion)
        try wait("Turn on Reduce motion", same: motion)
        try press(motion)
        try wait("Turn off Reduce motion", same: motion)
        let veteran = try wait("Difficulty Veteran")
        try press(veteran)
        try wait("Difficulty Veteran, selected", same: veteran)
        try press(wait("Difficulty Regular"))
        try wait("Difficulty Regular, selected")
        try wait("Play Ochre Flats", exact: menu, same: play)
        try press(wait("About Skarnfall"))
        try press(wait("Close", exact: ["Close", "Copy for a Bug Report"]))
        try press(wait("Play Ochre Flats", exact: menu))
        try press(wait("Pause"))
        let paused = levels.union(["Resume", "Restart map", "Main menu"])
        let resume = try wait("Resume", exact: paused)
        let up = try wait("Voice up, 0 of 10")
        let down = try wait("Voice down, 0 of 10")
        try press(down)
        try press(up)
        try wait("Voice up, 1 of 10", same: up)
        try wait("Voice down, 1 of 10", same: down)
        try press(down)
        try wait("Voice up, 0 of 10", same: up)
        try wait("Resume", exact: paused, same: resume)
        try press(resume)
        try wait("Pause")
        try wait("Build Muster Post, 60 ore")
    }
}

func run() throws {
    guard AXIsProcessTrusted() else {
        throw Failure("This check requires an Accessibility-authorized terminal. No settings changed.")
    }
    let fm = FileManager.default
    let home = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try fm.createDirectory(at: home, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
    defer { try? fm.removeItem(at: home) }
    let save = home.appendingPathComponent("Library/Application Support/Skarnfall")
    try fm.createDirectory(at: save, withIntermediateDirectories: true)
    let settings = #"{"schema_version":1,"difficulty":"regular","music":0,"effects":0,"voice":0,"reduce_motion":true}"#
    try Data(settings.utf8).write(to: save.appendingPathComponent("settings.json"))
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "dist/Skarnfall.app/Contents/MacOS/Skarnfall")
    process.environment = ["HOME": home.path, "PATH": "/usr/bin:/bin"]
    process.standardOutput = FileHandle.nullDevice
    process.standardError = FileHandle.nullDevice
    try process.run()
    defer {
        if process.isRunning { process.terminate() }
        process.waitUntilExit()
    }
    try Player(process: process, app: AXUIElementCreateApplication(process.processIdentifier)).test()
    print("macOS AXPress passed for menu, settings, About, battle, pause and resume.")
}

do {
    try run()
} catch {
    FileHandle.standardError.write(Data("Accessibility check failed: \(error)\n".utf8))
    exit(1)
}
