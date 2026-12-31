//! ベクタ化されたハンドラ (AddVectoredExceptionHandler・AddVectoredContinueHandler) の並びと呼び方。
//!
//! ベクタ化されたハンドラ (Windows の RtlpCallVectoredHandlers): 例外の配送は、FS:[0] の連なりより先に例外の
//! ハンドラ (AddVectoredExceptionHandler) を `handler(EXCEPTION_POINTERS)` (stdcall) で並んだ順に呼び、どれかが
//! EXCEPTION_CONTINUE_EXECUTION を答えれば連なりを飛ばして続ける。続けると決まれば (ベクタ化されたハンドラ、
//! 連なりのハンドラ、未処理の例外の関数のどれでも)、続ける時のハンドラ (AddVectoredContinueHandler) を
//! 同じ形で呼んでから CONTEXT で続ける。呼ぶ間、連なりには何も積まない。
//!
//! 順と答えの扱いは Windows 実機で測った (guest/vectored.golden)。

use sake_kernel32_core::exception::vectored::continues;
use super::*;

pub use sake_kernel32_core::exception::vectored::{List, Place, Vectored};

impl Windows {
    /// `after` より後のベクタ化された例外のハンドラを呼ぶ。残りが無ければ連なりへ進む (続けられない失敗の知らせはプロセスを終える)。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 次のハンドラがあれば EXCEPTION_POINTERS を渡して移り、無ければ連なりの先頭から探す。続けられない失敗の知らせなら、連なりへ進まずにプロセスを例外の番号で終える @test(sake::guests vectored::the_default_host_matches_windows) @test(sake::guests oncefatal::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, ExceptionRecord, Option<u32>) -> Result<(), End>)]
    pub(super) fn vectored_after(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: ExceptionRecord, after: Option<u32>) -> Result<(), End> {
        if let Some(entry) = self.own.kernel32.vectored.following(List::Exceptions, after) {
            // x64 のプログラムのハンドラには、32 ビットの関数の中の例外の 32 ビットの形を渡せない。
            if self.is_wide() {
                return self.terminate(env, record);
            }
            return self.call_vectored(env, thread, at, block, Stage::Vectored, entry);
        }
        if block.kind == Kind::Fatal {
            return self.terminate(env, record);
        }
        if matches!(block.kind, Kind::WideText | Kind::AnsiText) {
            return self.text_caught(env, thread, block, record.address);
        }
        let mut block = block;
        block.stage = Stage::Handler;
        block.current = NO_HANDLER;
        self.search_chain(env, thread, at, block, record)
    }

    /// ベクタ化された例外のハンドラが `answer` を答えた。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: EXCEPTION_CONTINUE_EXECUTION なら (続けられない例外でも) 続ける時のハンドラへ進み、他は次のハンドラへ進む @test(sake::guests vectored::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, ExceptionRecord, u32) -> Result<(), End>)]
    pub(super) fn vectored_returned(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: ExceptionRecord, answer: u32) -> Result<(), End> {
        if continues(answer) {
            return self.continue_through(env, thread, at, block);
        }
        self.vectored_after(env, thread, at, block, record, Some(block.current))
    }

    /// 続けると決まった: 続ける時のハンドラを先頭から呼び、終われば CONTEXT で続ける。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 続ける時のハンドラがあれば先頭へ移り、無ければ CONTEXT で続ける @test(sake::guests vectored::the_default_host_matches_windows) @test(sake::guests seh::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block) -> Result<(), End>)]
    pub(super) fn continue_through(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block) -> Result<(), End> {
        self.continuing_after(env, thread, at, block, None)
    }

    /// 続ける時のハンドラが `answer` を答えた。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: EXCEPTION_CONTINUE_EXECUTION なら残りを呼ばずに CONTEXT で続け、他は次の続ける時のハンドラへ進む @test(sake::guests vectored::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, u32) -> Result<(), End>)]
    pub(super) fn continuing_returned(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, answer: u32) -> Result<(), End> {
        if continues(answer) {
            self.text_finished(env, block)?;
            return self.continue_from(env, thread, block.context);
        }
        self.continuing_after(env, thread, at, block, Some(block.current))
    }

    /// `after` より後の続ける時のハンドラを呼ぶ。残りが無ければ CONTEXT で続ける。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 次のハンドラがあれば EXCEPTION_POINTERS を渡して移り、無ければ CONTEXT で続ける @test(sake::guests vectored::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, Option<u32>) -> Result<(), End>)]
    fn continuing_after(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, after: Option<u32>) -> Result<(), End> {
        if let Some(entry) = self.own.kernel32.vectored.following(List::Continues, after) {
            return self.call_vectored(env, thread, at, block, Stage::Continuing, entry);
        }
        self.text_finished(env, block)?;
        self.continue_from(env, thread, block.context)
    }

    /// 登録 `(番号, ハンドラ)` を段 `stage` で呼ぶ。連なりには何も積まない。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 段と番号を配送の状態に覚え、戻り先と EXCEPTION_POINTERS を置いてハンドラへ移る。置けなければプロセスを例外の番号で終える @test(sake::guests vectored::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — スタックへ書いた後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, Stage, (u32, u32)) -> Result<(), End>)]
    fn call_vectored(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, stage: Stage, entry: (u32, u32)) -> Result<(), End> {
        let (number, handler) = entry;
        let mut block = block;
        block.stage = stage;
        block.current = number;
        let args = [Self::exception_return_gate(), at.wrapping_add(BLOCK_POINTERS)];
        self.enter_guest(env, thread, at, &block, handler, (&args, &[]))
    }
}
