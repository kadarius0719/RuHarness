//! vinkla/hashids 5.x (`src/Hashids.php`, clone 5f18db1) translated whole into safe Rust. The
//! contract is what the PHP does, quirks included; each step names the PHP it reproduces.
//!
//! Strings are handled as Unicode code points (`u32`), as the PHP's `mb_*` functions handle
//! UTF-8. One PHP helper does not work on code points: `multiByteSplit` splits with
//! `/(?!^)(?=.)/u`, and `.` does not match "\n", so a newline sticks to the character before
//! it. Where that matters (a newline in the salt or the alphabet, where the PHP then indexes
//! past its arrays and prints warnings) the constructor answers `Fallback` and the PHP class
//! takes over; in an id being decoded it is reproduced (`unhash`).
//!
//! Numbers: the PHP does its arithmetic on decimal strings through bcmath, so any size works;
//! here a number is a `u64` or, above that, a [`big::Big`]. One step uses PHP's own `%`
//! operator instead (`$number %= ...`), which turns a number above PHP_INT_MAX into
//! PHP_INT_MAX (and prints a deprecation notice the PHP side reproduces): `capped_i64`.

pub mod big;

use big::Big;

pub const DEFAULT_ALPHABET: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890";
const GUARD_DIV: f64 = 12.0;
const SEP_DIV: f64 = 3.5;
const SEPS: &str = "cfhistuCFHISTU";
const NL: u32 = b'\n' as u32;
const I64_MAX: u64 = i64::MAX as u64;

/// A non-negative integer as hashids sees one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Num {
    Small(u64),
    /// Always above u64::MAX.
    Big(Big),
}

impl Num {
    /// Digits only (what `ctype_digit` accepted), leading zeros allowed.
    pub fn from_decimal(d: &[u8]) -> Option<Num> {
        if d.len() <= 19 {
            if d.is_empty() || !d.iter().all(u8::is_ascii_digit) {
                return None;
            }
            return Some(Num::Small(d.iter().fold(0u64, |v, c| v * 10 + u64::from(c - b'0'))));
        }
        Some(Num::from_big(Big::from_decimal(d)?))
    }

    fn from_big(b: Big) -> Num {
        match b.to_u128() {
            Some(v) if v <= u128::from(u64::MAX) => Num::Small(v as u64),
            _ => Num::Big(b),
        }
    }

    /// bcmod($n, $d) for $d > 0.
    fn rem(&self, d: u64) -> u64 {
        match self {
            Num::Small(v) => v % d,
            Num::Big(b) => b.rem_small(d),
        }
    }

    /// The value PHP's `%` operator sees: the number, or PHP_INT_MAX if it is above it
    /// (PHP converts the "float-string" with saturation).
    fn capped_i64(&self) -> u64 {
        match self {
            Num::Small(v) => (*v).min(I64_MAX),
            Num::Big(_) => I64_MAX,
        }
    }

    /// Above PHP_INT_MAX: PHP's decode returns it as a string, not an int.
    pub fn above_i64(&self) -> bool {
        match self {
            Num::Small(v) => *v > I64_MAX,
            Num::Big(_) => true,
        }
    }

