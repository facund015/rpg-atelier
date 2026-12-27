# Spec Delta

## MODIFIED Requirements

### Requirement: Manage token images, player visibility, and multi-token area selection
The system SHALL persist optional portrait image hashes and player-visibility flags on `TokenRecord`, render circular token portraits and a GM-only hidden-from-players indicator on the canvas, filter hidden tokens and their portrait assets server-side from connected players, and provide an `Area` marquee selection tool that supports group dragging and restricts the multi-token inspector exclusively to toggling player visibility.

#### Scenario: Assigning a portrait image and toggling visibility on single and multi-selected tokens
- **WHEN** the GM assigns a PNG/JPEG/WebP portrait to a token, hides tokens from players via the single-token `Visibility` toggle or the `Area` marquee multi-selection inspector, or drags multiple selected tokens together across the scene
- **THEN** the circular portrait renders cleanly for authorized viewers and replicates over P2P, hidden tokens show an `EYE_SLASH` indicator to the GM while being omitted or removed from non-GM peers, multi-token dragging moves all selected tokens together, and selecting more than one token exposes only visibility toggle controls in the floating selected-token canvas overlay
