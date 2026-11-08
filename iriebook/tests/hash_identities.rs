//! Direct coverage of the one lowercase SHA-256 gate used by durable identities.

use iriebook::utilities::hash::{Sha256Digest, is_lowercase_sha256, sha256_hex};

const VALID: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

#[test]
fn a_lowercase_sha256_is_accepted() {
    assert!(is_lowercase_sha256(VALID));
    let digest = Sha256Digest::try_from(VALID.to_owned()).unwrap();
    assert_eq!(digest.as_str(), VALID);
}

#[test]
fn uppercase_hex_is_rejected() {
    let uppercase = VALID.to_ascii_uppercase();
    assert!(!is_lowercase_sha256(&uppercase));
    assert!(Sha256Digest::try_from(uppercase).is_err());
}

#[test]
fn sixty_three_and_sixty_five_digits_are_rejected() {
    assert!(!is_lowercase_sha256(&VALID[..63]));
    assert!(!is_lowercase_sha256(&format!("{VALID}0")));
    assert!(Sha256Digest::try_from(VALID[..63].to_owned()).is_err());
    assert!(Sha256Digest::try_from(format!("{VALID}0")).is_err());
}

#[test]
fn a_single_non_hex_character_is_rejected() {
    let mut invalid = VALID.to_owned();
    invalid.replace_range(31..32, "g");
    assert!(!is_lowercase_sha256(&invalid));
    assert!(Sha256Digest::try_from(invalid).is_err());
}

#[test]
fn hash_formatting_matches_a_known_sha256_vector() {
    assert_eq!(sha256_hex("abc"), VALID);
    assert_eq!(Sha256Digest::of("abc").as_str(), VALID);
}

#[test]
fn a_digest_round_trips_through_json() {
    let digest = Sha256Digest::of("abc");
    let encoded = serde_json::to_string(&digest).unwrap();
    let decoded: Sha256Digest = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, digest);
}
