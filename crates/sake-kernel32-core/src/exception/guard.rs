//! 呼び返しを呼ぶ関数が自分で例外を受け止める登録 (Windows の列挙の関数の中の __except)。
//!
//! 呼び返しを呼ぶ前に、スレッドのスタックの呼び出しの枠より上へ登録を一つ積む。呼び返しの中の例外が、呼び返しの
//! 登録をどれも通り抜けてこの登録に着くと、ここまで巻き戻して (内側のハンドラは EXCEPTION_UNWINDING で呼ばれる)、
//! 関数は FALSE と、例外の番号を RtlNtStatusToDosError で写したエラーで戻る (guest/enumres.golden の bad-proc・raising-proc)。

use sake_cpu::Reg;
use sake_mem::guest::Va;
use sake_winapi::error::status;
use sake_winapi::exception::{Touch, Violation, violation};
use sake_winapi::guest::OrFault as _;
use sake_winapi::step::Halt;

use super::block::{Block, Kind};
use super::dispatch::Delivery;
use super::record::EXCEPTION_UNWINDING;
use super::thread::{Back, Delivering, NO_HANDLER, Outcome, broken, exception_list, guest, resume, set_exception_list, surely};
use crate::cases::Kernel32Case;
use crate::counts::RoundDown;
use crate::memory::regions::At;

/// 呼び出しを始めるときの ESP `esp` の下に積む登録 (次の登録、ハンドラの二つの語) の番地。
///
/// # 契約
/// - 後: `esp` より下の 4 バイトの境で、二つの語が `esp` を超えない @test(a_guard_sits_below_the_stack_pointer)
#[must_use]
pub const fn guard_at(esp: u32) -> u32 {
    At { base: RoundDown { value: esp, align: 4 }.apply(), offset: 8 }.back()
}

/// 登録 `reg` を連なりから外す (呼び返しが普通に戻った)。
///
/// # 契約
/// - 後: 連なりの先頭を `reg` の次の登録にする。登録を読めなければ連なりの終わりにする @test(sake::guests enumres::the_default_host_matches_windows) @test(a_guard_is_unlinked)
///
/// # Errors
///
/// スレッドの状態が無いか、スレッド環境へ書けない内部の障害。
pub fn leave(state: &mut dyn Delivering, reg: u32) -> Result<(), Halt> {
    let next = match guest(state).words(Va::new(reg)).or_fault()? {
        Ok([next]) => next,
        Err(_) => NO_HANDLER,
    };
    set_exception_list(state, next)
}

/// ゲストが呼び返しの登録のハンドラを直接呼んだ (cdecl): ExceptionContinueSearch で戻る。
///
/// # 契約
/// - 後: 戻り先へ EAX = 1 (ExceptionContinueSearch) で戻る。戻り先を読めなければアクセス違反 @test(a_called_guard_keeps_searching)
///
/// # Errors
///
/// スレッドの状態が無い内部の障害。
pub fn guard_called(state: &mut dyn Delivering, gate: u32) -> Result<Outcome, Halt> {
    let esp = state.cpu()?.reg(Reg::Esp);
    let Ok([ret]) = guest(state).words(Va::new(esp)).or_fault()? else {
        return Ok(Outcome::Raise(violation(gate, Violation { addr: esp, access: Touch::Read })));
    };
    resume(state, Back { ret, esp: esp.wrapping_add(4) }, 1)
}

/// 呼び返しの登録 [`Block::target`] まで巻き戻した: 呼んだ関数を FALSE と例外の番号のエラーで戻す。
///
/// # 契約
/// - 前: `unwound` は [`Delivery::guard_caught`] の巻き戻し @caller
/// - 拒む: 測っていない番号の例外なら `Refused`
/// - 後: この登録より内側の呼び出しを捨て、登録を外して、関数の呼び出し元へ FALSE と例外の番号のエラーで戻る @test(sake::guests enumres::the_default_host_matches_windows)
pub(super) fn guard_arrived(state: &mut dyn Delivering, unwound: Block) -> Result<Outcome, Halt> {
    let [code] = surely(guest(state).words(Va::new(unwound.record)), "受け止めた例外の記録を読めない")?;
    let error = status::dos_error(code).ok_or(Halt::Refused(Kernel32Case::UnknownCallbackException.into()))?;
    let back = state.abandon(unwound.target)?.ok_or(broken("例外を受け止める呼び出しが無い"))?;
    leave(state, unwound.target)?;
    Ok(Outcome::Fail { back, error })
}

impl Delivery {
    /// 例外の配送が呼び返しの登録 [`Block::current`] に着いた: そこまで巻き戻す。
    ///
    /// # 契約
    /// - 後: 元の記録に EXCEPTION_UNWINDING を立てて、連なりの先頭からこの登録まで巻き戻す。置けなければ例外の番号で終える @test(sake::guests enumres::the_default_host_matches_windows)
    pub(super) fn guard_caught(&self, state: &mut dyn Delivering) -> Result<Outcome, Halt> {
        let mut record = self.record;
        record.flags |= EXCEPTION_UNWINDING;
        let Ok(unwinding) = self.unwinding_below(state, Kind::Guard, record)? else { return Ok(self.ended()) };
        let head = exception_list(state)?;
        unwinding.unwind_from(state, head)
    }
}
