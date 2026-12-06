use std::hint::black_box;
use std::time::Instant;

use fixed::Fixed;
use jsonaf::{Json, JsonOf, OfJson};

const BOOK: &str = include_str!("../tests/data/deribit_book.json");
const DEPTH: &str = include_str!("../tests/data/binance_depth.json");

#[derive(OfJson, JsonOf)]
#[json(allow_extra_fields)]
struct Rpc<T> {
    result: T,
}

#[derive(OfJson, JsonOf)]
#[json(allow_extra_fields)]
struct Book<'a> {
    timestamp: u64,
    instrument_name: &'a str,
    bids: Vec<(Fixed<1>, Fixed<0>)>,
    asks: Vec<(Fixed<1>, Fixed<0>)>,
    mark_price: Fixed<2>,
    current_funding: Fixed<8>,
}

#[derive(OfJson)]
#[json(allow_extra_fields)]
struct BookF<'a> {
    timestamp: u64,
    instrument_name: &'a str,
    bids: Vec<(f64, f64)>,
    asks: Vec<(f64, f64)>,
    mark_price: f64,
    current_funding: f64,
}

#[derive(serde::Deserialize)]
struct SRpc<T> {
    result: T,
}

#[derive(serde::Deserialize)]
struct SBook<'a> {
    timestamp: u64,
    instrument_name: &'a str,
    bids: Vec<(f64, f64)>,
    asks: Vec<(f64, f64)>,
    mark_price: f64,
    current_funding: f64,
}

#[derive(OfJson)]
struct Depth {
    #[json(rename = "lastUpdateId")]
    last_update_id: u64,
    bids: Vec<Quote>,
    asks: Vec<Quote>,
}

#[derive(OfJson)]
struct Quote(#[json(string)] Fixed<2>, #[json(string)] Fixed<8>);

#[derive(OfJson)]
struct DepthStr<'a> {
    #[json(rename = "lastUpdateId")]
    last_update_id: u64,
    bids: Vec<(&'a str, &'a str)>,
    asks: Vec<(&'a str, &'a str)>,
}

#[derive(serde::Deserialize)]
struct SDepth<'a> {
    #[serde(rename = "lastUpdateId")]
    last_update_id: u64,
    #[serde(borrow)]
    bids: Vec<(&'a str, &'a str)>,
    #[serde(borrow)]
    asks: Vec<(&'a str, &'a str)>,
}

fn per_op(name: &str, n: u32, mut f: impl FnMut()) {
    for _ in 0..n / 10 {
        f();
    }
    let start = Instant::now();
    for _ in 0..n {
        f();
    }
    let tenths = start.elapsed().as_nanos() * 10 / u128::from(n);
    println!("{name:<48} {:>9}.{} ns/op", tenths / 10, tenths % 10);
}

fn rate(name: &str, bytes: usize, n: u32, mut f: impl FnMut()) {
    f();
    let start = Instant::now();
    for _ in 0..n {
        f();
    }
    let mib = f64::from(u32::try_from(bytes).expect("fits")) * f64::from(n) / f64::from(1 << 20);
    println!(
        "{name:<48} {:>11.1} MiB/s",
        mib / start.elapsed().as_secs_f64()
    );
}

fn typed() {
    per_op("deribit book -> Book (Fixed), jsonaf", 200_000, || {
        let r: Rpc<Book> = jsonaf::from_str(black_box(BOOK)).expect("decodes");
        black_box((
            r.result.timestamp,
            r.result.instrument_name,
            r.result.bids.len(),
        ));
        black_box((
            r.result.asks.len(),
            r.result.mark_price,
            r.result.current_funding,
        ));
    });
    per_op("deribit book -> Book (f64), jsonaf", 200_000, || {
        let r: Rpc<BookF> = jsonaf::from_str(black_box(BOOK)).expect("decodes");
        black_box((
            r.result.timestamp,
            r.result.instrument_name,
            r.result.bids.len(),
        ));
        black_box((
            r.result.asks.len(),
            r.result.mark_price,
            r.result.current_funding,
        ));
    });
    per_op("deribit book -> Book (f64), serde_json", 200_000, || {
        let r: SRpc<SBook> = serde_json::from_str(black_box(BOOK)).expect("decodes");
        black_box((
            r.result.timestamp,
            r.result.instrument_name,
            r.result.bids.len(),
        ));
        black_box((
            r.result.asks.len(),
            r.result.mark_price,
            r.result.current_funding,
        ));
    });
    per_op("binance depth -> Depth (Fixed), jsonaf", 200_000, || {
        let d: Depth = jsonaf::from_str(black_box(DEPTH)).expect("decodes");
        black_box((
            d.last_update_id,
            d.bids.len(),
            d.asks.len(),
            d.bids[0].0,
            d.asks[0].1,
        ));
    });
    per_op("binance depth -> Depth (&str), jsonaf", 200_000, || {
        let d: DepthStr = jsonaf::from_str(black_box(DEPTH)).expect("decodes");
        black_box((
            d.last_update_id,
            d.bids.len(),
            d.asks.len(),
            d.bids[0].0,
            d.asks[0].1,
        ));
    });
    per_op("binance depth -> Depth (&str), serde_json", 200_000, || {
        let d: SDepth = serde_json::from_str(black_box(DEPTH)).expect("decodes");
        black_box((
            d.last_update_id,
            d.bids.len(),
            d.asks.len(),
            d.bids[0].0,
            d.asks[0].1,
        ));
    });
    let r: Rpc<Book> = jsonaf::from_str(BOOK).expect("decodes");
    per_op("Book -> string, jsonaf", 200_000, || {
        black_box(jsonaf::to_string(black_box(&r)).expect("prints"));
    });
}

fn tree(path: &str) {
    let big = std::fs::read_to_string(path).expect("summary file");
    rate(
        "option summary -> Json tree, jsonaf",
        big.len(),
        100,
        || {
            drop(black_box(Json::parse(black_box(&big)).expect("parses")));
        },
    );
    rate(
        "option summary -> Value tree, serde_json",
        big.len(),
        100,
        || {
            let v: serde_json::Value = serde_json::from_str(black_box(&big)).expect("parses");
            drop(black_box(v));
        },
    );
    let mut lx = jsonaf::Lexer::new(&big);
    rate(
        "option summary skip (lex only), jsonaf",
        big.len(),
        100,
        || {
            lx = jsonaf::Lexer::new(black_box(&big));
            lx.skip().expect("skips");
        },
    );
    rate(
        "option summary skip (lex only), serde_json",
        big.len(),
        100,
        || {
            let v: serde::de::IgnoredAny = serde_json::from_str(black_box(&big)).expect("parses");
            black_box(v);
        },
    );
    let tree = Json::parse(&big).expect("parses");
    let value: serde_json::Value = serde_json::from_str(&big).expect("parses");
    rate("Json tree -> string, jsonaf", big.len(), 100, || {
        black_box(jsonaf::to_string(black_box(&tree)).expect("prints"));
    });
    rate("Value tree -> string, serde_json", big.len(), 100, || {
        black_box(serde_json::to_string(black_box(&value)).expect("prints"));
    });
}

fn main() {
    typed();
    if let Some(path) = std::env::args().nth(1).filter(|a| !a.starts_with('-')) {
        tree(&path);
    }
}
