//! バイナリのプロパティリスト (`bplist00`)。末尾の 32 バイトが、番地の表の位置と大きさを持つ。
//!
//! 並びは、頭の 8 バイト、物、番地の表、末尾の 32 バイトの順で、隙間なく表が末尾に続く。物は表より前にだけある。

use sake_ordered::BTreeMap;

use super::{Broken, Budget, DEPTH, VALUES, Value};

/// 表の形。
struct Table<'a> {
    /// 頭と物。番地の表より前。
    objects: &'a [u8],
    /// 番地の表。
    entries: &'a [u8],
    offset_size: usize,
    reference_size: usize,
    count: usize,
}

/// 大きい順に並んだ整数。8 バイトより長ければ、上は 0 のみ。
fn number(bytes: &[u8]) -> Result<u64, Broken> {
    let mut value: u64 = 0;
    for &byte in bytes {
        value = value.checked_mul(256).and_then(|value| value.checked_add(u64::from(byte))).ok_or(Broken::Shape)?;
    }
    Ok(value)
}

fn length(bytes: &[u8]) -> Result<usize, Broken> {
    usize::try_from(number(bytes)?).map_err(|_| Broken::Large)
}

impl<'a> Table<'a> {
    fn piece(&self, at: usize, size: usize) -> Result<&'a [u8], Broken> {
        let end = at.checked_add(size).ok_or(Broken::Short)?;
        self.objects.get(at..end).ok_or(Broken::Short)
    }

    /// `index` 番の物の番地。
    fn object(&self, index: usize) -> Result<usize, Broken> {
        if index >= self.count {
            return Err(Broken::Shape);
        }
        let entry = self.entries.chunks(self.offset_size).nth(index).ok_or(Broken::Short)?;
        let at = length(entry)?;
        // (頭の 8 バイトは物でない)
        if at < 8 {
            return Err(Broken::Shape);
        }
        Ok(at)
    }

    /// `at` の物の印の後ろの数と、中身の始まり。下の 4 ビットが 15 なら、整数の物が続く。
    fn sized(&self, at: usize, marker: u8) -> Result<(usize, usize), Broken> {
        let next = at.checked_add(1).ok_or(Broken::Short)?;
        let low = marker & 0x0F;
        if low != 0x0F {
            return Ok((usize::from(low), next));
        }
        let [head] = *self.piece(next, 1)? else { return Err(Broken::Short) };
        if head >> 4 != 1 {
            return Err(Broken::Shape);
        }
        let size = 1usize.checked_shl(u32::from(head & 0x0F)).ok_or(Broken::Shape)?;
        let start = next.checked_add(1).ok_or(Broken::Short)?;
        let count = length(self.piece(start, size)?)?;
        Ok((count, start.checked_add(size).ok_or(Broken::Short)?))
    }

    /// `at` から `count` 個の物の番号。
    fn references(&self, at: usize, count: usize) -> Result<Vec<usize>, Broken> {
        let size = count.checked_mul(self.reference_size).ok_or(Broken::Large)?;
        self.piece(at, size)?.chunks(self.reference_size).map(length).collect()
    }

    fn value(&self, index: usize, path: &mut Vec<usize>, budget: &mut Budget) -> Result<Value, Broken> {
        budget.take()?;
        if path.len() >= DEPTH {
            return Err(Broken::Large);
        }
        if path.contains(&index) {
            return Err(Broken::Shape);
        }
        let at = self.object(index)?;
        let [marker] = *self.piece(at, 1)? else { return Err(Broken::Short) };
        let after = at.checked_add(1).ok_or(Broken::Short)?;
        match marker >> 4 {
            0x0 => match marker {
                0x08 => Ok(Value::Bool(false)),
                0x09 => Ok(Value::Bool(true)),
                _ => Err(Broken::Shape),
            },
            0x1 => self.integer(after, marker & 0x0F),
            0x2 => match marker & 0x0F {
                2 => {
                    let bits = u32::try_from(number(self.piece(after, 4)?)?).map_err(|_| Broken::Shape)?;
                    Ok(Value::Real(f64::from(f32::from_bits(bits)).to_bits()))
                }
                3 => Ok(Value::Real(number(self.piece(after, 8)?)?)),
                _ => Err(Broken::Shape),
            },
            0x3 if marker == 0x33 => Ok(Value::Date(number(self.piece(after, 8)?)?)),
            // (下の 4 ビットはバイトの数より一つ少ない)
            0x8 => Ok(Value::Uid(number(self.piece(after, usize::from(marker & 0x0F).saturating_add(1))?)?)),
            0x4 => {
                let (count, start) = self.sized(at, marker)?;
                Ok(Value::Data(self.piece(start, count)?.to_vec()))
            }
            0x5 => {
                let (count, start) = self.sized(at, marker)?;
                let ascii = self.piece(start, count)?;
                if !ascii.is_ascii() {
                    return Err(Broken::Shape);
                }
                Ok(Value::String(ascii.iter().map(|&byte| char::from(byte)).collect()))
            }
            0x6 => {
                let (count, start) = self.sized(at, marker)?;
                let size = count.checked_mul(2).ok_or(Broken::Large)?;
                let mut units = Vec::new();
                for pair in self.piece(start, size)?.chunks(2) {
                    units.push(u16::try_from(number(pair)?).map_err(|_| Broken::Shape)?);
                }
                crate::foundation::string::utf8(&units).and_then(|bytes| String::from_utf8(bytes).ok()).map(Value::String).ok_or(Broken::Shape)
            }
            0xA => {
                let (count, start) = self.sized(at, marker)?;
                path.push(index);
                let mut items = Vec::new();
                for item in self.references(start, count)? {
                    items.push(self.value(item, path, budget)?);
                }
                path.pop();
                Ok(Value::Array(items))
            }
            0xD => {
                let (count, start) = self.sized(at, marker)?;
                let keys = self.references(start, count)?;
                let past = count.checked_mul(self.reference_size).and_then(|past| start.checked_add(past)).ok_or(Broken::Short)?;
                let values = self.references(past, count)?;
                path.push(index);
                let mut held = BTreeMap::new();
                for (key, item) in keys.into_iter().zip(values) {
                    let Value::String(key) = self.value(key, path, budget)? else { return Err(Broken::Shape) };
                    held.insert(key, self.value(item, path, budget)?);
                }
                path.pop();
                Ok(Value::Dictionary(held))
            }
            _ => Err(Broken::Shape),
        }
    }

    /// 整数。1・2・4 バイトは符号無し、8 バイトは符号付き、16 バイトは下の 8 バイトの符号付き。
    fn integer(&self, at: usize, power: u8) -> Result<Value, Broken> {
        let size = 1usize.checked_shl(u32::from(power)).ok_or(Broken::Shape)?;
        if size > 16 {
            return Err(Broken::Shape);
        }
        let bytes = self.piece(at, size)?;
        match bytes.last_chunk::<8>() {
            Some(low) => Ok(Value::Integer(i64::from_be_bytes(*low))),
            None => i64::try_from(number(bytes)?).map(Value::Integer).map_err(|_| Broken::Shape),
        }
    }
}

