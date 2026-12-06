use std::{fmt, mem, slice};

use crate::error::Error;
use crate::lex::{Lexer, Token};
use crate::num::Num;
use crate::out::Out;
use crate::{JsonOf, OfJson};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn parse(s: &str) -> Result<Self, Error> {
        crate::from_str(s)
    }

    pub fn parse_many(s: &str) -> Result<Vec<Self>, Error> {
        let mut lx = Lexer::new(s);
        let mut out = Vec::new();
        while lx.more() {
            out.push(Self::of_json(&mut lx)?);
        }
        Ok(out)
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(o) => o.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn index(&self, i: usize) -> Option<&Json> {
        self.as_array()?.get(i)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_num(&self) -> Option<Num<'_>> {
        match self {
            Json::Number(s) => Some(Num::checked(s)),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, Json)]> {
        match self {
            Json::Object(o) => Some(o),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }
}

impl Drop for Json {
    fn drop(&mut self) {
        let mut stack = match self {
            Json::Array(a) if a.iter().any(nested) => mem::take(a),
            Json::Object(o) if o.iter().any(|(_, v)| nested(v)) => {
                mem::take(o).into_iter().map(|(_, v)| v).collect()
            }
            _ => return,
        };
        while let Some(mut v) = stack.pop() {
            match &mut v {
                Json::Array(a) => stack.append(a),
                Json::Object(o) => stack.extend(mem::take(o).into_iter().map(|(_, v)| v)),
                _ => {}
            }
        }
    }
}

fn nested(v: &Json) -> bool {
    matches!(v, Json::Array(_) | Json::Object(_))
}

enum Partial {
    Array(Vec<Json>),
    Object(Vec<(String, Json)>, String),
}

impl<'a> OfJson<'a> for Json {
    fn of_json(lx: &mut Lexer<'a>) -> Result<Self, Error> {
        let mut stack: Vec<Partial> = Vec::new();
        loop {
            let v = match lx.token()? {
                Token::ObjectStart => {
                    stack.push(Partial::Object(Vec::new(), String::new()));
                    continue;
                }
                Token::ArrayStart => {
                    stack.push(Partial::Array(Vec::new()));
                    continue;
                }
                Token::Key(k) => {
                    if let Some(Partial::Object(_, key)) = stack.last_mut() {
                        *key = k.cow().into_owned();
                    }
                    continue;
                }
                Token::ObjectEnd | Token::ArrayEnd => match stack.pop() {
                    Some(Partial::Array(a)) => Json::Array(a),
                    Some(Partial::Object(o, _)) => Json::Object(o),
                    None => unreachable!("lexer balances containers"),
                },
                Token::Str(s) => Json::String(s.cow().into_owned()),
                Token::Num(n) => Json::Number(n.as_str().to_owned()),
                Token::Bool(b) => Json::Bool(b),
                Token::Null => Json::Null,
            };
            match stack.last_mut() {
                None => return Ok(v),
                Some(Partial::Array(a)) => a.push(v),
                Some(Partial::Object(o, key)) => {
                    o.push((mem::take(key), v));
                }
            }
        }
    }
}

enum Frame<'j> {
    Array(slice::Iter<'j, Json>),
    Object(slice::Iter<'j, (String, Json)>),
}

impl JsonOf for Json {
    fn json_of(&self, out: &mut Out<'_>) -> Result<(), Error> {
        let mut stack: Vec<Frame<'_>> = Vec::new();
        let mut next = Some(self);
        loop {
            match next.take() {
                Some(Json::Null) => out.null(),
                Some(Json::Bool(b)) => out.bool(*b),
                Some(Json::Number(n)) => out.number(n)?,
                Some(Json::String(s)) => out.str(s),
                Some(Json::Array(a)) => {
                    out.begin_array();
                    stack.push(Frame::Array(a.iter()));
                }
                Some(Json::Object(o)) => {
                    out.begin_object();
                    stack.push(Frame::Object(o.iter()));
                }
                None => {}
            }
            match stack.last_mut() {
                None => return Ok(()),
                Some(Frame::Array(it)) => {
                    next = it.next();
                    if next.is_none() {
                        out.end_array();
                        stack.pop();
                    }
                }
                Some(Frame::Object(it)) => {
                    if let Some((k, v)) = it.next() {
                        out.key(k);
                        next = Some(v);
                    } else {
                        out.end_object();
                        stack.pop();
                    }
                }
            }
        }
    }
}

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = if f.alternate() {
            crate::to_string_hum(self, 2)
        } else {
            crate::to_string(self)
        };
        f.write_str(&s.map_err(|_| fmt::Error)?)
    }
}
