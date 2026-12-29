# rpg-atelier

Cross-platform, cloudless Virtual Tabletop (VTT) built in Rust with native OS GPU rendering (`eframe` + `wgpu`).

## Highlights

- **Native desktop rendering**: Hardware-accelerated UI and battlemap canvas with no WebView runtime in the main VTT process (an opt-in, short-lived sign-in WebView subprocess is used only for external account authentication).
- **Cloudless GM-hosted multiplayer**: Peer-to-peer lobbies powered by `iroh` and `iroh-blobs` with hash-deduplicated asset sync, Co-GM delegation, and host-authoritative state.
- **Multi-map scenes**: Place, arrange, resize, and grid-configure multiple maps per scene with live peer sync.
- **Scripted multi-system architecture**: Bundled JSON/Rhai sheet schemas and math scripts, plus an offline character vault and campaign-scoped compendium snapshots.
- **External JSON compendium loader**: Import user-supplied `schema_version: 2` packs from local folders or `.zip` archives (see [`schemas/README.md`](schemas/README.md)).
- **Optional third-party character import and sync**: Opt-in character import and account sync behind the `ddb-auth` and `ddb-webview` Cargo features.

## Downloads

Pre-built binaries for macOS ARM (`aarch64`), Windows 11 (`x86_64`), and Linux (`x86_64`) are published on the [GitHub Releases](https://github.com/facund015/rpg-atelier/releases/latest) page alongside `SHA256SUMS.txt`.

### First-Launch Workarounds (Unsigned Builds)

Release binaries are not signed with paid Apple Developer or Windows code-signing certificates yet, so OS security prompts appear on first launch. Verify file integrity against `SHA256SUMS.txt` before running.

- **macOS (Apple Silicon `.dmg` / `.tar.gz`)** — If macOS says *"Apple could not verify “RPG Atelier” is free of malware..."*:
  1. Drag `RPG Atelier.app` into **Applications**, open it once, and click **Done** on the warning dialog.
  2. Open **System Settings -> Privacy & Security**, scroll to **Security**, click **Open Anyway**, and authenticate.
  - Or remove the download quarantine flag in Terminal:
    ```bash
    xattr -dr com.apple.quarantine "/Applications/RPG Atelier.app"
    ```
- **Windows 11 (`-setup.exe` / `.zip`)** — On the Windows SmartScreen prompt, click **More info** -> **Run anyway**.
- **Linux (`x86_64` `.AppImage` / `.tar.gz`)** — Make the AppImage executable before running:
  ```bash
  chmod +x rpg-atelier-<version>-linux-x86_64.AppImage
  ```

## External Compendiums and Non-Affiliation

RPG Atelier does **not** ship third-party TTRPG rules text, stat blocks, spell lists, or copyrighted setting content. Bundled system definitions contain only generic sheet layouts and math scripts. Users supply their own external JSON compendium packs (documented in [`schemas/README.md`](schemas/README.md)) and character data locally. This project is not affiliated with, endorsed by, or sponsored by any tabletop RPG publisher.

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

## Auto-Updates and Release Signing

Released builds check `https://github.com/facund015/rpg-atelier/releases/latest/download/latest.json` and its detached Ed25519 signature `latest.json.sig` asynchronously from the Launcher (opt-out via the **Auto-check** toggle or manual **Check for Updates** button). Updates are never forced during an active campaign or P2P lobby, and development (`target/`) or read-only installs fall back safely to opening the verified installer or release page.

Maintainers generate the Ed25519 signing keypair once locally:

```bash
cargo run -p atelier-net --no-default-features --example sign_release -- \
  keygen --private-out ~/.config/rpg-atelier/release-signing.key
```

1. Embed the printed base64 public key into `RELEASE_PUBLIC_KEY_B64` in `crates/atelier-net/src/updater.rs`.
2. Store the contents of the generated private key file in the repository's `RELEASE_SIGNING_KEY` GitHub Actions secret and keep an encrypted offline backup (never commit it).
3. `.github/workflows/release.yml` fails fast if `publish_release=true` and `RELEASE_SIGNING_KEY` is missing, and automatically signs and attaches `latest.json` and `latest.json.sig` to each published release.

## macOS Keychain & Local Development

When running locally built binaries (`cargo run` / `cargo build`), macOS binds legacy Login Keychain "Always Allow" approvals to the binary's code-signature hash. Each unsigned or ad-hoc rebuild changes that hash, which causes macOS to prompt again for your D&D Beyond keychain entry on the next launch.

The app caches keychain reads in memory so you are prompted at most once per launch. To keep "Always Allow" persistent across local rebuilds, sign the dev binary with a stable local code-signing certificate:

1. Open **Keychain Access** -> **Certificate Assistant** -> **Create a Certificate...**
2. Set a name (for example, `rpg-atelier-local`), choose **Identity Type**: `Self Signed Root`, and **Certificate Type**: `Code Signing`.
3. After building, sign the binary before launching:

```bash
codesign --force --sign "rpg-atelier-local" target/debug/atelier-app
```

## Contributing

Contributions are welcome. Please read [`CONTRIBUTING.md`](CONTRIBUTING.md) before opening a pull request—especially the legal/IP hygiene rules and required checks.

## License

Licensed under the **GNU Affero General Public License v3.0 or later** (`AGPL-3.0-or-later`). See [`LICENSE`](LICENSE) for the full text.
