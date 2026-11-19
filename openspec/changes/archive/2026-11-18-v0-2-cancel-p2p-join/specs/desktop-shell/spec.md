# Spec Delta

## MODIFIED Requirements

### Requirement: Provide GM Host and Player Join lobby controls in the desktop shell
The application SHALL provide lobby controls on the Launcher and in-session top-right HUD allowing a Game Master to host, copy, and inspect a persistent Lobby ID in a hover popup, or allowing a player without a local campaign file to join a hosted session using their active profile without duplicating in-flight join requests while offering a Cancel action during connection.

#### Scenario: Hosting and displaying connected peers
- **WHEN** the Game Master activates Host Lobby on an open campaign
- **THEN** the interface shows a `Copy ID` action with a persistent selectable hover popup for the Lobby ID and the list of connected players

#### Scenario: Joining as a remote player
- **WHEN** a user enters a Lobby ID and activates Join Lobby with an active profile selected
- **THEN** all manual and saved-lobby join controls stay disabled and a Cancel control is shown until connection completes, fails, or is cancelled, and upon connecting the desktop shell enters the live tabletop workspace while authenticating with the active profile and disabling GM-only editing controls

#### Scenario: Canceling an in-flight join attempt from the Launcher
- **WHEN** a user activates Cancel while `is_joining_lobby()` is true
- **THEN** the client aborts the active connection attempt, clears `pending_join_id`, updates `status_message` to `"Connection cancelled."`, and immediately re-enables `Join Lobby`, saved-lobby `Join` buttons, and `Change Role`
