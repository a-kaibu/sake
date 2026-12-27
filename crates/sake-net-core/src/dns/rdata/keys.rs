//! TKEY・TSIG と SVCB の欄。

use super::*;

/// TKEY と TSIG の、名前の後の欄の大きさ。
const KEY_FIELDS: usize = 16;

impl Reader<'_> {
    /// TKEY と TSIG の先頭のアルゴリズムの名前: 電文のバイトのまま (圧縮も解かない)。名前の後に欄より多いバイトが要る。
    pub(super) fn algorithm<'m>(&self, fields: &mut Fields<'m>, range: &std::ops::Range<usize>) -> Result<&'m [u8], u32> {
        let position = range.end.saturating_sub(fields.data.len());
        let name = self.name_in(position, range.end)?;
        let packet = fields.take(name.end.saturating_sub(position))?;
        if fields.data.len() <= KEY_FIELDS { Err(INVALID_DATA) } else { Ok(packet) }
    }

    /// TKEY の欄。長さ 0 の鍵と他のデータの番地は NULL。
    pub(super) fn tkey(&self, fields: &mut Fields<'_>, range: &std::ops::Range<usize>) -> Result<Vec<Item>, u32> {
        let packet = self.algorithm(fields, range)?;
        let times = [fields.long()?, fields.long()?].concat();
        let numbers = [fields.word()?, fields.word()?].concat();
        let key_length = u16::from_be_bytes(fields.array::<2>()?);
        let key = fields.take(usize::from(key_length))?;
        let other_length = u16::from_be_bytes(fields.array::<2>()?);
        let other = fields.take(usize::from(other_length))?;
        let mut tail = [times, numbers, key_length.to_le_bytes().to_vec(), other_length.to_le_bytes().to_vec()].concat();
        tail.extend([u8::try_from(packet.len()).map_err(|_| INVALID_DATA)?, 0, 0, 0, 0, 0, 0, 0]);
        Ok(vec![Item::Null, referred(packet), blob(key), blob(other), Item::Bytes(tail)])
    }

    /// TSIG の欄。元の ID はネットワークの並びのまま。
    pub(super) fn tsig(&self, fields: &mut Fields<'_>, range: &std::ops::Range<usize>) -> Result<Vec<Item>, u32> {
        let packet = self.algorithm(fields, range)?;
        let [a, b, c, d, e, f] = fields.array::<6>()?;
        let time = [f, e, d, c, b, a, 0, 0];
        let fudge = fields.word()?;
        let signature_length = u16::from_be_bytes(fields.array::<2>()?);
        let signature = fields.take(usize::from(signature_length))?;
        let original = fields.array::<2>()?;
        let error = fields.word()?;
        let other_length = u16::from_be_bytes(fields.array::<2>()?);
        let other = fields.take(usize::from(other_length))?;
        let mut tail = [&time[..], &fudge, &original, &error, &signature_length.to_le_bytes(), &other_length.to_le_bytes()].concat();
        tail.extend([u8::try_from(packet.len()).map_err(|_| INVALID_DATA)?, 0, 0, 0, 0, 0]);
        Ok(vec![Item::Null, referred(packet), referred(signature), referred(other), Item::Bytes(tail)])
    }

    /// SVCB と HTTPS のデータの形を確かめる: 優先度、圧縮しない名前、番号の増えていく引数。
    pub(super) fn service_binding(&self, fields: &mut Fields<'_>, range: &std::ops::Range<usize>) -> Result<(), u32> {
        fields.word()?;
        let position = range.end.saturating_sub(fields.data.len());
        let target = self.name_in(position, range.end)?;
        // 圧縮を使っていれば、位置の進みは圧縮を解いた長さと違う。
        if target.end.saturating_sub(position) != target.wire {
            return Err(INVALID_DATA);
        }
        fields.take(target.wire)?;
        let mut last = None;
        while !fields.data.is_empty() {
            let key = u16::from_be_bytes(fields.array::<2>()?);
            let length = u16::from_be_bytes(fields.array::<2>()?);
            if last.is_some_and(|last| key <= last) {
                return Err(INVALID_DATA);
            }
            last = Some(key);
            fields.take(usize::from(length))?;
        }
        Ok(())
    }
}