    pub fn write_decimal(&self, out: &mut Vec<u8>) {
        match self {
            Num::Small(v) => out.extend_from_slice(v.to_string().as_bytes()),
            Num::Big(b) => b.write_decimal(out),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum NewError {
    /// InvalidArgumentException 'The Hashids alphabet must contain at least 16 unique characters.'
    TooShort,
    /// InvalidArgumentException 'The Hashids alphabet can\'t contain spaces.'
    Space,
    /// Outside what this translation reproduces (a newline in the salt or alphabet, or a
    /// degenerate split): the PHP class takes the object.
    Fallback,
}

/// encode's two ways to throw DivisionByZeroError('Modulo by zero'), possible only with
/// caller-chosen array keys (the PHP uses the key, not the position, in two divisors).
#[derive(Debug, PartialEq, Eq)]
pub enum EncodeError {
    /// In the first loop (`bcmod($number, $i + 100)`), before anything else happens.
    First,
    /// In the main loop (`$number %= (mb_ord($last) + $i)`) at this position.
    Main { at: usize },
}

pub struct Hashids {
    salt: Vec<u32>,
    min_len: i64,
    alphabet: Vec<u32>,
    seps: Vec<u32>,
    guards: Vec<u32>,
}

/// Scratch buffers, kept between calls so a call allocates nothing once warm.
#[derive(Default)]
pub struct Work {
    alphabet: Vec<u32>,
    key: Vec<u32>,
    digits: Vec<u32>,
    tmp: Vec<u32>,
    chars: Vec<u32>,
    again: Vec<u32>,
}

/// `shuffle()`: the salt-driven swap walk (the PHP's memo table changes nothing observable).
fn shuffle(alphabet: &mut [u32], salt: &[u32]) {
    if salt.is_empty() {
        return;
    }
    let mut p: u64 = 0;
    let mut v: usize = 0;
    let mut i = alphabet.len();
    while i > 1 {
        i -= 1;
        v %= salt.len();
        let int = u64::from(salt[v]);
        p += int;
        let j = ((int + v as u64 + p) % i as u64) as usize;
        alphabet.swap(i, j);
        v += 1;
    }
}

/// `hash()`: the number's digits in the alphabet's base, most significant first, into `out`.
fn hash_into(n: &Num, alphabet: &[u32], out: &mut Vec<u32>) {
    out.clear();
    let alen = alphabet.len() as u64;
    let mut x = match n {
        Num::Small(v) => *v,
        Num::Big(b) => {
            let mut b = b.clone();
            loop {
                let r = b.div_small(alen);
                out.push(alphabet[r as usize]);
                if let Some(v) = b.to_u128().filter(|v| *v <= u128::from(u64::MAX)) {
                    break v as u64;
                }
            }
        }
    };
    // PHP: do { ... } while ($input > 0), so zero gives one digit; a Big that shrank to
    // exactly zero has already given all its digits.
    if !(matches!(n, Num::Big(_)) && x == 0) {
        loop {
            out.push(alphabet[(x % alen) as usize]);
            x /= alen;
            if x == 0 {
                break;
            }
        }
    }
    out.reverse();
}

fn chars(s: &str) -> Vec<u32> {
    s.chars().map(u32::from).collect()
}

/// Appends code points as UTF-8.
pub fn push_utf8(cps: &[u32], out: &mut Vec<u8>) {
    for &c in cps {
        if c < 0x80 {
            out.push(c as u8);
        } else {
            let ch = char::from_u32(c).unwrap_or('\u{FFFD}');
            let mut b = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut b).as_bytes());
        }
    }
}

/// PHP's `trim()` default set: " \t\n\r\0\x0B".
fn php_trim(s: &[u8]) -> &[u8] {
    let ws = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0B);
    let a = s.iter().position(|b| !ws(b)).unwrap_or(s.len());
    let z = s.iter().rposition(|b| !ws(b)).map_or(a, |p| p + 1);
    &s[a..z]
}

/// What `decode` found: the values PHP returns (empty = `[]`), and the values above
/// PHP_INT_MAX that PHP's re-encode check fed to its `%` operator (each may print the
/// "Implicit conversion from float-string" deprecation; the PHP side replays them).
#[derive(Default)]
pub struct Decoded {
    pub values: Vec<Num>,
    pub notices: Vec<Num>,
}

impl Hashids {
    /// The constructor, after the PHP side has run `mb_convert_encoding` on both strings (so
    /// they are UTF-8) and checked for a math extension.
    pub fn new(salt: &str, min_len: i64, alphabet: &str) -> Result<Hashids, NewError> {
        let salt = chars(salt);
        let given = chars(alphabet);
        if salt.contains(&NL) || given.contains(&NL) {
            return Err(NewError::Fallback);
        }
        // array_unique(multiByteSplit(...)): first occurrence kept.
        let mut uniq: Vec<u32> = Vec::with_capacity(given.len());
        for c in given {
            if !uniq.contains(&c) {
                uniq.push(c);
            }
        }
        if uniq.len() < 16 {
            return Err(NewError::TooShort);
        }
        if uniq.contains(&u32::from(b' ')) {
            return Err(NewError::Space);
        }
        let sep_chars = chars(SEPS);
        let mut seps: Vec<u32> = sep_chars.iter().copied().filter(|c| uniq.contains(c)).collect();
        let mut alpha: Vec<u32> = uniq.iter().copied().filter(|c| !sep_chars.contains(c)).collect();
        shuffle(&mut seps, &salt);

        if seps.is_empty() || (alpha.len() as f64 / seps.len() as f64) > SEP_DIV {
            let seps_len = (alpha.len() as f64 / SEP_DIV).ceil() as usize;
            if seps_len > seps.len() {
                let diff = (seps_len - seps.len()).min(alpha.len());
                seps.extend_from_slice(&alpha[..diff]);
                alpha.drain(..diff);
            }
        }
        shuffle(&mut alpha, &salt);
        let guard_count = (alpha.len() as f64 / GUARD_DIV).ceil() as usize;
        let guards: Vec<u32>;
        if alpha.len() < 3 {
            let g = guard_count.min(seps.len());
            guards = seps.drain(..g).collect();
        } else {
            let g = guard_count.min(alpha.len());
            guards = alpha.drain(..g).collect();
        }
        if alpha.is_empty() || seps.is_empty() || guards.is_empty() {
            return Err(NewError::Fallback);
        }
        Ok(Hashids { salt, min_len, alphabet: alpha, seps, guards })
    }

