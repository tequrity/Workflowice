//! Confirming the person's presence. A phone may be stolen unlocked, and a copy of its database would hold its
//! connection key; so the computer also asks for a signature with a second key, which the phone's hardware uses only
//! after a fingerprint or the screen lock.
//!
//! The signature covers a number the computer made a moment ago, the binding of this very connection and both keys: it
//! is of no use later, on another connection, or for another computer.

use workflowice_direct::EndpointId;

pub const NONCE: usize = 32;
const LABEL: &[u8] = b"workflowice/remote-flow/1 confirm\0";

/// What the phone signs (ECDSA P-256 with SHA-256).
pub fn message(
    nonce: &[u8; NONCE],
    binding: &[u8; 32],
    host: &EndpointId,
    device: &EndpointId,
) -> Vec<u8> {
    [LABEL, nonce, binding, host.as_bytes(), device.as_bytes()].concat()
}

/// An uncompressed P-256 point: 4, x, y.
pub const POINT: usize = 65;
/// What stands before the point in the X.509 form Android gives a P-256 key in.
const SPKI: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

/// The point of a public key given as it is or in the X.509 form.
pub fn point(key: &[u8]) -> Option<[u8; POINT]> {
    let p = key.strip_prefix(SPKI.as_slice()).unwrap_or(key);
    <[u8; POINT]>::try_from(p).ok().filter(|p| p[0] == 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_taken_as_a_point_or_as_android_gives_it() {
        let mut p = [7u8; POINT];
        p[0] = 4;
        assert_eq!(point(&p), Some(p));
        assert_eq!(point(&[SPKI.as_slice(), &p].concat()), Some(p));
        assert_eq!(point(&p[1..]), None);
        assert_eq!(point(&[&[2], &p[1..]].concat()), None, "compressed");
        assert_eq!(point(&[]), None);
    }

    #[test]
    fn the_signed_text_differs_with_every_part() {
        let id =
            |n: u8| workflowice_direct::key_id(&workflowice_direct::public_id(&[n; 32])).unwrap();
        let all = [
            message(&[1; 32], &[2; 32], &id(3), &id(4)),
            message(&[9; 32], &[2; 32], &id(3), &id(4)),
            message(&[1; 32], &[9; 32], &id(3), &id(4)),
            message(&[1; 32], &[2; 32], &id(9), &id(4)),
            message(&[1; 32], &[2; 32], &id(3), &id(9)),
            message(&[1; 32], &[2; 32], &id(4), &id(3)),
        ];
        let distinct: std::collections::HashSet<_> = all.iter().collect();
        assert_eq!(distinct.len(), all.len());
    }
}
