pub mod cache;
pub mod dndbeyond;
pub mod lobbies;
pub mod protocol;
pub mod session;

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
