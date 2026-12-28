# rpg-atelier

Cross-platform, cloudless Virtual Tabletop (VTT) built in Rust with native OS GPU rendering (`eframe` + `wgpu`).

## Build Dependencies

- **All platforms**: Rust stable toolchain (`rustup`).
- **macOS ARM (`aarch64-apple-darwin`)**: Xcode Command Line Tools (`sips`, `iconutil`, `hdiutil`, and `codesign` are preinstalled).
- **Windows 11 (`x86_64-pc-windows-msvc`)**: Visual Studio C++ Build Tools and WebView2 Runtime (preinstalled on Windows 11). NSIS (`makensis`) is required for `.exe` installer packaging.
- **Linux (`x86_64-unknown-linux-gnu`)**:
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    pkg-config \
    libdbus-1-dev \
    libxcb-render0-dev \
    libxcb-shape0-dev \
    libxcb-xfixes0-dev \
    libxkbcommon-dev \
    libgtk-3-dev \
    libwebkit2gtk-4.1-dev \
    libwayland-dev
  ```
  `zenity` or `kdialog` is optional at runtime for native file pickers; `libwebkit2gtk-4.1` is optional if building with `--no-default-features` or using the paste-cookie fallback.

## Feature Flags & Building

- Default features (`ddb-auth`, `ddb-webview`):
  ```bash
  cargo build --release -p atelier-app
  ```
- Without D&D Beyond authentication or WebView subprocess:
  ```bash
  cargo build --release -p atelier-app --no-default-features
  ```

## Release Packaging

All packaging scripts emit both a portable archive, a native installer, and a platform SHA-256 file under `dist/`:

- **macOS ARM** (`RPG Atelier.app`, `.dmg`, `.tar.gz`):
  ```bash
  bash packaging/package-macos.sh
  ```
- **Windows 11** (NSIS `setup.exe`, `.zip`):
  ```powershell
  ./packaging/package-windows.ps1
  ```
- **Linux** (`.AppImage`, `.tar.gz`):
  ```bash
  bash packaging/package-linux.sh --download-appimagetool
  ```

CI (`.github/workflows/ci.yml`) and release packaging (`.github/workflows/release.yml`) are configured strictly for manual `workflow_dispatch` execution to avoid automatic runner charges. Release builds are currently unsigned (expect Windows SmartScreen or macOS Gatekeeper prompts on first launch).

See [docs/release-smoke-checklist.md](docs/release-smoke-checklist.md) for the full cross-platform verification checklist.

## macOS Keychain & Local Development

When running locally built binaries (`cargo run` / `cargo build`), macOS binds legacy Login Keychain "Always Allow" approvals to the binary's code-signature hash. Each unsigned or ad-hoc rebuild changes that hash, which causes macOS to prompt again for your D&D Beyond keychain entry on the next launch.

The app caches keychain reads in memory so you are prompted at most once per launch. To keep "Always Allow" persistent across local rebuilds, sign the dev binary with a stable local code-signing certificate:

1. Open **Keychain Access** -> **Certificate Assistant** -> **Create a Certificate...**
2. Set a name (for example, `rpg-atelier-local`), choose **Identity Type**: `Self Signed Root`, and **Certificate Type**: `Code Signing`.
3. After building, sign the binary before launching:

```bash
codesign --force --sign "rpg-atelier-local" target/debug/atelier-app
```
