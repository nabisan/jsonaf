use std::fmt::Write;

use proc_macro::{Delimiter, Spacing, TokenStream, TokenTree};

#[proc_macro_derive(OfJson, attributes(json))]
pub fn derive_of_json(input: TokenStream) -> TokenStream {
    run(input, of_json)
}

#[proc_macro_derive(JsonOf, attributes(json))]
pub fn derive_json_of(input: TokenStream) -> TokenStream {
    run(input, |item| Ok(json_of(item)))
}

fn run(input: TokenStream, expand: impl Fn(&Item) -> Result<String, String>) -> TokenStream {
    let code = match parse(input).and_then(|item| expand(&item)) {
        Ok(code) => code,
        Err(msg) => format!("::core::compile_error!({:?});", format!("json: {msg}")),
    };
    code.parse().expect("generated code is valid Rust")
}

enum Param {
    Lifetime(String),
    Type(String),
    Const { decl: String, name: String },
}

enum Mode {
    Required,
    Default(String),
    Option,
}

struct Field {
    name: String,
    key: String,
    mode: Mode,
    string: bool,
}

enum Fields {
    Unit,
    Named(Vec<Field>),
    Tuple(Vec<bool>),
}

struct Variant {
    name: String,
    key: String,
    fields: Fields,
}

enum Body {
    Struct(Fields),
    Enum(Vec<Variant>),
}

struct Item {
    name: String,
    allow_extra_fields: bool,
    tag: Option<String>,
    params: Vec<Param>,
    body: Body,
}

fn is_punct(t: Option<&TokenTree>, c: char) -> bool {
    matches!(t, Some(TokenTree::Punct(p)) if p.as_char() == c)
}

fn ident(t: Option<&TokenTree>) -> Option<String> {
    match t {
        Some(TokenTree::Ident(i)) => Some(i.to_string()),
        _ => None,
    }
}

fn group(t: Option<&TokenTree>, d: Delimiter) -> Option<Vec<TokenTree>> {
    match t {
        Some(TokenTree::Group(g)) if g.delimiter() == d => Some(g.stream().into_iter().collect()),
        _ => None,
    }
}

