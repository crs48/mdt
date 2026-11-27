// swift-tools-version:5.3
import PackageDescription

let package = Package(
    name: "tauri-plugin-mdt-device",
    platforms: [.iOS("15.0")],
    products: [.library(name: "tauri-plugin-mdt-device", type: .static, targets: ["tauri-plugin-mdt-device"])],
    dependencies: [.package(name: "Tauri", path: "../.tauri/tauri-api")],
    targets: [.target(name: "tauri-plugin-mdt-device", dependencies: [.byName(name: "Tauri")], path: "Sources")]
)
