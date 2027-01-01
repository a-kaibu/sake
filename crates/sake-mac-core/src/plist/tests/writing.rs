//! 性質の試験が読ませるプロパティリストを書く。

use super::{Value, calendar};

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut group = [0; 4];
        group.iter_mut().skip(1).zip(chunk).for_each(|(to, &from)| *to = from);
        let bits = u32::from_be_bytes(group);
        for (place, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let digit = usize::try_from(bits.wrapping_shr(shift) & 63).expect("six bits");
            out.push(if place <= chunk.len() { char::from(DIGITS[digit]) } else { '=' });
        }
    }
    out
}

fn element(out: &mut String, value: &Value) {
    match value {
        Value::String(text) => out.push_str(&format!("<string>{}</string>", escaped(text))),
        Value::Integer(number) => out.push_str(&format!("<integer>{number}</integer>")),
        Value::Real(bits) => out.push_str(&format!("<real>{}</real>", f64::from_bits(*bits))),
        Value::Bool(held) => out.push_str(if *held { "<true/>" } else { "<false />" }),
        Value::Data(bytes) => out.push_str(&format!("<data>\n\t{}\n</data>", base64(bytes))),
        Value::Date(bits) => {
            let seconds = format!("{}", f64::from_bits(*bits)).parse::<i64>().expect("whole").wrapping_add(978_307_200);
            let tm = calendar::broken_down(seconds).expect("year");
            out.push_str(&format!("<date>{}-{:02}-{:02}T{:02}:{:02}:{:02}Z</date>", tm.year.wrapping_add(1900), tm.month.wrapping_add(1), tm.day, tm.hour, tm.minute, tm.second));
        }
        Value::Uid(_) => panic!("XML のプロパティリストに物の番号は無い"),
        Value::Array(items) => {
            out.push_str("<array>");
            for item in items {
                element(out, item);
            }
            out.push_str("</array>");
        }
        Value::Dictionary(held) => {
            out.push_str("<dict>");
            for (key, item) in held {
                out.push_str(&format!("\n<key>{}</key>", escaped(key)));
                element(out, item);
            }
            out.push_str("</dict>");
        }
    }
}

pub(super) fn xml(value: &Value) -> Vec<u8> {
    let mut out = String::from("<?xml version=\"1.0\"?><plist version=\"1.0\">\n");
    element(&mut out, value);
    out.push_str("\n</plist>\n");
    out.into_bytes()
}

/// 印の下の 4 ビットに数を書く。15 以上は整数の物が続く。
fn marker(out: &mut Vec<u8>, kind: u8, count: usize) {
    match u8::try_from(count) {
        Ok(small) if small < 15 => out.push(kind | small),
        _ => {
            out.extend([kind | 15, 0x12]);
            out.extend(u32::try_from(count).expect("short").to_be_bytes());
        }
    }
}

/// `value` を物にして `objects` に足し、番号を返す。
fn object(objects: &mut Vec<Vec<u8>>, value: &Value) -> u16 {
    let index = objects.len();
    objects.push(Vec::new());
    let mut out = Vec::new();
    match value {
        Value::String(text) if text.is_ascii() => {
            marker(&mut out, 0x50, text.len());
            out.extend(text.as_bytes());
        }
        Value::String(text) => {
            let units: Vec<u16> = text.encode_utf16().collect();
            marker(&mut out, 0x60, units.len());
            for unit in &units {
                out.extend(unit.to_be_bytes());
            }
        }
        Value::Integer(number) => {
            out.push(0x13);
            out.extend(number.to_be_bytes());
        }
        Value::Real(bits) => {
            out.push(0x23);
            out.extend(bits.to_be_bytes());
        }
        Value::Bool(held) => out.push(if *held { 9 } else { 8 }),
        Value::Data(bytes) => {
            marker(&mut out, 0x40, bytes.len());
            out.extend(bytes);
        }
        Value::Date(bits) => {
            out.push(0x33);
            out.extend(bits.to_be_bytes());
        }
        Value::Uid(at) => {
            out.push(0x87);
            out.extend(at.to_be_bytes());
        }
        Value::Array(items) => {
            let references: Vec<u16> = items.iter().map(|item| object(objects, item)).collect();
            marker(&mut out, 0xA0, references.len());
            for at in &references {
                out.extend(at.to_be_bytes());
            }
        }
        Value::Dictionary(held) => {
            let keys: Vec<u16> = held.iter().map(|(key, _)| object(objects, &Value::String(key.clone()))).collect();
            let values: Vec<u16> = held.iter().map(|(_, item)| object(objects, item)).collect();
            marker(&mut out, 0xD0, keys.len());
            for at in keys.iter().chain(&values) {
                out.extend(at.to_be_bytes());
            }
        }
    }
    objects[index] = out;
    u16::try_from(index).expect("few")
}

pub(super) fn binary(value: &Value) -> Vec<u8> {
    let mut objects = Vec::new();
    let top = object(&mut objects, value);
    let mut out = b"bplist00".to_vec();
    let mut offsets = Vec::new();
    for held in &objects {
        offsets.push(u32::try_from(out.len()).expect("short"));
        out.extend(held);
    }
    let table = out.len();
    for at in &offsets {
        out.extend(at.to_be_bytes());
    }
    out.extend([0, 0, 0, 0, 0, 0, 4, 2]);
    for number in [objects.len(), usize::from(top), table] {
        out.extend(u64::try_from(number).expect("short").to_be_bytes());
    }
    out
}
