//! ベクタ化されたハンドラ (AddVectoredExceptionHandler・AddVectoredContinueHandler) の呼び方。
//!
//! ベクタ化されたハンドラ (Windows の RtlpCallVectoredHandlers): 例外の配送は、FS:[0] の連なりより先に例外の
//! ハンドラ (AddVectoredExceptionHandler) を `handler(EXCEPTION_POINTERS)` (stdcall) で並んだ順に呼び、どれかが
//! EXCEPTION_CONTINUE_EXECUTION を答えれば連なりを飛ばして続ける。続けると決まれば (ベクタ化されたハンドラ、
//! 連なりのハンドラ、未処理の例外の関数のどれでも)、続ける時のハンドラ (AddVectoredContinueHandler) を
//! 同じ形で呼んでから CONTEXT で続ける。呼ぶ間、連なりには何も積まない。
//!
//! 順と答えの扱いは Windows 実機で測った (guest/vectored.golden)。

use sake_winapi::step::Halt;

use super::block::{BLOCK_POINTERS, Kind, Stage};
use super::dispatch::{Delivery, continue_from};
use super::print::{text_caught, text_finished};
use super::thread::{Delivering, NO_HANDLER, Outcome};
use super::vectored::{List, continues};

impl Delivery {
    /// `after` より後のベクタ化された例外のハンドラを呼ぶ。残りが無ければ連なりへ進む (続けられない失敗の知らせはプロセスを終える)。
    ///
    /// # 契約
    /// - 後: 次のハンドラがあれば EXCEPTION_POINTERS を渡して移り、無ければ連なりの先頭から探す。続けられない失敗の知らせなら、連なりへ進まずにプロセスを例外の番号で終える @test(sake::guests vectored::the_default_host_matches_windows) @test(sake::guests oncefatal::the_default_host_matches_windows) @test(a_delivery_calls_what_the_chain_holds)
    pub(super) fn vectored_after(mut self, state: &mut dyn Delivering, after: Option<u32>) -> Result<Outcome, Halt> {
        if let Some(entry) = state.following(List::Exceptions, after) {
            // x64 のプログラムのハンドラには、32 ビットの関数の中の例外の 32 ビットの形を渡せない。
            return if state.wide() { Ok(self.ended()) } else { self.call_vectored(state, Stage::Vectored, entry) };
        }
        match self.block.kind {
            Kind::Fatal => Ok(self.ended()),
            Kind::WideText | Kind::AnsiText => text_caught(state, self.block, self.record.address),
            Kind::Exception | Kind::Unwind | Kind::Final | Kind::Called | Kind::Guard => {
                self.block.stage = Stage::Handler;
                self.block.current = NO_HANDLER;
                self.search_chain(state)
            }
        }
    }

    /// ベクタ化された例外のハンドラが `answer` を答えた。
    ///
    /// # 契約
    /// - 後: EXCEPTION_CONTINUE_EXECUTION なら (続けられない例外でも) 続ける時のハンドラへ進み、他は次のハンドラへ進む @test(sake::guests vectored::the_default_host_matches_windows)
    pub(super) fn vectored_returned(self, state: &mut dyn Delivering, answer: u32) -> Result<Outcome, Halt> {
        if continues(answer) { self.continue_through(state) } else { self.vectored_after(state, Some(self.block.current)) }
    }

    /// 続けると決まった: 続ける時のハンドラを先頭から呼び、終われば CONTEXT で続ける。
    pub(super) fn continue_through(self, state: &mut dyn Delivering) -> Result<Outcome, Halt> {
        self.continuing_after(state, None)
    }

    /// 続ける時のハンドラが `answer` を答えた。
    ///
    /// # 契約
    /// - 後: EXCEPTION_CONTINUE_EXECUTION なら残りを呼ばずに CONTEXT で続け、他は次の続ける時のハンドラへ進む @test(sake::guests vectored::the_default_host_matches_windows)
    pub(super) fn continuing_returned(self, state: &mut dyn Delivering, answer: u32) -> Result<Outcome, Halt> {
        if continues(answer) { self.continued(state) } else { self.continuing_after(state, Some(self.block.current)) }
    }

    /// `after` より後の続ける時のハンドラを呼ぶ。残りが無ければ CONTEXT で続ける。
    fn continuing_after(self, state: &mut dyn Delivering, after: Option<u32>) -> Result<Outcome, Halt> {
        match state.following(List::Continues, after) {
            Some(entry) => self.call_vectored(state, Stage::Continuing, entry),
            None => self.continued(state),
        }
    }

    /// 続ける時のハンドラを呼び終えた: CONTEXT で続ける。
    fn continued(&self, state: &mut dyn Delivering) -> Result<Outcome, Halt> {
        text_finished(state, self.block)?;
        continue_from(state, self.block.context)
    }

    /// 登録 `(番号, ハンドラ)` を段 `stage` で呼ぶ。連なりには何も積まない。
    fn call_vectored(mut self, state: &mut dyn Delivering, stage: Stage, (number, handler): (u32, u32)) -> Result<Outcome, Halt> {
        self.block.stage = stage;
        self.block.current = number;
        let args = [state.gates().returned, self.at.wrapping_add(BLOCK_POINTERS)];
        self.enter(state, handler, (&args, &[]))
    }
}
