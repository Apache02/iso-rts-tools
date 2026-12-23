//! Builds synthetic archives for tests.

use blowfish::cipher::BlockCipherEncrypt;

use crate::key::{CIPHER_BLOCK, KEY_BLOCK, cipher};
use crate::{FLAG_CHECKSUM, FLAG_ENCRYPTED, id};

/// Any block whose halves are below the modulus opens to some key, so no private key is needed.
const TEST_KEY_BLOCK: [u8; KEY_BLOCK] = [1; KEY_BLOCK];

/// The forms of an archive's header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// Without flags: the file starts with the count.
    Old,
    Plain,
    /// Only the flag: the digest after the body is left out, as the reader does not look at it.
    Checksum,
    Encrypted,
}

/// An archive with these entries, stored in this order.
pub fn build_mix(form: Form, entries: &[(&str, &[u8])]) -> Vec<u8> {
    let body: Vec<u8> = entries
        .iter()
        .flat_map(|(_, data)| *data)
        .copied()
        .collect();
    let mut index = (entries.len() as u16).to_le_bytes().to_vec();
    index.extend_from_slice(&(body.len() as u32).to_le_bytes());
    let mut offset = 0;
    for (name, data) in entries {
        for value in [id(name), offset, data.len() as u32] {
            index.extend_from_slice(&value.to_le_bytes());
        }
        offset += data.len() as u32;
    }

    let mut out = Vec::new();
    let flags = match form {
        Form::Old => None,
        Form::Plain => Some(0),
        Form::Checksum => Some(FLAG_CHECKSUM),
        Form::Encrypted => Some(FLAG_ENCRYPTED),
    };
    if let Some(flags) = flags {
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&flags.to_le_bytes());
    }
    if form == Form::Encrypted {
        out.extend_from_slice(&TEST_KEY_BLOCK);
        index.resize(index.len().next_multiple_of(CIPHER_BLOCK), 0);
        let cipher = cipher(&TEST_KEY_BLOCK);
        let (blocks, _) = index.as_chunks_mut::<CIPHER_BLOCK>();
        for block in blocks {
            cipher.encrypt_block(block.into());
        }
    }
    out.extend_from_slice(&index);
    out.extend_from_slice(&body);
    out
}