    /// `encode()` after the PHP side has checked every value with `ctype_digit`. `keys` are
    /// the array's keys when it is not a list (the PHP uses `$i` in two divisors and in
    /// `$i + 1 < $numbersSize`); `None` means 0, 1, 2, ... The id is appended to `out`.
    pub fn encode(&self, nums: &[Num], keys: Option<&[i64]>, w: &mut Work, out: &mut Vec<u32>) -> Result<(), EncodeError> {
        let size = nums.len();
        if size == 0 {
            return Ok(());
        }
        let key_of = |p: usize| keys.map_or(p as i64, |k| k[p]);
        let alen = self.alphabet.len();
        let mut hash_int: u64 = 0;
        for (p, n) in nums.iter().enumerate() {
            let d = key_of(p) + 100;
            if d == 0 {
                return Err(EncodeError::First);
            }
            hash_int += n.rem(d.unsigned_abs());
        }
        w.alphabet.clear();
        w.alphabet.extend_from_slice(&self.alphabet);
        let lottery = w.alphabet[(hash_int % alen as u64) as usize];
        let start = out.len();
        out.push(lottery);
        for (p, n) in nums.iter().enumerate() {
            // mb_substr($lottery . $this->salt . $alphabet, 0, mb_strlen($alphabet))
            w.key.clear();
            w.key.push(lottery);
            w.key.extend_from_slice(&self.salt);
            w.key.extend_from_slice(&w.alphabet);
            w.key.truncate(alen);
            shuffle(&mut w.alphabet, &w.key);
            hash_into(n, &w.alphabet, &mut w.digits);
            let last = w.digits[0];
            out.extend_from_slice(&w.digits);
            let k = key_of(p);
            if k + 1 < size as i64 {
                let d = i64::from(last as i32) + k;
                if d == 0 {
                    return Err(EncodeError::Main { at: p });
                }
                let r = n.capped_i64() % d.unsigned_abs();
                out.push(self.seps[(r % self.seps.len() as u64) as usize]);
            }
        }

        let glen = self.guards.len() as u64;
        let len = |o: &Vec<u32>| (o.len() - start) as i64;
        if len(out) < self.min_len {
            let gi = (hash_int + u64::from(out[start])) % glen;
            out.insert(start, self.guards[gi as usize]);
            if len(out) < self.min_len {
                let gi = (hash_int + u64::from(out[start + 2])) % glen;
                out.push(self.guards[gi as usize]);
            }
        }
        let half = alen / 2;
        while len(out) < self.min_len {
            w.tmp.clear();
            w.tmp.extend_from_slice(&w.alphabet);
            shuffle(&mut w.alphabet, &w.tmp);
            w.key.clear();
            w.key.extend_from_slice(&w.alphabet[half..]);
            w.key.extend_from_slice(&out[start..]);
            w.key.extend_from_slice(&w.alphabet[..half]);
            out.truncate(start);
            let excess = w.key.len() as i64 - self.min_len;
            if excess > 0 {
                let from = (excess / 2) as usize;
                let to = (from + self.min_len as usize).min(w.key.len());
                out.extend_from_slice(&w.key[from..to]);
            } else {
                out.extend_from_slice(&w.key);
            }
        }
        Ok(())
    }

