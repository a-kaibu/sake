//! 電文の中の名前とレコードのデータの読み方。

use sake_kernel32_core::codepage::{self, CodePage};
use sake_num::{Absent, OrAbsent as _};
mod data;
mod keys;
mod text;

use super::wire::{Fields, Name, blob, length16, name_at, pointer, referred, wide_bytes};
use super::{BAD_PACKET, Charset, INVALID_DATA, Item, LastError, Mark, OUT_OF_MEMORY, Record, Section};

/// 別名のレコードの型 (CNAME・DNAME)。
const ALIASES: [u16; 2] = [5, 39];
/// 答えの節を電文の順のまま返す質問の型 (CNAME・DNAME・ANY)。型は最後の質問のもの。
const ALIAS_QUESTIONS: [u16; 3] = [5, 39, 255];

/// 電文の読み手。
pub(super) struct Reader<'a> {
    pub(super) message: &'a [u8],
    pub(super) at: usize,
    pub(super) charset: Charset,
    pub(super) ansi: CodePage,
    pub(super) last_error: Option<LastError>,
    pub(super) unconvertible: bool,
}

/// 別名のレコードを先にする。
pub(super) fn aliases_first(records: Vec<Record>) -> Vec<Record> {
    let mut first = Vec::new();
    let mut rest = Vec::new();
    for record in records {
        if ALIASES.contains(&record.kind) {
            first.push(record);
        } else {
            rest.push(record);
        }
    }
    first.append(&mut rest);
    first
}

impl Reader<'_> {
    /// 質問を飛ばして、三つの節を読む。権威と追加の節の失敗は、読み終えた節のレコードを残す。
    pub(super) fn sections(&mut self, questions: usize, counts: [usize; 3], records: &mut Vec<Record>) -> Result<(), u32> {
        let asked = self.questions(questions)?;
        let [answers, authorities, additions] = counts;
        let read = self.section(Section::Answer, answers)?;
        // 別名のレコードを先に並べる。それぞれの中の順は電文のまま。
        let mut read = if ALIAS_QUESTIONS.contains(&asked) { read } else { aliases_first(read) };
        records.append(&mut read);
        records.append(&mut self.section(Section::Authority, authorities)?);
        records.append(&mut self.section(Section::Additional, additions)?);
        Ok(())
    }

    /// 質問を飛ばして、最後の質問の型を返す (質問が無ければ 0)。
    pub(super) fn questions(&mut self, count: usize) -> Result<u16, u32> {
        let mut asked = 0;
        for _ in 0..count {
            let name = name_at(self.message, self.at).ok_or(BAD_PACKET)?;
            if let (Some(&high), Some(&low)) = (self.message.get(name.end), self.message.get(name.end.saturating_add(1))) {
                asked = u16::from_be_bytes([high, low]);
            }
            let Some(at) = name.end.checked_add(4) else { return Err(BAD_PACKET) };
            if at > self.message.len() {
                return Err(BAD_PACKET);
            }
            self.at = at;
        }
        Ok(asked)
    }

    /// 節のレコード。
    pub(super) fn section(&mut self, section: Section, count: usize) -> Result<Vec<Record>, u32> {
        let mut read = Vec::new();
        for _ in 0..count {
            if let Some(record) = self.record(section)? {
                read.push(record);
            }
        }
        Ok(read)
    }

    /// 次のレコード。渡さない型は `None`。
    pub(super) fn record(&mut self, section: Section) -> Result<Option<Record>, u32> {
        let name = name_at(self.message, self.at).ok_or(BAD_PACKET)?;
        let mut head = Fields { data: self.message.get(name.end..).ok_or(BAD_PACKET)? };
        let bad = |_| BAD_PACKET;
        let kind = u16::from_le_bytes(head.word().map_err(bad)?);
        let class = u16::from_le_bytes(head.word().map_err(bad)?);
        let ttl = u32::from_le_bytes(head.long().map_err(bad)?);
        let length = usize::from(u16::from_le_bytes(head.word().map_err(bad)?));
        let start = name.end.checked_add(10).ok_or(BAD_PACKET)?;
        let end = start.checked_add(length).filter(|&end| end <= self.message.len()).ok_or(BAD_PACKET)?;
        self.at = end;
        // NULL・SIG・NXT はレコードにしない。
        if matches!(kind, 10 | 24 | 30) {
            return Ok(None);
        }
        let (mark, items) = self.data(kind, start..end)?;
        let owner = if kind == 0 { None } else { Some(self.owner(&name.text)?) };
        Ok(Some(Record { name: owner, kind, section, ttl, class, mark, charset: self.charset, items }))
    }

    /// 持ち主の名前。
    pub(super) fn owner(&mut self, text: &[u8]) -> Result<Vec<u8>, u32> {
        self.encoded(text).ok_or_else(|| {
            self.last_error = Some(LastError::NoTranslation);
            OUT_OF_MEMORY
        })
    }

    /// データの `position` から始まる名前と、その終わりの位置。データ `end` を越えれば失敗。
    pub(super) fn name_in(&self, position: usize, end: usize) -> Result<Name, u32> {
        name_at(self.message, position).filter(|name| name.end <= end).ok_or(INVALID_DATA)
    }

}
