//! デバッガへの文字列 (OutputDebugStringW) の二つの例外と、ANSI の文字列 (OutputDebugStringA) の一つの例外の配送。
//!
//! Windows は DBG_PRINTEXCEPTION_WIDE_C を起こし、自分の枠の中で捕まえると、ANSI にした文字列で DBG_PRINTEXCEPTION_C を
//! 起こして捕まえ、戻る。OutputDebugStringA は渡された文字列の DBG_PRINTEXCEPTION_C だけを起こす (guest/dbgstrb.golden)。捕まえる枠は FS:[0] の連なりの一番内側にあるので、呼び出し元の連なりのハンドラは呼ばれず、
//! ベクタ化されたハンドラだけが見る (guest/dbgstrv.golden)。ハンドラが続けると答えれば、起こした所から戻る。
//!
//! 捕まえる枠は呼び出し元へ戻る所の CONTEXT と、文字列を置いたヒープのブロックの番地 (無ければ 0) で、スタックに置き、[`Block::origin`] が指す。

use super::context::CONTEXT_BYTES;
use super::*;
use crate::win::abi::{self, Guest};
use crate::win::encoding::Encoding;
use crate::win::kernel32::lstr::length_of;

/// 引数が UTF-16 と ANSI の文字列の例外 (DBG_PRINTEXCEPTION_WIDE_C)。
const DBG_PRINTEXCEPTION_WIDE_C: u32 = 0x4001_000A;
/// 引数が ANSI の文字列の例外 (DBG_PRINTEXCEPTION_C)。
const DBG_PRINTEXCEPTION_C: u32 = 0x4001_0006;
/// 捕まえる枠のバイト数 (CONTEXT とヒープのブロックの番地)。
const CATCH_BYTES: u32 = CONTEXT_BYTES + 4;

/// ゲストのメモリの、終わりの 0 を含む文字列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::kernel32) struct Text {
    /// 先頭の番地。
    pub(in crate::win::kernel32) at: u32,
    /// 終わりの 0 を含む単位の数。
    pub(in crate::win::kernel32) count: u32,
}

/// 起こす例外の文字列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Printed {
    /// UTF-16 の文字列。無ければ ANSI の文字列の例外だけを起こす。
    pub(in crate::win::kernel32) wide: Option<Text>,
    /// ANSI の文字列。
    pub(in crate::win::kernel32) ansi: Text,
    /// 文字列を置いた、プロセスのヒープのブロック。配送が終われば解放する。`wide` があれば `ansi` の番地。
    pub(in crate::win::kernel32) held: Option<u32>,
    /// 例外のアドレス。
    pub(in crate::win::kernel32) address: u32,
}

/// 文字列の例外 `code` の記録。
///
/// # 契約
/// - 後: 旗が 0 で、`texts` のそれぞれの単位の数と番地を順に引数に持つ記録 @kani(seh_print_records)
///
/// 篩型で絞らない: 番地と数はどの値でも (写すだけ)
#[flux_rs::spec(fn(u32, u32, Text, Option<Text>) -> ExceptionRecord)]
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