    /// `unhash()`: the PHP splits the sub-id with `multiByteSplit`, so a newline sticks to the
    /// character before it and that piece is found nowhere in the alphabet; `mb_strpos`
    /// answers false, and bcadd treats false as 0. Any character not in the alphabet counts 0.
    fn unhash(&self, sub: &[u32], alphabet: &[u32]) -> Num {
        let alen = alphabet.len() as u64;
        let mut small: u128 = 0;
        let mut big: Option<Big> = None;
        let mut i = 0;
        while i < sub.len() {
            let mut j = i + 1;
            while j < sub.len() && sub[j] == NL {
                j += 1;
            }
            let pos = if j == i + 1 {
                alphabet.iter().position(|&a| a == sub[i]).unwrap_or(0) as u64
            } else {
                0
            };
            match big.as_mut() {
                Some(b) => b.mul_add_small(alen, pos),
                None => match small.checked_mul(u128::from(alen)).and_then(|v| v.checked_add(u128::from(pos))) {
                    Some(v) => small = v,
                    None => {
                        let mut b = Big::from_u128(small);
                        b.mul_add_small(alen, pos);
                        big = Some(b);
                    }
                },
            }
            i = j;
        }
        match big {
            Some(b) => Num::from_big(b),
            None if small <= u128::from(u64::MAX) => Num::Small(small as u64),
            None => Num::Big(Big::from_u128(small)),
        }
    }

    /// `decode()`. `Err(())` when the id is not valid UTF-8: there the PHP's answer comes from
    /// mbstring's handling of broken bytes, and the PHP class is asked instead.
    pub fn decode(&self, hash: &[u8], w: &mut Work, out: &mut Decoded) -> Result<(), ()> {
        out.values.clear();
        out.notices.clear();
        let hash = php_trim(hash);
        if hash.is_empty() || hash == b"0" {
            return Ok(());
        }
        let Ok(s) = std::str::from_utf8(hash) else {
            return if self.broken_id_gives_nothing(hash) { Ok(()) } else { Err(()) };
        };
        w.chars.clear();
        w.chars.extend(s.chars().map(u32::from));
        let hc = &w.chars;
        // str_replace(guards, ' ', $hash), explode(' ', ...): spaces split too.
        let parts: Vec<&[u32]> = hc.split(|c| *c == u32::from(b' ') || self.guards.contains(c)).collect();
        let idx = if parts.len() == 2 || parts.len() == 3 { 1 } else { 0 };
        let breakdown = parts[idx];
        if breakdown.is_empty() {
            return Ok(());
        }
        let lottery = breakdown[0];
        let alen = self.alphabet.len();
        w.alphabet.clear();
        w.alphabet.extend_from_slice(&self.alphabet);
        for sub in breakdown[1..].split(|c| self.seps.contains(c)) {
            w.key.clear();
            w.key.push(lottery);
            w.key.extend_from_slice(&self.salt);
            w.key.extend_from_slice(&w.alphabet);
            w.key.truncate(alen);
            shuffle(&mut w.alphabet, &w.key);
            out.values.push(self.unhash(sub, &w.alphabet));
        }
        // The PHP re-encodes its result and returns [] unless that gives the id back.
        let n = out.values.len();
        for v in &out.values[..n - 1] {
            if v.above_i64() {
                out.notices.push(v.clone());
            }
        }
        let mut again = std::mem::take(&mut w.again);
        again.clear();
        let r = self.encode(&out.values, None, w, &mut again);
        debug_assert!(r.is_ok(), "list keys cannot divide by zero");
        if again != w.chars {
            out.values.clear();
        }
        w.again = again;
        Ok(())
    }

    /// An id that is not valid UTF-8 (already trimmed, not "" or "0"). The PHP's re-encode check
    /// always fails on it (its encode only writes alphabet characters), so it returns [];
    /// mb_substr turns each broken sequence into one or more '?' (measured: never a warning).
    /// What can still be seen is a deprecation notice from the re-encode, if a sub-id before
    /// the last decodes past PHP_INT_MAX; its digits depend on how many '?' mbstring makes,
    /// which is not reproduced here. So: true (the answer is a silent []) when no such sub-id
    /// can exist, bounding each one's characters by its bytes; false = ask the PHP class.
    fn broken_id_gives_nothing(&self, hash: &[u8]) -> bool {
        const BROKEN: u32 = u32::MAX;
        let mut units: Vec<(u32, usize)> = Vec::with_capacity(hash.len());
        for chunk in hash.utf8_chunks() {
            units.extend(chunk.valid().chars().map(|c| (u32::from(c), c.len_utf8())));
            if !chunk.invalid().is_empty() {
                units.push((BROKEN, chunk.invalid().len()));
            }
        }
        let parts: Vec<&[(u32, usize)]> = units.split(|u| u.0 == u32::from(b' ') || self.guards.contains(&u.0)).collect();
        let idx = if parts.len() == 2 || parts.len() == 3 { 1 } else { 0 };
        let breakdown = parts[idx];
        if breakdown.is_empty() {
            return true;
        }
        if self.seps.contains(&u32::from(b'?')) {
            return false;
        }
        let alen = self.alphabet.len() as f64;
        let subs: Vec<&[(u32, usize)]> = breakdown[1..].split(|u| self.seps.contains(&u.0)).collect();
        let lottery_extra = if breakdown[0].0 == BROKEN { breakdown[0].1 - 1 } else { 0 };
        subs[..subs.len() - 1].iter().enumerate().all(|(i, sub)| {
            let chars = sub.iter().map(|u| u.1).sum::<usize>() + if i == 0 { lottery_extra } else { 0 };
            alen.powi(chars as i32) <= 9.2e18
        })
    }

