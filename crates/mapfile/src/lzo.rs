//! LZO1X decompression, written from the format description.
//!
//! Every read and every back-reference is checked; bad input is an error, never a panic.

use std::fmt;

/// Distance bias of an M1 match that directly follows a literal run.
const M2_MAX_OFFSET: usize = 0x0800;
/// Extra distance of an M4 match.
const M4_BASE: usize = 0x4000;
/// A first byte above this starts the stream with a literal run.
const FIRST_LITERAL_BIAS: u8 = 17;

/// Why decompression failed, and at which input offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LzoError {
    pub offset: usize,
    pub kind: LzoErrorKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LzoErrorKind {
    /// The input ended before the end marker.
    Truncated,
    /// A match points before the start of the output.
    BadDistance,
    /// The output would grow past the expected length.
    OutputOverrun,
    /// The stream ended with a different output length, or with a malformed end marker.
    LengthMismatch,
}

impl fmt::Display for LzoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            LzoErrorKind::Truncated => "input ends early",
            LzoErrorKind::BadDistance => "match points before the start",
            LzoErrorKind::OutputOverrun => "output longer than expected",
            LzoErrorKind::LengthMismatch => "output length does not match",
        };
        write!(f, "LZO: {what} at offset {}", self.offset)
    }
}

impl std::error::Error for LzoError {}

struct Decoder<'a> {
    src: &'a [u8],
    ip: usize,
    out: Vec<u8>,
    out_len: usize,
}

/// What the decoder does next.
enum Step {
    /// Read an instruction that may start a literal run.
    Instruction,
    /// Read an instruction right after a literal run.
    AfterLiteral,
    /// Read a match instruction.
    Match(u8),
}

impl Decoder<'_> {
    fn error(&self, kind: LzoErrorKind) -> LzoError {
        LzoError {
            offset: self.ip,
            kind,
        }
    }

    fn byte(&mut self) -> Result<u8, LzoError> {
        let b = *self
            .src
            .get(self.ip)
            .ok_or_else(|| self.error(LzoErrorKind::Truncated))?;
        self.ip += 1;
        Ok(b)
    }

    fn u16le(&mut self) -> Result<usize, LzoError> {
        let low = self.byte()? as usize;
        let high = self.byte()? as usize;
        Ok(low | high << 8)
    }

    /// A length whose short field was zero: runs of zero bytes add 255 each.
    fn long_length(&mut self, base: usize) -> Result<usize, LzoError> {
        let mut length = base;
        loop {
            match self.byte()? {
                0 => length += 255,
                b => return Ok(length + b as usize),
            }
        }
    }

    fn literals(&mut self, count: usize) -> Result<(), LzoError> {
        let end = self.ip + count;
        if end > self.src.len() {
            return Err(self.error(LzoErrorKind::Truncated));
        }
        if self.out.len() + count > self.out_len {
            return Err(self.error(LzoErrorKind::OutputOverrun));
        }
        self.out.extend_from_slice(&self.src[self.ip..end]);
        self.ip = end;
        Ok(())
    }

    /// Copies `count` bytes from `back` bytes before the end of the output.
    fn copy_match(&mut self, back: usize, count: usize) -> Result<(), LzoError> {
        if back == 0 || back > self.out.len() {
            return Err(self.error(LzoErrorKind::BadDistance));
        }
        if self.out.len() + count > self.out_len {
            return Err(self.error(LzoErrorKind::OutputOverrun));
        }
        let start = self.out.len() - back;
        for i in 0..count {
            let b = self.out[start + i];
            self.out.push(b);
        }
        Ok(())
    }

    /// Copies the 0–3 literals a match carries in its low bits, then picks the next step.
    fn trailing(&mut self, state: u8) -> Result<Step, LzoError> {
        let count = (state & 3) as usize;
        if count == 0 {
            return Ok(Step::Instruction);
        }
        self.literals(count)?;
        Ok(Step::Match(self.byte()?))
    }

    fn run(mut self) -> Result<Vec<u8>, LzoError> {
        let first = *self
            .src
            .first()
            .ok_or_else(|| self.error(LzoErrorKind::Truncated))?;
        let mut step = if first > FIRST_LITERAL_BIAS {
            self.ip = 1;
            let count = (first - FIRST_LITERAL_BIAS) as usize;
            self.literals(count)?;
            if count < 4 {
                Step::Match(self.byte()?)
            } else {
                Step::AfterLiteral
            }
        } else {
            Step::Instruction
        };
        loop {
            step = match step {
                Step::Instruction => {
                    let t = self.byte()?;
                    if t >= 16 {
                        Step::Match(t)
                    } else {
                        let count = if t == 0 {
                            self.long_length(15)?
                        } else {
                            t as usize
                        };
                        self.literals(count + 3)?;
                        Step::AfterLiteral
                    }
                }
                Step::AfterLiteral => {
                    let t = self.byte()?;
                    if t >= 16 {
                        Step::Match(t)
                    } else {
                        let far = self.byte()? as usize;
                        let back = 1 + M2_MAX_OFFSET + (t as usize >> 2) + (far << 2);
                        self.copy_match(back, 3)?;
                        self.trailing(t)?
                    }
                }
                Step::Match(t) => {
                    if t >= 64 {
                        let far = self.byte()? as usize;
                        let back = 1 + ((t as usize >> 2) & 7) + (far << 3);
                        self.copy_match(back, (t as usize >> 5) + 1)?;
                        self.trailing(t)?
                    } else if t >= 32 {
                        let short = (t & 31) as usize;
                        let count = if short == 0 {
                            self.long_length(31)?
                        } else {
                            short
                        };
                        let distance = self.u16le()?;
                        self.copy_match(1 + (distance >> 2), count + 2)?;
                        self.trailing(distance as u8)?
                    } else if t >= 16 {
                        let short = (t & 7) as usize;
                        let count = if short == 0 {
                            self.long_length(7)?
                        } else {
                            short
                        };
                        let distance = self.u16le()?;
                        let back = ((t as usize & 8) << 11) + (distance >> 2);
                        if back == 0 {
                            return self.finish(count);
                        }
                        self.copy_match(back + M4_BASE, count + 2)?;
                        self.trailing(distance as u8)?
                    } else {
                        let far = self.byte()? as usize;
                        let back = 1 + (t as usize >> 2) + (far << 2);
                        self.copy_match(back, 2)?;
                        self.trailing(t)?
                    }
                }
            };
        }
    }

    /// Checks the end marker and the output length.
    fn finish(self, marker_length: usize) -> Result<Vec<u8>, LzoError> {
        if marker_length != 1 || self.out.len() != self.out_len {
            return Err(self.error(LzoErrorKind::LengthMismatch));
        }
        Ok(self.out)
    }
}

/// Decompresses an LZO1X stream that must produce exactly `out_len` bytes.
pub fn decompress(src: &[u8], out_len: usize) -> Result<Vec<u8>, LzoError> {
    Decoder {
        src,
        ip: 0,
        out: Vec::with_capacity(out_len),
        out_len,
    }
    .run()
}
