//! Reader for the MIX archives of Red Alert 2 and Yuri's Revenge.
//!
//! An archive is an index of `(id, offset, size)` and a body. Names are not stored: an entry is
//! found by the [`id`] of its name. The index may be encrypted, and an entry may be an archive
//! itself. Only the index is kept in memory; entries are read when asked for.

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use blowfish::cipher::BlockCipherDecrypt;

mod key;
#[cfg(feature = "test-util")]
pub mod test_util;

use key::{CIPHER_BLOCK, KEY_BLOCK};

/// A digest follows the body. The reader does not look at it.
#[cfg(feature = "test-util")]
const FLAG_CHECKSUM: u16 = 1;
/// The index is encrypted, and a key block stands before it.
const FLAG_ENCRYPTED: u16 = 2;

/// The zero and the flags before the index of all but the old form.
const FLAGS_SIZE: u64 = 4;
/// Count and body size, before the entries of the index.
const INDEX_HEADER: usize = 6;
const INDEX_ENTRY: usize = 12;

/// Names are padded to a multiple of this before they are hashed.
const NAME_BLOCK: usize = 4;
/// The reflected polynomial of zlib's CRC-32.
const CRC_POLYNOMIAL: u32 = 0xedb8_8320;

/// The id under which an archive holds the file with this name, ignoring ASCII case.
pub fn id(name: &str) -> u32 {
    let mut bytes = name.to_ascii_uppercase().into_bytes();
    let rest = bytes.len() % NAME_BLOCK;
    if rest != 0 {
        let first = bytes[bytes.len() - rest];
        bytes.push(rest as u8);
        bytes.resize(bytes.len() + NAME_BLOCK - 1 - rest, first);
    }
    !bytes.iter().fold(u32::MAX, |crc, &byte| {
        (0..u8::BITS).fold(crc ^ u32::from(byte), |crc, _| {
            (crc >> 1) ^ (CRC_POLYNOMIAL & (crc & 1).wrapping_neg())
        })
    })
}

/// What is wrong with an archive, and where in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixError {
    pub offset: u64,
    pub message: String,
}

impl fmt::Display for MixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "offset {}: {}", self.offset, self.message)
    }
}

impl std::error::Error for MixError {}

fn error(offset: u64, message: impl Into<String>) -> MixError {
    MixError {
        offset,
        message: message.into(),
    }
}

#[derive(Clone)]
enum Source {
    File(Arc<Mutex<File>>),
    Bytes(Arc<[u8]>),
}

/// A part of the source, which reads may not leave.
#[derive(Clone)]
struct Span {
    source: Source,
    start: u64,
    size: u64,
}

impl Span {
    /// The part of this span at `offset`, if it lies inside.
    fn part(&self, offset: u64, size: u64) -> Result<Span, MixError> {
        match offset.checked_add(size) {
            Some(end) if end <= self.size => Ok(Span {
                source: self.source.clone(),
                start: self.start + offset,
                size,
            }),
            _ => Err(error(
                self.start.saturating_add(offset),
                "the archive ends early",
            )),
        }
    }

    fn bytes(&self) -> Result<Vec<u8>, MixError> {
        let too_large = |_| error(self.start, "too large for this computer's memory");
        let size = usize::try_from(self.size).map_err(too_large)?;
        match &self.source {
            Source::Bytes(bytes) => {
                let start = usize::try_from(self.start).map_err(too_large)?;
                Ok(bytes[start..start + size].to_vec())
            }
            Source::File(file) => {
                let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
                let mut bytes = vec![0; size];
                file.seek(SeekFrom::Start(self.start))
                    .and_then(|_| file.read_exact(&mut bytes))
                    .map_err(|e| error(self.start, format!("cannot read: {e}")))?;
                Ok(bytes)
            }
        }
    }

    fn array<const N: usize>(&self, offset: u64) -> Result<[u8; N], MixError> {
        let bytes = self.part(offset, N as u64)?.bytes()?;
        Ok(bytes.try_into().expect("the part has N bytes"))
    }
}

