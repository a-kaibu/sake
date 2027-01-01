//! `keyed.py` の書いた記録を、プロパティリストの値に戻す。長いデータは記録にある頭だけを持つ。

use sake_ordered::BTreeMap;

use crate::plist::Value;

/// 引用符で始まる文字列と、その後ろ。
fn string(text: &str) -> (String, &str) {
    let mut letters = text.chars();
    let quote = letters.next().expect("quote");
    let mut out = String::new();
    while let Some(letter) = letters.next() {
        if letter == quote {
            return (out, letters.as_str());
        }
        if letter == '\\' {
            out.push(match letters.next().expect("escaped") {
                'n' => '\n',
                't' => '\t',
                other => other,
            });
        } else {
            out.push(letter);
        }
    }
    panic!("open string {text}")
}

/// `text` の始めの数や語と、その後ろ。
fn word(text: &str) -> (&str, &str) {
    let end = text.find([',', ']', '}', ' ']).unwrap_or(text.len());
    text.split_at(end)
}

fn hex(text: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut rest = text;
    while let Some((pair, tail)) = rest.split_at_checked(2) {
        bytes.push(u8::from_str_radix(pair, 16).expect("hex"));
        rest = tail;
    }
    bytes
}

fn value(text: &str) -> (Value, &str) {
    if let Some(mut rest) = text.strip_prefix('[') {
        let mut items = Vec::new();
        loop {
            if let Some(tail) = rest.strip_prefix(']') {
                return (Value::Array(items), tail);
            }
            let (item, tail) = value(rest);
            items.push(item);
            rest = tail.strip_prefix(", ").unwrap_or(tail);
        }
    }
    if let Some(mut rest) = text.strip_prefix('{') {
        let mut held = BTreeMap::new();
        loop {
            if let Some(tail) = rest.strip_prefix('}') {
                return (Value::Dictionary(held), tail);
            }
            let (key, tail) = string(rest);
            let (item, tail) = value(tail.strip_prefix(": ").expect("colon"));
            held.insert(key, item);
            rest = tail.strip_prefix(", ").unwrap_or(tail);
        }
    }
    if text.starts_with(['\'', '"']) {
        let (held, rest) = string(text);
        return (Value::String(held), rest);
    }
    if let Some(rest) = text.strip_prefix("data[") {
        let (_, rest) = rest.split_once("] ").expect("length");
        let (bytes, rest) = word(rest);
        return (Value::Data(hex(bytes)), rest);
    }
    let (held, rest) = word(text);
    let found = match held {
        "True" => Value::Bool(true),
        "False" => Value::Bool(false),
        _ => match (held.strip_prefix('@'), held.parse::<i64>()) {
            (Some(at), _) => Value::Uid(at.parse().expect("number")),
            (None, Ok(number)) => Value::Integer(number),
            (None, Err(_)) => Value::Real(held.parse::<f64>().expect("real").to_bits()),
        },
    };
    (found, rest)
}

/// 記録の全体を、アーカイブの辞書にする。
pub(super) fn list(record: &str) -> Value {
    let mut objects = Vec::new();
    let mut held = BTreeMap::new();
    for line in record.lines() {
        if line.starts_with("archiver ") {
            held.insert("$archiver".to_owned(), Value::String("NSKeyedArchiver".to_owned()));
        } else if let Some(top) = line.strip_prefix("top ") {
            held.insert("$top".to_owned(), value(top).0);
        } else {
            let (_, shown) = line.split_once(' ').expect("number");
            objects.push(value(shown).0);
        }
    }
    held.insert("$objects".to_owned(), Value::Array(objects));
    Value::Dictionary(held)
}
