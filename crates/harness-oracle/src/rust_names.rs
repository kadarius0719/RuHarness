//! A Rust function's name as Rust writes it, from the name the linker knows
//! it by: `_ZN9u_hash_rs5logic5start17h0123456789abcdefE` is
//! `u_hash_rs::logic::start`.
//!
//! Only what is shown to a person or a model goes through here; nothing is
//! compared or counted by it. The compiler's older spelling is read (the
//! one it uses unless asked for the newer, `_R…`); a name that is not whole
//! in it is `None`, and is shown as it stands.

/// `symbol` as Rust writes it, without the number the compiler adds.
pub(crate) fn readable(symbol: &str) -> Option<String> {
    let mut rest = symbol.strip_prefix("_ZN")?;
    let mut parts: Vec<&str> = Vec::new();
    while rest != "E" {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let len: usize = rest.get(..digits)?.parse().ok()?;
        let end = digits.checked_add(len)?;
        parts.push(rest.get(digits..end)?);
        rest = rest.get(end..)?;
    }
    // The last part is the compiler's number; a name of C++ has none.
    let number = parts.pop()?.strip_prefix('h')?;
    if number.len() != 16 || !number.bytes().all(|b| b.is_ascii_hexdigit()) || parts.is_empty() {
        return None;
    }
    let parts: Option<Vec<String>> = parts.into_iter().map(part).collect();
    Some(parts?.join("::"))
}

/// One part of a path, with the signs a linker takes no part in put back.
fn part(written: &str) -> Option<String> {
    // A part that would start with such a sign starts with `_`.
    let mut rest = match written.strip_prefix('_') {
        Some(after) if after.starts_with('$') => after,
        _ => written,
    };
    let mut out = String::new();
    while let Some(c) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("..") {
            out.push_str("::");
            rest = after;
        } else if let Some(after) = rest.strip_prefix('$') {
            let (sign, after) = after.split_once('$')?;
            out.push(match sign {
                "SP" => '@',
                "BP" => '*',
                "RF" => '&',
                "LT" => '<',
                "GT" => '>',
                "LP" => '(',
                "RP" => ')',
                "C" => ',',
                _ => {
                    let code = u32::from_str_radix(sign.strip_prefix('u')?, 16).ok()?;
                    char::from_u32(code).filter(|c| !harness_core::text::unsafe_to_show(*c))?
                }
            });
            rest = after;
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_reads_as_rust_writes_it() {
        for (symbol, name) in [
            (
                "_ZN20u_zstd_compress_7_rs5logic21init_compress_stream217h73dbc0aab162bd01E",
                "u_zstd_compress_7_rs::logic::init_compress_stream2",
            ),
            (
                "_ZN4a_rs3run28_$u7b$$u7b$closure$u7d$$u7d$17h0123456789abcdefE",
                "a_rs::run::{{closure}}",
            ),
            (
                "_ZN52_$LT$a_rs..Slot$u20$as$u20$core..ops..drop..Drop$GT$4drop17h0123456789abcdefE",
                "<a_rs::Slot as core::ops::drop::Drop>::drop",
            ),
        ] {
            assert_eq!(readable(symbol).as_deref(), Some(name), "{symbol}");
        }
    }

    #[test]
    fn a_name_it_cannot_read_is_none() {
        for symbol in [
            // C's own, C++'s (no number at its end), Rust's newer spelling.
            "ZSTD_compressBegin_internal",
            "_ZN3foo3barE",
            "_ZN3foo3barEv",
            "_RNvCs1234_7mycrate3foo",
            // Cut short, a length past the end, one too large, no path.
            "_ZN4a_rs3run17h0123456789abcdef",
            "_ZN4a_rs99run17h0123456789abcdefE",
            "_ZN99999999999999999999999a17h0123456789abcdefE",
            "_ZN17h0123456789abcdefE",
            "_ZN",
            "_ZNE",
            // Something after its end, a sign nobody knows, one that is
            // never shown, a length that ends inside a character.
            "_ZN4a_rs3run17h0123456789abcdefE.llvm.1",
            "_ZN4a_rs4$XX$17h0123456789abcdefE",
            "_ZN4a_rs5$u1b$17h0123456789abcdefE",
            "_ZN1é17h0123456789abcdefE",
        ] {
            assert_eq!(readable(symbol), None, "{symbol}");
        }
    }
}
