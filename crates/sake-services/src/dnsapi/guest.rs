//! ゲストの DNS_RECORD の読み書き。

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_net_core::dns::{Comparing, Shape, Slot, Strings, View, head_length, shape};
use sake_num::{Absent, OrAbsent as _};

use crate::dnsapi::Dnsapi;
use crate::dnsapi::cases::DnsapiCase;

/// 読む文字列の長さの上限。
const LIMIT: usize = 0x1_0000;
/// たどるレコードの数の上限。
pub(super) const MOST_RECORDS: usize = 0x400;
/// DNS_RECORD の先頭の欄の大きさ。
const HEAD: u32 = 24;

/// レコードの先頭の欄。
#[derive(Debug, Clone, Copy)]
pub(super) struct Header {
    pub(super) next: u32,
    pub(super) name: u32,
    pub(super) kind: u16,
    pub(super) length: u16,
    pub(super) flags: u32,
    pub(super) ttl: u32,
    pub(super) reserved: u32,
}

/// 番地 `at` の `length` バイト。
pub(super) fn bytes(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, at: u32, length: usize) -> Result<Vec<u8>, End> {
    let mut bytes = vec![0u8; length];
    abi::read_into(ctx.process(), ctx.env(), Va::new(at), &mut bytes).or_unsupported(api, DnsapiCase::UnknownBlock)?;
    Ok(bytes)
}

/// レコード `at` の先頭の欄。
pub(super) fn header(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, at: u32) -> Result<Header, End> {
    let raw = bytes(ctx, api, at, 24)?;
    let (words, _) = raw.as_chunks::<4>();
    let &[next, name, typed, flags, ttl, reserved] = words else { return Err(unsupported(api, DnsapiCase::UnknownBlock)) };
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
pub(super) fn list(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, first: u32) -> Result<Vec<u32>, End> {
    let mut records = Vec::new();
    let mut at = first;
    while at != 0 {
        if records.len() >= MOST_RECORDS {
            return Err(unsupported(api, DnsapiCase::LongList));
        }
        records.push(at);
        at = header(ctx, api, at)?.next;
    }
    Ok(records)
}

/// 番地 `at` の版 `strings` の文字列の、終わりの 0 を除くバイト。NULL は `None`。
pub(super) fn text(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, at: u32, strings: Strings) -> Result<Option<Vec<u8>>, End> {
    if at == 0 {
        return Ok(None);
    }
    let read = if strings == Strings::Wide {
        match abi::read_wide(ctx.process(), ctx.env(), Va::new(at), LIMIT).or_unsupported(api, DnsapiCase::UnknownBlock)? {
            Some(wide) => Some(wide.units().iter().flat_map(|unit| unit.to_le_bytes()).collect()),
            None => None,
        }
    } else {
        abi::read_c_string(ctx.process(), ctx.env(), Va::new(at), LIMIT).or_unsupported(api, DnsapiCase::UnknownBlock)?
    };
    Ok(Some(read.ok_or(unsupported(api, DnsapiCase::LongName))?))
}

/// レコード `at` を版 `strings` で読む。
pub(super) fn view(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, at: u32, strings: Strings) -> Result<(View, Shape), End> {
    let head = header(ctx, api, at)?;
    let data_at = at.wrapping_add(HEAD);
    let start = bytes(ctx, api, data_at, head_length(head.kind))?;
    let shaped = shape(head.kind, head.length, &start).ok_or(unsupported(api, DnsapiCase::TooManyStrings))?;
    let used = if shaped.comparing == Comparing::Raw { shaped.used().max(usize::from(head.length)) } else { shaped.used() };
    let data = bytes(ctx, api, data_at, used)?;
    let mut texts = Vec::new();
    let mut buffers = Vec::new();
    for slot in &shaped.slots {
        match *slot {
            Slot::Bytes { .. } => {}
            Slot::Text { at, .. } => {
                let pointer = word(&data, at);
                texts.push(text(ctx, api, pointer, strings)?);
            }
            Slot::Buffer { at, length } => {
                let pointer = word(&data, at);
                buffers.push(if pointer == 0 { None } else { Some(bytes(ctx, api, pointer, length)?) });
            }
        }
    }
    let name = text(ctx, api, head.name, strings)?;
    Ok((View { kind: head.kind, length: head.length, flags: head.flags, ttl: head.ttl, reserved: head.reserved, name, data, texts, buffers }, shaped))
}

/// データの位置 `at` の 32 ビット。
fn word(data: &[u8], at: usize) -> u32 {
    let four = data.get(at..).and_then(|rest| rest.first_chunk::<4>()).copied().absent(Absent::PastEnd, [0; 4]);
    u32::from_le_bytes(four)
}
