use std::fs;
use std::path::PathBuf;

use jsonaf::{Json, to_string, to_string_hum};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn float(r: &mut Rng) -> f64 {
    loop {
        let x = match r.below(3) {
            0 => f64::from_bits(r.next()),
            1 => {
                let n = i32::try_from(r.below(2_000_000)).expect("small") - 1_000_000;
                f64::from(n) / 10f64.powi(i32::try_from(r.below(12)).expect("small"))
            }
            _ => {
                let m = f64::from(u32::try_from(r.below(1 << 30)).expect("small"));
                m * 10f64.powi(i32::try_from(r.below(80)).expect("small") - 40)
            }
        };
        if x.is_finite() {
            return x;
        }
    }
}

const CHARS: &[char] = &[
    'a', 'b', 'z', 'Q', '0', ' ', '"', '\\', '/', '\n', '\r', '\t', '\u{8}', '\u{c}', '\u{1}',
    '\u{1f}', '\u{7f}', 'é', '€', '😀', '\u{2028}', '\u{fffd}',
];

fn string(r: &mut Rng) -> String {
    (0..r.below(10))
        .map(|_| CHARS[usize::try_from(r.below(CHARS.len() as u64)).expect("small")])
        .collect()
}

fn value(r: &mut Rng, depth: u32) -> Json {
    match r.below(if depth >= 4 { 4 } else { 6 }) {
        0 => Json::Null,
        1 => Json::Bool(r.below(2) == 0),
        2 => Json::Number(to_string(&float(r)).expect("finite")),
        3 => Json::String(string(r)),
        4 => Json::Array((0..r.below(5)).map(|_| value(r, depth + 1)).collect()),
        _ => Json::Object(
            (0..r.below(5))
                .map(|i| (format!("k{i}{}", string(r)), value(r, depth + 1)))
                .collect(),
        ),
    }
}

fn floats() -> Vec<f64> {
    let mut v = vec![
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.1,
        100.0,
        1e20,
        1e21,
        1.5e21,
        1e-6,
        1e-7,
        1.234e-6,
        123_456_789_012_345_680_000.0,
        9_007_199_254_740_993.0,
        5e-324,
        f64::MAX,
        f64::MIN_POSITIVE,
        46474.0,
        -9.62e-5,
    ];
    let mut r = Rng(7);
    v.extend((0..3000).map(|_| float(&mut r)));
    v
}

fn values() -> Vec<Json> {
    let mut r = Rng(42);
    (0..400).map(|_| value(&mut r, 0)).collect()
}

#[test]
fn matches_json_stringify() {
    let mach: Vec<String> = values()
        .iter()
        .map(|v| to_string(v).expect("prints"))
        .collect();
    if std::env::var_os("JSONAF_GOLDEN").is_some() {
        fs::write(dir().join("values.json"), mach.join("\n") + "\n").expect("write");
        let hex: Vec<String> = floats()
            .iter()
            .map(|x| format!("{:016x}", x.to_bits()))
            .collect();
        fs::write(dir().join("floats.in"), hex.join("\n") + "\n").expect("write");
        return;
    }
    let lines = fs::read_to_string(dir().join("values.json")).expect("values.json");
    assert_eq!(lines.lines().collect::<Vec<_>>(), mach, "generator drifted");
    let hum: Vec<String> =
        jsonaf::from_str(&fs::read_to_string(dir().join("values.hum.json")).expect("hum"))
            .expect("parses");
    for (i, v) in values().iter().enumerate() {
        assert_eq!(to_string_hum(v, 2).expect("prints"), hum[i], "value {i}");
    }
    let golden = fs::read_to_string(dir().join("floats.txt")).expect("floats.txt");
    for (line, x) in golden.lines().zip(floats()) {
        let (hex, js) = line.split_once(' ').expect("two fields");
        assert_eq!(hex, format!("{:016x}", x.to_bits()));
        assert_eq!(to_string(&x).expect("finite"), js, "{x:e}");
        let back: f64 = jsonaf::from_str(js).expect("parses");
        assert_eq!(
            back.to_bits(),
            x.to_bits() & !(u64::from(x == 0.0) << 63),
            "{js}"
        );
    }
}
