//! JavaScript number semantics (V8 9.4): `String(n)`, `Number(str)`, `parseInt`, `parseFloat`,
//! `Math.round`, `Math.floor`.

use crate::jscompat::string::{is_js_whitespace, trim, trim_start};

/// `Number.prototype.toString()` / `String(n)` / `n + ''`.
pub fn to_string(n: f64) -> String {
    if n == 0.0 {
        return "0".to_string(); // also -0
    }
    ryu_js::Buffer::new().format(n).to_string()
}

/// `Number(str)` (ECMAScript StringToNumber).
pub fn string_to_number(s: &str) -> f64 {
    let t = trim(s);
    if t.is_empty() {
        return 0.0;
    }
    for (prefix, bits) in [("0x", 4), ("0X", 4), ("0o", 3), ("0O", 3), ("0b", 1), ("0B", 1)] {
        if let Some(rest) = t.strip_prefix(prefix) {
            return radix_pow2_to_f64(rest, bits).unwrap_or(f64::NAN);
        }
    }
    let (neg, body) = match t.as_bytes()[0] {
        b'-' => (true, &t[1..]),
        b'+' => (false, &t[1..]),
        _ => (false, t),
    };
    let v = if body == "Infinity" {
        f64::INFINITY
    } else if decimal_literal_len(body) == Some(body.len()) {
        body.parse::<f64>().unwrap_or(f64::NAN)
    } else {
        return f64::NAN;
    };
    if neg {
        -v
    } else {
        v
    }
}

/// Length of the longest prefix of `s` that is a StrUnsignedDecimalLiteral without "Infinity":
/// `digits [. digits] [(e|E) [+-] digits]` or `. digits [exponent]`. `None` when there is no digit.
fn decimal_literal_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    let int_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut digits = i - int_start;
    if i < b.len() && b[i] == b'.' {
        let frac_start = i + 1;
        let mut j = frac_start;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if digits > 0 || j > frac_start {
            digits += j - frac_start;
            i = j;
        }
    }
    if digits == 0 {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let exp_start = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp_start {
            i = j;
        }
    }
    Some(i)
}

/// Digits in a power-of-two radix, correctly rounded (round half to even). `None` if empty or invalid.
fn radix_pow2_to_f64(digits: &str, bits_per_digit: u32) -> Option<f64> {
    if digits.is_empty() {
        return None;
    }
    let radix = 1u32 << bits_per_digit;
    let mut bits: Vec<u8> = Vec::with_capacity(digits.len() * bits_per_digit as usize);
    for c in digits.chars() {
        let d = c.to_digit(radix)?;
        for k in (0..bits_per_digit).rev() {
            bits.push(((d >> k) & 1) as u8);
        }
    }
    Some(bits_to_f64(&bits))
}

fn bits_to_f64(bits: &[u8]) -> f64 {
    let first = match bits.iter().position(|&b| b == 1) {
        Some(p) => p,
        None => return 0.0,
    };
    let bits = &bits[first..];
    if bits.len() <= 53 {
        return bits.iter().fold(0u64, |a, &b| (a << 1) | b as u64) as f64;
    }
    let mut mant = bits[..53].iter().fold(0u64, |a, &b| (a << 1) | b as u64);
    let round = bits[53] == 1;
    let sticky = bits[54..].contains(&1);
    if round && (sticky || mant & 1 == 1) {
        mant += 1;
    }
    let exp = (bits.len() - 53) as i32;
    if exp > 1024 {
        return f64::INFINITY;
    }
    (mant as f64) * 2f64.powi(exp)
}

/// `parseInt(str)` with no radix argument (partytime2 never passes one).
pub fn parse_int(s: &str) -> f64 {
    let t = trim_start(s);
    let (neg, mut body) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let mut radix = 10;
    if body.starts_with("0x") || body.starts_with("0X") {
        radix = 16;
        body = &body[2..];
    }
    let end = body.find(|c: char| !c.is_digit(radix)).unwrap_or(body.len());
    let digits = &body[..end];
    if digits.is_empty() {
        return f64::NAN;
    }
    let v = if radix == 16 {
        radix_pow2_to_f64(digits, 4).unwrap_or(f64::NAN)
    } else {
        digits.parse::<f64>().unwrap_or(f64::NAN)
    };
    if neg {
        -v
    } else {
        v
    }
}

/// `parseFloat(str)`.
pub fn parse_float(s: &str) -> f64 {
    let t = trim_start(s);
    let (neg, body) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let v = if body.starts_with("Infinity") {
        f64::INFINITY
    } else {
        match decimal_literal_len(body) {
            Some(n) => body[..n].parse::<f64>().unwrap_or(f64::NAN),
            None => return f64::NAN,
        }
    };
    if neg {
        -v
    } else {
        v
    }
}

/// `Math.round(x)` exactly as V8's Float64Round: ceil, then step back if that overshot by more than 0.5.
pub fn math_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let c = x.ceil();
    if c - 0.5 <= x {
        c
    } else {
        c - 1.0
    }
}

/// True for the characters `Number()` / `parseInt` skip.
pub fn is_whitespace_char(c: char) -> bool {
    is_js_whitespace(c as u32)
}
