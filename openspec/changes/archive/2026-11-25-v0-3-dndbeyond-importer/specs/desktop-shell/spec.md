## ADDED Requirements

### Requirement: Import D&D Beyond characters into the Local Characters vault with post-import review
The application SHALL provide an `Import from D&D Beyond` modal inside the `Local Characters` workspace supporting both Public URL/ID fetch (with progress indicator and `Cancel`) and local `.json` file upload, presenting an editable post-import review summary (detected edition, mapped core stats, and import warnings) before saving the character into the Offline Character Vault.

#### Scenario: Reviewing and saving an imported D&D Beyond character in the UI
- **WHEN** a user opens `Import from D&D Beyond`, selects a valid local `.json` export (or completes a Public URL fetch), inspects the detected edition, core stat preview, and warning list, and clicks `Save to Vault`
- **THEN** the imported character is persisted in the active profile's Offline Character Vault and opens cleanly in the character editor for further adjustments or campaign linking