    /// `encodeHex()`: "" unless every byte is a hex digit; 12-digit chunks, each read with a
    /// leading "1", encoded as a list.
    pub fn encode_hex(&self, s: &[u8], w: &mut Work, out: &mut Vec<u32>) {
        if s.is_empty() || !s.iter().all(u8::is_ascii_hexdigit) {
            return;
        }
        let nums: Vec<Num> = s
            .chunks(12)
            .map(|c| {
                let v = c.iter().fold(1u64, |v, &b| v * 16 + u64::from((b as char).to_digit(16).unwrap_or(0)));
                Num::Small(v)
            })
            .collect();
        let r = self.encode(&nums, None, w, out);
        debug_assert!(r.is_ok());
    }
}

/// `decodeHex()`'s loop for values that fit an int: `mb_substr(dechex($number), 1)`.
pub fn hex_of(values: &[Num], out: &mut Vec<u8>) -> bool {
    for v in values {
        match v {
            Num::Small(x) if *x <= I64_MAX => {
                let h = format!("{x:x}");
                out.extend_from_slice(&h.as_bytes()[1..]);
            }
            _ => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(h: &Hashids, n: &[u64]) -> String {
        let nums: Vec<Num> = n.iter().map(|&v| Num::Small(v)).collect();
        let mut w = Work::default();
        let mut out = Vec::new();
        h.encode(&nums, None, &mut w, &mut out).unwrap();
        let mut b = Vec::new();
        push_utf8(&out, &mut b);
        String::from_utf8(b).unwrap()
    }

    fn dec(h: &Hashids, s: &str) -> Vec<String> {
        let mut w = Work::default();
        let mut d = Decoded::default();
        h.decode(s.as_bytes(), &mut w, &mut d).unwrap();
        d.values
            .iter()
            .map(|v| {
                let mut b = Vec::new();
                v.write_decimal(&mut b);
                String::from_utf8(b).unwrap()
            })
            .collect()
    }

    #[test]
    fn library_vectors() {
        let h = Hashids::new("", 0, DEFAULT_ALPHABET).unwrap();
        assert_eq!(enc(&h, &[0]), "gY");
        assert_eq!(enc(&h, &[1, 2, 3]), "o2fXhV");
        assert_eq!(enc(&h, &[9007199254740991]), "lEW77X7g527");
        assert_eq!(dec(&h, "o2fXhV"), ["1", "2", "3"]);
        let c = Hashids::new("this is my salt", 30, "xzal86grmb4jhysfoqp3we7291kuct5iv0nd").unwrap();
        assert_eq!(enc(&c, &[1, 2, 3]), "18apy3wlqkjvd5h1id7mn5ore2d06b");
        let s = Hashids::new("this is my salt", 0, DEFAULT_ALPHABET).unwrap();
        assert_eq!(enc(&s, &[u64::MAX]), "zXVjmzBamYlqX");
        assert_eq!(dec(&s, "zXVjmzBamYlqX"), ["18446744073709551615"]);
        let v = Hashids::new("世界", 0, "áàãăâeéèêiíìĩoóòõôơuúùũưyýỳđ").unwrap();
        assert_eq!(enc(&v, &[9007199254740991]), "óôòúỳưúoỳééưýy");
        let z = Hashids::new("", 9, "零0一1二2三3四4五5六6七7七8八9九").unwrap();
        assert_eq!(enc(&z, &[4231]), "5三77九58三九");
    }

    #[test]
    fn constructor_errors() {
        assert!(matches!(Hashids::new("", 0, "1234567890"), Err(NewError::TooShort)));
        assert!(matches!(Hashids::new("", 0, "a cdefghijklmnopqrstuvwxyz"), Err(NewError::Space)));
        assert!(matches!(Hashids::new("a\nb", 0, DEFAULT_ALPHABET), Err(NewError::Fallback)));
    }
}
