# rpg-atelier

## macOS Keychain & Local Development

When running locally built binaries (`cargo run` / `cargo build`), macOS binds legacy Login Keychain "Always Allow" approvals to the binary's code-signature hash. Each unsigned or ad-hoc rebuild changes that hash, which causes macOS to prompt again for your D&D Beyond keychain entry on the next launch.

The app caches keychain reads in memory so you are prompted at most once per launch. To keep "Always Allow" persistent across local rebuilds, sign the dev binary with a stable local code-signing certificate:

1. Open **Keychain Access** -> **Certificate Assistant** -> **Create a Certificate...**
2. Set a name (for example, `rpg-atelier-local`), choose **Identity Type**: `Self Signed Root`, and **Certificate Type**: `Code Signing`.
3. After building, sign the binary before launching:

```bash
codesign --force --sign "rpg-atelier-local" target/debug/atelier-app
```
