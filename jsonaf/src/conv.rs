use std::borrow::Cow;

use fixed::Fixed;

use crate::error::{Error, Reason};
use crate::lex::{Lexer, Token};
use crate::num::{self, Num};
use crate::out::Out;
use crate::{JsonOf, OfJson};

impl<'a> OfJson<'a> for bool {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
        match lx.token()? {
            Token::Bool(b) => Ok(b),
            _ => Err(lx.fail(Reason::Expected("a boolean"))),
        }
    }
}

impl JsonOf for bool {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        out.bool(*self);
        Ok(())
    }
}

macro_rules! ints {
    ($via:ident, $write:ident, $wide:ty: $($t:ty),*) => {$(
        impl OfNum for $t {
            fn of_num(n: &Num<'_>) -> Result<Self, Reason> {
                <$t>::try_from(n.$via()?).map_err(|_| Reason::Range)
            }
        }

        impl<'a> OfJson<'a> for $t {
            fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
                let v = lx.$via()?;
                <$t>::try_from(v).map_err(|_| lx.fail(Reason::Range))
            }
        }

        impl JsonOf for $t {
            fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
                out.$write(<$wide>::try_from(*self).expect("fits the wide type"));
                Ok(())
            }
        }
    )*};
}

ints!(i64, i64, i64: i8, i16, i32, i64, isize);
ints!(u64, u64, u64: u8, u16, u32, u64, usize);

impl OfNum for f64 {
    fn of_num(n: &Num<'_>) -> Result<Self, Reason> {
        n.f64()
    }
}

impl OfNum for f32 {
    fn of_num(n: &Num<'_>) -> Result<Self, Reason> {
        n.f32()
    }
}

impl<const D: u32> OfNum for Fixed<D> {
    fn of_num(n: &Num<'_>) -> Result<Self, Reason> {
        n.fixed()
    }
}

impl<'a> OfJson<'a> for f64 {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
        lx.f64()
    }
}

impl JsonOf for f64 {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        out.f64(*self)
    }
}

impl<'a> OfJson<'a> for f32 {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
        let n = lx.num()?;
        n.f32().map_err(|r| lx.fail(r))
    }
}

impl JsonOf for f32 {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        out.f32(*self)
    }
}

impl<'a, const D: u32> OfJson<'a> for Fixed<D> {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
        lx.fixed()
    }
}

impl<const D: u32> JsonOf for Fixed<D> {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        out.fixed(*self);
        Ok(())
    }
}

impl<'a> OfJson<'a> for String {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
        Ok(lx.str()?.cow().into_owned())
    }
}

impl<'a> OfJson<'a> for Cow<'a, str> {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
        Ok(lx.str()?.cow())
    }
}

impl<'a> OfJson<'a> for &'a str {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
        let s = lx.str()?;
        s.as_str()
            .ok_or_else(|| lx.fail(Reason::Expected("a string without escapes")))
    }
}

impl JsonOf for str {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        out.str(self);
        Ok(())
    }
}

impl JsonOf for String {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        out.str(self);
        Ok(())
    }
}

impl JsonOf for Cow<'_, str> {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        out.str(self);
        Ok(())
    }
}

impl<T: JsonOf + ?Sized> JsonOf for &T {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        (**self).json_of(out)
    }
}

impl<'a> OfJson<'a> for () {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
        match lx.token()? {
            Token::Null => Ok(()),
            _ => Err(lx.fail(Reason::Expected("null"))),
        }
    }
}

impl JsonOf for () {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        out.null();
        Ok(())
    }
}

impl<'a, T: OfJson<'a>> OfJson<'a> for Option<T> {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
        if lx.null()? {
            Ok(None)
        } else {
            T::of_json(lx).map(Some)
        }
    }
}

impl<T: JsonOf> JsonOf for Option<T> {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        if let Some(v) = self {
            return v.json_of(out);
        }
        out.null();
        Ok(())
    }
}

impl<'a, T: OfJson<'a>> OfJson<'a> for Box<T> {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
        T::of_json(lx).map(Box::new)
    }
}

impl<T: JsonOf + ?Sized> JsonOf for Box<T> {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        (**self).json_of(out)
    }
}

impl<'a, T: OfJson<'a>> OfJson<'a> for Vec<T> {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
        lx.begin_array()?;
        let mut v = Vec::new();
        while lx.next_item()? {
            let i = v.len();
            v.push(T::of_json(lx).map_err(|e| e.within_index(i))?);
        }
        Ok(v)
    }
}

impl<T: JsonOf> JsonOf for [T] {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        out.begin_array();
        for x in self {
            x.json_of(out)?;
        }
        out.end_array();
        Ok(())
    }
}

impl<T: JsonOf> JsonOf for Vec<T> {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        self.as_slice().json_of(out)
    }
}

macro_rules! tuples {
    ($n:literal: $($t:ident $i:tt),*) => {
        impl<'a, $($t: OfJson<'a>),*> OfJson<'a> for ($($t,)*) {
            fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
                lx.begin_array()?;
                let v = ($({
                    if !lx.next_item()? {
                        return Err(lx.fail(Reason::Expected(concat!("an array of ", $n))));
                    }
                    $t::of_json(lx).map_err(|e| e.within_index($i))?
                },)*);
                if lx.next_item()? {
                    return Err(lx.fail(Reason::Expected(concat!("an array of ", $n))));
                }
                Ok(v)
            }
        }

        impl<$($t: JsonOf),*> JsonOf for ($($t,)*) {
            fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
                out.begin_array();
                $(self.$i.json_of(out)?;)*
                out.end_array();
                Ok(())
            }
        }
    };
}

tuples!(1: A 0);
tuples!(2: A 0, B 1);
tuples!(3: A 0, B 1, C 2);
tuples!(4: A 0, B 1, C 2, D 3);

pub trait OfNum: Sized {
    fn of_num(n: &Num<'_>) -> Result<Self, Reason>;
}

// A number carried inside a JSON string, "46559.09000000".
pub fn quoted<T: OfNum>(lx: &mut Lexer<'_>) -> Result<T, Error> {
    let s = lx.str()?;
    match s.as_str() {
        Some(raw) if num::valid(raw) => T::of_num(&Num::checked(raw)).map_err(|r| lx.fail(r)),
        _ => Err(lx.fail(Reason::Expected("a number inside the quotes"))),
    }
}

pub fn write_quoted<T: JsonOf + ?Sized>(v: &T, out: &mut Out<'_>) -> Result<(), Error> {
    out.quoted(|o| v.json_of(o))
}
