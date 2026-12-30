//! 電文からレコードを作る `DnsExtractRecordsFromMessage` と、レコードを返す `DnsFree`・`DnsRecordListFree`。
//!
//! 読み方とレコードの並びは `sake-net-core` の dns。レコードごとにプロセスのヒープのブロックを作ってつなぐ。

use sake_winapi::step::refuse_fault;
use core::marker::PhantomData;

use sake_net_core::dns::{self, Charset, Extraction, LastError, Outcome, Placement};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::alloc::{Allocate, Release};
use sake_winapi::args::InfoClass;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::{Dns, DnsapiCase, case};

/// 引数の語の下の 16 ビット (WORD)。
const fn word(raw: u32) -> u16 {
    let [low, high, ..] = raw.to_le_bytes();
    u16::from_le_bytes([low, high])
}

sake_winapi::word_args! {
    u16, word;
    /// 電文の大きさ (WORD)。
    MessageLength,
}

sake_winapi::portable_low!(MessageLength);

/// DnsFreeFlat (一つのブロックを返す)。
const FLAT: u32 = 0;
/// DnsFreeRecordList (つないだレコードを全部返す)。
const RECORD_LIST: u32 = 1;
/// 返すレコードの数の上限。
const MOST_FREED: u32 = 0x1_0000;

/// `DnsExtractRecordsFromMessage_W` (`WIDE` が真) か `_UTF8`。
#[derive(Debug)]
pub struct Extract<const WIDE: bool>(PhantomData<()>);

/// ブロックを取る前に読んだもの。
#[derive(Clone, Debug, Save)]
pub struct Extracting {
    message: Vec<u8>,
    out: WordOut,
}

fn extraction(message: &[u8], wide: bool, state: &Dns<'_>) -> Result<Option<Extraction>, Halt> {
    let charset = if wide { Charset::Wide } else { Charset::Utf8 };
    match dns::extract(message, charset, state.code_page) {
        Outcome::Short => Ok(None),
        Outcome::Unconvertible => Err(case(DnsapiCase::UnconvertibleText)),
        Outcome::Done(extraction) => Ok(Some(extraction)),
    }
}

impl<const WIDE: bool> Operation for Extract<WIDE> {
    type Args = (Va, MessageLength, WordOut);
    type State<'a> = Dns<'a>;
    type Ask = Allocate;
    type Next = Extracting;

    fn start(mut state: Dns<'_>, (message, length, out): Self::Args) -> Result<Step<Allocate, Extracting>, Halt> {
        if message.get() == 0 || out.at().get() == 0 {
            return Err(case(DnsapiCase::UnreadableMessage));
        }
        let mut bytes = vec![0; usize::from(length.0)];
        refuse_fault(state.guest.read_into(message, &mut bytes), DnsapiCase::UnreadableMessage)?;
        let Some(extraction) = extraction(&bytes, WIDE, &state)? else { return Ok(Step::Done(Answer::new(dns::INVALID_PARAMETER))) };
        let mut sizes = Vec::with_capacity(extraction.records.len());
        for record in &extraction.records {
            sizes.push(sake_num::len32(record.block_length(out.width())).ok_or(case(DnsapiCase::HeapExhausted))?);
        }
        Ok(Step::Ask(Allocate(sizes), Extracting { message: bytes, out }))
    }

    fn resume(mut state: Dns<'_>, next: Extracting, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Extracting>, Halt> {
        let blocks = reply.ok_or(case(DnsapiCase::HeapExhausted))?;
        let Some(Extraction { status, records, last_error }) = extraction(&next.message, WIDE, &state)? else {
            return Err(case(DnsapiCase::UnreadableMessage));
        };
        for (index, (record, &at)) in records.iter().zip(&blocks).enumerate() {
            let after = blocks.get(index.saturating_add(1)).copied().absent(Absent::PastEnd, 0);
            refuse_fault(state.guest.write(Va::new(at), &record.block(Placement { at, next: after }, next.out.width())), DnsapiCase::UnwritableReceiver)?;
        }
        let first = blocks.first().copied().absent(Absent::PastEnd, 0);
        refuse_fault(state.guest.write(next.out.at(), &next.out.encoded(first)), DnsapiCase::UnwritableReceiver)?;
        let error = last_error.map(|error| match error {
            LastError::EmptyText => WinError::INVALID_PARAMETER,
            LastError::NoTranslation => WinError::code::<1113>(),
            LastError::InvalidData => WinError::code::<13>(),
        });
        Ok(Step::Done(Answer { error, ..Answer::new(status) }))
    }
}

/// ブロックを返す続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Freeing {
    /// 一つのブロック。
    Flat,
    /// つないだレコードの、次の番地と残りの数。
    List {
        /// 次のレコードの番地。
        next: u32,
        /// 返してよい残りの数。
        left: u32,
    },
}

/// レコード `at` の次の番地を読み、返してもらう。
fn release_list(state: &mut Dns<'_>, at: u32, left: u32) -> Result<Step<Release, Freeing>, Halt> {
    if at == 0 {
        return Ok(Step::Done(Answer::new(0)));
    }
    let Some(left) = left.checked_sub(1) else { return Err(case(DnsapiCase::UnknownBlock)) };
    let mut next = [0; 4];
    refuse_fault(state.guest.read_into(Va::new(at), &mut next), DnsapiCase::UnknownBlock)?;
    Ok(Step::Ask(Release { block: at }, Freeing::List { next: u32::from_le_bytes(next), left }))
}

/// `DnsFree(番地, 返し方)` (`LIST` が偽) と `DnsRecordListFree(レコード, 返し方)`。後者は DnsFreeRecordList だけを受ける。
#[derive(Debug)]
pub struct Free<const LIST: bool>;

impl<const LIST: bool> Operation for Free<LIST> {
    type Args = (Va, InfoClass);
    type State<'a> = Dns<'a>;
    type Ask = Release;
    type Next = Freeing;

    fn start(mut state: Dns<'_>, (data, kind): Self::Args) -> Result<Step<Release, Freeing>, Halt> {
        match kind.0 {
            FLAT if !LIST && data.get() == 0 => Ok(Step::Done(Answer::new(0))),
            FLAT if !LIST => Ok(Step::Ask(Release { block: data.get() }, Freeing::Flat)),
            RECORD_LIST => release_list(&mut state, data.get(), MOST_FREED),
            _ => Err(case(DnsapiCase::UnknownFreeType)),
        }
    }

    fn resume(mut state: Dns<'_>, next: Freeing, freed: bool) -> Result<Step<Release, Freeing>, Halt> {
        if !freed {
            return Err(case(DnsapiCase::UnknownBlock));
        }
        match next {
            Freeing::Flat => Ok(Step::Done(Answer::new(0))),
            Freeing::List { next, left } => release_list(&mut state, next, left),
        }
    }
}
