//! 連なりの底の登録 (Windows の RtlUserThreadStart の __except と UnhandledExceptionFilter)。
//!
//! 配送が底に着くと未処理の例外の関数 (SetUnhandledExceptionFilter) を `(EXCEPTION_POINTERS)` で呼び
//! (stdcall)、負の答え (EXCEPTION_CONTINUE_EXECUTION) なら続け、他の答えか関数が無ければ底まで
//! 巻き戻して (RtlUnwind(底, NULL, NULL, 0)、内側のハンドラが STATUS_UNWIND と EXCEPTION_UNWINDING
//! で呼ばれる) プロセスを例外の番号で終える (guest/sehunhandled.golden、guest/sehsearch.golden)。

use sake_cpu::Reg;
use sake_mem::guest::Va;
use sake_winapi::exception::{Touch, Violation, violation};
use sake_winapi::guest::OrFault as _;
use sake_winapi::step::Halt;

use super::answers::{Nested, Verdict, verdict};
use super::block::{BLOCK_BYTES, BLOCK_POINTERS, Block, Kind, Stage};
use super::dispatch::Delivery;
use super::record::{EXCEPTION_NONCONTINUABLE, EXCEPTION_UNWIND, EXCEPTION_UNWINDING, ExceptionRecord, RECORD_BYTES, STATUS_NONCONTINUABLE_EXCEPTION, STATUS_UNWIND};
use super::thread::{Back, Delivering, Outcome, exception_list, guest, placed, resume, surely};

/// 番地 `at` の、配送が置いたか確かめた例外の記録。
pub(super) fn record_at(state: &mut dyn Delivering, at: u32) -> Result<ExceptionRecord, Halt> {
    let bytes = surely(guest(state).read::<80>(Va::new(at)), "配送の記録を読めない")?;
    Ok(ExceptionRecord::from_bytes(&bytes))
}

/// 底まで巻き戻した: 元の例外の番号でプロセスを終える。
///
/// # 契約
/// - 前: `unwound` は底の巻き戻し @caller
/// - 後: 元の記録の例外で終える @test(sake::guests sehunhandled::the_default_host_matches_windows) @test(a_delivery_calls_what_the_chain_holds)
pub(super) fn final_arrived(state: &mut dyn Delivering, unwound: Block) -> Result<Outcome, Halt> {
    Ok(Outcome::End(record_at(state, unwound.origin)?.exception()))
}

/// ゲストが底のハンドラを直接呼んだ (cdecl の `(記録, 登録, CONTEXT, 配送の文脈)`): 巻き戻しなら
/// ExceptionContinueSearch で戻り、例外なら配送が底に着いたのと同じく扱う。
///
/// # 契約
/// - 後: 引数を読めなければアクセス違反を上げる。巻き戻しの記録なら 1 を返して戻る。他は ESP の下に配送の状態を置き、底に着いた扱い (関数が続けると答えれば 0 を返して戻る) @test(sake::guests seh::the_default_host_matches_windows) @test(a_called_bottom_asks_the_filter)
///
/// # Errors
///
/// 例外の記録の全体を読めないか、スレッドの状態に触れない内部の障害。
pub fn bottom_called(state: &mut dyn Delivering, gate: u32) -> Result<Outcome, Halt> {
    let esp = state.cpu()?.reg(Reg::Esp);
    let raised = |addr, access| Ok(Outcome::Raise(violation(gate, Violation { addr, access })));
    let mut memory = guest(state);
    let Ok([ret, record, frame, context, _]) = memory.words(Va::new(esp)).or_fault()? else { return raised(esp, Touch::Read) };
    let Ok([flags]) = memory.words(Va::new(record).wrapping_add(4)).or_fault()? else { return raised(record, Touch::Read) };
    let after = esp.wrapping_add(4);
    if flags & EXCEPTION_UNWIND != 0 {
        return resume(state, Back { ret, esp: after }, 1);
    }
    let at = esp.wrapping_sub(BLOCK_BYTES);
    let mut block = Block::new(Kind::Called, record, context, ret);
    block.current = frame;
    block.origin = after;
    if !placed(state, &[(at, &block.bytes(at))])? {
        return raised(at, Touch::Write);
    }
    let record = record_at(state, record)?;
    Delivery { at, block, record }.bottom(state)
}

