//! 型ごとのデータの欄。

use super::*;

/// ATMA のデータの上限 (形式の 1 バイトと番地の 20 バイト)。
const ATMA_LIMIT: usize = 21;

/// 型の番号。
const WKS: u16 = 11;

impl Reader<'_> {
    /// データの先頭の `skip` バイトの後の名前を読み、残りの欄を返す。
    pub(super) fn named(&mut self, fields: &mut Fields<'_>, range: &std::ops::Range<usize>) -> Result<(Item, usize), u32> {
        let position = range.end.saturating_sub(fields.data.len());
        let name = self.name_in(position, range.end)?;
        fields.take(name.end.saturating_sub(position))?;
        Ok((self.strict(&name.text)?, name.wire))
    }

    /// NAPTR の欄。置き換えの名前がデータの終わりで終わることを、文字列を直す前に確かめる。
    pub(super) fn naptr(&mut self, fields: &mut Fields<'_>, range: &std::ops::Range<usize>) -> Result<Vec<Item>, u32> {
        let numbers = [fields.word()?, fields.word()?].concat();
        let flags = fields.text()?;
        let service = fields.text()?;
        let expression = fields.text()?;
        let position = range.end.saturating_sub(fields.data.len());
        let replacement = self.name_in(position, range.end)?;
        if replacement.end != range.end {
            return Err(INVALID_DATA);
        }
        let _replacement = fields.rest();
        Ok(vec![Item::Bytes(numbers), self.strict(flags)?, self.strict(service)?, self.strict(expression)?, self.strict(&replacement.text)?])
    }

    /// 型 `kind` のデータ `range` の欄。
    pub(super) fn data(&mut self, kind: u16, range: std::ops::Range<usize>) -> Result<(Mark, Vec<Item>), u32> {
        let data = self.message.get(range.clone()).ok_or(BAD_PACKET)?;
        let mut fields = Fields { data };
        let mut mark = Mark::Typed;
        let items = match kind {
            1 => vec![Item::Bytes(fields.array::<4>()?.to_vec())],
            28 => vec![Item::Bytes(fields.array::<16>()?.to_vec())],
            2..=5 | 7..=9 | 12 | 39 => vec![self.named(&mut fields, &range)?.0],
            14 | 17 => vec![self.named(&mut fields, &range)?.0, self.named(&mut fields, &range)?.0],
            15 | 18 | 21 => {
                let [low, high] = fields.word()?;
                vec![self.named(&mut fields, &range)?.0, Item::Bytes(vec![low, high, 0, 0])]
            }
            33 => {
                let mut numbers = [fields.word()?, fields.word()?, fields.word()?].concat();
                numbers.extend([0, 0]);
                vec![self.named(&mut fields, &range)?.0, Item::Bytes(numbers)]
            }
            6 => {
                let primary = self.named(&mut fields, &range)?.0;
                let administrator = self.named(&mut fields, &range)?.0;
                let numbers = [fields.long()?, fields.long()?, fields.long()?, fields.long()?, fields.long()?].concat();
                vec![primary, administrator, Item::Bytes(numbers)]
            }
            13 | 16 | 19 | 20 => self.strings(fields.rest())?,
            25 | 43 | 48 => {
                let mut head = fields.word()?.to_vec();
                head.extend(fields.array::<2>()?);
                let key = fields.nonempty_rest()?;
                head.extend(length16(key.len())?);
                head.extend([0, 0]);
                head.extend_from_slice(key);
                vec![Item::Bytes(head)]
            }
            41 => {
                let option = fields.rest();
                let mut bytes = length16(option.len())?.to_vec();
                bytes.extend([0, 0]);
                bytes.extend_from_slice(option);
                vec![Item::Bytes(bytes)]
            }
            49 => {
                let digest = fields.nonempty_rest()?;
                let mut bytes = u32::try_from(digest.len()).map_err(|_| INVALID_DATA)?.to_le_bytes().to_vec();
                bytes.extend_from_slice(digest);
                vec![Item::Bytes(bytes)]
            }
            46 => {
                let mut head = fields.word()?.to_vec();
                head.extend(fields.array::<2>()?);
                head.extend([fields.long()?, fields.long()?, fields.long()?].concat());
                head.extend(fields.word()?);
                let (signer, _) = self.named(&mut fields, &range)?;
                let signature = fields.nonempty_rest()?;
                head.extend(length16(signature.len())?);
                vec![Item::Bytes(head), signer, Item::Bytes(signature.to_vec())]
            }
            47 => {
                let next = self.named(&mut fields, &range)?.0;
                let bitmap = fields.rest();
                let mut bytes = length16(bitmap.len())?.to_vec();
                bytes.extend([0, 0]);
                bytes.extend_from_slice(bitmap);
                vec![next, Item::Bytes(bytes)]
            }
            50 => {
                let [algorithm, flags] = fields.array::<2>()?;
                let iterations = fields.word()?;
                let salt_length = fields.byte()?;
                let salt = fields.take(usize::from(salt_length))?;
                let hash_length = fields.byte()?;
                let hash = fields.take(usize::from(hash_length))?;
                let bitmap = fields.rest();
                let mut bytes = vec![algorithm, flags];
                bytes.extend(iterations);
                bytes.extend([salt_length, hash_length]);
                bytes.extend(length16(bitmap.len())?);
                bytes.extend([salt, hash, bitmap].concat());
                vec![Item::Bytes(bytes)]
            }
            51 => {
                let [algorithm, flags] = fields.array::<2>()?;
                let iterations = fields.word()?;
                // 電文の塩の長さは読み捨て、残り全部を塩にする。
                fields.byte()?;
                let salt = fields.rest();
                let mut bytes = vec![algorithm, flags];
                bytes.extend(iterations);
                bytes.extend([u8::try_from(salt.len()).map_err(|_| INVALID_DATA)?, 0, 0, 0]);
                bytes.extend_from_slice(salt);
                vec![Item::Bytes(bytes)]
            }
            52 => {
                let [usage, selector, matching] = fields.array::<3>()?;
                let certificate = fields.rest();
                let mut bytes = vec![usage, selector, matching, 0];
                bytes.extend(length16(certificate.len())?);
                bytes.extend([0, 0, 0]);
                bytes.extend_from_slice(certificate);
                bytes.resize(bytes.len().max(10), 0);
                vec![Item::Bytes(bytes)]
            }
            35 => self.naptr(&mut fields, &range)?,
            34 => {
                if !(2..=ATMA_LIMIT).contains(&data.len()) {
                    return Err(INVALID_DATA);
                }
                vec![Item::Bytes(fields.rest().to_vec())]
            }
            0xFF01 => {
                let head = [fields.long()?, fields.long()?, fields.long()?].concat();
                let count = fields.long()?;
                let servers = fields.rest();
                if usize::try_from(u32::from_le_bytes(count)).ok().and_then(|count| count.checked_mul(4)) != Some(servers.len()) {
                    return Err(INVALID_DATA);
                }
                vec![Item::Bytes([head, count.to_vec(), servers.to_vec()].concat())]
            }
            0xFF02 => {
                let head = [fields.long()?, fields.long()?, fields.long()?].concat();
                vec![Item::Bytes(head), self.named(&mut fields, &range)?.0]
            }
            249 => {
                mark = Mark::Keyed;
                self.tkey(&mut fields, &range)?
            }
            250 => {
                mark = Mark::Keyed;
                self.tsig(&mut fields, &range)?
            }
            WKS => {
                self.last_error = Some(LastError::InvalidData);
                return Err(INVALID_DATA);
            }
            64 | 65 => {
                self.service_binding(&mut fields, &range)?;
                mark = Mark::Raw;
                vec![Item::Bytes(data.to_vec())]
            }
            _ => {
                mark = Mark::Raw;
                vec![Item::Bytes(fields.rest().to_vec())]
            }
        };
        // 名前で終わる型は、データをちょうど使う。
        if matches!(kind, 1..=9 | 12 | 14 | 15 | 17 | 18 | 21 | 28 | 33 | 35 | 39 | 0xFF02) {
            fields.done()?;
        }
        Ok((mark, items))
    }
}
