//! komodaru/kikizake の mac/objc/golden/appkit-nib.nib.txt (本物の macOS 26 の `ibtool` が建てた nib の
//! 中身) から、同じ中身の NIBArchive を組む。長いデータは記録にある頭だけを持つ。

use super::writing::{Model, Thing};
use super::{Reference, Value};

const RECORD: &str = include_str!("../../testdata/appkit-nib.nib.txt");

fn position(names: &mut Vec<String>, name: &str) -> usize {
    if let Some(at) = names.iter().position(|held| held == name) {
        return at;
    }
    names.push(name.to_owned());
    names.len().saturating_sub(1)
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

fn value(kind: &str, shown: &str) -> Value {
    match kind {
        "0" | "1" | "2" | "3" => Value::Int(shown.parse().expect("integer")),
        "4" => Value::Bool(true),
        "5" => Value::Bool(false),
        "6" => Value::Float(shown.parse::<f32>().expect("float").to_bits()),
        "7" => Value::Double(shown.parse::<f64>().expect("double").to_bits()),
        "8" => {
            let data = shown.strip_prefix("bytes").expect("bytes").trim_start();
            Value::Data(hex(data.split(' ').next().expect("data")))
        }
        "9" => Value::Nil,
        "10" => Value::Object(Reference(shown.parse().expect("object"))),
        other => panic!("kind {other}"),
    }
}

pub(super) fn recorded() -> Model {
    read(RECORD)
}

/// 記録 `record` の中身の nib。
pub(super) fn read(record: &str) -> Model {
    let (mut classes, mut keys, mut things): (Vec<String>, Vec<String>, Vec<Thing>) = (Vec::new(), Vec::new(), Vec::new());
    for line in record.lines() {
        if let Some(field) = line.strip_prefix("    ") {
            let mut parts = field.splitn(3, ' ');
            let (Some(name), Some(kind)) = (parts.next(), parts.next()) else { panic!("{line}") };
            let shown = parts.next().map_or("", str::trim);
            let key = position(&mut keys, name);
            things.last_mut().expect("object").fields.push((key, value(kind, shown)));
        } else if let Some((number, class)) = line.split_once(' ')
            && number.parse::<usize>().is_ok()
        {
            things.push(Thing { class: position(&mut classes, class), fields: Vec::new() });
        }
    }
    Model { classes, keys, things }
}