impl Delivery {
    /// 配送が底の登録 [`Block::current`] に着いた: 未処理の例外の関数があれば入れ子の登録を積んで呼び、
    /// 無ければ底まで巻き戻す。
    ///
    /// # 契約
    /// - 後: 関数があれば入れ子の登録を積み、戻り先と EXCEPTION_POINTERS を置いて関数へ移る。無ければ底まで巻き戻す @test(sake::guests sehunhandled::the_default_host_matches_windows) @test(a_delivery_calls_what_the_chain_holds)
    pub(super) fn bottom(mut self, state: &mut dyn Delivering) -> Result<Outcome, Halt> {
        let Some(filter) = state.filter() else { return self.final_unwind(state) };
        self.block.stage = Stage::Filter;
        self.push_nested(state, Nested::Exception)?;
        let args = [state.gates().returned, self.at.wrapping_add(BLOCK_POINTERS)];
        self.enter(state, filter, (&args, &[]))
    }

    /// 未処理の例外の関数が `value` を答えた。
    ///
    /// # 契約
    /// - 後: 続けるなら、配送からは CONTEXT で続け (続けられない例外は STATUS_NONCONTINUABLE_EXCEPTION を上げ)、ゲストが底のハンドラを呼んだのなら ExceptionContinueExecution で呼び出し元へ戻る。他は底まで巻き戻す @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sehunhandled::the_default_host_matches_windows)
    pub(super) fn filter_returned(self, state: &mut dyn Delivering, value: u32) -> Result<Outcome, Halt> {
        match (verdict(value), self.block.kind) {
            (Verdict::Continue, Kind::Called) => resume(state, Back { ret: self.block.target, esp: self.block.origin }, 0),
            (Verdict::Continue, Kind::Exception | Kind::Unwind | Kind::Final | Kind::WideText | Kind::AnsiText | Kind::Fatal | Kind::Guard) if self.record.flags & EXCEPTION_NONCONTINUABLE != 0 => {
                self.raise_nested(state, STATUS_NONCONTINUABLE_EXCEPTION)
            }
            (Verdict::Continue, Kind::Exception | Kind::Unwind | Kind::Final | Kind::WideText | Kind::AnsiText | Kind::Fatal | Kind::Guard) => self.continue_through(state),
            (Verdict::Final, _) => self.final_unwind(state),
        }
    }

    /// 底の登録 [`Block::current`] まで巻き戻す (STATUS_UNWIND の記録を作る)。着いたら元の例外の番号で終える。
    fn final_unwind(&self, state: &mut dyn Delivering) -> Result<Outcome, Halt> {
        let record = ExceptionRecord::plain(STATUS_UNWIND, EXCEPTION_UNWINDING, 0, state.gates().bottom);
        match self.unwinding_below(state, Kind::Final, record)? {
            Ok(unwinding) => {
                let head = exception_list(state)?;
                unwinding.unwind_from(state, head)
            }
            Err(unplaced) => final_arrived(state, unplaced),
        }
    }

    /// この配送の状態の下に、登録 [`Block::current`] までの巻き戻しの記録 `record` と状態を置く。置けなければ、置けなかった状態。
    pub(super) fn unwinding_below(&self, state: &mut dyn Delivering, kind: Kind, record: ExceptionRecord) -> Result<Result<Delivery, Block>, Halt> {
        let local = self.at.wrapping_sub(RECORD_BYTES);
        let at = local.wrapping_sub(BLOCK_BYTES);
        let mut block = Block::new(kind, local, self.block.context, self.block.current);
        block.origin = self.block.record;
        let written = placed(state, &[(local, &record.bytes()), (at, &block.bytes(at))])?;
        Ok(if written { Ok(Delivery { at, block, record }) } else { Err(block) })
    }
}
