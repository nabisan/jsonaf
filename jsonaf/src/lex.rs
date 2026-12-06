use std::borrow::Cow;

use fixed::Fixed;

use crate::error::{Error, Pos, Reason};
use crate::num::Num;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Str<'a> {
    raw: &'a str,
    escaped: bool,
}

impl<'a> Str<'a> {
    pub fn as_str(&self) -> Option<&'a str> {
        (!self.escaped).then_some(self.raw)
    }

    pub fn raw(&self) -> &'a str {
        self.raw
    }

    pub fn cow(&self) -> Cow<'a, str> {
        if self.escaped {
            Cow::Owned(unescape(self.raw))
        } else {
            Cow::Borrowed(self.raw)
        }
    }
}

fn hex4(b: &[u8]) -> u32 {
    b.iter().fold(0, |n, &c| {
        n * 16 + char::from(c).to_digit(16).expect("validated by the lexer")
    })
}

fn unescape(raw: &str) -> String {
    let b = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let (mut i, mut run) = (0, 0);
    while i < b.len() {
        if b[i] != b'\\' {
            i += 1;
            continue;
        }
        out.push_str(&raw[run..i]);
        let c = match b[i + 1] {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            _ => {
                let hi = hex4(&b[i + 2..i + 6]);
                let code = if (0xd800..0xdc00).contains(&hi) {
                    i += 6;
                    0x10000 + ((hi - 0xd800) << 10) + (hex4(&b[i + 2..i + 6]) - 0xdc00)
                } else {
                    hi
                };
                i += 4;
                char::from_u32(code).expect("validated by the lexer")
            }
        };
        out.push(c);
        i += 2;
        run = i;
    }
    out.push_str(&raw[run..]);
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token<'a> {
    ObjectStart,
    ObjectEnd,
    ArrayStart,
    ArrayEnd,
    Key(Str<'a>),
    Str(Str<'a>),
    Num(Num<'a>),
    Bool(bool),
    Null,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    Object,
    Array,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Value,
    ArrayFirst,
    ObjectFirst,
    Key,
    After,
    Done,
}

#[derive(Clone, Copy, Debug)]
pub struct Mark {
    at: usize,
    tok: usize,
    depth: usize,
    state: State,
}

#[derive(Debug)]
pub struct Lexer<'a> {
    src: &'a str,
    at: usize,
    tok: usize,
    stack: Vec<Frame>,
    state: State,
    scan: Scan,
}

// The last number's digits, gathered while lexing it.
#[derive(Clone, Copy, Debug, Default)]
struct Scan {
    negative: bool,
    integral: bool,
    mantissa: u64,
    digits: u32,
    e10: i32,
}

fn run(b: &[u8], i: &mut usize, m: &mut u64) -> u32 {
    let from = *i;
    while *i < b.len() && b[*i].is_ascii_digit() {
        *m = m.wrapping_mul(10).wrapping_add(u64::from(b[*i] - b'0'));
        *i += 1;
    }
    u32::try_from(*i - from).unwrap_or(u32::MAX)
}

const POW10: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

impl<'a> Lexer<'a> {
    pub fn new(src: &'a str) -> Self {
        Self {
            src,
            at: 0,
            tok: 0,
            stack: Vec::new(),
            state: State::Value,
            scan: Scan::default(),
        }
    }

    pub fn pos(&self) -> Pos {
        Pos::of(self.src, self.at)
    }

    pub fn token_pos(&self) -> Pos {
        Pos::of(self.src, self.tok)
    }

    pub fn fail(&self, reason: Reason) -> Error {
        self.fail_at(self.tok, reason)
    }

    fn fail_at(&self, offset: usize, reason: Reason) -> Error {
        Error::new(Some(Pos::of(self.src, offset)), reason)
    }

    fn byte(&self) -> Option<u8> {
        self.src.as_bytes().get(self.at).copied()
    }

    fn ws(&mut self) {
        let b = self.src.as_bytes();
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = b.get(self.at) {
            self.at += 1;
        }
    }

    fn unexpected(&self) -> Error {
        match self.src[self.at..].chars().next() {
            Some(c) => self.fail_at(self.at, Reason::Unexpected(c)),
            None => self.fail_at(self.at, Reason::End),
        }
    }

    fn top(&self) -> Option<Frame> {
        self.stack.last().copied()
    }

    fn complete(&mut self) {
        self.state = if self.stack.is_empty() {
            State::Done
        } else {
            State::After
        };
    }

    fn close(&mut self) {
        self.at += 1;
        self.stack.pop();
        self.complete();
    }

    pub fn token(&mut self) -> Result<Token<'a>, Error> {
        loop {
            self.ws();
            self.tok = self.at;
            let c = self.byte();
            return match self.state {
                State::ArrayFirst if c == Some(b']') => {
                    self.close();
                    Ok(Token::ArrayEnd)
                }
                State::Value | State::ArrayFirst => self.value(c),
                State::ObjectFirst if c == Some(b'}') => {
                    self.close();
                    Ok(Token::ObjectEnd)
                }
                State::ObjectFirst | State::Key => Ok(Token::Key(self.key()?)),
                State::After => match (c, self.top()) {
                    (Some(b','), Some(Frame::Object)) => {
                        self.at += 1;
                        self.state = State::Key;
                        continue;
                    }
                    (Some(b','), _) => {
                        self.at += 1;
                        self.state = State::Value;
                        continue;
                    }
                    (Some(b']'), Some(Frame::Array)) => {
                        self.close();
                        Ok(Token::ArrayEnd)
                    }
                    (Some(b'}'), Some(Frame::Object)) => {
                        self.close();
                        Ok(Token::ObjectEnd)
                    }
                    (_, Some(Frame::Array)) => Err(self.expected("',' or ']'")),
                    _ => Err(self.expected("',' or '}'")),
                },
                State::Done => Err(self.fail_at(self.at, Reason::End)),
            };
        }
    }

    fn expected(&self, what: &'static str) -> Error {
        match self.byte() {
            None => self.fail_at(self.at, Reason::End),
            Some(_) => self.fail_at(self.at, Reason::Expected(what)),
        }
    }

    fn key(&mut self) -> Result<Str<'a>, Error> {
        if self.byte() != Some(b'"') {
            return Err(self.expected("a string key"));
        }
        let s = self.string()?;
        self.ws();
        if self.byte() != Some(b':') {
            return Err(self.expected("':'"));
        }
        self.at += 1;
        self.state = State::Value;
        Ok(s)
    }

    fn value(&mut self, c: Option<u8>) -> Result<Token<'a>, Error> {
        let t = match c {
            Some(b'{') => {
                self.at += 1;
                self.stack.push(Frame::Object);
                self.state = State::ObjectFirst;
                return Ok(Token::ObjectStart);
            }
            Some(b'[') => {
                self.at += 1;
                self.stack.push(Frame::Array);
                self.state = State::ArrayFirst;
                return Ok(Token::ArrayStart);
            }
            Some(b'"') => Token::Str(self.string()?),
            Some(b'-' | b'0'..=b'9') => Token::Num(self.number()?),
            Some(b't') => self.word("true", Token::Bool(true))?,
            Some(b'f') => self.word("false", Token::Bool(false))?,
            Some(b'n') => self.word("null", Token::Null)?,
            _ => return Err(self.unexpected()),
        };
        self.complete();
        Ok(t)
    }

    fn word(&mut self, w: &str, t: Token<'a>) -> Result<Token<'a>, Error> {
        let rest = &self.src.as_bytes()[self.at..];
        let n = rest
            .iter()
            .zip(w.bytes())
            .take_while(|(a, b)| a == &b)
            .count();
        if n == w.len() {
            self.at += n;
            Ok(t)
        } else {
            self.at += n;
            Err(self.unexpected())
        }
    }

    fn number(&mut self) -> Result<Num<'a>, Error> {
        let b = self.src.as_bytes();
        let start = self.at;
        let negative = b[start] == b'-';
        let mut i = start + usize::from(negative);
        let mut mantissa = 0;
        let mut digits = match b.get(i) {
            Some(b'0') => {
                i += 1;
                1
            }
            Some(b'1'..=b'9') => run(b, &mut i, &mut mantissa),
            _ => return Err(self.fail_at(i, Reason::Number)),
        };
        let mut frac = 0;
        if b.get(i) == Some(&b'.') {
            i += 1;
            frac = run(b, &mut i, &mut mantissa);
            if frac == 0 {
                return Err(self.fail_at(i, Reason::Number));
            }
            digits = digits.saturating_add(frac);
        }
        let mut e10 = 0i64;
        let integral = frac == 0 && !matches!(b.get(i), Some(b'e' | b'E'));
        if !integral && let Some(b'e' | b'E') = b.get(i) {
            i += 1;
            let minus = b.get(i) == Some(&b'-');
            if let Some(b'+' | b'-') = b.get(i) {
                i += 1;
            }
            let mut exp = 0;
            let exp_digits = run(b, &mut i, &mut exp);
            if exp_digits == 0 {
                return Err(self.fail_at(i, Reason::Number));
            }
            e10 = if exp_digits > 9 {
                1 << 40
            } else {
                i64::try_from(exp).expect("9 digits")
            };
            if minus {
                e10 = -e10;
            }
        }
        if b.get(i).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
            return Err(self.fail_at(i, Reason::Number));
        }
        self.scan = Scan {
            negative,
            integral,
            mantissa,
            digits,
            e10: i32::try_from((e10 - i64::from(frac)).clamp(-1 << 30, 1 << 30)).expect("clamped"),
        };
        self.at = i;
        Ok(Num::checked(&self.src[start..i]))
    }

    pub fn f64(&mut self) -> Result<f64, Error> {
        let num = self.num()?;
        let scan = self.scan;
        if scan.digits <= 15 && (-22..=22).contains(&scan.e10) {
            // Exact mantissa and exact power of ten: one rounding.
            let mantissa = f64::from(u32::try_from(scan.mantissa >> 32).expect("below 2^50"))
                * 4_294_967_296.0
                + f64::from(u32::try_from(scan.mantissa & 0xffff_ffff).expect("32 bits"));
            let pow = POW10[usize::try_from(scan.e10.unsigned_abs()).expect("small")];
            let value = if scan.e10 >= 0 {
                mantissa * pow
            } else {
                mantissa / pow
            };
            return Ok(if scan.negative { -value } else { value });
        }
        num.f64().map_err(|r| self.fail(r))
    }

    pub fn fixed<const D: u32>(&mut self) -> Result<Fixed<D>, Error> {
        let num = self.num()?;
        let scan = self.scan;
        if scan.digits > 18 {
            return num.fixed().map_err(|r| self.fail(r));
        }
        let shift = i64::from(scan.e10) + i64::from(D);
        let magnitude = match u32::try_from(shift.unsigned_abs()) {
            _ if scan.mantissa == 0 => Ok(0),
            Ok(k) if shift >= 0 => 10u64
                .checked_pow(k)
                .and_then(|p| scan.mantissa.checked_mul(p))
                .ok_or(Reason::Range),
            Ok(k) => match 10u64.checked_pow(k) {
                Some(p) if scan.mantissa.is_multiple_of(p) => Ok(scan.mantissa / p),
                _ => Err(Reason::Decimals),
            },
            Err(_) if shift >= 0 => Err(Reason::Range),
            Err(_) => Err(Reason::Decimals),
        };
        let raw = magnitude.and_then(|m| {
            if scan.negative {
                0i64.checked_sub_unsigned(m).ok_or(Reason::Range)
            } else {
                i64::try_from(m).map_err(|_| Reason::Range)
            }
        });
        raw.map(Fixed::from_raw).map_err(|r| self.fail(r))
    }

    pub fn i64(&mut self) -> Result<i64, Error> {
        let n = self.num()?;
        let s = self.scan;
        if s.integral && s.digits <= 18 {
            let m = i64::try_from(s.mantissa).expect("18 digits");
            return Ok(if s.negative { -m } else { m });
        }
        n.i64().map_err(|r| self.fail(r))
    }

    pub fn u64(&mut self) -> Result<u64, Error> {
        let n = self.num()?;
        let s = self.scan;
        if s.integral && s.digits <= 19 && !s.negative {
            return Ok(s.mantissa);
        }
        n.u64().map_err(|r| self.fail(r))
    }

    fn hex(&self, at: usize) -> Result<u32, Error> {
        let b = self.src.as_bytes();
        match b.get(at..at + 4) {
            Some(h) if h.iter().all(u8::is_ascii_hexdigit) => Ok(hex4(h)),
            _ => Err(self.fail_at(at - 2, Reason::Escape)),
        }
    }

    fn string(&mut self) -> Result<Str<'a>, Error> {
        let b = self.src.as_bytes();
        let start = self.at + 1;
        let mut i = start;
        let mut escaped = false;
        loop {
            while i < b.len() && !matches!(b[i], b'"' | b'\\' | 0..0x20) {
                i += 1;
            }
            match b.get(i) {
                None => return Err(self.fail_at(i, Reason::End)),
                Some(b'"') => break,
                Some(0..0x20) => return Err(self.fail_at(i, Reason::Control)),
                Some(b'\\') => {
                    escaped = true;
                    match b.get(i + 1) {
                        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => i += 2,
                        Some(b'u') => {
                            let hi = self.hex(i + 2)?;
                            if (0xdc00..0xe000).contains(&hi) {
                                return Err(self.fail_at(i, Reason::Surrogate));
                            }
                            if (0xd800..0xdc00).contains(&hi) {
                                let lo = match b.get(i + 6..i + 8) {
                                    Some(b"\\u") => self.hex(i + 8)?,
                                    _ => return Err(self.fail_at(i, Reason::Surrogate)),
                                };
                                if !(0xdc00..0xe000).contains(&lo) {
                                    return Err(self.fail_at(i, Reason::Surrogate));
                                }
                                i += 6;
                            }
                            i += 6;
                        }
                        _ => return Err(self.fail_at(i, Reason::Escape)),
                    }
                }
                Some(_) => i += 1,
            }
        }
        self.at = i + 1;
        Ok(Str {
            raw: &self.src[start..i],
            escaped,
        })
    }

    pub fn finish(&mut self) -> Result<(), Error> {
        self.ws();
        match (self.state, self.byte()) {
            (State::Done, None) => Ok(()),
            (State::Done, Some(_)) => Err(self.fail_at(self.at, Reason::Trailing)),
            _ => Err(self.fail_at(self.at, Reason::End)),
        }
    }

    pub fn more(&mut self) -> bool {
        self.ws();
        let more = self.byte().is_some();
        if more && self.state == State::Done {
            self.state = State::Value;
        }
        more
    }

    pub fn skip(&mut self) -> Result<(), Error> {
        let depth = self.stack.len();
        loop {
            self.token()?;
            if self.stack.len() == depth && matches!(self.state, State::After | State::Done) {
                return Ok(());
            }
        }
    }

    pub fn begin_object(&mut self) -> Result<(), Error> {
        match self.token()? {
            Token::ObjectStart => Ok(()),
            _ => Err(self.fail(Reason::Expected("an object"))),
        }
    }

    pub fn begin_array(&mut self) -> Result<(), Error> {
        match self.token()? {
            Token::ArrayStart => Ok(()),
            _ => Err(self.fail(Reason::Expected("an array"))),
        }
    }

    pub fn next_key(&mut self) -> Result<Option<Str<'a>>, Error> {
        match self.token()? {
            Token::Key(k) => Ok(Some(k)),
            Token::ObjectEnd => Ok(None),
            _ => unreachable!("next_key called outside an object"),
        }
    }

    pub fn next_item(&mut self) -> Result<bool, Error> {
        self.ws();
        match (self.state, self.byte(), self.top()) {
            (State::ArrayFirst | State::After, Some(b']'), Some(Frame::Array)) => {
                self.tok = self.at;
                self.close();
                Ok(false)
            }
            (State::ArrayFirst, Some(_), _) => {
                self.state = State::Value;
                Ok(true)
            }
            (State::After, Some(b','), Some(Frame::Array)) => {
                self.at += 1;
                self.state = State::Value;
                Ok(true)
            }
            (State::ArrayFirst | State::After, _, Some(Frame::Array)) => {
                Err(self.expected("',' or ']'"))
            }
            _ => unreachable!("next_item called outside an array"),
        }
    }

    pub fn null(&mut self) -> Result<bool, Error> {
        self.ws();
        if self.state != State::Value || self.byte() != Some(b'n') {
            return Ok(false);
        }
        self.tok = self.at;
        self.word("null", Token::Null)?;
        self.complete();
        Ok(true)
    }

    pub fn str(&mut self) -> Result<Str<'a>, Error> {
        match self.token()? {
            Token::Str(s) => Ok(s),
            _ => Err(self.fail(Reason::Expected("a string"))),
        }
    }

    pub fn num(&mut self) -> Result<Num<'a>, Error> {
        match self.token()? {
            Token::Num(n) => Ok(n),
            _ => Err(self.fail(Reason::Expected("a number"))),
        }
    }

    pub fn mark(&self) -> Mark {
        Mark {
            at: self.at,
            tok: self.tok,
            depth: self.stack.len(),
            state: self.state,
        }
    }

    pub fn rewind(&mut self, m: Mark) {
        self.at = m.at;
        self.tok = m.tok;
        self.stack.truncate(m.depth);
        self.state = m.state;
    }
}