fn split(t: &[TokenTree], angles: bool) -> Vec<&[TokenTree]> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0i32, 0);
    for (i, tt) in t.iter().enumerate() {
        let TokenTree::Punct(p) = tt else { continue };
        let arrow = i > 0
            && matches!(&t[i - 1], TokenTree::Punct(q) if q.as_char() == '-' && q.spacing() == Spacing::Joint);
        match p.as_char() {
            '<' if angles => depth += 1,
            '>' if angles && !arrow => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&t[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < t.len() {
        parts.push(&t[start..]);
    }
    parts
}

type Attrs = Vec<(String, Option<Vec<TokenTree>>)>;

// Leading #[...] and visibility; collects the contents of every #[json(...)].
fn attrs(t: &[TokenTree]) -> Result<(Attrs, usize), String> {
    let mut out = Vec::new();
    let mut i = 0;
    loop {
        if is_punct(t.get(i), '#')
            && let Some(attr) = group(t.get(i + 1), Delimiter::Bracket)
        {
            i += 2;
            if ident(attr.first()).as_deref() != Some("json") {
                continue;
            }
            let inner =
                group(attr.get(1), Delimiter::Parenthesis).ok_or("expected #[json(...)]")?;
            for part in split(&inner, false) {
                let key = ident(part.first()).ok_or("expected an attribute name")?;
                let value = match part {
                    [_] => None,
                    [_, eq, rest @ ..] if is_punct(Some(eq), '=') && !rest.is_empty() => {
                        Some(rest.to_vec())
                    }
                    _ => return Err(format!("malformed #[json({key} ...)]")),
                };
                out.push((key, value));
            }
        } else if ident(t.get(i)).as_deref() == Some("pub") {
            i += 1;
            if group(t.get(i), Delimiter::Parenthesis).is_some() {
                i += 1;
            }
        } else {
            return Ok((out, i));
        }
    }
}

fn string_lit(v: &[TokenTree], what: &str) -> Result<String, String> {
    let s = match v {
        [TokenTree::Literal(l)] => l.to_string(),
        _ => String::new(),
    };
    match s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        Some(s) if !s.contains('\\') => Ok(s.to_owned()),
        _ => Err(format!("{what} expects a plain string literal")),
    }
}

fn unraw(name: &str) -> &str {
    name.strip_prefix("r#").unwrap_or(name)
}

fn field(f: &[TokenTree]) -> Result<Field, String> {
    let (attrs, i) = attrs(f)?;
    let name = ident(f.get(i)).ok_or("expected a field name")?;
    if !is_punct(f.get(i + 1), ':') {
        return Err("expected a field type".to_owned());
    }
    let mut key = unraw(&name).to_owned();
    let mut mode = Mode::Required;
    let mut string = false;
    for (k, v) in attrs {
        let m = match (k.as_str(), v) {
            ("rename", Some(v)) => {
                key = string_lit(&v, "rename")?;
                continue;
            }
            ("string", None) => {
                string = true;
                continue;
            }
            ("default", Some(v)) => {
                Mode::Default(v.into_iter().collect::<TokenStream>().to_string())
            }
            ("option", None) => Mode::Option,
            (k, _) => return Err(format!("unknown field attribute {k}")),
        };
        if !matches!(mode, Mode::Required) {
            return Err(format!("field {name} has both default and option"));
        }
        mode = m;
    }
    Ok(Field {
        name,
        key,
        mode,
        string,
    })
}

fn parse_fields(t: Option<&TokenTree>) -> Result<Fields, String> {
    if let Some(body) = group(t, Delimiter::Brace) {
        let fields = split(&body, true)
            .into_iter()
            .map(field)
            .collect::<Result<_, _>>()?;
        return Ok(Fields::Named(fields));
    }
    if let Some(body) = group(t, Delimiter::Parenthesis) {
        let quoted = split(&body, true)
            .into_iter()
            .map(|p| {
                let mut string = false;
                for (k, v) in attrs(p)?.0 {
                    match (k.as_str(), v) {
                        ("string", None) => string = true,
                        (k, _) => return Err(format!("unknown tuple field attribute {k}")),
                    }
                }
                Ok(string)
            })
            .collect::<Result<_, String>>()?;
        return Ok(Fields::Tuple(quoted));
    }
    Ok(Fields::Unit)
}

fn parse_variants(t: Option<&TokenTree>) -> Result<Vec<Variant>, String> {
    let body = group(t, Delimiter::Brace).ok_or("expected an enum body")?;
    split(&body, false)
        .into_iter()
        .map(|v| {
            let (attrs, i) = attrs(v)?;
            let name = ident(v.get(i)).ok_or("expected a variant name")?;
            if is_punct(v.get(i + 1), '=') {
                return Err("explicit discriminants are not supported".to_owned());
            }
            let mut key = unraw(&name).to_owned();
            for (k, value) in attrs {
                match (k.as_str(), value) {
                    ("rename", Some(value)) => key = string_lit(&value, "rename")?,
                    (k, _) => return Err(format!("unknown variant attribute {k}")),
                }
            }
            Ok(Variant {
                name,
                key,
                fields: parse_fields(v.get(i + 1))?,
            })
        })
        .collect()
}

fn parse_params(t: &[TokenTree]) -> Result<Vec<Param>, String> {
    split(t, true)
        .into_iter()
        .map(|p| match p {
            [TokenTree::Punct(q), TokenTree::Ident(i)] if q.as_char() == '\'' => {
                Ok(Param::Lifetime(format!("'{i}")))
            }
            [TokenTree::Ident(i)] => Ok(Param::Type(i.to_string())),
            [
                TokenTree::Ident(c),
                TokenTree::Ident(n),
                TokenTree::Punct(colon),
                ty @ ..,
            ] if c.to_string() == "const"
                && colon.as_char() == ':'
                && !ty.iter().any(|t| is_punct(Some(t), '=')) =>
            {
                let ty: Vec<String> = ty.iter().map(ToString::to_string).collect();
                Ok(Param::Const {
                    decl: format!("const {n}: {}", ty.join(" ")),
                    name: n.to_string(),
                })
            }
            _ => Err("bounds and defaults on generic parameters are not supported".to_owned()),
        })
        .collect()
}

fn parse(input: TokenStream) -> Result<Item, String> {
    let t: Vec<TokenTree> = input.into_iter().collect();
    let (attrs, mut i) = attrs(&t)?;
    let mut allow_extra_fields = false;
    let mut tag = None;
    for (k, v) in attrs {
        match (k.as_str(), v) {
            ("allow_extra_fields", None) => allow_extra_fields = true,
            ("tag", Some(v)) => tag = Some(string_lit(&v, "tag")?),
            (k, _) => return Err(format!("unknown container attribute {k}")),
        }
    }
    let kind = ident(t.get(i)).ok_or("expected struct or enum")?;
    let name = ident(t.get(i + 1)).ok_or("expected a type name")?;
    i += 2;
    let mut params = Vec::new();
    if is_punct(t.get(i), '<') {
        let mut depth = 0;
        let end = t[i..]
            .iter()
            .position(|tt| {
                depth += i32::from(is_punct(Some(tt), '<')) - i32::from(is_punct(Some(tt), '>'));
                depth == 0
            })
            .ok_or("unclosed generics")?;
        params = parse_params(&t[i + 1..i + end])?;
        i += end + 1;
    }
    if ident(t.get(i)).as_deref() == Some("where") {
        return Err("where clauses are not supported".to_owned());
    }
    let body = match kind.as_str() {
        "struct" => Body::Struct(parse_fields(t.get(i))?),
        "enum" => Body::Enum(parse_variants(t.get(i))?),
        _ => return Err("expected struct or enum".to_owned()),
    };
    match (&body, &tag) {
        (Body::Struct(_), Some(_)) => return Err("tag applies to enums only".to_owned()),
        (Body::Enum(v), _) if v.is_empty() => {
            return Err("empty enums are not supported".to_owned());
        }
        (Body::Enum(v), None) if v.iter().any(|v| !matches!(v.fields, Fields::Unit)) => {
            return Err("an enum with fields needs #[json(tag = \"..\")]".to_owned());
        }
        (Body::Enum(v), Some(_)) if v.iter().any(|v| matches!(v.fields, Fields::Tuple(_))) => {
            return Err("tuple variants are not supported".to_owned());
        }
        _ => {}
    }
    Ok(Item {
        name,
        allow_extra_fields,
        tag,
        params,
        body,
    })
}

const OK: &str = "::core::result::Result::Ok";
const ERR: &str = "::core::result::Result::Err";
const SOME: &str = "::core::option::Option::Some";
const NONE: &str = "::core::option::Option::None";
const R: &str = "::jsonaf::Reason";

fn header(item: &Item, tr: &str, input: Option<&str>) -> String {
    let (mut decls, mut args, mut bounds) = (Vec::new(), Vec::new(), String::new());
    if let Some(lt) = input
        && !item
            .params
            .iter()
            .any(|p| matches!(p, Param::Lifetime(n) if n == lt))
    {
        decls.push(lt);
    }
    let tr = match input {
        Some(lt) => format!("{tr}<{lt}>"),
        None => tr.to_owned(),
    };
    for p in &item.params {
        match p {
            Param::Lifetime(n) => {
                decls.push(n.as_str());
                args.push(n.as_str());
            }
            Param::Type(n) => {
                decls.push(n.as_str());
                args.push(n.as_str());
                write!(bounds, "{n}: {tr}, ").expect("String write");
            }
            Param::Const { decl, name } => {
                decls.push(decl.as_str());
                args.push(name.as_str());
            }
        }
    }
    format!(
        "#[automatically_derived] impl<{}> {tr} for {}<{}> where {bounds}",
        decls.join(", "),
        item.name,
        args.join(", ")
    )
}

fn input_lifetime(item: &Item) -> Result<String, String> {
    let lts: Vec<&String> = item
        .params
        .iter()
        .filter_map(|p| match p {
            Param::Lifetime(n) => Some(n),
            _ => None,
        })
        .collect();
    match lts.as_slice() {
        [] => Ok("'__a".to_owned()),
        [lt] => Ok((*lt).clone()),
        _ => Err("at most one lifetime parameter is supported".to_owned()),
    }
}

fn bind(i: usize) -> String {
    format!("__f{i}")
}

fn pattern(path: &str, fields: &Fields) -> String {
    match fields {
        Fields::Unit => path.to_owned(),
        Fields::Named(f) => {
            let b: Vec<String> = f
                .iter()
                .enumerate()
                .map(|(i, f)| format!("{}: {}", f.name, bind(i)))
                .collect();
            format!("{path} {{ {} }}", b.join(", "))
        }
        Fields::Tuple(q) => format!(
            "{path}({})",
            (0..q.len()).map(bind).collect::<Vec<_>>().join(", ")
        ),
    }
}

fn one(string: bool) -> &'static str {
    if string {
        "::jsonaf::quoted(__lx)"
    } else {
        "::jsonaf::OfJson::of_json(__lx)"
    }
}

