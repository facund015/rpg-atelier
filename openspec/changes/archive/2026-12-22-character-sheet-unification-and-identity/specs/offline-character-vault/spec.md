# Spec Delta

## ADDED Requirements

### Requirement: Share unified character header, identity, and sheet rendering between Vault and Campaign views
The Character Vault editor and the Campaign Characters tab SHALL render through the same shared top header card (portrait, editable name, system/edition/DDB badge, and `"dnd5e"` identity plus multiline notes) and the same shared sheet body (checks, rests, actions and features, spellcasting, defenses, inventory, and pack sections). View-specific differences SHALL be limited to explicit campaign-only or vault-only controls.

#### Scenario: Viewing matching header, portrait, and sheet body across Vault and Campaign
- **WHEN** a `"dnd5e"` character linked to a local Vault record with a portrait opens in both the Character Vault editor and the Campaign Characters tab
- **THEN** both views render the same full-width top header card (including the 36x36 portrait, editable name, system/edition/DDB badge, and embedded identity and notes controls) and the same balanced two-column sheet body, while hiding campaign-only target, contest, coin-grant, transfer, and GM metadata controls inside the standalone Vault
