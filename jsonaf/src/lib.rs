//! JSON per RFC 8259: a pull lexer over `&str`, an owned tree, and
//! `#[derive(OfJson, JsonOf)]` that decodes straight from the lexer.
//!
//! ```
//! use jsonaf::{JsonOf, OfJson};
//! use fixed::Fixed;
//!
//! #[derive(OfJson, JsonOf, Debug)]
//! struct Level(Fixed<1>, Fixed<0>);
//!
//! #[derive(OfJson, JsonOf, Debug)]
//! struct Book<'a> {
//!     instrument_name: &'a str,
//!     bids: Vec<Level>,
//!     #[json(option)]
//!     state: Option<String>,
//! }
//!
//! let b: Book = jsonaf::from_str(r#"{"instrument_name":"BTC-PERPETUAL","bids":[[46474.0,1.0e3]]}"#)?;
//! assert_eq!(b.bids[0].1, Fixed::lit("1000"));
//! assert_eq!(jsonaf::to_string(&b)?, r#"{"instrument_name":"BTC-PERPETUAL","bids":[[46474.0,1000]]}"#);
//! # Ok::<(), jsonaf::Error>(())
//! ```

#![forbid(unsafe_code)]

mod conv;
mod error;
mod lex;
mod num;
mod out;
mod tree;

pub use conv::{OfNum, quoted, write_quoted};
pub use error::{Error, Pos, Reason};
pub use jsonaf_derive::{JsonOf, OfJson};
pub use lex::{Lexer, Mark, Str, Token};
pub use num::Num;
pub use out::Out;
pub use tree::Json;

pub trait OfJson<'a>: Sized {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error>;
}

pub trait JsonOf {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error>;
}

pub fn from_str<'a, T: OfJson<'a>>(s: &'a str) -> Result<T, Error> {
    let mut lx = Lexer::new(s);
    let v = T::of_json(&mut lx)?;
    lx.finish()?;
    Ok(v)
}

pub fn write<T: JsonOf + ?Sized>(v: &T, buf: &mut String) -> Result<(), Error> {
    v.json_of(&mut Out::new(buf))
}

pub fn to_string<T: JsonOf + ?Sized>(v: &T) -> Result<String, Error> {
    let mut s = String::new();
    write(v, &mut s)?;
    Ok(s)
}

pub fn to_string_hum<T: JsonOf + ?Sized>(v: &T, spaces: usize) -> Result<String, Error> {
    let mut s = String::new();
    v.json_of(&mut Out::hum(&mut s, spaces))?;
    Ok(s)
}
