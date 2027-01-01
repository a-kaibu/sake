//! 巻き戻し (RtlUnwind) の進め方: 行き先の登録より内側のハンドラを、巻き戻しの印を立てた記録で順に呼んで連なりから外し、
//! 行き先に着いたら続ける。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use super::answers::{Disposition, Nested, after_unwind};
use super::block::Kind;
use super::bottom::final_arrived;
use super::dispatch::{Delivery, continue_from};
use super::guard::guard_arrived;
use super::record::{STATUS_BAD_STACK, STATUS_INVALID_UNWIND_TARGET};
use super::thread::{Delivering, NO_HANDLER, Outcome, Registration, Stack, set_exception_list};

/// 登録 `done` を連なりから外し (先頭をその次にし)、その次を返す。
fn unlink(state: &mut dyn Delivering, stack: Stack, done: u32) -> Result<u32, Halt> {
    let next = stack.registration(state, done)?.map(|found| found.next).absent(Absent::NotFound, NO_HANDLER);
    set_exception_list(state, next)?;
    Ok(next)
}

impl Delivery {
    /// 登録 `start` から巻き戻す: 行き先に着けば CONTEXT で続け、他の登録はハンドラを呼んで連なりから外す。
    ///
    /// # 契約
    /// - 後: 行き先 (行き先が無い巻き戻しは連なりの終わり) に着けば CONTEXT で続ける (底の巻き戻しは元の例外の番号で終える)。行き先がある巻き戻しで連なりが終われば記録の番号でプロセスを終える。行き先より外の登録なら STATUS_INVALID_UNWIND_TARGET、スタックの外の登録なら STATUS_BAD_STACK を上げる。入れ子の登録と底の登録はその場で答えて外し、他はハンドラを呼ぶ @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sehunhandled::the_default_host_matches_windows) @test(an_unwind_visits_the_chain_up_to_its_target)
    pub(super) fn unwind_from(mut self, state: &mut dyn Delivering, start: u32) -> Result<Outcome, Halt> {
        let stack = Stack::of(state)?;
        let gates = state.gates();
        let target = self.block.target;
        let mut reg = start;
        loop {
            if reg == target || (reg == NO_HANDLER && target == NO_HANDLER) {
                return match self.block.kind {
                    Kind::Final => final_arrived(state, self.block),
                    Kind::Guard => guard_arrived(state, self.block),
                    Kind::Unwind | Kind::Exception | Kind::Called | Kind::WideText | Kind::AnsiText | Kind::Fatal => continue_from(state, self.block.context),
                };
            }
            if reg == NO_HANDLER {
                return Ok(self.ended());
            }
            if target != 0 && target < reg {
                return self.raise_nested(state, STATUS_INVALID_UNWIND_TARGET);
            }
            let Some(Registration { handler, establisher, .. }) = stack.registration(state, reg)? else {
                return self.raise_nested(state, STATUS_BAD_STACK);
            };
            self.block.current = reg;
            if handler == gates.bottom {
                // 底のハンドラ (__except の関数) は巻き戻しに探し続けると答える。
                reg = unlink(state, stack, reg)?;
                continue;
            }
            if state.guards(handler) {
                // 呼び返しを抜けて外まで巻き戻す: 呼び出しを捨てて、登録を外す。
                state.abandon(reg)?;
                reg = unlink(state, stack, reg)?;
                continue;
            }
            let Some(nested) = gates.nested(handler) else {
                self.save(state)?;
                return self.call_handler(state, handler, Nested::Unwind);
            };
            let (disposition, written) = nested.answer(self.record.flags, establisher);
            self.block.dispatcher = written.absent(Absent::Omitted, self.block.dispatcher);
            reg = match after_unwind(disposition, reg, self.block.dispatcher) {
                Ok(done) => unlink(state, stack, done)?,
                Err(code) => return self.raise_nested(state, code),
            };
        }
    }

    /// 巻き戻しのハンドラが答えた: 外す登録を決めて外し、次の登録から巻き戻し続ける。
    ///
    /// # 契約
    /// - 後: 探し続けるなら呼んだ登録、衝突なら配送の文脈の登録を外して次から巻き戻す。他の答えは STATUS_INVALID_DISPOSITION を上げる @test(sake::guests seh::the_default_host_matches_windows) @test(an_unwind_visits_the_chain_up_to_its_target)
    pub(super) fn unwind_returned(self, state: &mut dyn Delivering, disposition: Disposition) -> Result<Outcome, Halt> {
        match after_unwind(disposition, self.block.current, self.block.dispatcher) {
            Ok(done) => {
                let stack = Stack::of(state)?;
                let next = unlink(state, stack, done)?;
                self.unwind_from(state, next)
            }
            Err(code) => self.raise_nested(state, code),
        }
    }
}
