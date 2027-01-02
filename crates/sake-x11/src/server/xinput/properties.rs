//! 装置の性質 (`XIGetProperty`)。値は Xvfb の装置の持つもの。

use super::devices;
use crate::atom::Atom;
use crate::server::{Client, Code, Fail, Server, Unsupported};
use crate::wire::{Fields, Writer};

/// 性質の値。型の名前は `FLOAT` か `INTEGER`。
#[derive(Clone, Copy)]
enum Value {
    /// 8 ビットの整数の 1。
    One,
    /// 32 ビットの整数の 0。
    Zero,
    /// 32 ビットの小数の列。
    Floats(&'static [u32]),
}

/// 単位行列。
const MATRIX: Value = Value::Floats(&[0x3F80_0000, 0, 0, 0, 0x3F80_0000, 0, 0, 0, 0x3F80_0000]);
/// 加速の倍率 1 と 10。
const ONE: Value = Value::Floats(&[0x3F80_0000]);
const TEN: Value = Value::Floats(&[0x4120_0000]);

/// (名前, 持つ装置, 値)。
const PROPERTIES: [(&str, &[u16], Value); 7] = [
    ("Device Enabled", &[2, 3, 4, 5, 6, 7], Value::One),
    ("Coordinate Transformation Matrix", &[2, 3, 4, 5, 6, 7], MATRIX),
    ("XTEST Device", &[4, 5], Value::One),
    ("Device Accel Profile", &[6], Value::Zero),
    ("Device Accel Constant Deceleration", &[6], ONE),
    ("Device Accel Adaptive Deceleration", &[6], ONE),
    ("Device Accel Velocity Scaling", &[6], TEN),
];

impl Value {
    const fn format(self) -> u8 {
        match self {
            Value::One => 8,
            Value::Zero | Value::Floats(_) => 32,
        }
    }

    const fn type_name(self) -> &'static [u8] {
        match self {
            Value::One | Value::Zero => b"INTEGER",
            Value::Floats(_) => b"FLOAT",
        }
    }

    /// 値の一つ分 (書式の幅の数) の列。
    const fn items(self) -> &'static [u32] {
        match self {
            Value::One => &[1],
            Value::Zero => &[0],
            Value::Floats(floats) => floats,
        }
    }

    const fn unit(self) -> usize {
        match self {
            Value::One => 1,
            Value::Zero | Value::Floats(_) => 4,
        }
    }
}

/// `XIGetProperty` の要求の欄。
struct Asked {
    device: u16,
    delete: u8,
    property: u32,
    kind: u32,
    offset: u32,
    length: u32,
}

/// 返す性質の欄。
#[derive(Clone, Copy)]
struct Found {
    kind: u32,
    after: u32,
    format: u8,
    /// 返す値の始めの番号と数。
    first: usize,
    count: usize,
    value: Option<Value>,
}

const NOTHING: Found = Found { kind: 0, after: 0, format: 0, first: 0, count: 0, value: None };

impl Server {
    pub(super) fn xi_get_property(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let device = fields.u16()?;
        let delete = fields.u8()?;
        fields.skip(1)?;
        let asked = Asked { device, delete, property: fields.u32()?, kind: fields.u32()?, offset: fields.u32()?, length: fields.u32()? };
        fields.done()?;
        let found = self.property(&asked)?;
        let items = sake_num::len32(found.count).ok_or(Fail::Error(Code::Value, asked.length))?;
        self.reply(client, 59, |out| {
            let out = out.u32(found.kind).u32(found.after).u32(items).u8(found.format).zeros(11);
            written(out, found)
        });
        Ok(())
    }

    fn property(&self, asked: &Asked) -> Result<Found, Fail> {
        if !devices::exists(asked.device) {
            return Err(Fail::Error(Code::Device, u32::from(asked.device)));
        }
        let name = self.atoms.name(Atom(asked.property)).ok_or(Fail::Error(Code::Atom, asked.property))?;
        if asked.delete > 1 {
            return Err(Fail::Error(Code::Value, u32::from(asked.delete)));
        }
        if asked.kind != 0 && self.atoms.name(Atom(asked.kind)).is_none() {
            return Err(Fail::Error(Code::Atom, asked.kind));
        }
        let Some(&(_, _, value)) = PROPERTIES.iter().find(|(known, holders, _)| known.as_bytes() == name && holders.contains(&asked.device)) else { return Ok(NOTHING) };
        let kind = self.atoms.find(value.type_name()).map_or(0, |atom| atom.0);
        let size = value.items().len().saturating_mul(value.unit());
        if asked.kind != 0 && asked.kind != kind {
            // 型が違えば、値の大きさ (項目の数) を残りとして返す。
            let items = sake_num::len32(value.items().len()).ok_or(Fail::Error(Code::Value, asked.kind))?;
            return Ok(Found { kind, after: items, format: value.format(), ..NOTHING });
        }
        let start = sake_num::host_len(asked.offset).saturating_mul(4);
        let left = size.checked_sub(start).ok_or(Fail::Error(Code::Value, asked.offset))?;
        let length = left.min(sake_num::host_len(asked.length).saturating_mul(4));
        // 消すのは、残りを全て読んだ時。
        if asked.delete == 1 && length == left && length > 0 {
            return Err(Fail::Unsupported(Unsupported::Argument(super::XINPUT)));
        }
        let after = sake_num::len32(left.saturating_sub(length)).ok_or(Fail::Error(Code::Value, asked.length))?;
        let unit = core::num::NonZeroUsize::new(value.unit()).ok_or(Fail::Error(Code::Value, asked.length))?;
        Ok(Found { kind, after, format: value.format(), first: start / unit, count: length / unit, value: Some(value) })
    }
}

fn written(mut out: Writer, found: Found) -> Writer {
    let Some(value) = found.value else { return out };
    for &item in value.items().iter().skip(found.first).take(found.count) {
        out = match value {
            Value::One => out.u8(1),
            Value::Zero | Value::Floats(_) => out.u32(item),
        };
    }
    out
}