pub(super) fn parse(bytes: &[u8]) -> Result<Value, Broken> {
    let trailer = bytes.last_chunk::<32>().ok_or(Broken::Short)?;
    let (_, rest) = trailer.split_at_checked(6).ok_or(Broken::Short)?;
    let (offset_size, rest) = rest.split_first().ok_or(Broken::Short)?;
    let (reference_size, numbers) = rest.split_first().ok_or(Broken::Short)?;
    let (count, rest) = numbers.split_at_checked(8).ok_or(Broken::Short)?;
    let (top, offsets) = rest.split_at_checked(8).ok_or(Broken::Short)?;
    let (offset_size, reference_size) = (usize::from(*offset_size), usize::from(*reference_size));
    let (count, offsets) = (length(count)?, length(offsets)?);
    if offset_size == 0 || reference_size == 0 || offsets < 8 {
        return Err(Broken::Shape);
    }
    let before = bytes.len().checked_sub(32).ok_or(Broken::Short)?;
    let size = count.checked_mul(offset_size).ok_or(Broken::Large)?;
    if offsets.checked_add(size) != Some(before) {
        return Err(Broken::Shape);
    }
    let (objects, rest) = bytes.split_at_checked(offsets).ok_or(Broken::Short)?;
    let entries = rest.get(..size).ok_or(Broken::Short)?;
    let table = Table { objects, entries, offset_size, reference_size, count };
    table.value(length(top)?, &mut Vec::new(), &mut Budget(VALUES))
}
