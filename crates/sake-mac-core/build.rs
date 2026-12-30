//! 大小文字の表 (`src/foundation/case/table.tsv`) から Rust の定数 (`OUT_DIR/case_table.rs`) を作る。

use std::error::Error;
use std::path::PathBuf;

use sake_tablegen::{places, read, write};

/// 表の名前と、定数の名前・型・説明。
const TABLES: [(&str, &str, &str, &str); 6] = [
    ("upper", "UPPER", "Run", "一文字の大文字への対応。"),
    ("upper-many", "UPPER_MANY", "Many", "何文字かになる大文字への対応。"),
    ("lower", "LOWER", "Run", "一文字の小文字への対応。"),
    ("lower-many", "LOWER_MANY", "Many", "何文字かになる小文字への対応。"),
    ("cased", "CASED", "(u32, u32)", "語末のシグマの判断で、文字とする符号位置の範囲。"),
    ("passed", "PASSED", "(u32, u32)", "語末のシグマの判断で、読み飛ばす符号位置の範囲。"),
];

/// 一行の値を `kind` の一つの値の式にする。欄の数が違えば `None`。
fn entry(kind: &str, values: &[&str]) -> Option<String> {
    match (kind, values) {
        ("Run", [first, last, step, delta]) => Some(format!("Run {{ first: {first}, last: {last}, step: {step}, delta: {delta} }}")),
        ("Many", [code, units @ ..]) if !units.is_empty() => Some(format!("Many {{ code: {code}, units: &[{}] }}", units.join(", "))),
        ("(u32, u32)", [first, last]) => Some(format!("({first}, {last})")),
        _ => None,
    }
}

/// `text` の行から表の Rust を作る。
fn generate(text: &str) -> Result<String, String> {
    let rows: Vec<Vec<&str>> = text.lines().filter(|line| !line.starts_with('#')).map(|line| line.split('\t').collect()).collect();
    if let Some(unknown) = rows.iter().find(|row| !TABLES.iter().any(|table| row.first() == Some(&table.0))) {
        return Err(format!("知らない表の行: {unknown:?}"));
    }
    let mut code = String::new();
    for (key, name, kind, about) in TABLES {
        let entries = rows
            .iter()
            .filter(|row| row.first() == Some(&key))
            .map(|row| row.get(1..).and_then(|values| entry(kind, values)).ok_or_else(|| format!("欄の数が違う行: {row:?}")))
            .collect::<Result<Vec<_>, _>>()?;
        code.push_str(&format!("/// {about}\npub(super) const {name}: [{kind}; {}] = [\n", entries.len()));
        for entry in entries {
            code.push_str(&format!("    {entry},\n"));
        }
        code.push_str("];\n");
    }
    Ok(code)
}

fn main() -> Result<(), Box<dyn Error>> {
    let (_, out) = places()?;
    let table = read(&PathBuf::from("src/foundation/case/table.tsv"))?;
    write(&out, "case_table.rs", &generate(&table)?)
}
