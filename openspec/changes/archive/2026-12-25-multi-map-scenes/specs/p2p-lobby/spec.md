# Spec Delta

## ADDED Requirements

### Requirement: Synchronize multi-map scenes, map library updates, and active-scene assets
The system SHALL replicate multi-map `SceneRecord` placements, `MapRecord` library creations, grid calibration edits, deletions, and scene deletions across connected peers under GM authority. `Welcome` and live updates SHALL enumerate all unique map asset references placed in the active scene so clients prioritize downloading active-scene map blobs before inactive maps while reusing the bounded local LRU disk cache.

#### Scenario: Joining and live-editing a multi-map scene streams all active-scene map assets
- **WHEN** the GM places two maps onto the active scene, repositions or scales one, updates per-placement grid calibration, and a remote player is connected or joins afterward
- **THEN** both live and newly joining peers receive the complete `maps` and multi-map `SceneRecord` state with independent per-placement grids, prioritize fetching all uncached active-scene map blobs over inactive library maps, and render both maps with their calibrated grids

#### Scenario: Rejecting unauthorized remote player scene or map mutations
- **WHEN** a remote player attempts to select/drag a placed map or sends an unauthorized scene or map library mutation
- **THEN** the host rejects the mutation without altering canonical multi-map scene state or the campaign map library
