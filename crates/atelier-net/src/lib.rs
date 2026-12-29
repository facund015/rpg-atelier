pub mod cache;
#[cfg(feature = "ddb-auth")]
pub mod ddb_auth;
#[cfg(feature = "ddb-auth")]
pub mod ddb_gamelog;
#[cfg(feature = "ddb-auth")]
pub mod ddb_inbound;
#[cfg(feature = "ddb-auth")]
pub mod ddb_sync;
pub mod dndbeyond;
pub mod lobbies;
pub mod protocol;
pub mod session;
pub mod updater;

/// Default ALPN protocol identifier reserved for RPG Atelier P2P sessions.
pub const ALPN_PROTOCOL: &[u8] = b"rpg-atelier/0.1";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpn_protocol_is_non_empty() {
        assert_eq!(ALPN_PROTOCOL, b"rpg-atelier/0.1");
    }
}
