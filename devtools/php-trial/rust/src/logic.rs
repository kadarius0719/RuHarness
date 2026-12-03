//! Safe Rust only (the module is `#[forbid(unsafe_code)]` in lib.rs).

// ---------------------------------------------------------------------------------------------
// Part B: tiny bodies, so a call measures the crossing and not the work.

/// Sum of the bytes, so every byte is really read.
pub fn sum_bytes(s: &[u8]) -> i64 {
    s.iter().map(|&b| b as i64).sum()
}

/// Writes `s` reversed into `out`; returns the length written (`s.len()`), or `None` if it
/// does not fit.
pub fn reverse_into(s: &[u8], out: &mut [u8]) -> Option<usize> {
    let dst = out.get_mut(..s.len())?;
    for (d, &b) in dst.iter_mut().zip(s.iter().rev()) {
        *d = b;
    }
    Some(s.len())
}

/// `[1, 22, 333]` → `"1,22,333"`, appended to `out`.
pub fn ints_to_str(nums: &[i64], out: &mut Vec<u8>) {
    for (i, n) in nums.iter().enumerate() {
        if i > 0 {
            out.push(b',');
        }
        out.extend_from_slice(n.to_string().as_bytes());
    }
}

/// `"1,22,333"` → `[1, 22, 333]` written into `out`; returns how many, or `None` on a bad
/// number or too many for `out`.
pub fn str_to_ints(s: &[u8], out: &mut [i64]) -> Option<usize> {
    if s.is_empty() {
        return Some(0);
    }
    let mut n = 0;
    for part in s.split(|&b| b == b',') {
        let v: i64 = std::str::from_utf8(part).ok()?.parse().ok()?;
        *out.get_mut(n)? = v;
        n += 1;
    }
    Some(n)
}

// ---------------------------------------------------------------------------------------------
// Part D: the hashids algorithm, translated from vinkla/hashids 5.x `src/Hashids.php`, for
// single-byte (ASCII) alphabets and salts and numbers 0..=i64::MAX. Anything outside that is
// reported as `Unsupported`, and the PHP wrapper then calls the PHP class instead.

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The PHP constructor would throw this message.
    Invalid(&'static str),
    /// Outside what this core handles; the caller falls back to PHP.
    Unsupported,
}

pub struct Hashids {
    salt: Vec<u8>,
    min_len: usize,
    alphabet: Vec<u8>,
    seps: Vec<u8>,
    guards: Vec<u8>,
}

const GUARD_DIV: f64 = 12.0;
const SEP_DIV: f64 = 3.5;
const SEPS: &[u8] = b"cfhistuCFHISTU";

/// PHP's `shuffle` (without its memo table): a salt-driven Fisher-Yates over the bytes.
fn shuffle(alphabet: &mut [u8], salt: &[u8]) {
    if salt.is_empty() {
        return;
    }
    let mut p: usize = 0;
    let mut v: usize = 0;
    let mut i = alphabet.len();
    while i > 1 {
        i -= 1;
        v %= salt.len();
        let int = salt[v] as usize;
        p += int;
        let j = (int + v + p) % i;
        alphabet.swap(i, j);
        v += 1;
    }
}

impl Hashids {
    pub fn new(salt: &[u8], min_len: i64, alphabet: &[u8]) -> Result<Hashids, Error> {
        if !salt.is_ascii() || !alphabet.is_ascii() || min_len < 0 {
            return Err(Error::Unsupported);
        }
        let mut uniq: Vec<u8> = Vec::new();
        for &b in alphabet {
            if !uniq.contains(&b) {
                uniq.push(b);
            }
        }
        if uniq.len() < 16 {
            return Err(Error::Invalid("The Hashids alphabet must contain at least 16 unique characters."));
        }
        if uniq.contains(&b' ') {
            return Err(Error::Invalid("The Hashids alphabet can't contain spaces."));
        }
        let mut seps: Vec<u8> = SEPS.iter().copied().filter(|b| uniq.contains(b)).collect();
        let mut alpha: Vec<u8> = uniq.iter().copied().filter(|b| !SEPS.contains(b)).collect();
        shuffle(&mut seps, salt);

        if seps.is_empty() || (alpha.len() as f64 / seps.len() as f64) > SEP_DIV {
            let seps_len = (alpha.len() as f64 / SEP_DIV).ceil() as usize;
            if seps_len > seps.len() {
                let diff = seps_len - seps.len();
                let diff = diff.min(alpha.len());
                seps.extend_from_slice(&alpha[..diff]);
                alpha.drain(..diff);
            }
        }
        shuffle(&mut alpha, salt);
        let guard_count = (alpha.len() as f64 / GUARD_DIV).ceil() as usize;
        let guards;
        if alpha.len() < 3 {
            let g = guard_count.min(seps.len());
            guards = seps[..g].to_vec();
            seps.drain(..g);
        } else {
            let g = guard_count.min(alpha.len());
            guards = alpha[..g].to_vec();
            alpha.drain(..g);
        }
        if alpha.is_empty() || seps.is_empty() || guards.is_empty() {
            return Err(Error::Unsupported);
        }
        Ok(Hashids { salt: salt.to_vec(), min_len: min_len as usize, alphabet: alpha, seps, guards })
    }

