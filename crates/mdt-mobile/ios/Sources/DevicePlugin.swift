import Foundation
import Network
import Tauri
import UIKit

private struct WatchArgs: Decodable { let channel: Channel }

private struct ExportArgs: Decodable { let path: String }

final class DevicePlugin: Plugin, UIDocumentPickerDelegate {
    private var exportInvoke: Invoke?

    @objc public func exportFile(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(ExportArgs.self)
        guard exportInvoke == nil else { invoke.reject("An export is already open"); return }
        guard let presenter = manager.viewController else { invoke.reject("The app is not ready to show the export picker"); return }
        exportInvoke = invoke
        let picker = UIDocumentPickerViewController(forExporting: [URL(fileURLWithPath: args.path)], asCopy: true)
        picker.delegate = self
        presenter.present(picker, animated: true)
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        exportInvoke?.resolve(!urls.isEmpty)
        exportInvoke = nil
    }
    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        exportInvoke?.resolve(false)
        exportInvoke = nil
    }

    private var channel: Channel?
    private let network = NWPathMonitor()
    private var path: NWPath?
    private var observers: [NSObjectProtocol] = []
    private var timer: Timer?
    private var started = false

    @objc public func watch(_ invoke: Invoke) throws {
        channel = try invoke.parseArgs(WatchArgs.self).channel
        if !started {
            started = true
            UIDevice.current.isBatteryMonitoringEnabled = true
            let notifications: [Notification.Name] = [
                UIDevice.batteryStateDidChangeNotification,
                .NSProcessInfoPowerStateDidChange,
                UIApplication.didBecomeActiveNotification,
                UIApplication.willResignActiveNotification,
                UIApplication.didEnterBackgroundNotification
            ]
            for name in notifications {
                observers.append(NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { [weak self] notification in
                    // willResignActive fires before applicationState changes.
                    self?.report(forceInactive: notification.name == UIApplication.willResignActiveNotification)
                })
            }
            network.pathUpdateHandler = { [weak self] path in
                DispatchQueue.main.async { self?.path = path; self?.report() }
            }
            network.start(queue: DispatchQueue(label: "sh.mdt.network-monitor"))
            timer = Timer.scheduledTimer(withTimeInterval: 20, repeats: true) { [weak self] _ in self?.report() }
        }
        report()
        invoke.resolve()
    }

    private func report(forceInactive: Bool = false) {
        let battery = UIDevice.current.batteryState
        let power = battery == .charging || battery == .full ? "external" : battery == .unplugged ? "battery" : "unknown"
        let connection: String
        if let path = path {
            if path.status != .satisfied { connection = "offline" }
            else if path.usesInterfaceType(.cellular) { connection = "cellular" }
            else if path.usesInterfaceType(.wifi) { connection = "wifi" }
            else { connection = "other" }
        } else { connection = "unknown" }
        channel?.send([
            "power": power, "connection": connection,
            "expensive": path?.isExpensive ?? true,
            "constrained": path?.isConstrained ?? true,
            "low_power": ProcessInfo.processInfo.isLowPowerModeEnabled,
            "foreground": !forceInactive && UIApplication.shared.applicationState == .active
        ])
    }

    deinit {
        network.cancel()
        timer?.invalidate()
        observers.forEach { NotificationCenter.default.removeObserver($0) }
    }
}

@_cdecl("init_plugin_mdt_device")
public func initPlugin() -> Plugin { DevicePlugin() }
