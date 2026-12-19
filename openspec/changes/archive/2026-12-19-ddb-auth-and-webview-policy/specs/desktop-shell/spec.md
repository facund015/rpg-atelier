## MODIFIED Requirements

### Requirement: Launch native desktop window without WebView
The application SHALL start a native GPU-accelerated main window on macOS ARM, Windows 11, and Linux without embedding a browser or WebView runtime for the Launcher, battlemap canvas, HUD, drawers, or character sheets. As an optional, feature-gated exception per `DEC-014`, the application MAY launch a separate, short-lived, on-demand native OS WebView subprocess strictly for third-party sign-in before `eframe::run_native`, closing and exiting the subprocess as soon as sign-in completes or is cancelled so the main process retains zero WebView runtime.

#### Scenario: Starting the desktop application
- **WHEN** the user launches the application binary normally
- **THEN** a native GPU-accelerated window opens showing the campaign start controls and ready status with no embedded browser or WebView runtime

#### Scenario: Launching the temporary sign-in WebView subprocess on demand
- **WHEN** the user triggers opt-in third-party sign-in with the sign-in WebView feature enabled
- **THEN** a short-lived subprocess opens a visible native OS WebView window strictly for authentication, closes automatically when sign-in succeeds or is cancelled, prints only a non-secret status result, and leaves the main VTT process free of any WebView runtime
