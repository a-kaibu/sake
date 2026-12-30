//! ゲストの DNS_RECORD と名前の読み書き。

use sake_winapi::step::refuse_fault;
use sake_net_core::dns::{Comparing, Shape, Slot, Strings, Typed, View, head_length, shape};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use crate::{DnsapiCase, case};

/// 読む文字列の長さの上限 (終わりの 0 を含む)。
pub(crate) const LIMIT: usize = 0x1_0000;
/// たどるレコードの数の上限。
const MOST_RECORDS: usize = 0x400;
/// DNS_RECORD の先頭の欄の大きさ (pNext、pName の後に 16 バイトの数の欄)。
const fn head_size(width: Word) -> u32 {
    width.size().wrapping_mul(2).wrapping_add(16)
}

/// `bytes` の位置 `at` の番地の幅の番地。4 GiB より上は読めないブロック。
fn address(bytes: &[u8], at: usize, width: Word) -> Result<u32, Halt> {
    let low = word(bytes, at);
    if width == Word::Wide && word(bytes, at.saturating_add(4)) != 0 {
        return Err(case(DnsapiCase::UnknownBlock));
    }
    Ok(low)
}

/// レコードの先頭の欄。
#[derive(Debug, Clone, Copy)]
pub(crate) struct Header {
    pub(crate) next: u32,
    pub(crate) name: u32,
    pub(crate) kind: u16,
    pub(crate) length: u16,
    pub(crate) flags: u32,
    pub(crate) ttl: u32,
    pub(crate) reserved: u32,
}

/// 番地 `at` の `length` バイト。
pub(crate) fn bytes(guest: &mut Guest<'_>, at: u32, length: usize) -> Result<Vec<u8>, Halt> {
    let mut bytes = vec![0; length];
    refuse_fault(guest.read_into(Va::new(at), &mut bytes), DnsapiCase::UnknownBlock)?;
    Ok(bytes)
}

/// レコード `at` の先頭の欄。
pub(crate) fn header(guest: &mut Guest<'_>, at: u32, width: Word) -> Result<Header, Halt> {
    let raw = bytes(guest, at, sake_num::host_len(head_size(width)))?;
    let size = sake_num::host_len(width.size());
    let next = address(&raw, 0, width)?;
    let name = address(&raw, size, width)?;
    let numbers = raw.get(size.saturating_mul(2)..).absent_default(Absent::PastEnd);
    let (words, _) = numbers.as_chunks::<4>();
    let &[typed, flags, ttl, reserved] = words else { return Err(case(DnsapiCase::UnknownBlock)) };
    let [kind_low, kind_high, length_low, length_high] = typed;
    Ok(Header {
        next,
        name,
        kind: u16::from_le_bytes([kind_low, kind_high]),
        length: u16::from_le_bytes([length_low, length_high]),
        flags: u32::from_le_bytes(flags),
        ttl: u32::from_le_bytes(ttl),
        reserved: u32::from_le_bytes(reserved),
    })
}

/// つないだレコードの番地。
pub(crate) fn list(guest: &mut Guest<'_>, first: u32, width: Word) -> Result<Vec<u32>, Halt> {
    let mut records = Vec::new();
    let mut at = first;
    while at != 0 {
        if records.len() >= MOST_RECORDS {
            return Err(case(DnsapiCase::LongList));
        }
        records.push(at);
        at = header(guest, at, width)?.next;
    }
    Ok(records)
}

/// 番地 `at` の版 `strings` の文字列の、終わりの 0 を除くバイト。NULL は `None`。
pub(crate) fn text(guest: &mut Guest<'_>, at: u32, strings: Strings) -> Result<Option<Vec<u8>>, Halt> {
    if at == 0 {
        return Ok(None);
    }
    let read = if strings == Strings::Wide {
        let wide = refuse_fault(guest.wide_string(Va::new(at), LIMIT), DnsapiCase::UnknownBlock)?;
        wide.map(|units| units.iter().flat_map(|unit| unit.to_le_bytes()).collect())
    } else {
        refuse_fault(guest.c_string(Va::new(at), LIMIT), DnsapiCase::UnknownBlock)?
    };
    Ok(Some(read.ok_or(case(DnsapiCase::LongName))?))
}

/// レコード `at` を版 `strings` で読む。
pub(crate) fn view(guest: &mut Guest<'_>, at: u32, strings: Strings, width: Word) -> Result<(View, Shape), Halt> {
    let head = header(guest, at, width)?;
    let data_at = at.wrapping_add(head_size(width));
    let start = bytes(guest, data_at, head_length(head.kind, width))?;
    let shaped = shape(Typed { kind: head.kind, length: head.length, width }, &start).ok_or(case(DnsapiCase::TooManyStrings))?;
    let used = if shaped.comparing == Comparing::Raw { shaped.used().max(usize::from(head.length)) } else { shaped.used() };
    let data = bytes(guest, data_at, used)?;
    let mut texts = Vec::new();
    let mut buffers = Vec::new();
    for slot in &shaped.slots {
        match *slot {
            Slot::Bytes { .. } => {}
            Slot::Text { at, .. } => {
                let pointer = address(&data, at, width)?;
                texts.push(text(guest, pointer, strings)?);
            }
            Slot::Buffer { at, length } => {
                let pointer = address(&data, at, width)?;
                buffers.push(if pointer == 0 { None } else { Some(bytes(guest, pointer, length)?) });
            }
        }
    }
    let name = text(guest, head.name, strings)?;
    Ok((View { kind: head.kind, length: head.length, flags: head.flags, ttl: head.ttl, reserved: head.reserved, name, data, texts, buffers }, shaped))
}

/// データの位置 `at` の 32 ビット。
fn word(data: &[u8], at: usize) -> u32 {
    let four = data.get(at..).and_then(|rest| rest.first_chunk::<4>()).copied().absent(Absent::PastEnd, [0; 4]);
    u32::from_le_bytes(four)
}