fn put(string: bool, v: &str) -> String {
    if string {
        format!("::jsonaf::write_quoted({v}, __out)")
    } else {
        format!("::jsonaf::JsonOf::json_of({v}, __out)")
    }
}

fn decode(f: &Field) -> String {
    let one = one(f.string);
    let v = match f.mode {
        Mode::Option => {
            format!("(if __lx.null()? {{ {OK}({NONE}) }} else {{ {one}.map({SOME}) }})")
        }
        Mode::Required | Mode::Default(_) => one.to_owned(),
    };
    format!("{v}.map_err(|__e| __e.within_field({:?}))?", f.key)
}

// Decodes the object's fields; `tag` is the key the tagged enum skips.
fn record_of(path: &str, fields: &[Field], allow_extra: bool, tag: Option<&str>) -> String {
    let mut s = "__lx.begin_object()?; ".to_owned();
    let mut arms = String::new();
    for (i, f) in fields.iter().enumerate() {
        let b = bind(i);
        writeln!(s, "let mut {b} = {NONE};").expect("String write");
        write!(
            arms,
            "{k:?} => {{ if {b}.is_some() {{ return {ERR}(__lx.fail({R}::Duplicate({k:?}))); }} {b} = {SOME}({}); }} ",
            decode(f),
            k = f.key
        )
        .expect("String write");
    }
    if let Some(t) = tag {
        s.push_str("let mut __tags = 0u8; ");
        write!(
            arms,
            "{t:?} => {{ __tags += 1; if __tags > 1 {{ return {ERR}(__lx.fail({R}::Duplicate({t:?}))); }} __lx.skip()?; }} "
        )
        .expect("String write");
    }
    let other = if allow_extra {
        "_ => __lx.skip()?,".to_owned()
    } else {
        format!(
            "__o => return {ERR}(__lx.fail({R}::Unknown(::std::borrow::ToOwned::to_owned(__o)))),"
        )
    };
    let init: Vec<String> = fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let b = bind(i);
            let missing = match &f.mode {
                Mode::Required => format!("return {ERR}(__lx.fail({R}::Missing({:?})))", f.key),
                Mode::Default(e) => e.clone(),
                Mode::Option => NONE.to_owned(),
            };
            format!(
                "{}: match {b} {{ {SOME}(__v) => __v, {NONE} => {missing} }}",
                f.name
            )
        })
        .collect();
    write!(
        s,
        "while let {SOME}(__k) = __lx.next_key()? {{ match &*__k.cow() {{ {arms} {other} }} }} \
         {OK}({path} {{ {} }})",
        init.join(", ")
    )
    .expect("String write");
    s
}

