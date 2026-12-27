//! レコードの複写 (`DnsRecordCopyEx`・`DnsRecordSetCopyEx`)。
//!
//! 全て Windows 実機 (guest/dnsrecords.golden) で測った。写し方は `sake-net-core` の dns。
//! 写したレコードは一つずつヒープのブロックにする。組の複写で、元の持ち主の名前の番地が前のレコードと
//! 同じなら、写しも前の名前を指し、持ち主の印を付けない。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::ValueType;
use sake::win::ctx::Ctx;
use sake_net_core::dns::{Converting, Copied, Placement, Strings};
use sake_num::{Absent, OrAbsent as _};

use crate::dnsapi::cases::DnsapiCase;
use crate::dnsapi::{Dnsapi, guest};

/// 複写の関数。
pub static APIS: [Api; 2] = [api!(Dnsapi, "DnsRecordCopyEx", dns_record_copy), api!(Dnsapi, "DnsRecordSetCopyEx", dns_record_set_copy)];

/// 写したレコードと、前のレコードの名前を共にするか。
struct Planned {
    copied: Copied,
    shared: bool,
}

/// レコードを版 `to` へ写したもの。元の版は旗の版、無ければ `from`。写せなければ `None`。
fn planned(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, at: u32, from: Option<Strings>, to: Strings) -> Result<Option<Copied>, End> {
    let flags = guest::header(ctx, api, at)?.flags;
    let from = match Strings::from_flags(flags) {
        Some(own) => Some(own),
        None => from,
    };
    let Some(from) = from else { return Ok(None) };
    let (view, shaped) = guest::view(ctx, api, at, from)?;
    Ok(Converting { ansi: ctx.core().code_page }.copy(&view, &shaped, from, to))
}

/// 写したレコードをヒープに置いてつなぎ、先頭の番地を返す (無ければ 0)。
fn place(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, records: &[Planned]) -> Result<u32, End> {
    let mut blocks = Vec::with_capacity(records.len());
    for record in records {
        let size = sake_num::len32(record.copied.block_length(record.shared)).ok_or(unsupported(api, DnsapiCase::HeapExhausted))?;
        blocks.push(ctx.heap_alloc(size)?.ok_or(unsupported(api, DnsapiCase::HeapExhausted))?);
    }
    let mut name = 0;
    for (index, (record, &at)) in records.iter().zip(&blocks).enumerate() {
        let next = blocks.get(index.saturating_add(1)).copied().absent(Absent::PastEnd, 0);
        let shared = record.shared.then_some(name);
        if !record.shared {
            let offset = sake_num::len32(record.copied.name_offset()).ok_or(unsupported(api, DnsapiCase::HeapExhausted))?;
            name = if record.copied.name.is_some() { at.wrapping_add(offset) } else { 0 };
        }
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &record.copied.block(Placement { at, next }, shared))
            .or_unsupported(api, DnsapiCase::UnwritableReceiver)?;
    }
    Ok(blocks.first().copied().absent(Absent::PastEnd, 0))
}

/// 組の比較の残りを、それぞれの版のままで写す。版の無いレコードは写せないので入らない。
pub(super) fn diff(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, records: &[u32]) -> Result<u32, End> {
    let mut copies = Vec::new();
    for &at in records {
        let flags = guest::header(ctx, api, at)?.flags;
        let Some(strings) = Strings::from_flags(flags) else { continue };
        if let Some(copied) = planned(ctx, api, at, None, strings)? {
            copies.push(Planned { copied, shared: false });
        }
    }
    place(ctx, api, &copies)
}

/// `DnsRecordCopyEx(レコード, 元の版, 写し先の版)`。
///
/// # 契約
/// - 拒む: 読めないレコード (NULL を含む) と尽きたヒープは `Unsupported`
/// - 後: 写し先の版が 1 から 3 でない、元の版が無い、写せないなら NULL、他は写したレコード @test(sake::guests dnsrecords::the_default_host_matches_windows)
fn dns_record_copy(ctx: &mut Ctx<'_, '_, Dnsapi>, (record, from, to): (Va, ValueType, ValueType)) -> Result<Reply, End> {
    const API: &str = "DnsRecordCopyEx";
    let Some(to) = Strings::from_number(to.0) else { return Ok(Reply::Return(0)) };
    let Some(copied) = planned(ctx, API, record.get(), Strings::from_number(from.0), to)? else { return Ok(Reply::Return(0)) };
    let first = place(ctx, API, &[Planned { copied, shared: false }])?;
    Ok(Reply::Return(first))
}

/// `DnsRecordSetCopyEx(組, 元の版, 写し先の版)`。
///
/// # 契約
/// - 拒む: [`dns_record_copy`] と同じ
/// - 後: 組の全てを順に写してつなぐ。一つでも写せなければ NULL、組が空なら NULL @test(sake::guests dnsrecords::the_default_host_matches_windows)
fn dns_record_set_copy(ctx: &mut Ctx<'_, '_, Dnsapi>, (set, from, to): (Va, ValueType, ValueType)) -> Result<Reply, End> {
    const API: &str = "DnsRecordSetCopyEx";
    let Some(to) = Strings::from_number(to.0) else { return Ok(Reply::Return(0)) };
    let records = guest::list(ctx, API, set.get())?;
    let mut copies = Vec::with_capacity(records.len());
    let mut previous = 0;
    for &at in &records {
        let name = guest::header(ctx, API, at)?.name;
        let Some(copied) = planned(ctx, API, at, Strings::from_number(from.0), to)? else { return Ok(Reply::Return(0)) };
        copies.push(Planned { copied, shared: name != 0 && name == previous });
        previous = name;
    }
    Ok(Reply::Return(place(ctx, API, &copies)?))
}
