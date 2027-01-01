//! 性質の試験が読ませる NIBArchive を組む。

use super::{Reference, Value};

#[derive(Clone, Debug)]
pub(super) struct Thing {
    pub(super) class: usize,
    pub(super) fields: Vec<(usize, Value)>,
}

#[derive(Clone, Debug)]
pub(super) struct Model {
    pub(super) classes: Vec<String>,
    pub(super) keys: Vec<String>,
    pub(super) things: Vec<Thing>,
}

pub(super) fn number(out: &mut Vec<u8>, mut value: u32) {
    while value >= 0x80 {
        out.push(low(value));
        value >>= 7;
    }
    out.push(low(value) | 0x80);
}

/// 下の 7 ビット。
fn low(value: u32) -> u8 {
    let [byte, ..] = value.to_le_bytes();
    byte & 0x7F
}

fn length(of: usize) -> u32 {
    u32::try_from(of).expect("short")
}

fn value(out: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Int(v) => {
            if let Ok(v) = i8::try_from(*v) {
                out.push(0);
                out.extend(v.to_le_bytes());
            } else if let Ok(v) = i16::try_from(*v) {
                out.push(1);
                out.extend(v.to_le_bytes());
            } else if let Ok(v) = i32::try_from(*v) {
                out.push(2);
                out.extend(v.to_le_bytes());
            } else {
                out.push(3);
                out.extend(v.to_le_bytes());
            }
        }
        Value::Bool(v) => out.push(if *v { 5 } else { 4 }),
        Value::Float(bits) => {
            out.push(6);
            out.extend(bits.to_le_bytes());
        }
        Value::Double(bits) => {
            out.push(7);
            out.extend(bits.to_le_bytes());
        }
        Value::Data(bytes) => {
            out.push(8);
            number(out, length(bytes.len()));
            out.extend(bytes);
        }
        Value::Nil => out.push(9),
        Value::Object(Reference(index)) => {
            out.push(10);
            out.extend(index.to_le_bytes());
        }
    }
}

impl Model {
    pub(super) fn bytes(&self) -> Vec<u8> {
        let (mut objects, mut keys, mut values, mut classes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut count: u32 = 0;
        for thing in &self.things {
            number(&mut objects, length(thing.class));
            number(&mut objects, count);
            number(&mut objects, length(thing.fields.len()));
            for (key, held) in &thing.fields {
                number(&mut values, length(*key));
                value(&mut values, held);
                count = count.saturating_add(1);
            }
        }
        for key in &self.keys {
            number(&mut keys, length(key.len()));
            keys.extend(key.as_bytes());
        }
        for class in &self.classes {
            number(&mut classes, length(class.len().saturating_add(1)));
            number(&mut classes, 0);
            classes.extend(class.as_bytes());
            classes.push(0);
        }
        let mut out = b"NIBArchive".to_vec();
        out.extend(1u32.to_le_bytes());
        out.extend(9u32.to_le_bytes());
        let mut offset: usize = 50;
        let tables = [(self.things.len(), &objects), (self.keys.len(), &keys), (usize::try_from(count).expect("short"), &values), (self.classes.len(), &classes)];
        for (held, bytes) in tables {
            out.extend(length(held).to_le_bytes());
            out.extend(length(offset).to_le_bytes());
            offset = offset.saturating_add(bytes.len());
        }
        for bytes in [objects, keys, values, classes] {
            out.extend(bytes);
        }
        out
    }
}
