# Spec Delta

## ADDED Requirements

### Requirement: Process hosted lobby requests in the background regardless of window focus
While a Game Master hosts a P2P lobby, the host SHALL process incoming peer and Co-GM requests, persist canonical SQLite updates, acknowledge uploads, and broadcast updates on a background loop decoupled from UI paint frames, opting out of macOS App Nap throttling during hosting. Stopping hosting, closing the campaign, host failure, or exiting SHALL release the OS activity assertion cleanly and idle the background loop.

#### Scenario: Player and Co-GM actions persist and broadcast while GM window does not repaint
- **WHEN** a GM starts hosting and stops rendering UI frames (simulating an occluded or background fullscreen Space window) while connected players or Co-GMs move tokens, roll dice, edit sheets, execute Co-GM actions, or upload assets
- **THEN** the background host pump processes every event immediately, writes canonical updates to SQLite, sends upload acknowledgements and broadcasts to peers, and triggers a UI repaint request so returning focus displays all mutations with zero stale state

#### Scenario: Stopping hosting or closing campaign releases App Nap activity assertion and idles background pump
- **WHEN** the GM stops hosting, closes the campaign, receives `HostStopped`, or exits the application
- **THEN** the host immediately releases its OS background-activity assertion, stops background host ticking, and resumes zero-polling sleep until hosting starts again
