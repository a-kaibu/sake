//! ゲストの DNS_RECORD と名前の読み書き。

use sake_net_core::dns::{Comparing, Shape, Slot, Strings, Typed, View, head_length, shape};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::{DnsapiCase, case};

/// 読む文字列の長さの上限 (終わりの 0 を含む)。
pub(crate) const LIMIT: usize = 0x1_0000;
/// たどるレコードの数の上限。
const MOST_RECORDS: usize = 0x400;
/// DNS_RECORD の先頭の欄の大きさ。
const HEAD: u32 = 24;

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

/// 触れられない番地を、扱わない使い方 `reason` にする。
pub(crate) fn reach<T>(result: Result<T, Halt>, reason: DnsapiCase) -> Result<T, Halt> {
    match result {
        Err(Halt::Fault(_)) => Err(case(reason)),
        other @ (Ok(_) | Err(Halt::Refused(_) | Halt::Exhausted(_) | Halt::Broken(_))) => other,
    }
}

/// 番地 `at` の `length` バイト。
pub(crate) fn bytes(guest: &mut Guest<'_>, at: u32, length: usize) -> Result<Vec<u8>, Halt> {
    let mut bytes = vec![0; length];
    reach(guest.read_into(Va::new(at), &mut bytes), DnsapiCase::UnknownBlock)?;
    Ok(bytes)
}

/// レコード `at` の先頭の欄。
pub(crate) fn header(guest: &mut Guest<'_>, at: u32) -> Result<Header, Halt> {
    let raw = bytes(guest, at, 24)?;
    let (words, _) = raw.as_chunks::<4>();
    let &[next, name, typed, flags, ttl, reserved] = words else { return Err(case(DnsapiCase::UnknownBlock)) };
    let [kind_low, kind_high, length_low, length_high] = typed;
    Ok(Header {
        next: u32::from_le_bytes(next),
        name: u32::from_le_bytes(name),
        kind: u16::from_le_bytes([kind_low, kind_high]),
        length: u16::from_le_bytes([length_low, length_high]),
        flags: u32::from_le_bytes(flags),
        ttl: u32::from_le_bytes(ttl),
        reserved: u32::from_le_bytes(reserved),
    })
}

/// つないだレコードの番地。
pub(crate) fn list(guest: &mut Guest<'_>, first: u32) -> Result<Vec<u32>, Halt> {
    let mut records = Vec::new();
    let mut at = first;
    while at != 0 {
        if records.len() >= MOST_RECORDS {
            return Err(case(DnsapiCase::LongList));
        }
        records.push(at);
        at = header(guest, at)?.next;
    }
    Ok(records)
}

/// 番地 `at` の版 `strings` の文字列の、終わりの 0 を除くバイト。NULL は `None`。
pub(crate) fn text(guest: &mut Guest<'_>, at: u32, strings: Strings) -> Result<Option<Vec<u8>>, Halt> {
    if at == 0 {
        return Ok(None);
    }
    let read = if strings == Strings::Wide {
        let wide = reach(guest.wide_string(Va::new(at), LIMIT), DnsapiCase::UnknownBlock)?;
        wide.map(|units| units.iter().flat_map(|unit| unit.to_le_bytes()).collect())
    } else {
        reach(guest.c_string(Va::new(at), LIMIT), DnsapiCase::UnknownBlock)?
    };
    Ok(Some(read.ok_or(case(DnsapiCase::LongName))?))
}

/// レコード `at` を版 `strings` で読む。
pub(crate) fn view(guest: &mut Guest<'_>, at: u32, strings: Strings) -> Result<(View, Shape), Halt> {
    let head = header(guest, at)?;
    let data_at = at.wrapping_add(HEAD);
    let start = bytes(guest, data_at, head_length(head.kind))?;
    let shaped = shape(Typed { kind: head.kind, length: head.length }, &start).ok_or(case(DnsapiCase::TooManyStrings))?;
    let used = if shaped.comparing == Comparing::Raw { shaped.used().max(usize::from(head.length)) } else { shaped.used() };
    let data = bytes(guest, data_at, used)?;
    let mut texts = Vec::new();
    let mut buffers = Vec::new();
    for slot in &shaped.slots {
        match *slot {
            Slot::Bytes { .. } => {}
            Slot::Text { at, .. } => {
                let pointer = word(&data, at);
                texts.push(text(guest, pointer, strings)?);
            }
            Slot::Buffer { at, length } => {
                let pointer = word(&data, at);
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
