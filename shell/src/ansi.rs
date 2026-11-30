//! Turns raw console bytes into display text: UTF-8 (decoded across chunk
//! boundaries) without terminal escape sequences.

#[derive(Default)]
pub struct Cleaner {
    pending: Vec<u8>,
    state: State,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum State {
    #[default]
    Text,
    Esc,
    /// CSI: ESC [ ... final byte in 0x40..=0x7e
    Csi,
    /// OSC / DCS: until BEL or ESC \
    Str,
    StrEsc,
    /// ESC ( X : charset selection, one more byte
    Charset,
}

impl Cleaner {
    /// Feed bytes; returns the printable text they complete.
    pub fn push(&mut self, bytes: &[u8]) -> String {
        let mut text = Vec::with_capacity(bytes.len());
        for &b in bytes {
            match self.state {
                State::Text => match b {
                    0x1b => self.state = State::Esc,
                    b'\r' | 0xff | 0x07 | 0x08 => {}
                    _ => text.push(b),
                },
                State::Esc => {
                    self.state = match b {
                        b'[' => State::Csi,
                        b']' | b'P' => State::Str,
                        b'(' | b')' => State::Charset,
                        _ => State::Text, // two-byte escape (ESC M, ESC 7, ...)
                    }
                }
                State::Csi => {
                    if (0x40..=0x7e).contains(&b) {
                        self.state = State::Text;
                    }
                }
                State::Str => match b {
                    0x07 => self.state = State::Text,
                    0x1b => self.state = State::StrEsc,
                    _ => {}
                },
                State::StrEsc => self.state = if b == b'\\' { State::Text } else { State::Str },
                State::Charset => self.state = State::Text,
            }
        }
        // Decode UTF-8, keeping an incomplete trailing sequence for next time.
        self.pending.extend_from_slice(&text);
        let valid = match std::str::from_utf8(&self.pending) {
            Ok(_) => self.pending.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => self.pending.len(), // invalid bytes: lossy below
        };
        let rest = self.pending.split_off(valid);
        let out = String::from_utf8_lossy(&self.pending).replace('\u{fffd}', "");
        self.pending = rest;
        out
    }
}
