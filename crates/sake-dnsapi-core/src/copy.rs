//! レコードの複写 (`DnsRecordCopyEx`・`DnsRecordSetCopyEx`)。
//!
//! 全て Windows 実機 (guest/dnsrecords.golden) で測った。写し方は `sake-net-core` の dns。
//! 写したレコードは一つずつヒープのブロックにする。組の複写で、元の持ち主の名前の番地が前のレコードと
//! 同じなら、写しも前の名前を指し、持ち主の印を付けない。

use sake_winapi::step::refuse_fault;
use sake_net_core::dns::{Converting, Copied, Placement, Strings};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::ValueType;
use sake_winapi::guest::Va;
use sake_winapi::portable::DnsRecordAt;
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::memory::{header, list, view};
use crate::{Dns, DnsapiCase, case};

/// 写したレコードと、前のレコードの名前を共にするか。
pub(crate) struct Planned {
    copied: Copied,
    shared: bool,
}

/// レコードを版 `to` へ写したもの。元の版は旗の版、無ければ `from`。写せなければ `None`。
fn planned(state: &mut Dns<'_>, at: u32, from: Option<Strings>, to: Strings, width: Word) -> Result<Option<Copied>, Halt> {
    let flags = header(&mut state.guest, at, width)?.flags;
    let from = match Strings::from_flags(flags) {
        Some(own) => Some(own),
        None => from,
    };
    let Some(from) = from else { return Ok(None) };
    let (view, shaped) = view(&mut state.guest, at, from, width)?;
    Ok(Converting { ansi: state.code_page }.copy(&view, &shaped, from, to))
}

/// 写すレコードの組を読む。組の比較の残り (`from` が無い) は、版の無いレコードを飛ばし、それぞれの版のまま写す。
pub(crate) fn leftovers_of(state: &mut Dns<'_>, records: &[u32], width: Word) -> Result<Vec<Planned>, Halt> {
    let mut copies = Vec::new();
    for &at in records {
        let flags = header(&mut state.guest, at, width)?.flags;
        let Some(strings) = Strings::from_flags(flags) else { continue };
        if let Some(copied) = planned(state, at, None, strings, width)? {
            copies.push(Planned { copied, shared: false });
        }
    }
    Ok(copies)
}

/// 写しのブロックの大きさ。
pub(crate) fn sizes(records: &[Planned]) -> Result<Vec<u32>, Halt> {
    let mut sizes = Vec::with_capacity(records.len());
    for record in records {
        sizes.push(sake_num::len32(record.copied.block_length(record.shared)).ok_or(case(DnsapiCase::HeapExhausted))?);
    }
    Ok(sizes)
}

/// 写したレコードを取ったブロックに置いてつなぎ、先頭の番地を返す (無ければ 0)。
pub(crate) fn place(state: &mut Dns<'_>, records: &[Planned], blocks: &[u32]) -> Result<u32, Halt> {
    let mut name = 0;
    for (index, (record, &at)) in records.iter().zip(blocks).enumerate() {
        let next = blocks.get(index.saturating_add(1)).copied().absent(Absent::PastEnd, 0);
        let shared = record.shared.then_some(name);
        if !record.shared {
            name = record.copied.name_address(at);
        }
        refuse_fault(state.guest.write(Va::new(at), &record.copied.block(Placement { at, next }, shared)), DnsapiCase::UnwritableReceiver)?;
    }
    Ok(blocks.first().copied().absent(Absent::PastEnd, 0))
}

/// 写しの引数: 写す相手 (一つか組か) と版。
#[derive(Clone, Copy, Debug, Save)]
pub struct Copying {
    record: DnsRecordAt,
    from: u32,
    to: u32,
}

/// `DnsRecordSetCopyEx` (`SET` が真) か `DnsRecordCopyEx` の写し。写せないものがあれば `None`。
fn copies<const SET: bool>(state: &mut Dns<'_>, copying: Copying) -> Result<Option<Vec<Planned>>, Halt> {
    let width = copying.record.width();
    let Some(to) = Strings::from_number(copying.to) else { return Ok(None) };
    let from = Strings::from_number(copying.from);
    if !SET {
        return Ok(planned(state, copying.record.at().get(), from, to, width)?.map(|copied| vec![Planned { copied, shared: false }]));
    }
    let records = list(&mut state.guest, copying.record.at().get(), width)?;
    let mut copies = Vec::with_capacity(records.len());
    let mut previous = 0;
    for &at in &records {
        let name = header(&mut state.guest, at, width)?.name;
        let Some(copied) = planned(state, at, from, to, width)? else { return Ok(None) };
        copies.push(Planned { copied, shared: name != 0 && name == previous });
        previous = name;
    }
    Ok(Some(copies))
}

/// `DnsRecordCopyEx(レコード, 元の版, 写し先の版)` (`SET` が偽) と `DnsRecordSetCopyEx(組, …)`。写し先の版が 1 から 3 でない、
/// 元の版が無い、写せないレコードがあれば NULL。組が空なら NULL。
#[derive(Debug)]
pub struct CopyRecords<const SET: bool>;

impl<const SET: bool> Operation for CopyRecords<SET> {
    type Args = (DnsRecordAt, ValueType, ValueType);
    type State<'a> = Dns<'a>;
    type Ask = Allocate;
    type Next = Copying;

    fn start(mut state: Dns<'_>, (record, from, to): Self::Args) -> Result<Step<Allocate, Copying>, Halt> {
        let copying = Copying { record, from: from.0, to: to.0 };
        let Some(copies) = copies::<SET>(&mut state, copying)? else { return Ok(Step::Done(Answer::new(0))) };
        Ok(Step::Ask(Allocate(sizes(&copies)?), copying))
    }

    fn resume(mut state: Dns<'_>, next: Copying, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Copying>, Halt> {
        let blocks = reply.ok_or(case(DnsapiCase::HeapExhausted))?;
        let Some(copies) = copies::<SET>(&mut state, next)? else { return Err(case(DnsapiCase::UnknownBlock)) };
        Ok(Step::Done(Answer::new(place(&mut state, &copies, &blocks)?)))
    }
}
