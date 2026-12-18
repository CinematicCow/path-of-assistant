//! A bounded byte-to-line buffer for CLI output.
//!
//! CLI output arrives in arbitrary chunks. Bytes are buffered until a newline,
//! then decoded as one line. UTF-8 sequences split across chunks therefore
//! survive. The buffer is capped at the original 16 MB read limit.

/// The original asyncio read limit: 16 MB for one stream line.
pub const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;

/// Buffers stream bytes and returns complete lines.
#[derive(Debug)]
pub struct LineBuffer {
    buffer: Vec<u8>,
    max_bytes: usize,
    overflowed: bool,
}

impl LineBuffer {
    /// A buffer with the 16 MB limit.
    pub fn new() -> Self {
        Self::with_limit(MAX_LINE_BYTES)
    }

    /// A buffer with a custom limit, for tests.
    pub fn with_limit(max_bytes: usize) -> Self {
        assert!(max_bytes > 0, "line limit must be positive");
        Self {
            buffer: Vec::new(),
            max_bytes,
            overflowed: false,
        }
    }

    /// Append bytes and return every complete line.
    ///
    /// Once one line exceeds the limit the buffer is dropped and `overflowed`
    /// stays set. Later bytes are ignored until the caller aborts the turn.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        let mut start = 0;
        while let Some(offset) = bytes[start..].iter().position(|byte| *byte == b'\n') {
            let end = start + offset;
            self.append(&bytes[start..end]);
            if !self.overflowed {
                let line = String::from_utf8_lossy(&self.buffer).into_owned();
                lines.push(line);
            }
            self.buffer.clear();
            start = end + 1;
        }
        self.append(&bytes[start..]);
        debug_assert!(self.buffer.len() <= self.max_bytes || self.overflowed);
        lines
    }

    /// The trailing line without a newline, at end of stream.
    ///
    /// Returns `None` when there is nothing buffered or the limit was exceeded.
    pub fn finish(&mut self) -> Option<String> {
        if self.overflowed || self.buffer.is_empty() {
            return None;
        }
        let line = String::from_utf8_lossy(&self.buffer).into_owned();
        self.buffer.clear();
        debug_assert!(self.buffer.is_empty());
        Some(line)
    }

    /// True once a line exceeded the limit. Clears the flag.
    pub fn take_overflowed(&mut self) -> bool {
        core::mem::take(&mut self.overflowed)
    }

    /// Bytes currently buffered for the next line.
    pub fn buffered_len(&self) -> usize {
        self.buffer.len()
    }

    /// Append one segment, or drop it when it would exceed the limit.
    fn append(&mut self, bytes: &[u8]) {
        if self.overflowed || bytes.is_empty() {
            return;
        }
        if self.buffer.len() + bytes.len() > self.max_bytes {
            self.buffer.clear();
            self.overflowed = true;
            return;
        }
        self.buffer.extend_from_slice(bytes);
    }
}

impl Default for LineBuffer {
    fn default() -> Self {
        Self::new()
    }
}
