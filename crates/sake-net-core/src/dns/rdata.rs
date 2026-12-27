//! 電文の中の名前とレコードのデータの読み方。

use sake_kernel32_core::codepage::{self, CodePage};
use sake_num::{Absent, OrAbsent as _};
use super::{BAD_PACKET, Charset, INVALID_DATA, Item, LastError, Mark, OUT_OF_MEMORY, Record, Section};

/// 別名のレコードの型 (CNAME・DNAME)。
const ALIASES: [u16; 2] = [5, 39];
/// 答えの節を電文の順のまま返す質問の型 (CNAME・DNAME・ANY)。型は最後の質問のもの。
const ALIAS_QUESTIONS: [u16; 3] = [5, 39, 255];
/// ATMA のデータの上限 (形式の 1 バイトと番地の 20 バイト)。
const ATMA_LIMIT: usize = 21;
/// TKEY と TSIG の、名前の後の欄の大きさ。
const KEY_FIELDS: usize = 16;
/// 型の番号。
const WKS: u16 = 11;
/// 名前の、電文の中の長さの上限。
const LONGEST_NAME: usize = 255;

/// 読んだ名前。
struct Name {
    /// 点で区切ったバイト (根は "."）。最初の 0 の前まで。
    text: Vec<u8>,
    /// 名前の次の位置。
    end: usize,
    /// 圧縮を解いた、電文の中の長さ。
    wire: usize,
}

/// 名前 `message` の `at` から。圧縮の指す先は前後どちらでも辿り、辿る回数は電文の長さより少ない。
fn name_at(message: &[u8], mut at: usize) -> Option<Name> {
    let mut text = Vec::new();
    let mut end = None;
    let mut jumps = 0usize;
    let mut wire = 1usize;
    loop {
        let length = *message.get(at)?;
        at = at.checked_add(1)?;
        match length & 0xC0 {
            _ if length == 0 => break,
            0 => {
                let label = message.get(at..at.checked_add(usize::from(length))?)?;
                wire = wire.checked_add(usize::from(length))?.checked_add(1)?;
                if wire > LONGEST_NAME {
                    return None;
                }
                if !text.is_empty() {
                    text.push(b'.');
                }
                text.extend_from_slice(label);
                at = at.checked_add(usize::from(length))?;
            }
            0xC0 => {
                let low = *message.get(at)?;
                end = end.or_else(|| at.checked_add(1));
                jumps = jumps.checked_add(1).filter(|&jumps| jumps < message.len())?;
                at = usize::from(u16::from_be_bytes([length & 0x3F, low]));
            }
            _ => return None,
        }
    }
    if text.is_empty() {
        text.push(b'.');
    }
    if let Some(zero) = text.iter().position(|&byte| byte == 0) {
        text.truncate(zero);
    }
    Some(Name { text, end: end.absent(Absent::Unset, at), wire })
}

/// データの欄を順に読む。どの読み方も、足りなければ ERROR_INVALID_DATA。
struct Fields<'a> {
    data: &'a [u8],
}

impl<'a> Fields<'a> {
    /// 長さを先に持つ文字列。
    fn text(&mut self) -> Result<&'a [u8], u32> {
        let length = self.byte()?;
        self.take(usize::from(length))
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], u32> {
        let (taken, rest) = self.data.split_at_checked(length).ok_or(INVALID_DATA)?;
        self.data = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], u32> {
        let (taken, rest) = self.data.split_first_chunk::<N>().ok_or(INVALID_DATA)?;
        self.data = rest;
        Ok(*taken)
    }

    fn byte(&mut self) -> Result<u8, u32> {
        self.array::<1>().map(|[byte]| byte)
    }

    /// ネットワークの並びの 16 ビットを、ホストの並びのバイトにする。
    fn word(&mut self) -> Result<[u8; 2], u32> {
        self.array::<2>().map(|[high, low]| [low, high])
    }

    fn long(&mut self) -> Result<[u8; 4], u32> {
        self.array::<4>().map(|[a, b, c, d]| [d, c, b, a])
    }

    const fn rest(&mut self) -> &'a [u8] {
        let rest = self.data;
        self.data = &[];
        rest
    }

    const fn done(&self) -> Result<(), u32> {
        if self.data.is_empty() { Ok(()) } else { Err(INVALID_DATA) }
    }

    fn nonempty_rest(&mut self) -> Result<&'a [u8], u32> {
        Some(self.rest()).filter(|rest| !rest.is_empty()).ok_or(INVALID_DATA)
    }
}

/// 16 ビットの長さ。収まらなければ ERROR_INVALID_DATA。
fn length16(length: usize) -> Result<[u8; 2], u32> {
    u16::try_from(length).map(u16::to_le_bytes).map_err(|_| INVALID_DATA)
}

const fn pointer(bytes: Vec<u8>) -> Item {
    Item::Pointer { bytes, counted: true }
}

/// wDataLength に数えない、指す先。
fn referred(bytes: &[u8]) -> Item {
    Item::Pointer { bytes: bytes.to_vec(), counted: false }
}

/// 長さ 0 なら NULL、他はバイトを指す。
fn blob(bytes: &[u8]) -> Item {
    if bytes.is_empty() { Item::Null } else { referred(bytes) }
}

/// 電文の読み手。
pub(super) struct Reader<'a> {
    pub(super) message: &'a [u8],
    pub(super) at: usize,
    pub(super) charset: Charset,
    pub(super) ansi: CodePage,
    pub(super) last_error: Option<LastError>,
    pub(super) unconvertible: bool,
}