/// An open archive. Clones share the file.
#[derive(Clone)]
pub struct Archive {
    body: Span,
    /// Offset in the body and size of each entry.
    entries: Arc<HashMap<u32, (u32, u32)>>,
}

impl fmt::Debug for Archive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Archive")
            .field("start", &self.body.start)
            .field("entries", &self.len())
            .finish_non_exhaustive()
    }
}

impl Archive {
    /// Opens an archive file and reads its index.
    pub fn open(path: &Path) -> Result<Archive, MixError> {
        let cannot_open = |e: std::io::Error| error(0, format!("cannot open: {e}"));
        let file = File::open(path).map_err(cannot_open)?;
        let size = file.metadata().map_err(cannot_open)?.len();
        Archive::parse(Span {
            source: Source::File(Arc::new(Mutex::new(file))),
            start: 0,
            size,
        })
    }

    /// Reads an archive that is in memory.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Archive, MixError> {
        let size = bytes.len() as u64;
        Archive::parse(Span {
            source: Source::Bytes(bytes.into()),
            start: 0,
            size,
        })
    }

    fn parse(span: Span) -> Result<Archive, MixError> {
        let (index, body_start) = if u16::from_le_bytes(span.array(0)?) != 0 {
            plain_index(&span, 0)?
        } else if u16::from_le_bytes(span.array(2)?) & FLAG_ENCRYPTED == 0 {
            plain_index(&span, FLAGS_SIZE)?
        } else {
            encrypted_index(&span)?
        };
        let word = |entry: &[u8; INDEX_ENTRY], at: usize| {
            u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]])
        };
        let (entries, _) = index[INDEX_HEADER..].as_chunks::<INDEX_ENTRY>();
        let entries = entries
            .iter()
            .map(|entry| (word(entry, 0), (word(entry, 4), word(entry, 8))))
            .collect();
        Ok(Archive {
            body: span.part(body_start, span.size - body_start)?,
            entries: Arc::new(entries),
        })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The ids of the entries, in order.
    pub fn ids(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.entries.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    fn entry(&self, id: u32) -> Option<Result<Span, MixError>> {
        let &(offset, size) = self.entries.get(&id)?;
        Some(self.body.part(offset.into(), size.into()))
    }

    /// The bytes of an entry; `None` when the archive has no such name.
    pub fn read(&self, name: &str) -> Option<Result<Vec<u8>, MixError>> {
        self.read_id(id(name))
    }

    /// Like [`Archive::read`], for an entry whose name is not known.
    pub fn read_id(&self, id: u32) -> Option<Result<Vec<u8>, MixError>> {
        Some(self.entry(id)?.and_then(|span| span.bytes()))
    }

    /// An entry that is an archive itself; `None` when the archive has no such name.
    pub fn nested(&self, name: &str) -> Option<Result<Archive, MixError>> {
        Some(self.entry(id(name))?.and_then(Archive::parse))
    }
}

/// Bytes of an index, from its first two, the count.
fn index_size(count: [u8; 2]) -> usize {
    INDEX_HEADER + INDEX_ENTRY * usize::from(u16::from_le_bytes(count))
}

/// The index at `start` and where the body starts.
fn plain_index(span: &Span, start: u64) -> Result<(Vec<u8>, u64), MixError> {
    let size = index_size(span.array(start)?) as u64;
    Ok((span.part(start, size)?.bytes()?, start + size))
}

fn encrypted_index(span: &Span) -> Result<(Vec<u8>, u64), MixError> {
    let cipher = key::cipher(&span.array::<KEY_BLOCK>(FLAGS_SIZE)?);
    let start = FLAGS_SIZE + KEY_BLOCK as u64;
    let mut first = span.array::<CIPHER_BLOCK>(start)?;
    cipher.decrypt_block((&mut first).into());
    let size = index_size([first[0], first[1]]);
    let stored = size.next_multiple_of(CIPHER_BLOCK);
    let mut index = span.part(start, stored as u64)?.bytes()?;
    let (blocks, _) = index.as_chunks_mut::<CIPHER_BLOCK>();
    for block in blocks {
        cipher.decrypt_block(block.into());
    }
    index.truncate(size);
    Ok((index, start + stored as u64))
}
