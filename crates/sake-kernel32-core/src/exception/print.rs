//! デバッガへの文字列 (OutputDebugStringW) の二つの例外と、ANSI の文字列 (OutputDebugStringA) の一つの例外の配送。
//!
//! Windows は DBG_PRINTEXCEPTION_WIDE_C を起こし、自分の枠の中で捕まえると、ANSI にした文字列で DBG_PRINTEXCEPTION_C を
//! 起こして捕まえ、戻る。OutputDebugStringA は渡された文字列の DBG_PRINTEXCEPTION_C だけを起こす (guest/dbgstrb.golden)。捕まえる枠は FS:[0] の連なりの一番内側にあるので、呼び出し元の連なりのハンドラは呼ばれず、
//! ベクタ化されたハンドラだけが見る (guest/dbgstrv.golden)。ハンドラが続けると答えれば、起こした所から戻る。
//!
//! 捕まえる枠は呼び出し元へ戻る所の CONTEXT と、文字列を置いたヒープのブロックの番地 (無ければ 0) で、スタックに置き、[`Block::origin`] が指す。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use super::block::{Block, Kind};
use super::context::CONTEXT_BYTES;
use super::dispatch::{begin, continue_from};
use super::record::ExceptionRecord;
use super::thread::{Delivering, Outcome, broken, guest, placed, surely};
use crate::counts::RoundDown;
use crate::memory::regions::At;

/// 引数が UTF-16 と ANSI の文字列の例外 (DBG_PRINTEXCEPTION_WIDE_C)。
const DBG_PRINTEXCEPTION_WIDE_C: u32 = 0x4001_000A;
/// 引数が ANSI の文字列の例外 (DBG_PRINTEXCEPTION_C)。
const DBG_PRINTEXCEPTION_C: u32 = 0x4001_0006;
/// 捕まえる枠のバイト数 (CONTEXT とヒープのブロックの番地)。
const CATCH_BYTES: u32 = CONTEXT_BYTES + 4;

/// ゲストのメモリの、終わりの 0 を含む文字列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Text {
    /// 先頭の番地。
    pub at: u32,
    /// 終わりの 0 を含む単位の数。
    pub count: u32,
}

/// 起こす例外の文字列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Printed {
    /// UTF-16 の文字列。無ければ ANSI の文字列の例外だけを起こす。
    pub wide: Option<Text>,
    /// ANSI の文字列。
    pub ansi: Text,
    /// 文字列を置いた、プロセスのヒープのブロック。配送が終われば解放する。`wide` があれば `ansi` の番地。
    pub held: Option<u32>,
    /// 例外のアドレス。
    pub address: u32,
}

/// 文字列の例外 `code` の記録。
///
/// # 契約
/// - 後: 旗が 0 で、`texts` のそれぞれの単位の数と番地を順に引数に持つ記録 @kani(seh_print_records)
pub(super) const fn text_record(code: u32, address: u32, first: Text, second: Option<Text>) -> ExceptionRecord {
    let mut record = ExceptionRecord::plain(code, 0, 0, address);
    let (params, third, fourth) = match second {
        Some(text) => (4, text.count, text.at),
        None => (2, 0, 0),
    };
    record.params = params;
    record.info = [first.count, first.at, third, fourth, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    record
}

/// 一つ目の例外を配る。`context` は呼び出し元へ戻る所、`sp` は関数の中の ESP。
///
/// # 契約
/// - 後: 捕まえる枠を `sp` の下に置き、UTF-16 の文字列があれば DBG_PRINTEXCEPTION_WIDE_C、無ければ DBG_PRINTEXCEPTION_C を配る @test(sake::guests dbgstrv::the_default_host_matches_windows) @test(sake::guests dbgstrb::the_default_host_matches_windows)。置けなければ (スタックが尽きた) プロセスを例外の番号で終える @test(a_printed_text_returns_to_its_caller)
pub(super) fn print(state: &mut dyn Delivering, sp: u32, printed: Printed, context: &[u8; 716]) -> Result<Outcome, Halt> {
    let catch = RoundDown { value: At { base: sp, offset: CATCH_BYTES }.back(), align: 4 }.apply();
    let (record, kind) = match printed.wide {
        Some(wide) => (text_record(DBG_PRINTEXCEPTION_WIDE_C, printed.address, wide, Some(printed.ansi)), Kind::WideText),
        None => (text_record(DBG_PRINTEXCEPTION_C, printed.address, printed.ansi, None), Kind::AnsiText),
    };
    let held = printed.held.absent(Absent::Omitted, 0).to_le_bytes();
    if !placed(state, &[(catch, context.as_slice()), (catch.wrapping_add(CONTEXT_BYTES), &held)])? {
        return Ok(Outcome::End(record.exception()));
    }
    begin(state, (kind, catch), record, context)
}

/// 捕まえる枠 `catch` のヒープのブロックの番地。
fn caught_block(state: &mut dyn Delivering, catch: u32) -> Result<u32, Halt> {
    let [block] = surely(guest(state).words(Va::new(catch.wrapping_add(CONTEXT_BYTES))), "文字列の例外の枠を読めない")?;
    Ok(block)
}

/// 文字列の例外を、どのベクタ化されたハンドラも処理しなかった: 関数の枠が捕まえ、二つ目の例外を配るか、呼び出し元へ戻る。
///
/// # 契約
/// - 後: 一つ目なら同じ ANSI の文字列の DBG_PRINTEXCEPTION_C を配り、二つ目なら ヒープのブロックを解放して、ハンドラが CONTEXT を書き換えていても、呼び出し元へ戻る所から続ける @test(sake::guests dbgstrv::the_default_host_matches_windows) @test(a_printed_text_returns_to_its_caller)
pub(super) fn text_caught(state: &mut dyn Delivering, block: Block, address: u32) -> Result<Outcome, Halt> {
    let catch = block.origin;
    if block.kind != Kind::WideText {
        text_finished(state, block)?;
        return continue_from(state, catch);
    }
    let at = caught_block(state, catch)?;
    let text = surely(guest(state).c_string(Va::new(at), usize::MAX), "ANSI の文字列を読めない")?;
    let count = text.and_then(|text| sake_num::len32(text.len().saturating_add(1))).ok_or(broken("ANSI の文字列の長さ"))?;
    let context = surely(guest(state).read::<716>(Va::new(catch)), "文字列の例外の枠を読めない")?;
    begin(state, (Kind::AnsiText, catch), text_record(DBG_PRINTEXCEPTION_C, address, Text { at, count }, None), &context)
}

/// 配送 `block` が終わって関数から戻る前に、文字列の例外ならヒープのブロックを解放する。
///
/// # 契約
/// - 後: 文字列の例外の、枠のブロックはプロセスのヒープに無い (枠が 0 なら何も解放しない)。他の配送では何もしない @test(sake::guests dbgstrv::the_default_host_matches_windows) @test(a_printed_text_returns_to_its_caller)
pub(super) fn text_finished(state: &mut dyn Delivering, block: Block) -> Result<(), Halt> {
    match block.kind {
        Kind::WideText | Kind::AnsiText => {
            let at = caught_block(state, block.origin)?;
            state.release(at);
            Ok(())
        }
        Kind::Exception | Kind::Unwind | Kind::Final | Kind::Called | Kind::Fatal | Kind::Guard => Ok(()),
    }
}
