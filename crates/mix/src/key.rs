//! The key of an encrypted index: an 80-byte block, opened with a public RSA key, gives the key
//! of a Blowfish cipher.

use blowfish::Blowfish;
use blowfish::cipher::KeyInit;
use num_bigint::BigUint;

/// Bytes of the key block in the archive.
pub const KEY_BLOCK: usize = 80;
/// Bytes Blowfish works on at a time.
pub const CIPHER_BLOCK: usize = 8;

/// The key block is two numbers of this many bytes, little-endian.
const NUMBER: usize = KEY_BLOCK / 2;
/// Bytes of each opened number that belong to the key.
const NUMBER_KEY: usize = NUMBER - 1;
const BLOWFISH_KEY: usize = 56;

const EXPONENT: u32 = 65_537;
/// The publicly documented modulus, big-endian.
const MODULUS: [u8; NUMBER] = [
    0x51, 0xbc, 0xda, 0x08, 0x6d, 0x39, 0xfc, 0xe4, 0x56, 0x51, 0x60, 0xd6, 0x51, 0x71, 0x3f, 0xa2,
    0xe8, 0xaa, 0x54, 0xfa, 0x66, 0x82, 0xb0, 0x4a, 0xab, 0xdd, 0x0e, 0x6a, 0xf8, 0xb0, 0xc1, 0xe6,
    0xd1, 0xfb, 0x4f, 0x3d, 0xaa, 0x43, 0x7f, 0x15,
];

/// The cipher of the index that follows this key block.
pub fn cipher(block: &[u8; KEY_BLOCK]) -> Blowfish {
    let modulus = BigUint::from_bytes_be(&MODULUS);
    let mut key = Vec::with_capacity(2 * NUMBER_KEY);
    for number in block.as_chunks::<NUMBER>().0 {
        let mut opened = BigUint::from_bytes_le(number)
            .modpow(&EXPONENT.into(), &modulus)
            .to_bytes_le();
        opened.resize(NUMBER_KEY, 0);
        key.extend_from_slice(&opened);
    }
    Blowfish::new_from_slice(&key[..BLOWFISH_KEY]).expect("Blowfish takes a key of 56 bytes")
}
