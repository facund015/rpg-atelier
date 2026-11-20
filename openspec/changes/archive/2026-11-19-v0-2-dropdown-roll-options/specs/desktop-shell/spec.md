# Spec Delta

## MODIFIED Requirements

### Requirement: Inspect, edit, link, and roll character sheets from the session drawer
Users SHALL browse and edit permitted actor sheets (live or cached offline), trigger and escalate Contests via compact roll drop-downs beneath the character name section, configure GM opposition via a context-filtered `Challenge` drop-down, and let the GM resolve reconnect draft conflicts.

#### Scenario: Triggering a scripted D&D check roll from the Characters drawer tab
- **WHEN** a user opens the `Characters` view in a `"dnd5e"` campaign, selects an actor they own (or any actor as GM), picks `Advantage` from the `Mode` drop-down and an ability or skill check from the grouped `Check` drop-down directly beneath the character name section, and clicks `Roll`
- **THEN** the client evaluates the scripted check formula using the actor's live sheet values, appends the evaluated roll outcome to the session log, and syncs it across connected peers

#### Scenario: GM raises queued opposition and targeted player resolves with chosen traits
- **WHEN** the GM selects a challenge type from the `Challenge` drop-down in the `Play` tab (`Opposition Queue`)—displaying only fields relevant to that challenge type (such as Challenge Pool dice, Opposition Traits for difficulty rolls, Subject Level for level-based DCs, or custom `Dice` / `Target Value` inputs)—and clicks `Roll` targeting `"All Characters"` or a specific character
- **THEN** the host logs and pushes each challenge to the queue, the targeted character's `Characters` drawer displays the queued target without exposing GM opposition controls on player sheets, and rolling against `#1` evaluates chosen traits against the target and dequeues `#1` cleanly

#### Scenario: Player or GM pushes and escalates Contests via the opposition queue
- **WHEN** a player or GM checks `Push roll as Contest` and triggers an eligible actor roll from the `Mode` and `Check` drop-downs
- **THEN** the host logs the roll, enqueues the Contest target while hiding self-pushed contests on the challenger's sheet, and routes winning replies against queued Contests back to the original challenger

#### Scenario: Rolling Pathfinder strikes, recovery checks, and GM level-based DCs from the drawer
- **WHEN** the GM creates a `"pathfinder"` campaign using a setup preset, raises a level-based or simple DC to the `Opposition Queue`, and a player or GM edits proficiencies or conditions and rolls a Strike, skill, or recovery check against `#1`
- **THEN** the queue logs the GM static DC target, the character check resolves with `Crit Pass`, `Pass`, `Fail`, or `Crit Fail` against `#1`, and the resolved challenge dequeues cleanly

#### Scenario: Player edits offline character draft from Launcher and GM resolves reconnect conflict
- **WHEN** a disconnected player opens `Offline Sheet` on a Saved Lobby in the Player Launcher to enter the dedicated offline character sheet menu (with a `Character` dropdown selector and `Back` button to return to the Player section), modifies permitted sheet fields or discards changes, reconnects to a GM session whose canonical revision changed in the meantime, and the GM clicks `Accept Draft`, `Merge (3-Way)`, or `Reject`
- **THEN** reconnect automatically submits dirty drafts, non-conflicting drafts fast-forward silently, and conflicted drafts appear in the GM conflict review card until resolved into canonical SQLite state and broadcast back to clear `dirty`
