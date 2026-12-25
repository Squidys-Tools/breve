//! Whether a nightly's files are the ones its publisher signed. The release workflow signs them
//! (`scripts/sign-release.sh`) with a key kept out of the repository; the public half is
//! `packaging/update-key.pem`.

use std::io;

use aws_lc_rs::signature::{ED25519, ED25519_PUBLIC_KEY_LEN, UnparsedPublicKey};
use model::update::{Nightly, signed};
use rustls::pki_types::SubjectPublicKeyInfoDer;
use rustls::pki_types::pem::PemObject;

const KEY: &str = include_str!("../../packaging/update-key.pem");
/// What comes before the key itself in an Ed25519 public key file (RFC 8410).
const ED25519_PREFIX: &[u8] = &[
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

/// An error unless `signature` is the publisher's, over these checksums for this version.
pub fn check(version: Nightly, sums: &[u8], signature: &[u8]) -> io::Result<()> {
    check_with(KEY, version, sums, signature)
}

fn check_with(pem: &str, version: Nightly, sums: &[u8], signature: &[u8]) -> io::Result<()> {
    let invalid = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why);
    let file = SubjectPublicKeyInfoDer::from_pem_slice(pem.as_bytes())
        .map_err(|_| invalid("this build has no update key"))?;
    let key = file
        .strip_prefix(ED25519_PREFIX)
        .filter(|key| key.len() == ED25519_PUBLIC_KEY_LEN)
        .ok_or_else(|| invalid("the update key isn't an Ed25519 key"))?;
    UnparsedPublicKey::new(&ED25519, key)
        .verify(&signed(version, sums), signature)
        .map_err(|_| invalid("the release isn't signed with Breve's key"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PUBLIC: &str = "-----BEGIN PUBLIC KEY-----\n\
        MCowBQYDK2VwAyEADROxmyVb3s8w/ORDne5xDCzzeMwHA9PcN2ulkqK4YBU=\n\
        -----END PUBLIC KEY-----\n";
    const OTHER: &str = "-----BEGIN PUBLIC KEY-----\n\
        MCowBQYDK2VwAyEAYyDSvOrICP1XTLDu2B/kiUA0FUgjmt92MCQvCXwPZSE=\n\
        -----END PUBLIC KEY-----\n";
    const SUMS: &[u8] =
        b"0000000000000000000000000000000000000000000000000000000000000000  breve-portable.exe\n";
    /// `scripts/sign-release.sh 0.1.1-nightly.20261121.12` over `SUMS`, with a key made for this test.
    const SIGNATURE: &str = "\
        194853b922d17cda33a1cda8d7589dd2d54614735762f9a3cc6c0650cd4bad65\
        f8ed9acb67bcd9732b91b77077b706e3520fb82c2bdbd9edf053a3c47efe2501";

    #[test]
    fn only_the_signed_checksums_for_the_signed_version_pass() {
        let signature: Vec<u8> = (0..SIGNATURE.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&SIGNATURE[at..at + 2], 16).expect("hex"))
            .collect();
        let version = Nightly::parse("0.1.1-nightly.20261121.12").expect("a nightly");
        let newer = Nightly::parse("0.1.1-nightly.20261121.13").expect("a nightly");
        let changed = [b"1", &SUMS[1..]].concat();
        let passes = |pem: &str, version, sums: &[u8], signature: &[u8]| {
            check_with(pem, version, sums, signature).is_ok()
        };

        assert!(passes(PUBLIC, version, SUMS, &signature));
        assert!(
            !passes(PUBLIC, newer, SUMS, &signature),
            "an old release as a newer one"
        );
        assert!(
            !passes(PUBLIC, version, &changed, &signature),
            "changed files"
        );
        assert!(
            !passes(OTHER, version, SUMS, &signature),
            "someone else's key"
        );
        assert!(!passes("", version, SUMS, &signature), "no key");
        assert!(!passes(PUBLIC, version, SUMS, b""), "no signature");
    }

    #[test]
    fn the_committed_key_can_check_a_signature() {
        let version = Nightly::parse("0.1.1-nightly.20261121.12").expect("a nightly");
        let refused = check(version, SUMS, b"").expect_err("nothing signed it");
        assert_eq!(
            refused.to_string(),
            "the release isn't signed with Breve's key"
        );
    }
}