fn tuple_of(path: &str, quoted: &[bool]) -> String {
    let n = quoted.len();
    let mut s = "__lx.begin_array()?; ".to_owned();
    let short = format!("{ERR}(__lx.fail({R}::Expected(\"an array of {n}\")))");
    let items: Vec<String> = quoted
        .iter()
        .enumerate()
        .map(|(i, &q)| {
            format!(
                "{{ if !__lx.next_item()? {{ return {short}; }} {}.map_err(|__e| __e.within_index({i}))? }}",
                one(q)
            )
        })
        .collect();
    write!(
        s,
        "let __v = {path}({}); if __lx.next_item()? {{ return {short}; }} {OK}(__v)",
        items.join(", ")
    )
    .expect("String write");
    s
}

fn unknown_tag() -> String {
    format!("__o => return {ERR}(__lx.fail({R}::Unknown(::std::borrow::ToOwned::to_owned(__o)))),")
}

fn enum_of(item: &Item, variants: &[Variant]) -> String {
    let Some(tag) = &item.tag else {
        let mut arms = String::new();
        for v in variants {
            write!(arms, "{:?} => {OK}(Self::{}), ", v.key, v.name).expect("String write");
        }
        return format!(
            "let __s = __lx.str()?; match &*__s.cow() {{ {arms} {} }}",
            unknown_tag()
        );
    };
    let (mut index, mut arms) = (String::new(), String::new());
    for (i, v) in variants.iter().enumerate() {
        let path = format!("Self::{}", v.name);
        let body = match &v.fields {
            Fields::Named(f) => record_of(&path, f, item.allow_extra_fields, Some(tag)),
            _ => record_of(&path, &[], item.allow_extra_fields, Some(tag)),
        };
        write!(index, "{:?} => {i}, ", v.key).expect("String write");
        write!(arms, "{i} => {{ {body} }} ").expect("String write");
    }
    format!(
        "let __m = __lx.mark(); __lx.begin_object()?; \
         let __t = loop {{ match __lx.next_key()? {{ \
             {SOME}(__k) if &*__k.cow() == {tag:?} => break __lx.str()?, \
             {SOME}(_) => __lx.skip()?, \
             {NONE} => return {ERR}(__lx.fail({R}::Missing({tag:?}))), \
         }} }}; \
         let __i: usize = match &*__t.cow() {{ {index} {} }}; \
         __lx.rewind(__m); \
         match __i {{ {arms} _ => ::core::unreachable!() }}",
        unknown_tag()
    )
}

