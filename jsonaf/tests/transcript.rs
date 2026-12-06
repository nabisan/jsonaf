use std::fs;
use std::path::PathBuf;

use expect_test::expect;
use fixed::Fixed;
use jsonaf::{Json, JsonOf, OfJson, from_str, to_string, to_string_hum};

fn data(name: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    fs::read_to_string(dir.join(name)).expect("fixture")
}

#[derive(OfJson, JsonOf, Debug)]
struct Rpc<'a, T> {
    jsonrpc: &'a str,
    result: T,
    #[json(rename = "usIn")]
    us_in: u64,
    #[json(rename = "usOut")]
    us_out: u64,
    #[json(rename = "usDiff")]
    us_diff: u64,
    testnet: bool,
}

#[derive(OfJson, JsonOf, Debug, PartialEq)]
enum State {
    #[json(rename = "open")]
    Open,
    #[json(rename = "closed")]
    Closed,
}

#[derive(OfJson, JsonOf, Debug)]
struct Level(Fixed<1>, Fixed<0>);

#[derive(OfJson, JsonOf, Debug)]
#[json(allow_extra_fields)]
struct Book<'a> {
    timestamp: u64,
    state: State,
    change_id: u64,
    instrument_name: &'a str,
    bids: Vec<Level>,
    asks: Vec<Level>,
    mark_price: Fixed<2>,
    interest_value: Fixed<18>,
    current_funding: Fixed<8>,
    funding_8h: Fixed<8>,
    stats: Json,
}

fn deribit_book() {
    let text = data("data/deribit_book.json");
    let r: Rpc<Book> = from_str(&text).expect("decodes");
    let b = &r.result;
    println!(
        "{} {:?} change {} at {}",
        b.instrument_name, b.state, b.change_id, b.timestamp
    );
    println!("bids {} asks {}", b.bids.len(), b.asks.len());
    println!("bid[6] {} x {}", b.bids[6].0, b.bids[6].1);
    println!("bid[15] {} x {}", b.bids[15].0, b.bids[15].1);
    println!("ask[1] {} x {}", b.asks[1].0, b.asks[1].1);
    println!("mark {} interest {}", b.mark_price, b.interest_value);
    println!("funding {} 8h {}", b.current_funding, b.funding_8h);
    println!(
        "stats.volume_usd {}",
        b.stats
            .get("volume_usd")
            .and_then(Json::as_num)
            .expect("num")
    );
    println!("rpc {} {}us testnet {}", r.jsonrpc, r.us_diff, r.testnet);
    let back = to_string(&r).expect("prints");
    let again: Rpc<Book> = from_str(&back).expect("decodes own output");
    println!("round trip {}", to_string(&again).expect("prints") == back);
    expect!(
        r"
        BTC-PERPETUAL Open change 130057862371 at 1796572057157
        bids 20 asks 20
        bid[6] 46474.0 x 1000
        bid[15] 46390.0 x 8008500
        ask[1] 46491.0 x 25000
        mark 46483.81 interest -0.023610472350995344
        funding -0.00009620 8h -0.00003633
        stats.volume_usd 11602637790.0
        rpc 2.0 295us testnet true
        round trip true
        "
    );
}

#[derive(OfJson, JsonOf, Debug)]
struct Funding {
    current_funding: Fixed<4>,
}

fn deribit_errors() {
    let text = data("data/deribit_ticker.json");
    for e in [
        from_str::<Rpc<Funding>>(&text).map(|_| ()),
        from_str::<Rpc<Book>>(&text).map(|_| ()),
    ] {
        println!("{}", e.expect_err("rejects"));
    }
    expect!(
        r#"
        1:28: result: unknown field or tag "timestamp"
        1:827: result: missing field "change_id"
        "#
    );
}

