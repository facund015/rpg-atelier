//! P2P networking boundary for RPG Atelier (`iroh` + `iroh-blobs` added in the P2P lobby change).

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
