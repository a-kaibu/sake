//! CPU の並び (kernel32 の `GetLogicalProcessorInformation`・`GetLogicalProcessorInformationEx`)。
//!
//! 項目の中身は [`sake_kernel32_core::processor`]。
//!
//! Windows 実機で測った断り方 (guest/machinfo.golden・guest/lpix.golden):
//! - 入れ物が足りなければ要る大きさを書き、ERROR_INSUFFICIENT_BUFFER で FALSE。
//! - 成功は最後のエラーを変えない。大きさの受け取り先が NULL なら ERROR_INVALID_PARAMETER で FALSE。
//! - `Ex` は知らない種類を ERROR_GEN_FAILURE (64 ビットは大きさに 0 を書く)、足りる大きさで書けない入れ物を渡すと ERROR_NOACCESS にする。

use sake_kernel32_core::memory::regions::At as Offset;
use sake_cpu::exec::Access;
use sake_kernel32_core::processor::legacy::{self, BYTES};
use sake_kernel32_core::processor::{CORES, MASK, Query, Width, answer, asked};

use sake::win::kernel32::affinity::PROCESSORS;
use sake::end::End;
use sake::guest::Va;
use sake::win::portable::ProcessorInfoAt;
use sake::win::abi::{self, Guest};
use sake::win::args::Number;
use sake::win::word::Word;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::ctx::Ctx;
use sake::win::error::{Side, WinError};
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::needs;

/// CPU の並びの関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetLogicalProcessorInformation", get_logical_processor_information),
    api!(Kernel32, "GetLogicalProcessorInformationEx", portable get_logical_processor_information_ex),
];

const _: () = assert!(PROCESSORS == MASK && PROCESSORS.count_ones() == CORES);

/// ERROR_GEN_FAILURE
const GEN_FAILURE: WinError = WinError::code::<31>();

/// `GetLogicalProcessorInformation(入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 大きさの欄を読めないか、書けなければ呼び出し元のスレッドのアクセス違反の返事
/// - 後: 大きさの受け取り先が NULL なら ERROR_INVALID_PARAMETER で FALSE。要る大きさ ([`BYTES`]) を `*length` に書き、入れ物が足りなければ何も書かずに ERROR_INSUFFICIENT_BUFFER で FALSE、足りれば [`legacy::table`] を書いて TRUE (最後のエラーは変えない) @test(sake::guests machinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn get_logical_processor_information(ctx: &mut Ctx<'_, '_, Kernel32>, (buffer, length): (Va, Va)) -> Result<Reply, End> {
    if length.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let given = match ctx.read_or_raise::<u32>(length)? {
        Ok(given) => given,
        Err(reply) => return Ok(reply),
    };
    if given >= BYTES
        && let Err(reply) = ctx.write_or_raise(buffer, &legacy::table())?
    {
        return Ok(reply);
    }
    if let Err(reply) = ctx.write_or_raise(length, &BYTES.to_le_bytes())? {
        return Ok(reply);
    }
    if given < BYTES { ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE) } else { Ok(Reply::Return(TRUE)) }
}

/// `GetLogicalProcessorInformationEx(種類, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 大きさの欄を読み書きできなければ呼び出し元のスレッドのアクセス違反の返事。kome の失敗は `End`
/// - 後: 大きさの受け取り先が NULL なら ERROR_INVALID_PARAMETER、知らない種類は ERROR_GEN_FAILURE (64 ビットは大きさに
///   0 を書く)、足りる大きさで
///   書けない入れ物は ERROR_NOACCESS。他は [`answer`] の通りに書き、要る大きさを返す。足りなければ
///   ERROR_INSUFFICIENT_BUFFER で FALSE @test(sake::guests lpix::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Number, ProcessorInfoAt, Va)) -> Result<Reply, End>)]
fn get_logical_processor_information_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (relationship, buffer, length): (Number, ProcessorInfoAt, Va)) -> Result<Reply, End> {
    let buffer = buffer.at();
    if length.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Some(asked) = asked(relationship.0) else {
        // 64 ビットは大きさに 0 を書き、32 ビットはそのままにする。
        if needs::word(ctx) == Word::Wide
            && let Err(reply) = ctx.write_or_raise(length, &0_u32.to_le_bytes())?
        {
            return Ok(reply);
        }
        return ctx.fail(GEN_FAILURE, FALSE);
    };
    let capacity = match ctx.read_or_raise::<u32>(length)? {
        Ok(capacity) => capacity,
        Err(reply) => return Ok(reply),
    };
    let width = match needs::word(ctx) {
        Word::Narrow => Width::Four,
        Word::Wide => Width::Eight,
    };
    let answer = answer(Query { asked, width, capacity });
    if answer.fits {
        let len = sake_num::host_len(answer.need);
        if let Err(fault) = abi::probe(ctx.process(), ctx.env(), buffer, len, Access::Write).or_fault()? {
            return ctx.fail(WinError::of_buffer(fault, Side::Out), FALSE);
        }
    }
    for (at, bytes) in &answer.writes {
        if let Err(reply) = ctx.write_or_raise(Va::new(Offset { base: buffer.get(), offset: *at }.address()), bytes)? {
            return Ok(reply);
        }
    }
    if let Err(reply) = ctx.write_or_raise(length, &answer.need.to_le_bytes())? {
        return Ok(reply);
    }
    if answer.fits { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE) }
}
