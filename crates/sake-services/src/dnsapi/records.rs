//! 電文からレコードを作る関数と、レコードを返す関数。
//!
//! 読み方とレコードの並びは `sake-net-core` の dns。ここはゲストの電文を読み、レコードごとにプロセスのヒープのブロックを作って
//! つなぐ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::InfoClass;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_num::{Absent, OrAbsent as _};
use sake_net_core::dns::{self, Charset, Extraction, LastError, Outcome, Placement};

use crate::dnsapi::Dnsapi;
use crate::dnsapi::cases::DnsapiCase;

/// 引数の語の下の 16 ビット (WORD)。
const fn word(raw: u32) -> u16 {
    let [low, high, ..] = raw.to_le_bytes();
    u16::from_le_bytes([low, high])
}

sake::word_args! {
    u16, word;
    /// 電文の大きさ (WORD)。
    MessageLength,
}

/// レコードの関数。
pub static APIS: [Api; 4] = [
    api!(Dnsapi, "DnsExtractRecordsFromMessage_UTF8", dns_extract_utf8),
    api!(Dnsapi, "DnsExtractRecordsFromMessage_W", dns_extract_wide),
    api!(Dnsapi, "DnsFree", dns_free),
    api!(Dnsapi, "DnsRecordListFree", dns_record_list_free),
];

/// DnsFreeFlat (一つのブロックを返す)。
const FLAT: u32 = 0;
/// DnsFreeRecordList (つないだレコードを全部返す)。
const RECORD_LIST: u32 = 1;
/// たどるレコードの数の上限。
const MOST_RECORDS: usize = 0x1_0000;

/// `DnsExtractRecordsFromMessage_W(電文, 大きさ, レコードの出力先)`。
///
/// # 契約
/// - 拒む: [`extract`] と同じ
/// - 後: [`extract`] @test(sake::guests dnsextract::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — レコードを置く途中で止まる
fn dns_extract_wide(ctx: &mut Ctx<'_, '_, Dnsapi>, (message, length, out): (Va, MessageLength, Va)) -> Result<Reply, End> {
    extract(ctx, "DnsExtractRecordsFromMessage_W", (message, length, out), Charset::Wide)
}

/// `DnsExtractRecordsFromMessage_UTF8(電文, 大きさ, レコードの出力先)`。
///
/// # 契約
/// - 拒む: [`extract`] と同じ
/// - 後: [`extract`] @test(sake::guests dnsextract::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — レコードを置く途中で止まる
fn dns_extract_utf8(ctx: &mut Ctx<'_, '_, Dnsapi>, (message, length, out): (Va, MessageLength, Va)) -> Result<Reply, End> {
    extract(ctx, "DnsExtractRecordsFromMessage_UTF8", (message, length, out), Charset::Utf8)
}

/// 電文を読んでレコードを置き、先頭の番地を出力先へ書く。
///
/// # 契約
/// - 拒む: NULL の番地、読めない電文、書けない出力先、尽きたヒープ、直せない ANSI の文字列は `api` の `Unsupported`、kome の失敗なら `End`
/// - 後: [`dns::extract`] の答え @test(sake::guests dnsextract::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — レコードを置く途中で止まる
fn extract(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, (message, length, out): (Va, MessageLength, Va), charset: Charset) -> Result<Reply, End> {
    let unreadable = || unsupported(api, DnsapiCase::UnreadableMessage);
    if message.get() == 0 || out.get() == 0 {
        return Err(unreadable());
    }
    let mut bytes = vec![0u8; usize::from(length.0)];
    abi::read_into(ctx.process(), ctx.env(), message, &mut bytes).or_unsupported(api, DnsapiCase::UnreadableMessage)?;
    let code_page = ctx.core().code_page;
    let extraction = match dns::extract(&bytes, charset, code_page) {
        Outcome::Short => return Ok(Reply::Return(dns::INVALID_PARAMETER)),
        Outcome::Unconvertible => return Err(unsupported(api, DnsapiCase::UnconvertibleText)),
        Outcome::Done(extraction) => extraction,
    };
    let Extraction { status, records, last_error } = extraction;
    let mut blocks = Vec::with_capacity(records.len());
    for record in &records {
        let size = sake_num::len32(record.block_length()).ok_or(unsupported(api, DnsapiCase::HeapExhausted))?;
        blocks.push(ctx.heap_alloc(size)?.ok_or(unsupported(api, DnsapiCase::HeapExhausted))?);
    }
    for (index, (record, &at)) in records.iter().zip(&blocks).enumerate() {
        let next = blocks.get(index.saturating_add(1)).copied().absent(Absent::PastEnd, 0);
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &record.block(Placement { at, next }))
            .or_unsupported(api, DnsapiCase::UnwritableReceiver)?;
    }
    let first = blocks.first().copied().absent(Absent::PastEnd, 0);
    abi::write_u32(ctx.process(), ctx.env(), out, first).or_unsupported(api, DnsapiCase::UnwritableReceiver)?;
    if let Some(error) = last_error {
        ctx.set_last_error(match error {
            LastError::EmptyText => WinError::INVALID_PARAMETER,
            LastError::NoTranslation => WinError::code::<1113>(),
            LastError::InvalidData => WinError::code::<13>(),
        })?;
    }
    Ok(Reply::Return(status))
}

/// `DnsFree(番地, 返し方)`。
///
/// # 契約
/// - 拒む: DnsFreeFlat と DnsFreeRecordList の他の返し方と、ブロックの先頭でない番地は `Unsupported`
/// - 後: NULL は何もしない。一つのブロックか、つないだレコードを返す @test(sake::guests dnsextract::the_default_host_matches_windows)
fn dns_free(ctx: &mut Ctx<'_, '_, Dnsapi>, (data, kind): (Va, InfoClass)) -> Result<Reply, End> {
    const API: &str = "DnsFree";
    match kind.0 {
        FLAT => {
            if data.get() != 0 && !ctx.heap_free(data.get()) {
                return Err(unsupported(API, DnsapiCase::UnknownBlock));
            }
            Ok(Reply::Return(0))
        }
        RECORD_LIST => free_list(ctx, API, data),
        _ => Err(unsupported(API, DnsapiCase::UnknownFreeType)),
    }
}

/// `DnsRecordListFree(レコード, 返し方)`。
///
/// # 契約
/// - 拒む: DnsFreeRecordList の他の返し方と、ブロックの先頭でない番地は `Unsupported`
/// - 後: つないだレコードを全部返す @test(sake::guests dnsextract::the_default_host_matches_windows)
fn dns_record_list_free(ctx: &mut Ctx<'_, '_, Dnsapi>, (list, kind): (Va, InfoClass)) -> Result<Reply, End> {
    const API: &str = "DnsRecordListFree";
    if kind.0 != RECORD_LIST {
        return Err(unsupported(API, DnsapiCase::UnknownFreeType));
    }
    free_list(ctx, API, list)
}

fn free_list(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, list: Va) -> Result<Reply, End> {
    let mut at = list.get();
    for _ in 0..MOST_RECORDS {
        if at == 0 {
            return Ok(Reply::Return(0));
        }
        let mut next = [0u8; 4];
        abi::read_into(ctx.process(), ctx.env(), Va::new(at), &mut next).or_unsupported(api, DnsapiCase::UnknownBlock)?;
        if !ctx.heap_free(at) {
            break;
        }
        at = u32::from_le_bytes(next);
    }
    Err(unsupported(api, DnsapiCase::UnknownBlock))
}
