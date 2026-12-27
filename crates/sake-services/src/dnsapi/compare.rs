//! レコードの比較と、組の切り離し (`DnsRecordCompare`・`DnsRecordSetCompare`・`DnsRecordSetDetach`)。
//!
//! 全て Windows 実機 (guest/dnsrecords.golden) で測った。比べ方と組の分け方は `sake-net-core` の dns。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake_net_core::dns::{Folding, Strings, View, Weighted, leftovers};
use sake_num::{Absent, OrAbsent as _};

use crate::dnsapi::cases::DnsapiCase;
use crate::dnsapi::{Dnsapi, copy, guest, needs};

/// 比較の関数。
pub static APIS: [Api; 3] = [
    api!(Dnsapi, "DnsRecordCompare", dns_record_compare),
    api!(Dnsapi, "DnsRecordSetCompare", dns_record_set_compare),
    api!(Dnsapi, "DnsRecordSetDetach", dns_record_set_detach),
];

fn folding(ctx: &Ctx<'_, '_, Dnsapi>) -> Folding {
    Folding { upper: needs::upper, ansi: ctx.core().code_page }
}

/// レコードの旗の版。指定が無ければ UTF-8 で読む。
fn strings_of(flags: u32) -> Strings {
    Strings::from_flags(flags).absent(Absent::Unset, Strings::Utf8)
}

/// 二つのレコードが同じか。二つ目の文字列も一つ目の版で読む。
fn same(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, (first, second): (u32, u32)) -> Result<bool, End> {
    let head = guest::header(ctx, api, first)?;
    // 型が違えば、二つ目のデータは読まない (一つ目の型の番地の欄が無いことがある)。
    if head.kind != guest::header(ctx, api, second)?.kind {
        return Ok(false);
    }
    let strings = strings_of(head.flags);
    let (one, shaped) = guest::view(ctx, api, first, strings)?;
    let (other, _) = guest::view(ctx, api, second, strings)?;
    match folding(ctx).same(&one, &other, &shaped, strings) {
        Ok(same) => Ok(same),
        Err(Weighted) => Err(unsupported(api, DnsapiCase::NonAsciiName)),
    }
}

/// `DnsRecordCompare(レコード, レコード)`。
///
/// # 契約
/// - 拒む: 読めないレコードと、同じでない ASCII でない名前は `Unsupported`
/// - 後: [`Folding::same`] @test(sake::guests dnsrecords::the_default_host_matches_windows)
fn dns_record_compare(ctx: &mut Ctx<'_, '_, Dnsapi>, (first, second): (Va, Va)) -> Result<Reply, End> {
    let same = same(ctx, "DnsRecordCompare", (first.get(), second.get()))?;
    Ok(Reply::Return(u32::from(same)))
}

/// 組の残り `records` を、自分の版で写してつなぎ、先頭の番地を `out` へ書く。
fn write_leftovers(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, records: &[u32], out: Va) -> Result<(), End> {
    if out.get() == 0 {
        return Ok(());
    }
    let first = copy::diff(ctx, api, records)?;
    abi::write_u32(ctx.process(), ctx.env(), out, first).or_unsupported(api, DnsapiCase::UnwritableReceiver)?;
    Ok(())
}

/// `DnsRecordSetCompare(組, 組, 一つ目にだけある出力先, 二つ目にだけある出力先)`。
///
/// # 契約
/// - 拒む: [`dns_record_compare`] と同じ
/// - 後: 両方に何かあり、残りが無ければ 1 ([`leftovers`]) @test(sake::guests dnsrecords::the_default_host_matches_windows)
fn dns_record_set_compare(ctx: &mut Ctx<'_, '_, Dnsapi>, (first, second, only_first, only_second): (Va, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "DnsRecordSetCompare";
    let ones = guest::list(ctx, API, first.get())?;
    let others = guest::list(ctx, API, second.get())?;
    let mut equal = Vec::with_capacity(ones.len());
    for &one in &ones {
        let mut row = Vec::with_capacity(others.len());
        for &other in &others {
            row.push(same(ctx, API, (one, other))?);
        }
        equal.push(row);
    }
    let (alone, rest) = leftovers(&equal, others.len());
    let matched = !ones.is_empty() && !others.is_empty() && alone.is_empty() && rest.is_empty();
    let alone = picked(&ones, &alone);
    let rest = picked(&others, &rest);
    write_leftovers(ctx, API, &alone, only_first)?;
    write_leftovers(ctx, API, &rest, only_second)?;
    Ok(Reply::Return(u32::from(matched)))
}

fn picked(records: &[u32], indices: &[usize]) -> Vec<u32> {
    indices.iter().filter_map(|&index| records.get(index).copied()).collect()
}

/// `DnsRecordSetDetach(組)`: 次の組の先頭を切り離して返す。
///
/// # 契約
/// - 拒む: 読めないレコードと、同じでない ASCII でない名前は `Unsupported`
/// - 後: [`Folding::begins_set`] が最初に真になるレコードの前を切る。無ければ NULL @test(sake::guests dnsrecords::the_default_host_matches_windows)
fn dns_record_set_detach(ctx: &mut Ctx<'_, '_, Dnsapi>, (set,): (Va,)) -> Result<Reply, End> {
    const API: &str = "DnsRecordSetDetach";
    let records = guest::list(ctx, API, set.get())?;
    let Some(&first) = records.first() else { return Ok(Reply::Return(0)) };
    let strings = strings_of(guest::header(ctx, API, first)?.flags);
    let mut last = key(ctx, API, first, strings)?;
    let mut previous = first;
    for &record in records.iter().skip(1) {
        let next = key(ctx, API, record, strings)?;
        let split = match folding(ctx).begins_set(&last, &next, strings) {
            Ok(split) => split,
            Err(Weighted) => return Err(unsupported(API, DnsapiCase::NonAsciiName)),
        };
        if split {
            abi::write_u32(ctx.process(), ctx.env(), Va::new(previous), 0).or_unsupported(API, DnsapiCase::UnwritableReceiver)?;
            return Ok(Reply::Return(record));
        }
        previous = record;
        last = next;
    }
    Ok(Reply::Return(0))
}

/// 組を分けるのに見る欄 (型、旗、持ち主の名前) だけのレコード。
fn key(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, at: u32, strings: Strings) -> Result<View, End> {
    let head = guest::header(ctx, api, at)?;
    let name = guest::text(ctx, api, head.name, strings)?;
    Ok(View { kind: head.kind, length: head.length, flags: head.flags, ttl: head.ttl, reserved: head.reserved, name, data: Vec::new(), texts: Vec::new(), buffers: Vec::new() })
}