#[derive(OfJson, JsonOf, Debug)]
struct Quote(#[json(string)] Fixed<2>, #[json(string)] Fixed<8>);

#[derive(OfJson, JsonOf, Debug)]
struct Depth {
    #[json(rename = "lastUpdateId")]
    last_update_id: u64,
    bids: Vec<Quote>,
    asks: Vec<Quote>,
}

#[derive(OfJson, JsonOf, Debug)]
struct Trade {
    id: u64,
    #[json(string)]
    price: Fixed<2>,
    #[json(string)]
    qty: Fixed<8>,
    #[json(rename = "quoteQty", string)]
    quote_qty: Fixed<8>,
    time: u64,
    #[json(rename = "isBuyerMaker")]
    is_buyer_maker: bool,
    #[json(rename = "isBestMatch")]
    is_best_match: bool,
}

fn binance() {
    let d: Depth = from_str(&data("data/binance_depth.json")).expect("decodes");
    println!(
        "depth {} bids {} asks {}",
        d.last_update_id,
        d.bids.len(),
        d.asks.len()
    );
    println!(
        "best {} x {} / {} x {}",
        d.bids[0].0, d.bids[0].1, d.asks[0].0, d.asks[0].1
    );
    let t: Vec<Trade> = from_str(&data("data/binance_trades.json")).expect("decodes");
    for x in &t {
        println!(
            "{} {} x {} = {} maker {}",
            x.id, x.price, x.qty, x.quote_qty, x.is_buyer_maker
        );
    }
    println!("{}", to_string(&t[0]).expect("prints"));
    println!("{}", to_string(&d.bids[0]).expect("prints"));
    expect!(
        r#"
        depth 104720309774 bids 20 asks 20
        best 46559.09 x 1.54395000 / 46559.10 x 0.04276000
        6988819785 46559.09 x 0.00267000 = 124.31277030 maker true
        6988819786 46559.10 x 0.00012000 = 5.58709200 maker false
        6988819787 46559.10 x 0.00012000 = 5.58709200 maker false
        6988819788 46559.10 x 0.00012000 = 5.58709200 maker false
        6988819789 46559.10 x 0.00072000 = 33.52255200 maker false
        {"id":6988819785,"price":"46559.09","qty":"0.00267000","quoteQty":"124.31277030","time":1796572058590,"isBuyerMaker":true,"isBestMatch":true}
        ["46559.09","1.54395000"]
        "#
    );
}

#[derive(OfJson, JsonOf, Debug, PartialEq)]
#[json(tag = "type")]
enum Event<'a> {
    #[json(rename = "trade")]
    Trade { px: Fixed<2>, qty: i64 },
    #[json(rename = "status")]
    Status { text: &'a str },
    #[json(rename = "heartbeat")]
    Heartbeat,
}

#[derive(OfJson, JsonOf, Debug, PartialEq)]
struct Order {
    id: i64,
    #[json(default = 1)]
    qty: i64,
    #[json(option)]
    venue: Option<String>,
    tags: Vec<String>,
}

fn derive() {
    for s in [
        r#"{"type":"trade","px":101.25,"qty":3}"#,
        r#"{"qty":3,"px":1.0125e2,"type":"trade"}"#,
        r#"{"type":"status","text":"ok"}"#,
        r#"{"type":"heartbeat"}"#,
    ] {
        let e: Event = from_str(s).expect("decodes");
        println!("{e:?} -> {}", to_string(&e).expect("prints"));
    }
    for s in [
        r#"{"type":"trade","px":101.255,"qty":3}"#,
        r#"{"type":"fill"}"#,
        r#"{"px":1}"#,
        r#"{"type":"heartbeat","type":"heartbeat"}"#,
        r#"{"type":"status","text":"a\nb"}"#,
        r#"["trade"]"#,
    ] {
        println!("{}", from_str::<Event>(s).expect_err("rejects"));
    }
    for s in [
        r#"{"id":7,"tags":[]}"#,
        r#"{"id":7,"qty":2,"venue":"XNAS","tags":["a","b"]}"#,
        r#"{"id":7,"venue":null,"tags":[]}"#,
    ] {
        let o: Order = from_str(s).expect("decodes");
        println!("{o:?} -> {}", to_string(&o).expect("prints"));
    }
    for s in [
        r#"{"tags":[]}"#,
        r#"{"id":7,"id":8,"tags":[]}"#,
        r#"{"id":7,"tags":[],"px":1}"#,
        r#"{"id":7.5,"tags":[]}"#,
        r#"{"id":9223372036854775808,"tags":[]}"#,
        r#"{"id":7,"tags":["a",2]}"#,
    ] {
        println!("{}", from_str::<Order>(s).expect_err("rejects"));
    }
    let o = Order {
        id: 7,
        qty: 2,
        venue: Some("XNAS".into()),
        tags: vec!["a".into()],
    };
    println!("{}", to_string_hum(&o, 2).expect("prints"));
    println!("{}", to_string(&f64::NAN).expect_err("non-finite"));
    expect!(
        r#"
        Trade { px: Fixed<2>(101.25), qty: 3 } -> {"type":"trade","px":101.25,"qty":3}
        Trade { px: Fixed<2>(101.25), qty: 3 } -> {"type":"trade","px":101.25,"qty":3}
        Status { text: "ok" } -> {"type":"status","text":"ok"}
        Heartbeat -> {"type":"heartbeat"}
        1:22: px: more decimals than the type holds
        1:9: unknown field or tag "fill"
        1:8: missing field "type"
        1:21: duplicate field "type"
        1:25: text: expected a string without escapes
        1:1: expected an object
        Order { id: 7, qty: 1, venue: None, tags: [] } -> {"id":7,"qty":1,"tags":[]}
        Order { id: 7, qty: 2, venue: Some("XNAS"), tags: ["a", "b"] } -> {"id":7,"qty":2,"venue":"XNAS","tags":["a","b"]}
        Order { id: 7, qty: 1, venue: None, tags: [] } -> {"id":7,"qty":1,"tags":[]}
        1:11: missing field "id"
        1:9: duplicate field "id"
        1:19: unknown field or tag "px"
        1:7: id: more decimals than the type holds
        1:7: id: number out of range
        1:21: tags[1]: expected a string
        {
          "id": 7,
          "qty": 2,
          "venue": "XNAS",
          "tags": [
            "a"
          ]
        }
        non-finite float
        "#
    );
}

fn errors() {
    for s in [
        "",
        " ",
        "01",
        "+1",
        ".5",
        "1.",
        "1e",
        "-",
        "1-2",
        "NaN",
        "[1,]",
        "[1 2]",
        "{\"a\" 1}",
        "{\"a\":1,}",
        "{1:2}",
        "[",
        "\"abc",
        "\"a\u{1}\"",
        "\"\\x\"",
        "\"\\ud800\"",
        "\"\\udc00\\ud800\"",
        "\"\\u12\"",
        "tru",
        "nul",
        "[1]x",
        "[1]\n\n  ]",
        "\u{feff}[]",
    ] {
        println!("{s:?}: {}", Json::parse(s).expect_err("rejects"));
    }
    expect!(
        r#"
        "": 1:1: unexpected end of input
        " ": 1:2: unexpected end of input
        "01": 1:2: malformed number
        "+1": 1:1: unexpected '+'
        ".5": 1:1: unexpected '.'
        "1.": 1:3: malformed number
        "1e": 1:3: malformed number
        "-": 1:2: malformed number
        "1-2": 1:2: data after the value
        "NaN": 1:1: unexpected 'N'
        "[1,]": 1:4: unexpected ']'
        "[1 2]": 1:4: expected ',' or ']'
        "{\"a\" 1}": 1:6: expected ':'
        "{\"a\":1,}": 1:8: expected a string key
        "{1:2}": 1:2: expected a string key
        "[": 1:2: unexpected end of input
        "\"abc": 1:5: unexpected end of input
        "\"a\u{1}\"": 1:3: control character in string
        "\"\\x\"": 1:2: malformed escape
        "\"\\ud800\"": 1:2: unpaired surrogate
        "\"\\udc00\\ud800\"": 1:2: unpaired surrogate
        "\"\\u12\"": 1:2: malformed escape
        "tru": 1:4: unexpected end of input
        "nul": 1:4: unexpected end of input
        "[1]x": 1:4: data after the value
        "[1]\n\n  ]": 3:3: data after the value
        "\u{feff}[]": 1:1: unexpected '\u{feff}'
        "#
    );
}

fn implementation_defined() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/JSONTestSuite/test_parsing");
    let mut names: Vec<_> = fs::read_dir(&dir)
        .expect("suite")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("i_"))
        .collect();
    names.sort();
    for n in names {
        let bytes = fs::read(dir.join(&n)).expect("read");
        let verdict = match std::str::from_utf8(&bytes) {
            Err(_) => "rejected: not UTF-8".to_owned(),
            Ok(s) => match Json::parse(s) {
                Ok(_) => "accepted".to_owned(),
                Err(e) => format!("rejected: {}", e.reason()),
            },
        };
        println!("{n} {verdict}");
    }
    expect!(
        r"
        i_number_double_huge_neg_exp.json accepted
        i_number_huge_exp.json accepted
        i_number_neg_int_huge_exp.json accepted
        i_number_pos_double_huge_exp.json accepted
        i_number_real_neg_overflow.json accepted
        i_number_real_pos_overflow.json accepted
        i_number_real_underflow.json accepted
        i_number_too_big_neg_int.json accepted
        i_number_too_big_pos_int.json accepted
        i_number_very_big_negative_int.json accepted
        i_object_key_lone_2nd_surrogate.json rejected: unpaired surrogate
        i_string_1st_surrogate_but_2nd_missing.json rejected: unpaired surrogate
        i_string_1st_valid_surrogate_2nd_invalid.json rejected: unpaired surrogate
        i_string_UTF-16LE_with_BOM.json rejected: not UTF-8
        i_string_UTF-8_invalid_sequence.json rejected: not UTF-8
        i_string_UTF8_surrogate_U+D800.json rejected: not UTF-8
        i_string_incomplete_surrogate_and_escape_valid.json rejected: unpaired surrogate
        i_string_incomplete_surrogate_pair.json rejected: unpaired surrogate
        i_string_incomplete_surrogates_escape_valid.json rejected: unpaired surrogate
        i_string_invalid_lonely_surrogate.json rejected: unpaired surrogate
        i_string_invalid_surrogate.json rejected: unpaired surrogate
        i_string_invalid_utf-8.json rejected: not UTF-8
        i_string_inverted_surrogates_U+1D11E.json rejected: unpaired surrogate
        i_string_iso_latin_1.json rejected: not UTF-8
        i_string_lone_second_surrogate.json rejected: unpaired surrogate
        i_string_lone_utf8_continuation_byte.json rejected: not UTF-8
        i_string_not_in_unicode_range.json rejected: not UTF-8
        i_string_overlong_sequence_2_bytes.json rejected: not UTF-8
        i_string_overlong_sequence_6_bytes.json rejected: not UTF-8
        i_string_overlong_sequence_6_bytes_null.json rejected: not UTF-8
        i_string_truncated-utf-8.json rejected: not UTF-8
        i_string_utf16BE_no_BOM.json rejected: not UTF-8
        i_string_utf16LE_no_BOM.json rejected: not UTF-8
        i_structure_500_nested_arrays.json accepted
        i_structure_UTF-8_BOM_empty_object.json rejected: unexpected '\u{feff}'
        "
    );
}

fn deep() {
    let n = 1_000_000;
    let text = format!("{}{}", "[".repeat(n), "]".repeat(n));
    let v = Json::parse(&text).expect("parses");
    println!("{}", to_string(&v).expect("prints").len());
    drop(v);
    let mut lx = jsonaf::Lexer::new(&text);
    lx.skip().expect("skips");
    println!("{:?}", lx.finish());
    let open = "[".repeat(n);
    println!("{}", Json::parse(&open).expect_err("unclosed"));
    expect!(
        r"
        2000000
        Ok(())
        1:1000001: unexpected end of input
        "
    );
}

fn many() {
    let v = Json::parse_many(" 1 \"a\" [true]\n{\"k\":null} ").expect("parses");
    for x in &v {
        println!("{x}");
    }
    println!("{}", Json::parse_many("1 2 ]").expect_err("rejects"));
    expect!(
        r#"
        1
        "a"
        [true]
        {"k":null}
        1:5: unexpected ']'
        "#
    );
}

expect_test::main!(
    deribit_book,
    deribit_errors,
    binance,
    derive,
    errors,
    implementation_defined,
    deep,
    many
);
