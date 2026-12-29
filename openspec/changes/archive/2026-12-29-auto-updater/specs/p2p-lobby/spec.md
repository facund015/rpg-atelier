# Spec Delta

## ADDED Requirements

### Requirement: Exchange client and host versions in lobby handshake and warn on mismatch
The P2P lobby `Hello` and `Welcome` handshake SHALL carry optional `client_version` and `host_version` strings defaulting to empty when omitted by older builds. When a connected client and host report different non-empty versions, both sides SHALL surface a non-blocking mismatch notice without disconnecting the session.

#### Scenario: Differing client and host versions display a non-blocking warning
- **WHEN** a client running version `0.1.0` connects to a host running version `0.2.0` (or vice versa)
- **THEN** the handshake completes normally, the client sees a non-blocking warning identifying the host's version and noting an update may be available, and the host's peer notice indicates the client's differing version

#### Scenario: Legacy peers omitting version fields still connect cleanly
- **WHEN** a peer built before version exchange sends a `Hello` or `Welcome` frame without `client_version` or `host_version`
- **THEN** deserialization succeeds via serde defaults and the lobby session operates normally without errors