    /// Appends the id to `out`. Negative numbers give "" as in PHP (`ctype_digit` fails).
    pub fn encode(&self, numbers: &[i64], out: &mut Vec<u8>) {
        if numbers.is_empty() || numbers.iter().any(|&n| n < 0) {
            return;
        }
        let start = out.len();
        let mut alphabet = self.alphabet.clone();
        let alen = alphabet.len();
        let mut hash_int: u64 = 0;
        for (i, &n) in numbers.iter().enumerate() {
            hash_int += (n as u64) % (i as u64 + 100);
        }
        let lottery = alphabet[(hash_int % alen as u64) as usize];
        out.push(lottery);
        let mut key: Vec<u8> = Vec::with_capacity(1 + self.salt.len() + alen);
        let mut digits = [0u8; 64];
        for (i, &n) in numbers.iter().enumerate() {
            key.clear();
            key.push(lottery);
            key.extend_from_slice(&self.salt);
            key.extend_from_slice(&alphabet);
            key.truncate(alen);
            shuffle(&mut alphabet, &key);
            // hash(): least significant digit last.
            let mut x = n as u64;
            let mut k = digits.len();
            loop {
                k -= 1;
                digits[k] = alphabet[(x % alen as u64) as usize];
                x /= alen as u64;
                if x == 0 {
                    break;
                }
            }
            let last_first = digits[k];
            out.extend_from_slice(&digits[k..]);
            if i + 1 < numbers.len() {
                let m = (n as u64) % (last_first as u64 + i as u64);
                out.push(self.seps[(m % self.seps.len() as u64) as usize]);
            }
        }

        let glen = self.guards.len() as u64;
        if out.len() - start < self.min_len {
            let gi = (hash_int + out[start] as u64) % glen;
            out.insert(start, self.guards[gi as usize]);
            if out.len() - start < self.min_len {
                let gi = (hash_int + out[start + 2] as u64) % glen;
                out.push(self.guards[gi as usize]);
            }
        }
        let half = alen / 2;
        while out.len() - start < self.min_len {
            let salt = alphabet.clone();
            shuffle(&mut alphabet, &salt);
            let mut ret: Vec<u8> = Vec::with_capacity(out.len() - start + alen);
            ret.extend_from_slice(&alphabet[half..]);
            ret.extend_from_slice(&out[start..]);
            ret.extend_from_slice(&alphabet[..half]);
            let excess = ret.len().saturating_sub(self.min_len);
            out.truncate(start);
            if excess > 0 {
                let from = excess / 2;
                out.extend_from_slice(&ret[from..from + self.min_len]);
            } else {
                out.extend_from_slice(&ret);
            }
        }
    }

    /// Decodes into `out`. `Ok(empty)` is PHP's `[]`; `Unsupported` means "ask PHP" (a
    /// character outside the alphabet, or a number above i64::MAX, which PHP returns as a string).
    pub fn decode(&self, hash: &[u8], out: &mut Vec<i64>) -> Result<(), Error> {
        let start = out.len();
        let hash = php_trim(hash);
        if hash.is_empty() || hash == b"0" {
            return Ok(());
        }
        if !hash.is_ascii() {
            return Err(Error::Unsupported);
        }
        let parts: Vec<&[u8]> = hash.split(|b| *b == b' ' || self.guards.contains(b)).collect();
        let idx = if parts.len() == 2 || parts.len() == 3 { 1 } else { 0 };
        let breakdown = parts[idx];
        if breakdown.is_empty() {
            return Ok(());
        }
        let lottery = breakdown[0];
        let mut alphabet = self.alphabet.clone();
        let alen = alphabet.len();
        let mut key: Vec<u8> = Vec::with_capacity(1 + self.salt.len() + alen);
        for sub in breakdown[1..].split(|b| self.seps.contains(b)) {
            key.clear();
            key.push(lottery);
            key.extend_from_slice(&self.salt);
            key.extend_from_slice(&alphabet);
            key.truncate(alen);
            shuffle(&mut alphabet, &key);
            let mut number: i64 = 0;
            for &c in sub {
                let pos = alphabet.iter().position(|&a| a == c).ok_or(Error::Unsupported)?;
                number = number
                    .checked_mul(alen as i64)
                    .and_then(|x| x.checked_add(pos as i64))
                    .ok_or(Error::Unsupported)?;
            }
            out.push(number);
        }
        let mut again = Vec::with_capacity(hash.len());
        self.encode(&out[start..], &mut again);
        if again != hash {
            out.truncate(start);
        }
        Ok(())
    }
}

/// PHP's `trim()` default set: " \t\n\r\0\x0B".
fn php_trim(s: &[u8]) -> &[u8] {
    let ws = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0B);
    let a = s.iter().position(|b| !ws(b)).unwrap_or(s.len());
    let z = s.iter().rposition(|b| !ws(b)).map_or(a, |p| p + 1);
    &s[a..z]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(h: &Hashids, n: &[i64]) -> String {
        let mut v = Vec::new();
        h.encode(n, &mut v);
        String::from_utf8(v).unwrap()
    }

    #[test]
    fn library_default_vectors() {
        let h = Hashids::new(b"", 0, b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890").unwrap();
        assert_eq!(enc(&h, &[0]), "gY");
        assert_eq!(enc(&h, &[1, 2, 3]), "o2fXhV");
        assert_eq!(enc(&h, &[9007199254740991]), "lEW77X7g527");
        let mut d = Vec::new();
        h.decode(b"o2fXhV", &mut d).unwrap();
        assert_eq!(d, vec![1, 2, 3]);
    }

    #[test]
    fn library_custom_vectors() {
        let h = Hashids::new(b"this is my salt", 30, b"xzal86grmb4jhysfoqp3we7291kuct5iv0nd").unwrap();
        assert_eq!(enc(&h, &[1, 2, 3]), "18apy3wlqkjvd5h1id7mn5ore2d06b");
        assert_eq!(enc(&h, &[0]), "nej1m3d5a6yn875e7gr9kbwpqol02q");
        let s = Hashids::new(b"this is my salt", 0, b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890").unwrap();
        assert_eq!(enc(&s, &[i64::MAX]), "jvNx4BjM5KYjv");
    }
}