fn of_json(item: &Item) -> Result<String, String> {
    let lt = input_lifetime(item)?;
    let body = match &item.body {
        Body::Struct(Fields::Unit) => {
            format!("<() as ::jsonaf::OfJson<{lt}>>::of_json(__lx).map(|()| Self)")
        }
        Body::Struct(Fields::Tuple(q)) if q.len() == 1 => format!("{}.map(Self)", one(q[0])),
        Body::Struct(Fields::Tuple(q)) => tuple_of("Self", q),
        Body::Struct(Fields::Named(f)) => record_of("Self", f, item.allow_extra_fields, None),
        Body::Enum(v) => enum_of(item, v),
    };
    Ok(format!(
        "{} {{ fn of_json(__lx: &mut ::jsonaf::Lexer<{lt}>) -> ::core::result::Result<Self, ::jsonaf::Error> {{ {body} }} }}",
        header(item, "::jsonaf::OfJson", Some(&lt))
    ))
}

fn write_value(f: &Field, v: &str) -> String {
    format!(
        "{}.map_err(|__e| __e.within_field({:?}))?;",
        put(f.string, v),
        f.key
    )
}

fn record_to(fields: &[Field], tag: Option<(&str, &str)>) -> String {
    let mut s = "__out.begin_object(); ".to_owned();
    if let Some((t, v)) = tag {
        write!(s, "__out.key({t:?}); __out.str({v:?}); ").expect("String write");
    }
    for (i, f) in fields.iter().enumerate() {
        let b = bind(i);
        let line = match f.mode {
            Mode::Option => format!(
                "if let {SOME}(__v) = {b} {{ __out.key({:?}); {} }}",
                f.key,
                write_value(f, "__v")
            ),
            Mode::Required | Mode::Default(_) => {
                format!("__out.key({:?}); {}", f.key, write_value(f, &b))
            }
        };
        s.push_str(&line);
    }
    s.push_str("__out.end_object(); ");
    s
}

fn json_of(item: &Item) -> String {
    let body = match &item.body {
        Body::Struct(Fields::Unit) => "__out.null();".to_owned(),
        Body::Struct(Fields::Tuple(q)) if q.len() == 1 => format!("{}?;", put(q[0], "&self.0")),
        Body::Struct(f @ Fields::Tuple(q)) => {
            let mut items = String::new();
            for (i, &q) in q.iter().enumerate() {
                let p = put(q, &bind(i));
                write!(items, "{p}.map_err(|__e| __e.within_index({i}))?; ").expect("String write");
            }
            format!(
                "let {} = self; __out.begin_array(); {items} __out.end_array();",
                pattern("Self", f)
            )
        }
        Body::Struct(f @ Fields::Named(fields)) => {
            format!(
                "let {} = self; {}",
                pattern("Self", f),
                record_to(fields, None)
            )
        }
        Body::Enum(variants) => {
            let mut arms = String::new();
            for v in variants {
                let pat = pattern(&format!("Self::{}", v.name), &v.fields);
                let e = match (&item.tag, &v.fields) {
                    (None, _) => format!("__out.str({:?});", v.key),
                    (Some(t), Fields::Named(f)) => record_to(f, Some((t, &v.key))),
                    (Some(t), _) => record_to(&[], Some((t, &v.key))),
                };
                write!(arms, "{pat} => {{ {e} }} ").expect("String write");
            }
            format!("match self {{ {arms} }}")
        }
    };
    format!(
        "{} {{ fn json_of(&self, __out: &mut ::jsonaf::Out<'_>) -> ::core::result::Result<(), ::jsonaf::Error> {{ {body} {OK}(()) }} }}",
        header(item, "::jsonaf::JsonOf", None)
    )
}
