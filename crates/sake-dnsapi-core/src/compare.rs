//! レコードの比較と、組の切り離し (`DnsRecordCompare`・`DnsRecordSetCompare`・`DnsRecordSetDetach`)。
//!
//! 全て Windows 実機 (guest/dnsrecords.golden) で測った。比べ方と組の分け方は `sake-net-core` の dns。

use sake_winapi::step::refuse_fault;
use sake_kernel32_core::ctype;
use sake_net_core::dns::{Folding, Strings, View, Weighted, leftovers};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::copy::{leftovers_of, place, sizes};
use crate::memory::{header, list, text, view};
use crate::{Dns, DnsapiCase, case};

fn folding(state: &Dns<'_>) -> Folding {
    Folding { upper: ctype::upper, ansi: state.code_page }
}

/// レコードの旗の版。指定が無ければ UTF-8 で読む。
fn strings_of(flags: u32) -> Strings {
    Strings::from_flags(flags).absent(Absent::Unset, Strings::Utf8)
}

/// 二つのレコードが同じか。二つ目の文字列も一つ目の版で読む。
fn same(state: &mut Dns<'_>, first: u32, second: u32) -> Result<bool, Halt> {
    let head = header(&mut state.guest, first)?;
    // 型が違えば、二つ目のデータは読まない (一つ目の型の番地の欄が無いことがある)。
    if head.kind != header(&mut state.guest, second)?.kind {
        return Ok(false);
    }
    let strings = strings_of(head.flags);
    let (one, shaped) = view(&mut state.guest, first, strings)?;
    let (other, _) = view(&mut state.guest, second, strings)?;
    match folding(state).same(&one, &other, &shaped, strings) {
        Ok(same) => Ok(same),
        Err(Weighted) => Err(case(DnsapiCase::NonAsciiName)),
    }
}

/// `DnsRecordCompare(レコード, レコード)`。
///
/// # Errors
///
/// 読めないレコードと、同じでない ASCII でない名前。
pub fn record_compare(mut state: Dns<'_>, (first, second): (Va, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(same(&mut state, first.get(), second.get())?)))
}

/// 組を分けるのに見る欄 (型、旗、持ち主の名前) だけのレコード。
fn key(state: &mut Dns<'_>, at: u32, strings: Strings) -> Result<View, Halt> {
    let head = header(&mut state.guest, at)?;
    let name = text(&mut state.guest, head.name, strings)?;
    Ok(View { kind: head.kind, length: head.length, flags: head.flags, ttl: head.ttl, reserved: head.reserved, name, data: Vec::new(), texts: Vec::new(), buffers: Vec::new() })
}

/// `DnsRecordSetDetach(組)`: 次の組の先頭を切り離して返す。[`Folding::begins_set`] が最初に真になるレコードの前を切り、無ければ NULL。
///
/// # Errors
///
/// 読めないレコードと、同じでない ASCII でない名前。
pub fn set_detach(mut state: Dns<'_>, (set,): (Va,)) -> Result<Answer, Halt> {
    let records = list(&mut state.guest, set.get())?;
    let Some(&first) = records.first() else { return Ok(Answer::new(0)) };
    let strings = strings_of(header(&mut state.guest, first)?.flags);
    let mut last = key(&mut state, first, strings)?;
    let mut previous = first;
    for &record in records.iter().skip(1) {
        let next = key(&mut state, record, strings)?;
        let split = match folding(&state).begins_set(&last, &next, strings) {
            Ok(split) => split,
            Err(Weighted) => return Err(case(DnsapiCase::NonAsciiName)),
        };
        if split {
            refuse_fault(state.guest.write(Va::new(previous), &0u32.to_le_bytes()), DnsapiCase::UnwritableReceiver)?;
            return Ok(Answer::new(record));
        }
        previous = record;
        last = next;
    }
    Ok(Answer::new(0))
}

/// 組の比較の、残りを書く続き。
#[derive(Clone, Debug, Save)]
pub struct Differing {
    matched: bool,
    /// 今ブロックを取っている残りのレコードと、その出力先。
    records: Vec<u32>,
    out: u32,
    /// まだの残りと出力先。
    later: Option<(Vec<u32>, u32)>,
}

/// 残り `records` を出力先 `out` へ書くためのブロックを頼む。出力先が無ければ次へ進む。
fn leftover_step(state: &mut Dns<'_>, mut next: Differing) -> Result<Step<Allocate, Differing>, Halt> {
    while next.out == 0 {
        let Some((records, out)) = next.later.take() else { return Ok(Step::Done(Answer::new(u32::from(next.matched)))) };
        next = Differing { records, out, ..next };
    }
    let copies = leftovers_of(state, &next.records)?;
    Ok(Step::Ask(Allocate(sizes(&copies)?), next))
}

fn picked(records: &[u32], indices: &[usize]) -> Vec<u32> {
    indices.iter().filter_map(|&index| records.get(index).copied()).collect()
}

/// `DnsRecordSetCompare(組, 組, 一つ目にだけある出力先, 二つ目にだけある出力先)`。両方に何かあり、残りが無ければ 1 ([`leftovers`])。
#[derive(Debug)]
pub struct SetCompare;

impl Operation for SetCompare {
    type Args = (Va, Va, Va, Va);
    type State<'a> = Dns<'a>;
    type Ask = Allocate;
    type Next = Differing;

    fn start(mut state: Dns<'_>, (first, second, only_first, only_second): Self::Args) -> Result<Step<Allocate, Differing>, Halt> {
        let ones = list(&mut state.guest, first.get())?;
        let others = list(&mut state.guest, second.get())?;
        let mut equal = Vec::with_capacity(ones.len());
        for &one in &ones {
            let mut row = Vec::with_capacity(others.len());
            for &other in &others {
                row.push(same(&mut state, one, other)?);
            }
            equal.push(row);
        }
        let (alone, rest) = leftovers(&equal, others.len());
        let matched = !ones.is_empty() && !others.is_empty() && alone.is_empty() && rest.is_empty();
        let next = Differing { matched, records: picked(&ones, &alone), out: only_first.get(), later: Some((picked(&others, &rest), only_second.get())) };
        leftover_step(&mut state, next)
    }

    fn resume(mut state: Dns<'_>, mut next: Differing, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Differing>, Halt> {
        let blocks = reply.ok_or(case(DnsapiCase::HeapExhausted))?;
        let copies = leftovers_of(&mut state, &next.records)?;
        let first = place(&mut state, &copies, &blocks)?;
        refuse_fault(state.guest.write(Va::new(next.out), &first.to_le_bytes()), DnsapiCase::UnwritableReceiver)?;
        next.out = 0;
        leftover_step(&mut state, next)
    }
}
