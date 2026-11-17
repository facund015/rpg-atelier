# Spec Delta

## ADDED Requirements

### Requirement: Inspect, edit, link, and roll character sheets from the session drawer
When a campaign is open or a remote lobby is connected, the session side panel SHALL offer a `[Play | Characters]` switcher where users can browse characters, create/delete/assign actors or link them to selected tokens (GM), view Rhai-computed derived stats, edit permitted sheet fields, and trigger one-click Normal, Advantage, or Disadvantage checks that record results in the shared session log.

#### Scenario: Triggering a scripted D&D check roll from the Characters drawer tab
- **WHEN** a user opens the `Characters` view in the right drawer, selects an actor they own (or any actor as GM), selects `Advantage`, and triggers an ability or skill check
- **THEN** the client evaluates the scripted check formula using the actor's live sheet values, appends the evaluated roll outcome to the session log, and syncs it across connected peers
