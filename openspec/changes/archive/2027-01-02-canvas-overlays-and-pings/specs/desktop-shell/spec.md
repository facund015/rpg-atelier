# Spec Delta

## ADDED Requirements

### Requirement: Display read-only keybinds reference in General Settings
The `General Settings` modal SHALL include a read-only `Keybinds` tab grouping canvas navigation, map ping, and tool editing shortcuts using OS-appropriate key labels (`Option`, `Cmd`, `Delete`, and `Return` on macOS; `Alt`, `Ctrl`, `Delete / Backspace`, and `Enter` on Windows and Linux). Inline canvas hints SHALL match the host OS labels.

#### Scenario: Viewing OS-aware read-only keybinds inside General Settings
- **WHEN** a user opens `General Settings` and selects the `Keybinds` tab on macOS, Windows, or Linux
- **THEN** the modal displays read-only grouped shortcuts with OS-appropriate labels (`Shift + Option + Click` / `Cmd + Scroll / Pinch` on macOS; `Shift + Alt + Click` / `Ctrl + Scroll / Pinch` on Windows and Linux) without offering inline remapping
