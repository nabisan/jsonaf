use std::fmt::{self, Write};

use fixed::{Fixed, ParseError};

use crate::error::Reason;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Num<'a>(&'a str);

impl<'a> Num<'a> {
    pub(crate) fn checked(text: &'a str) -> Self {
        Self(text)
    }

    pub fn as_str(&self) -> &'a str {
        self.0
    }

    // Exact: '1e3' is 1000, '1.5' is Decimals, never rounded.
    fn integer(&self) -> Result<(bool, u64), Reason> {
        let (negative, s) = match self.0.strip_prefix('-') {
            Some(s) => (true, s),
            None => (false, self.0),
        };
        let (mantissa, exponent) = match s.find(['e', 'E']) {
            Some(i) => (&s[..i], &s[i + 1..]),
            None => (s, "0"),
        };
        let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let exponent = exponent.trim_start_matches('+').parse::<i64>().unwrap_or(
            if exponent.starts_with('-') {
                i64::MIN
            } else {
                i64::MAX
            },
        );
        let len = |n: usize| i64::try_from(n).expect("input length fits i64");
        let total = len(int.len() + frac.len());
        let width = len(int.len()).saturating_add(exponent);
        let kept = usize::try_from(width.clamp(0, total)).expect("clamped to total");
        let mut magnitude: u64 = 0;
        for (i, c) in int.bytes().chain(frac.bytes()).enumerate() {
            let d = u64::from(c - b'0');
            if i < kept {
                magnitude = magnitude
                    .checked_mul(10)
                    .and_then(|m| m.checked_add(d))
                    .ok_or(Reason::Range)?;
            } else if d != 0 {
                return Err(Reason::Decimals);
            }
        }
        if magnitude != 0 {
            for _ in total..width {
                magnitude = magnitude.checked_mul(10).ok_or(Reason::Range)?;
            }
        }
        Ok((negative, magnitude))
    }

    pub fn i64(&self) -> Result<i64, Reason> {
        let (negative, m) = self.integer()?;
        if negative {
            0i64.checked_sub_unsigned(m).ok_or(Reason::Range)
        } else {
            i64::try_from(m).map_err(|_| Reason::Range)
        }
    }

    pub fn u64(&self) -> Result<u64, Reason> {
        match self.integer()? {
            (true, m) if m != 0 => Err(Reason::Range),
            (_, m) => Ok(m),
        }
    }

    pub fn f64(&self) -> Result<f64, Reason> {
        let x: f64 = self.0.parse().expect("JSON number grammar parses as f64");
        if x.is_finite() {
            Ok(x)
        } else {
            Err(Reason::Range)
        }
    }

    pub fn f32(&self) -> Result<f32, Reason> {
        let x: f32 = self.0.parse().expect("JSON number grammar parses as f32");
        if x.is_finite() {
            Ok(x)
        } else {
            Err(Reason::Range)
        }
    }

    pub fn fixed<const D: u32>(&self) -> Result<Fixed<D>, Reason> {
        Fixed::parse_exp(self.0).map_err(|e| match e {
            ParseError::TooManyDecimals => Reason::Decimals,
            ParseError::OutOfRange => Reason::Range,
            ParseError::Empty | ParseError::Invalid => Reason::Number,
        })
    }
}

impl fmt::Display for Num<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

pub(crate) fn valid(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = usize::from(b.first() == Some(&b'-'));
    let digits = |i: &mut usize| {
        let start = *i;
        while b.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i - start
    };
    match b.get(i) {
        Some(b'0') => i += 1,
        Some(b'1'..=b'9') => {
            digits(&mut i);
        }
        _ => return false,
    }
    if b.get(i) == Some(&b'.') {
        i += 1;
        if digits(&mut i) == 0 {
            return false;
        }
    }
    if let Some(b'e' | b'E') = b.get(i) {
        i += 1;
        if let Some(b'+' | b'-') = b.get(i) {
            i += 1;
        }
        if digits(&mut i) == 0 {
            return false;
        }
    }
    i == b.len()
}

struct Buf {
    bytes: [u8; 32],
    len: usize,
}

impl Write for Buf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.len + s.len();
        let dst = self.bytes.get_mut(self.len..end).ok_or(fmt::Error)?;
        dst.copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

// JS Number.prototype.toString layout of the shortest round-trip digits.
fn js(out: &mut String, sci: fmt::Arguments<'_>) {
    let mut buf = Buf {
        bytes: [0; 32],
        len: 0,
    };
    buf.write_fmt(sci).expect("shortest float fits 32 bytes");
    let text = std::str::from_utf8(&buf.bytes[..buf.len]).expect("ASCII");
    let (text, negative) = match text.strip_prefix('-') {
        Some(rest) => (rest, true),
        None => (text, false),
    };
    let (mantissa, exp) = text.split_once('e').expect("LowerExp has an exponent");
    let exp: i32 = exp.parse().expect("LowerExp exponent");
    let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if int == "0" {
        out.push('0');
        return;
    }
    if negative {
        out.push('-');
    }
    let len = i32::try_from(int.len() + frac.len()).expect("at most 17 digits");
    let point = exp + 1;
    let zeros = |out: &mut String, count: i32| {
        out.extend(std::iter::repeat_n(
            '0',
            usize::try_from(count).expect("non-negative"),
        ));
    };
    let split = usize::try_from(point.clamp(0, len)).expect("clamped");
    let digits = |out: &mut String, from: usize, to: usize| {
        for (i, c) in int.chars().chain(frac.chars()).enumerate() {
            if (from..to).contains(&i) {
                out.push(c);
            }
        }
    };
    let all = usize::try_from(len).expect("positive");
    if len <= point && point <= 21 {
        digits(out, 0, all);
        zeros(out, point - len);
    } else if 0 < point && point <= 21 {
        digits(out, 0, split);
        out.push('.');
        digits(out, split, all);
    } else if -6 < point && point <= 0 {
        out.push_str("0.");
        zeros(out, -point);
        digits(out, 0, all);
    } else {
        digits(out, 0, 1);
        if len > 1 {
            out.push('.');
            digits(out, 1, all);
        }
        let sign = if point > 0 { "+" } else { "-" };
        write!(out, "e{sign}{}", (point - 1).abs()).expect("String write");
    }
}

pub(crate) fn f64_js(out: &mut String, x: f64) {
    js(out, format_args!("{x:e}"));
}

pub(crate) fn f32_js(out: &mut String, x: f32) {
    js(out, format_args!("{x:e}"));
}
