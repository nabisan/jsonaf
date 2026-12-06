use fixed::Fixed;
use jsonaf::{Json, OfJson, Reason, from_str, to_string};

fn reason<'a, T: OfJson<'a> + std::fmt::Debug>(s: &'a str) -> Reason {
    from_str::<T>(s).expect_err("rejects").reason().clone()
}

#[test]
fn integers_are_exact() {
    assert_eq!(from_str::<i64>("1e3"), Ok(1000));
    assert_eq!(from_str::<i64>("1.5e1"), Ok(15));
    assert_eq!(from_str::<i64>("1500e-2"), Ok(15));
    assert_eq!(from_str::<i64>("-0"), Ok(0));
    assert_eq!(from_str::<u64>("-0"), Ok(0));
    assert_eq!(from_str::<i64>("-9223372036854775808"), Ok(i64::MIN));
    assert_eq!(from_str::<u64>("18446744073709551615"), Ok(u64::MAX));
    assert_eq!(from_str::<u64>("1.8446744073709551615e19"), Ok(u64::MAX));
    assert_eq!(from_str::<i8>("-128"), Ok(-128));
    assert_eq!(reason::<i8>("128"), Reason::Range);
    assert_eq!(reason::<u64>("-1"), Reason::Range);
    assert_eq!(reason::<u64>("18446744073709551616"), Reason::Range);
    assert_eq!(reason::<i64>("9223372036854775808"), Reason::Range);
    assert_eq!(reason::<i64>("1.5"), Reason::Decimals);
    assert_eq!(reason::<i64>("1e-1"), Reason::Decimals);
    assert_eq!(reason::<i64>("1e99999999999999999999"), Reason::Range);
    assert_eq!(from_str::<i64>("0e99999999999999999999"), Ok(0));
    assert_eq!(reason::<i64>("1e-99999999999999999999"), Reason::Decimals);
    assert_eq!(reason::<i64>("\"1\""), Reason::Expected("a number"));
}

#[test]
fn floats() {
    assert_eq!(from_str::<f64>("1e3"), Ok(1000.0));
    assert_eq!(from_str::<f64>("-9.62e-5"), Ok(-9.62e-5));
    assert_eq!(from_str::<f64>("1e-400"), Ok(0.0));
    assert_eq!(reason::<f64>("1e400"), Reason::Range);
    assert_eq!(from_str::<f32>("0.1"), Ok(0.1));
    assert_eq!(reason::<f32>("1e39"), Reason::Range);
    for (x, s) in [
        (0.1f32, "0.1"),
        (1e21, "1e+21"),
        (16_777_216.0, "16777216"),
        (-1.5e-7, "-1.5e-7"),
        (f32::MAX, "3.4028235e+38"),
    ] {
        assert_eq!(to_string(&x).as_deref(), Ok(s));
    }
    assert_eq!(
        to_string(&f32::INFINITY)
            .expect_err("non-finite")
            .reason()
            .clone(),
        Reason::NonFinite
    );
}

#[test]
fn fixed() {
    assert_eq!(from_str::<Fixed<0>>("1.0e3"), Ok(Fixed::lit("1000")));
    assert_eq!(
        from_str::<Fixed<8>>("-9.62e-5"),
        Ok(Fixed::lit("-0.0000962"))
    );
    assert_eq!(reason::<Fixed<4>>("-9.62e-5"), Reason::Decimals);
    assert_eq!(reason::<Fixed<18>>("10"), Reason::Range);
    assert_eq!(to_string(&Fixed::<2>::lit("-0.05")).as_deref(), Ok("-0.05"));
}

