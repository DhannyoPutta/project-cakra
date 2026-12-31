// The window of the app on the Mac, and what the app asks of the system
// (`lib/system/system.dart`). Everything in the window is drawn by Flutter.

import Cocoa
import FlutterMacOS
import UniformTypeIdentifiers

class MainFlutterWindow: NSWindow {
  // For tests: somewhere that nobody looks at, and without the keyboard.
  private let isAway = !(ProcessInfo.processInfo.environment["APP_AWAY"] ?? "").isEmpty
  private var channel: FlutterMethodChannel?

  override var canBecomeKey: Bool { !isAway }
  override var canBecomeMain: Bool { !isAway }
  // The Mac would move it back onto the screen.
  override func constrainFrameRect(_ frame: NSRect, to screen: NSScreen?) -> NSRect {
    isAway ? frame : super.constrainFrameRect(frame, to: screen)
  }

  override func awakeFromNib() {
    let view = FlutterViewController()
    contentViewController = view
    title = "Cakrawala"
    setContentSize(NSSize(width: 1440, height: 900))
    center()
    if isAway {
      NSApp.setActivationPolicy(.accessory)
      setFrameOrigin(NSPoint(x: -20000, y: 0))
    } else {
      // The Mac keeps the place and the size under this name.
      setFrameAutosaveName("Cakrawala")
    }
    // Until the first frame, it has the colour of the page in the theme of the computer.
    let isDark = NSApp.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
    show(page: isDark ? 0x282828 : 0xdde2ea, on: view)

    RegisterGeneratedPlugins(registry: view)
    let channel = FlutterMethodChannel(name: "cakrawala/system", binaryMessenger: view.engine.binaryMessenger)
    channel.setMethodCallHandler { [weak self, weak view] call, result in
      guard let self, let view else { return }
      self.answer(call.method, call.arguments as? [Any?] ?? [], on: view, result)
    }
    self.channel = channel
    registerForDraggedTypes([.fileURL])
    super.awakeFromNib()
  }

  private func show(page: Int, on view: FlutterViewController) {
    let colour = NSColor(
      srgbRed: CGFloat((page >> 16) & 255) / 255, green: CGFloat((page >> 8) & 255) / 255, blue: CGFloat(page & 255) / 255, alpha: 1)
    backgroundColor = colour
    view.backgroundColor = colour
  }

  private func answer(_ name: String, _ with: [Any?], on view: FlutterViewController, _ result: @escaping FlutterResult) {
    switch name {
    case "title":
      title = with[0] as? String ?? "Cakrawala"
      result(nil)
    case "look":
      appearance = NSAppearance(named: with[0] as? Bool == true ? .darkAqua : .aqua)
      show(page: with[1] as? Int ?? 0, on: view)
      result(nil)
    case "folder":
      let panel = NSOpenPanel()
      panel.canChooseDirectories = true
      panel.canChooseFiles = false
      panel.canCreateDirectories = true
      panel.message = with[0] as? String
      if let start = with[1] as? String { panel.directoryURL = URL(fileURLWithPath: start, isDirectory: true) }
      ask(panel, result)
    case "file":
      let panel = NSSavePanel()
      panel.canCreateDirectories = true
      panel.message = with[0] as? String
      panel.nameFieldStringValue = with[1] as? String ?? ""
      ask(panel, result)
    case "pictures":
      let panel = NSOpenPanel()
      panel.allowsMultipleSelection = true
      panel.message = with[0] as? String
      panel.allowedContentTypes = (with[1] as? [String] ?? []).compactMap { UTType(filenameExtension: $0) }
      panel.beginSheetModal(for: self) { answer in result(answer == .OK ? panel.urls.map(\.path) : nil) }
    case "browser":
      browse(with[0] as? String ?? "", result)
    case "picture":
      result(picture().map { FlutterStandardTypedData(bytes: $0) })
    case "copy":
      copy((with[0] as? FlutterStandardTypedData)?.data, drawing: (with[1] as? FlutterStandardTypedData)?.data, result)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  // Files that somebody drags above the window, and lets go there.
  @objc func draggingEntered(_ drag: NSDraggingInfo) -> NSDragOperation { .copy }
  @objc func performDragOperation(_ drag: NSDraggingInfo) -> Bool {
    let files = drag.draggingPasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
    // The Mac counts from below.
    let at = drag.draggingLocation, height = contentView?.frame.height ?? 0
    channel?.invokeMethod("dropped", arguments: [Double(at.x), Double(height - at.y), files.map(\.path)])
    return !files.isEmpty
  }

  private func ask(_ panel: NSSavePanel, _ result: @escaping FlutterResult) {
    panel.beginSheetModal(for: self) { answer in result(answer == .OK ? panel.url?.path : nil) }
  }

  // Dart has checked it. Pages of files go there too, and not to what else opens such files.
  private func browse(_ address: String, _ result: @escaping FlutterResult) {
    guard let page = URL(string: address), let web = URL(string: "https://example.com"),
      let browser = NSWorkspace.shared.urlForApplication(toOpen: web)
    else { return result(FlutterError(code: "no_browser", message: "No browser could be started", details: nil)) }
    NSWorkspace.shared.open([page], withApplicationAt: browser, configuration: NSWorkspace.OpenConfiguration()) { _, problem in
      DispatchQueue.main.async {
        result(problem == nil ? nil : FlutterError(code: "no_browser", message: "No browser could be started", details: nil))
      }
    }
  }

  // As a PNG, and a drawing as SVG too. The Mac makes a TIFF of the PNG for programs that want one.
  private func copy(_ picture: Data?, drawing: Data?, _ result: @escaping FlutterResult) {
    let board = NSPasteboard.general, svg = NSPasteboard.PasteboardType(UTType.svg.identifier)
    board.declareTypes(drawing == nil ? [.png] : [.png, svg], owner: nil)
    guard let picture, board.setData(picture, forType: .png), drawing.map({ board.setData($0, forType: svg) }) ?? true else {
      return result(FlutterError(code: "not_copied", message: "The clipboard did not take it", details: nil))
    }
    result(nil)
  }

  private func picture() -> Data? {
    let board = NSPasteboard.general
    if let ready = board.data(forType: .png) { return ready }
    guard let other = board.data(forType: .tiff), let bitmap = NSBitmapImageRep(data: other) else { return nil }
    return bitmap.representation(using: .png, properties: [:])
  }
}