/// UTF-16 の単位と終わりの 0 のバイト。
fn wide_bytes(units: impl Iterator<Item = u16>) -> Vec<u8> {
    units.chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// 別名のレコードを先にする。
fn aliases_first(records: Vec<Record>) -> Vec<Record> {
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
    fn questions(&mut self, count: usize) -> Result<u16, u32> {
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
    fn section(&mut self, section: Section, count: usize) -> Result<Vec<Record>, u32> {
        let mut read = Vec::new();
        for _ in 0..count {
            if let Some(record) = self.record(section)? {
                read.push(record);
            }
        }
        Ok(read)
    }

    /// 次のレコード。渡さない型は `None`。
    fn record(&mut self, section: Section) -> Result<Option<Record>, u32> {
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
    fn owner(&mut self, text: &[u8]) -> Result<Vec<u8>, u32> {
        self.encoded(text).ok_or_else(|| {
            self.last_error = Some(LastError::NoTranslation);
            OUT_OF_MEMORY
        })
    }

    /// 版の並びの文字列。W で UTF-8 でなければ `None`。
    fn encoded(&self, text: &[u8]) -> Option<Vec<u8>> {
        match self.charset {
            Charset::Utf8 => Some(text.iter().copied().chain([0]).collect()),
            Charset::Wide => str::from_utf8(text).ok().map(|text| wide_bytes(text.encode_utf16())),
        }
    }

    /// データの中の名前やそれと同じ扱いの文字列。
    fn strict(&mut self, text: &[u8]) -> Result<Item, u32> {
        if self.charset == Charset::Wide && text.is_empty() {
            self.last_error = Some(LastError::EmptyText);
        }
        if let Some(bytes) = self.encoded(text) {
            Ok(pointer(bytes))
        } else {
            self.last_error = Some(LastError::NoTranslation);
            Err(INVALID_DATA)
        }
    }

    /// TXT などの文字列。W で UTF-8 でなければ ANSI の表で直す。
    fn loose(&mut self, text: &[u8]) -> Item {
        let text = text.split(|&byte| byte == 0).next().absent(Absent::Empty, text);
        let bytes = match self.charset {
            Charset::Utf8 => text.iter().copied().chain([0]).collect(),
            Charset::Wide => {
                if text.is_empty() {
                    self.last_error = Some(LastError::EmptyText);
                }
                match str::from_utf8(text) {
                    Ok(text) => wide_bytes(text.encode_utf16()),
                    Err(_invalid) => {
                        self.last_error = Some(LastError::NoTranslation);
                        if let Some(units) = codepage::wide(text, self.ansi) {
                            wide_bytes(units.into_iter())
                        } else {
                            self.unconvertible = true;
                            vec![0, 0]
                        }
                    }
                }
            }
        };
        Item::Pointer { bytes, counted: false }
    }

    /// データの `position` から始まる名前と、その終わりの位置。データ `end` を越えれば失敗。
    fn name_in(&self, position: usize, end: usize) -> Result<Name, u32> {
        name_at(self.message, position).filter(|name| name.end <= end).ok_or(INVALID_DATA)
    }

    /// データの先頭の `skip` バイトの後の名前を読み、残りの欄を返す。
    fn named(&mut self, fields: &mut Fields<'_>, range: &std::ops::Range<usize>) -> Result<(Item, usize), u32> {
        let position = range.end.saturating_sub(fields.data.len());
        let name = self.name_in(position, range.end)?;
        fields.take(name.end.saturating_sub(position))?;
        Ok((self.strict(&name.text)?, name.wire))
    }

    /// NAPTR の欄。置き換えの名前がデータの終わりで終わることを、文字列を直す前に確かめる。
    fn naptr(&mut self, fields: &mut Fields<'_>, range: &std::ops::Range<usize>) -> Result<Vec<Item>, u32> {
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
    fn data(&mut self, kind: u16, range: std::ops::Range<usize>) -> Result<(Mark, Vec<Item>), u32> {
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

    /// TXT・HINFO・ISDN・X25 の欄。長さがデータを越える文字列は空の文字列一つにして終える。
    fn strings(&mut self, mut data: &[u8]) -> Result<Vec<Item>, u32> {
        let mut texts = Vec::new();
        while let Some((&length, rest)) = data.split_first() {
            if let Some((text, after)) = rest.split_at_checked(usize::from(length)) {
                texts.push(self.loose(text));
                data = after;
            } else {
                let empty = match self.charset {
                    Charset::Wide => vec![0, 0],
                    Charset::Utf8 => vec![0],
                };
                texts.push(Item::Pointer { bytes: empty, counted: false });
                break;
            }
        }
        let count = u32::try_from(texts.len()).map_err(|_| INVALID_DATA)?;
        let mut items = vec![Item::Bytes(count.to_le_bytes().to_vec())];
        items.append(&mut texts);
        Ok(items)
    }

    /// TKEY と TSIG の先頭のアルゴリズムの名前: 電文のバイトのまま (圧縮も解かない)。名前の後に欄より多いバイトが要る。
    fn algorithm<'m>(&self, fields: &mut Fields<'m>, range: &std::ops::Range<usize>) -> Result<&'m [u8], u32> {
        let position = range.end.saturating_sub(fields.data.len());
        let name = self.name_in(position, range.end)?;
        let packet = fields.take(name.end.saturating_sub(position))?;
        if fields.data.len() <= KEY_FIELDS { Err(INVALID_DATA) } else { Ok(packet) }
    }

    /// TKEY の欄。長さ 0 の鍵と他のデータの番地は NULL。
    fn tkey(&self, fields: &mut Fields<'_>, range: &std::ops::Range<usize>) -> Result<Vec<Item>, u32> {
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
    fn tsig(&self, fields: &mut Fields<'_>, range: &std::ops::Range<usize>) -> Result<Vec<Item>, u32> {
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
    fn service_binding(&self, fields: &mut Fields<'_>, range: &std::ops::Range<usize>) -> Result<(), u32> {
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
