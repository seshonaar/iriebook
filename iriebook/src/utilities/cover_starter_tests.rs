use super::*;
use crate::utilities::hash::sha256_hex_bytes;

#[test]
fn the_starter_is_a_non_empty_designcraft_archive() {
    let bytes = template_bytes();
    assert!(bytes.len() > 1000);
    assert_eq!(&bytes[..2], b"PK");
    assert_eq!(sha256_hex_bytes(bytes).len(), 64);
}