#[test]
fn quoted() {
    #[derive(jsonaf::OfJson, jsonaf::JsonOf, Debug, PartialEq)]
    struct Q(#[json(string)] Fixed<2>);

    assert_eq!(from_str::<Q>("\"46559.09\""), Ok(Q(Fixed::lit("46559.09"))));
    assert_eq!(from_str::<Q>("\"1e2\""), Ok(Q(Fixed::lit("100"))));
    for bad in [
        "\" 1\"",
        "\"1 \"",
        "\"\"",
        "\"-\"",
        "\"1,2\"",
        "\"\\u0031\"",
        "1",
        "\"1.001\"",
    ] {
        assert!(from_str::<Q>(bad).is_err(), "{bad}");
    }
    assert_eq!(reason::<Q>("\"1.001\""), Reason::Decimals);
    assert_eq!(to_string(&Q(Fixed::lit("1.5"))).as_deref(), Ok("\"1.50\""));
}

#[test]
fn tree() {
    let v = Json::parse(r#"{"a":[1,"x",null],"a":2,"b":{"c":true}}"#).expect("parses");
    assert_eq!(
        v.get("a").and_then(|a| a.index(1)).and_then(Json::as_str),
        Some("x")
    );
    assert_eq!(
        v.get("b").and_then(|b| b.get("c")).and_then(Json::as_bool),
        Some(true)
    );
    assert_eq!(v.as_object().map(<[_]>::len), Some(3));
    assert!(
        v.get("a")
            .and_then(|a| a.index(2))
            .is_some_and(Json::is_null)
    );
    assert_eq!(
        v.get("a")
            .and_then(|a| a.index(0))
            .and_then(Json::as_num)
            .map(|n| n.i64()),
        Some(Ok(1))
    );
    assert_eq!(
        to_string(&Json::Number("01".into()))
            .expect_err("bad")
            .reason()
            .clone(),
        Reason::Number
    );
    assert_eq!(
        to_string(&Json::String("\u{2028}\u{7f}é\u{0}".into())).as_deref(),
        Ok("\"\u{2028}\u{7f}é\\u0000\"")
    );
    assert_eq!(
        from_str::<Json>("\"\\ud83d\\ude00\\u00e9\\/\\b\"")
            .as_ref()
            .map(|j| j.as_str()),
        Ok(Some("😀é/\u{8}"))
    );
}

fn agree<const D: u32>(s: &str) {
    let fast = from_str::<Fixed<D>>(s).map_err(|e| e.reason().clone());
    let slow = Json::parse(s)
        .expect("number")
        .as_num()
        .expect("number")
        .fixed::<D>();
    assert_eq!(fast, slow, "{s} at {D}");
    let n = Json::parse(s).expect("number");
    let n = n.as_num().expect("number");
    let reason = |e: jsonaf::Error| e.reason().clone();
    assert_eq!(from_str::<i64>(s).map_err(reason), n.i64(), "{s} i64");
    assert_eq!(from_str::<u64>(s).map_err(reason), n.u64(), "{s} u64");
    let f = from_str::<f64>(s).map_err(reason).map(f64::to_bits);
    assert_eq!(f, n.f64().map(f64::to_bits), "{s} f64");
}

#[test]
fn fixed_fast_path_agrees() {
    let mut cases: Vec<String> = [
        "0",
        "-0",
        "0e5",
        "0.000e-99",
        "1",
        "-1",
        "1e3",
        "1.0e3",
        "8.0085e6",
        "-9.62e-5",
        "46474.0",
        "1001070.0",
        "-0.023610472350995344",
        "9.223372036854775807",
        "-9.223372036854775808",
        "922337203685477.5807",
        "922337203685477.5808",
        "-922337203685477.5808",
        "-922337203685477.5809",
        "123456789012345678",
        "1234567890123456789",
        "1e18",
        "1e19",
        "1e-18",
        "1e-19",
        "5e-1",
        "15e-1",
        "100e-2",
        "0.1",
        "1e400",
        "1e-400",
        "999999999999999999e-18",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    for m in ["1", "25", "1005", "123456", "99999999"] {
        for e in -24..=24 {
            cases.push(format!("{m}e{e}"));
            cases.push(format!("-{m}.0e{e}"));
        }
    }
    for s in &cases {
        agree::<0>(s);
        agree::<2>(s);
        agree::<4>(s);
        agree::<8>(s);
        agree::<18>(s);
    }
}
