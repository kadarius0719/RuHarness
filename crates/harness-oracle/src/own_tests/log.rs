//! A run's log: what it printed, its middle left out when it is too long.

/// Most bytes kept: half of them the log's first, half its last.
pub(crate) const MAX_LOG_BYTES: usize = 16 * 1024 * 1024;

/// What a run printed, read as it comes.
#[derive(Debug)]
pub(crate) struct Log {
    half: usize,
    head: Vec<u8>,
    /// The bytes after the head, the oldest dropped once over `half`.
    tail: std::collections::VecDeque<u8>,
    dropped: u64,
}

impl Log {
    /// A log that keeps at most `cap` bytes.
    pub(crate) fn new(cap: usize) -> Log {
        Log {
            half: cap / 2,
            head: Vec::new(),
            tail: std::collections::VecDeque::new(),
            dropped: 0,
        }
    }

    pub(crate) fn push(&mut self, bytes: &[u8]) {
        let (first, rest) = bytes.split_at(bytes.len().min(self.half - self.head.len()));
        self.head.extend_from_slice(first);
        self.tail.extend(rest);
        let over = self.tail.len().saturating_sub(self.half);
        self.tail.drain(..over);
        self.dropped += over as u64;
    }

    /// The log as it is kept, and whether its middle was left out.
    pub(crate) fn finish(self) -> (Vec<u8>, bool) {
        let mut out = self.head;
        if self.dropped > 0 {
            out.extend_from_slice(
                format!(
                    "\n[harness: {} bytes were left out here: a log keeps its first and its last \
                     {} bytes]\n",
                    harness_core::inputs_check::thousands(self.dropped),
                    harness_core::inputs_check::thousands(self.half as u64)
                )
                .as_bytes(),
            );
        }
        out.extend(self.tail);
        (out, self.dropped > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_log_loses_its_middle_and_says_so() {
        let mut log = Log::new(8);
        for part in ["ab", "cdef", "", "gh"] {
            log.push(part.as_bytes());
        }
        assert_eq!(log.finish(), (b"abcdefgh".to_vec(), false));
        let mut log = Log::new(8);
        for part in ["ab", "cdefghi", "j"] {
            log.push(part.as_bytes());
        }
        assert_eq!(
            log.finish(),
            (
                b"abcd\n[harness: 2 bytes were left out here: a log keeps its first and its last \
                  4 bytes]\nghij"
                    .to_vec(),
                true
            )
        );
    }
}