impl Windows {
    /// 一つ目の例外を配る。`context` は呼び出し元へ戻る所、`sp` は関数の中の ESP。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 捕まえる枠を `sp` の下に置き、UTF-16 の文字列があれば DBG_PRINTEXCEPTION_WIDE_C、無ければ DBG_PRINTEXCEPTION_C を配る @test(sake::guests dbgstrv::the_default_host_matches_windows) @test(sake::guests dbgstrb::the_default_host_matches_windows)。置けなければ (スタックが尽きた) プロセスを例外の番号で終える
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックへ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Printed, &[u8; 716]) -> Result<(), End>)]
    pub(super) fn print(&mut self, env: &mut Env<'_>, thread: ThreadId, sp: u32, printed: Printed, context: &[u8; 716]) -> Result<(), End> {
        let catch = sp.wrapping_sub(CATCH_BYTES) & !3;
        let (record, kind) = match printed.wide {
            Some(wide) => (text_record(DBG_PRINTEXCEPTION_WIDE_C, printed.address, wide, Some(printed.ansi)), Kind::WideText),
            None => (text_record(DBG_PRINTEXCEPTION_C, printed.address, printed.ansi, None), Kind::AnsiText),
        };
        let held = printed.held.unwrap_or(0).to_le_bytes();
        let pieces: [(u32, &[u8]); 2] = [(catch, context.as_slice()), (catch.wrapping_add(CONTEXT_BYTES), &held)];
        if abi::write_pieces(self.core.process, env, &pieces).or_fault()?.is_err() {
            return self.terminate(env, record);
        }
        self.dispatch_as(env, thread, (kind, catch), record, context)
    }

    /// 捕まえる枠 `catch` のヒープのブロックの番地。
    ///
    /// # 契約
    /// - 拒む: 枠を読めなければ `End`
    /// - 後: [`Windows::print`] が置いた番地
    /// - 変える: env
    /// - 失敗: 変えうる env — 読むために借りる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, u32) -> Result<u32, End>)]
    fn caught_block(&self, env: &mut Env<'_>, catch: u32) -> Result<u32, End> {
        abi::read_value::<u32>(self.core.process, env, Va::new(catch.wrapping_add(CONTEXT_BYTES))).or_fault()?.map_err(|_| state("文字列の例外の枠を読めない"))
    }

    /// 文字列の例外を、どのベクタ化されたハンドラも処理しなかった: 関数の枠が捕まえ、二つ目の例外を配るか、呼び出し元へ戻る。
    ///
    /// # 契約
    /// - 拒む: 枠か ANSI の文字列を読めない、スレッドの状態が無い、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 一つ目なら同じ ANSI の文字列の DBG_PRINTEXCEPTION_C を配り、二つ目なら ヒープのブロックを解放して、ハンドラが CONTEXT を書き換えていても、呼び出し元へ戻る所から続ける @test(sake::guests dbgstrv::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックへ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Block, u32) -> Result<(), End>)]
    pub(super) fn text_caught(&mut self, env: &mut Env<'_>, thread: ThreadId, block: Block, address: u32) -> Result<(), End> {
        let catch = block.origin;
        if block.kind != Kind::WideText {
            self.text_finished(env, block)?;
            return self.continue_from(env, thread, catch);
        }
        let at = self.caught_block(env, catch)?;
        let length = abi::batch(self.core.process, env, |mem| length_of(mem, Encoding::Ansi, at))?.map_err(|_| state("ANSI の文字列を読めない"))?;
        let context = abi::read_value::<[u8; 716]>(self.core.process, env, Va::new(catch)).or_fault()?.map_err(|_| state("文字列の例外の枠を読めない"))?;
        let record = text_record(DBG_PRINTEXCEPTION_C, address, Text { at, count: length.wrapping_add(1) }, None);
        self.dispatch_as(env, thread, (Kind::AnsiText, catch), record, &context)
    }

    /// 配送 `block` が終わって関数から戻る前に、文字列の例外ならヒープのブロックを解放する。
    ///
    /// # 契約
    /// - 拒む: 枠を読めなければ `End`
    /// - 後: 文字列の例外の、枠のブロックはプロセスのヒープに無い (枠が 0 なら何も解放しない)。他の配送では何もしない @test(sake::guests dbgstrv::the_default_host_matches_windows)
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env — 読むために借りる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Block) -> Result<(), End>)]
    pub(super) fn text_finished(&mut self, env: &mut Env<'_>, block: Block) -> Result<(), End> {
        match block.kind {
            Kind::WideText | Kind::AnsiText => {
                let at = self.caught_block(env, block.origin)?;
                self.kernel32.heaps.release_block(at);
                Ok(())
            }
            Kind::Exception | Kind::Unwind | Kind::Final | Kind::Called | Kind::Fatal => Ok(()),
        }
    }
}
