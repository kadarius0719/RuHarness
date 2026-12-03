//! Unsigned integers of any size: what PHP's hashids does with bcmath on decimal strings
//! (numbers past PHP_INT_MAX, and the values a long mangled id decodes to). Base 10^9 limbs,
//! least significant first, no leading zero limbs (zero is no limbs). Only the operations
//! hashids needs: parse decimal, remainder and division by a machine word, multiply-add by a
//! machine word, compare with i64::MAX, print decimal.

const BASE: u128 = 1_000_000_000;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Big {
    limbs: Vec<u32>,
}

impl Big {
    pub fn from_u128(mut v: u128) -> Big {
        let mut limbs = Vec::new();
        while v > 0 {
            limbs.push((v % BASE) as u32);
            v /= BASE;
        }
        Big { limbs }
    }

    /// ASCII digits (leading zeros allowed); `None` if empty or any byte is not a digit.
    pub fn from_decimal(d: &[u8]) -> Option<Big> {
        if d.is_empty() || !d.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let mut limbs = Vec::with_capacity(d.len() / 9 + 1);
        let mut end = d.len();
        while end > 0 {
            let start = end.saturating_sub(9);
            let mut v: u32 = 0;
            for &c in &d[start..end] {
                v = v * 10 + u32::from(c - b'0');
            }
            limbs.push(v);
            end = start;
        }
        let mut b = Big { limbs };
        b.trim();
        Some(b)
    }

    fn trim(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }

    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    pub fn to_u128(&self) -> Option<u128> {
        if self.limbs.len() > 4 {
            return None;
        }
        let mut v: u128 = 0;
        for &l in self.limbs.iter().rev() {
            v = v.checked_mul(BASE)?.checked_add(u128::from(l))?;
        }
        Some(v)
    }

    /// `self mod d`, `d > 0`.
    pub fn rem_small(&self, d: u64) -> u64 {
        let d = u128::from(d);
        let mut r: u128 = 0;
        for &l in self.limbs.iter().rev() {
            r = (r * BASE + u128::from(l)) % d;
        }
        r as u64
    }

    /// `self /= d` in place, returning the remainder; `d > 0`.
    pub fn div_small(&mut self, d: u64) -> u64 {
        let d = u128::from(d);
        let mut r: u128 = 0;
        for l in self.limbs.iter_mut().rev() {
            let cur = r * BASE + u128::from(*l);
            *l = (cur / d) as u32;
            r = cur % d;
        }
        self.trim();
        r as u64
    }

    /// `self = self * m + a`.
    pub fn mul_add_small(&mut self, m: u64, a: u64) {
        let m = u128::from(m);
        let mut carry = u128::from(a);
        for l in self.limbs.iter_mut() {
            let cur = u128::from(*l) * m + carry;
            *l = (cur % BASE) as u32;
            carry = cur / BASE;
        }
        while carry > 0 {
            self.limbs.push((carry % BASE) as u32);
            carry /= BASE;
        }
        self.trim();
    }

    /// Decimal digits, no leading zeros ("0" for zero), appended to `out`.
    pub fn write_decimal(&self, out: &mut Vec<u8>) {
        match self.limbs.split_last() {
            None => out.push(b'0'),
            Some((top, rest)) => {
                out.extend_from_slice(top.to_string().as_bytes());
                for l in rest.iter().rev() {
                    out.extend_from_slice(format!("{l:09}").as_bytes());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(b: &Big) -> String {
        let mut v = Vec::new();
        b.write_decimal(&mut v);
        String::from_utf8(v).unwrap()
    }

    #[test]
    fn round_trip_and_ops() {
        let s = "123456789012345678901234567890123456789012345678901234567890";
        let mut b = Big::from_decimal(s.as_bytes()).unwrap();
        assert_eq!(dec(&b), s);
        assert_eq!(dec(&Big::from_decimal(b"000").unwrap()), "0");
        assert_eq!(dec(&Big::from_decimal(b"0001000000000").unwrap()), "1000000000");
        assert_eq!(b.rem_small(97), (s.as_bytes().iter().fold(0u64, |r, c| (r * 10 + u64::from(c - b'0')) % 97)));
        let r = b.div_small(62);
        let mut back = b.clone();
        back.mul_add_small(62, r);
        assert_eq!(dec(&back), s);
        assert_eq!(Big::from_decimal(b"18446744073709551615").unwrap().to_u128(), Some(u128::from(u64::MAX)));
        assert!(Big::from_decimal(b"").is_none());
        assert!(Big::from_decimal(b"1a").is_none());
    }
}
