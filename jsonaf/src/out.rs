use std::fmt::Write;

use fixed::Fixed;

use crate::error::{Error, Reason};
use crate::num;

#[derive(Debug)]
pub struct Out<'b> {
    buf: &'b mut String,
    spaces: usize,
    stack: Vec<bool>,
    keyed: bool,
}

impl<'b> Out<'b> {
    pub fn new(buf: &'b mut String) -> Self {
        Self::hum(buf, 0)
    }

    pub fn hum(buf: &'b mut String, spaces: usize) -> Self {
        Self {
            buf,
            spaces,
            stack: Vec::new(),
            keyed: false,
        }
    }

    fn indent(&mut self) {
        if self.spaces > 0 {
            self.buf.push('\n');
            let n = self.spaces * self.stack.len();
            self.buf.extend(std::iter::repeat_n(' ', n));
        }
    }

    fn slot(&mut self) {
        if std::mem::take(&mut self.keyed) {
            return;
        }
        if let Some(any) = self.stack.last_mut() {
            if std::mem::replace(any, true) {
                self.buf.push(',');
            }
            self.indent();
        }
    }

    pub fn begin_object(&mut self) {
        self.slot();
        self.buf.push('{');
        self.stack.push(false);
    }

    pub fn end_object(&mut self) {
        if self.stack.pop() == Some(true) {
            self.indent();
        }
        self.buf.push('}');
    }

    pub fn begin_array(&mut self) {
        self.slot();
        self.buf.push('[');
        self.stack.push(false);
    }

    pub fn end_array(&mut self) {
        if self.stack.pop() == Some(true) {
            self.indent();
        }
        self.buf.push(']');
    }

    pub fn object(&mut self, f: impl FnOnce(&mut Self) -> Result<(), Error>) -> Result<(), Error> {
        self.begin_object();
        f(self)?;
        self.end_object();
        Ok(())
    }

    pub fn array(&mut self, f: impl FnOnce(&mut Self) -> Result<(), Error>) -> Result<(), Error> {
        self.begin_array();
        f(self)?;
        self.end_array();
        Ok(())
    }

    pub fn key(&mut self, k: &str) {
        self.slot();
        escape(self.buf, k);
        self.buf.push_str(if self.spaces > 0 { ": " } else { ":" });
        self.keyed = true;
    }

    pub fn str(&mut self, s: &str) {
        self.slot();
        escape(self.buf, s);
    }

    pub fn bool(&mut self, b: bool) {
        self.slot();
        self.buf.push_str(if b { "true" } else { "false" });
    }

    pub fn null(&mut self) {
        self.slot();
        self.buf.push_str("null");
    }

    pub fn i64(&mut self, n: i64) {
        self.slot();
        write!(self.buf, "{n}").expect("String write");
    }

    pub fn u64(&mut self, n: u64) {
        self.slot();
        write!(self.buf, "{n}").expect("String write");
    }

    pub fn f64(&mut self, x: f64) -> Result<(), Error> {
        if !x.is_finite() {
            return Err(Error::print(Reason::NonFinite));
        }
        self.slot();
        num::f64_js(self.buf, x);
        Ok(())
    }

    pub fn f32(&mut self, x: f32) -> Result<(), Error> {
        if !x.is_finite() {
            return Err(Error::print(Reason::NonFinite));
        }
        self.slot();
        num::f32_js(self.buf, x);
        Ok(())
    }

    pub fn fixed<const D: u32>(&mut self, x: Fixed<D>) {
        self.slot();
        write!(self.buf, "{x}").expect("String write");
    }

    pub fn number(&mut self, text: &str) -> Result<(), Error> {
        if !num::valid(text) {
            return Err(Error::print(Reason::Number));
        }
        self.slot();
        self.buf.push_str(text);
        Ok(())
    }

    // Writes the value, then wraps it in quotes; only numbers qualify.
    pub fn quoted(&mut self, f: impl FnOnce(&mut Self) -> Result<(), Error>) -> Result<(), Error> {
        self.slot();
        self.keyed = true;
        let start = self.buf.len();
        f(self)?;
        if !num::valid(&self.buf[start..]) {
            return Err(Error::print(Reason::Expected("a number inside the quotes")));
        }
        self.buf.insert(start, '"');
        self.buf.push('"');
        Ok(())
    }
}

pub(crate) fn escape(buf: &mut String, s: &str) {
    buf.push('"');
    let mut run = 0;
    for (i, b) in s.bytes().enumerate() {
        let e = match b {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0x08 => "\\b",
            0x0c => "\\f",
            0..0x20 => "",
            _ => continue,
        };
        buf.push_str(&s[run..i]);
        if e.is_empty() {
            write!(buf, "\\u{b:04x}").expect("String write");
        } else {
            buf.push_str(e);
        }
        run = i + 1;
    }
    buf.push_str(&s[run..]);
    buf.push('"');
}
