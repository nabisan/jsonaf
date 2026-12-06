use std::fs;
use std::path::PathBuf;

use jsonaf::{Json, to_string, to_string_hum};

fn cases(prefix: &str) -> Vec<(String, Vec<u8>)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/JSONTestSuite/test_parsing");
    let mut out: Vec<(String, Vec<u8>)> = fs::read_dir(dir)
        .expect("suite dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(prefix))
        })
        .map(|p| {
            let name = p.file_name().expect("name").to_string_lossy().into_owned();
            (name, fs::read(&p).expect("read"))
        })
        .collect();
    out.sort();
    out
}

fn parse(bytes: &[u8]) -> Option<Json> {
    Json::parse(std::str::from_utf8(bytes).ok()?).ok()
}

#[test]
fn accepts_every_y() {
    let y = cases("y_");
    assert_eq!(y.len(), 95);
    for (name, bytes) in &y {
        let v = parse(bytes).unwrap_or_else(|| panic!("{name} rejected"));
        let mach = to_string(&v).expect("prints");
        assert_eq!(
            Json::parse(&mach).as_ref(),
            Ok(&v),
            "{name} mach round trip"
        );
        let hum = to_string_hum(&v, 2).expect("prints");
        assert_eq!(Json::parse(&hum).as_ref(), Ok(&v), "{name} hum round trip");
        assert_eq!(
            to_string(&Json::parse(&hum).expect("parses")),
            Ok(mach),
            "{name}"
        );
    }
}

#[test]
fn rejects_every_n() {
    let n = cases("n_");
    assert_eq!(n.len(), 188);
    for (name, bytes) in &n {
        assert!(parse(bytes).is_none(), "{name} accepted");
    }
}
