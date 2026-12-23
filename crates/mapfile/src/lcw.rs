//! Format80 (LCW) decompression, as in the overlay packs of map files; written from the format
//! description.
//!
//! Commands, by their first byte `c`:
//! - `c < 0x80`: copy `((c >> 4) & 7) + 3` bytes from `((c & 0x0f) << 8) | next` bytes back;
//! - `0x80`: end of stream; `0x81..=0xBF`: `c & 0x3f` literal bytes;
//! - `0xC0..=0xFD`: copy `(c & 0x3f) + 3` bytes from an absolute output position (`u16`);
//! - `0xFE`: a `u16` count of one byte; `0xFF`: copy a `u16` count from a `u16` position.
//!
//! Copies go byte by byte and may overlap what they write. Every read and every reference is
//! checked; bad input is an error, never a panic.

use std::fmt;

const END: u8 = 0x80;
const FILL: u8 = 0xFE;
const LONG_COPY: u8 = 0xFF;
/// Commands from here up (below `FILL`) are short absolute copies.
const SHORT_COPY: u8 = 0xC0;
/// Bytes added to the count of relative and short absolute copies.
const COPY_BIAS: usize = 3;

/// Why decompression failed, and at which input offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LcwError {
    pub offset: usize,
    pub kind: LcwErrorKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LcwErrorKind {
    /// The input ended in the middle of a command.
    Truncated,
    /// A copy reads before the start or at or past the end of the output.
    BadReference,
    /// The output would grow past the expected length.
    OutputOverrun,
    /// The stream ended with a different output length.
    LengthMismatch,
}

impl fmt::Display for LcwError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            LcwErrorKind::Truncated => "input ends inside a command",
            LcwErrorKind::BadReference => "copy reads outside the output",
            LcwErrorKind::OutputOverrun => "output longer than expected",
            LcwErrorKind::LengthMismatch => "output length does not match",
        };
        write!(f, "LCW: {what} at offset {}", self.offset)
    }
}

impl std::error::Error for LcwError {}

struct Decoder<'a> {
    src: &'a [u8],
    ip: usize,
    /// Input offset of the command being decoded, for errors.
    command: usize,
    out: Vec<u8>,
    out_len: usize,
}

impl Decoder<'_> {
    fn error(&self, kind: LcwErrorKind) -> LcwError {
        LcwError {
            offset: self.command,
            kind,
        }
    }

    fn byte(&mut self) -> Result<u8, LcwError> {
        let value = *self
            .src
            .get(self.ip)
            .ok_or_else(|| self.error(LcwErrorKind::Truncated))?;
        self.ip += 1;
        Ok(value)
    }

    fn word(&mut self) -> Result<usize, LcwError> {
        let low = self.byte()?;
        let high = self.byte()?;
        Ok(usize::from(u16::from_le_bytes([low, high])))
    }

    fn room(&self, count: usize) -> Result<(), LcwError> {
        if self.out.len() + count > self.out_len {
            return Err(self.error(LcwErrorKind::OutputOverrun));
        }
        Ok(())
    }

    /// Copies `count` bytes starting at output position `from`, byte by byte.
    fn copy(&mut self, from: usize, count: usize) -> Result<(), LcwError> {
        if from >= self.out.len() {
            return Err(self.error(LcwErrorKind::BadReference));
        }
        self.room(count)?;
        for index in from..from + count {
            let value = self.out[index];
            self.out.push(value);
        }
        Ok(())
    }

    fn literal(&mut self, count: usize) -> Result<(), LcwError> {
        let bytes = self
            .src
            .get(self.ip..self.ip + count)
            .ok_or_else(|| self.error(LcwErrorKind::Truncated))?;
        self.room(count)?;
        self.out.extend_from_slice(bytes);
        self.ip += count;
        Ok(())
    }

    /// Decodes one command; `false` at the end marker.
    fn step(&mut self) -> Result<bool, LcwError> {
        self.command = self.ip;
        let c = self.byte()?;
        match c {
            END => return Ok(false),
            0..END => {
                let count = usize::from((c >> 4) & 7) + COPY_BIAS;
                let distance = (usize::from(c & 0x0f) << 8) | usize::from(self.byte()?);
                if distance == 0 || distance > self.out.len() {
                    return Err(self.error(LcwErrorKind::BadReference));
                }
                self.copy(self.out.len() - distance, count)?;
            }
            0x81..SHORT_COPY => self.literal(usize::from(c & 0x3f))?,
            FILL => {
                let count = self.word()?;
                let value = self.byte()?;
                self.room(count)?;
                self.out.resize(self.out.len() + count, value);
            }
            LONG_COPY => {
                let count = self.word()?;
                let from = self.word()?;
                self.copy(from, count)?;
            }
            SHORT_COPY..FILL => {
                let count = usize::from(c & 0x3f) + COPY_BIAS;
                let from = self.word()?;
                self.copy(from, count)?;
            }
        }
        Ok(true)
    }
}

/// Decompresses `src` into exactly `out_len` bytes. The stream ends at the end marker or at the
/// end of the input.
pub fn decompress(src: &[u8], out_len: usize) -> Result<Vec<u8>, LcwError> {
    let mut decoder = Decoder {
        src,
        ip: 0,
        command: 0,
        out: Vec::with_capacity(out_len),
        out_len,
    };
    while decoder.ip < src.len() {
        if !decoder.step()? {
            break;
        }
    }
    if decoder.out.len() != out_len {
        decoder.command = decoder.ip;
        return Err(decoder.error(LcwErrorKind::LengthMismatch));
    }
    Ok(decoder.out)
}
