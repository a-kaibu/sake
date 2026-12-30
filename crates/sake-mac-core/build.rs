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

/// 表の一行の値を `kind` の一つの値の式にする。欄の数が違えば `None`。
fn entry(kind: &str, values: &[&str]) -> Option<String> {
    let mut fields = values.iter();
    let first = fields.next()?;
    if kind == "Many" {
        let mut units = String::new();
        for unit in fields {
            units.push_str(unit);
            units.push(',');
        }
        return (!units.is_empty()).then(|| format!("Many {{ code: {first}, units: &[{units}] }}"));
    }
    let last = fields.next()?;
    if kind == "Run" {
        let (step, delta) = (fields.next()?, fields.next()?);
        return fields.next().is_none().then(|| format!("Run {{ first: {first}, last: {last}, step: {step}, delta: {delta} }}"));
    }
    fields.next().is_none().then(|| format!("({first}, {last})"))
}

/// `text` のうち `key` の行から、定数の要素の並びと数を作る。
fn entries(text: &str, key: &str, kind: &str) -> Result<(String, usize), String> {
    let mut code = String::new();
    let mut count = 0_usize;
    for line in text.lines() {
        let mut values: Vec<&str> = Vec::new();
        for value in line.split('\t') {
            values.push(value);
        }
        let Some((found, values)) = values.split_first() else { continue };
        if *found != key {
            continue;
        }
        let Some(value) = entry(kind, values) else { return Err(format!("欄の数が違う行: {line}")) };
        code.push_str(&format!("    {value},\n"));
        count = count.saturating_add(1);
    }
    Ok((code, count))
}

/// `text` の行から表の Rust を作る。
fn generate(text: &str) -> Result<String, String> {
    let mut code = String::new();
    let mut taken = 0_usize;
    for (key, name, kind, about) in TABLES {
        let (values, count) = entries(text, key, kind)?;
        code.push_str(&format!("/// {about}\npub(super) const {name}: [{kind}; {count}] = [\n{values}];\n"));
        taken = taken.saturating_add(count);
    }
    let mut rows = 0_usize;
    for line in text.lines() {
        if !line.starts_with('#') {
            rows = rows.saturating_add(1);
        }
    }
    if rows != taken {
        return Err(format!("知らない表の行がある: {rows} 行のうち {taken} 行だけを読んだ"));
    }
    Ok(code)
}

fn main() -> Result<(), Box<dyn Error>> {
    let (_, out) = places()?;
    let table = read(&PathBuf::from("src/foundation/case/table.tsv"))?;
    write(&out, "case_table.rs", &generate(&table)?)
}
