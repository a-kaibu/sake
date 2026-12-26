//! 呼び返しを呼ぶ関数が自分で例外を受け止める登録 (Windows の列挙の関数の中の __except)。
//!
//! 呼び返しを呼ぶ前に、スレッドのスタックの呼び出しの枠より上へ登録を一つ積む。呼び返しの中の例外が、呼び返しの
//! 登録をどれも通り抜けてこの登録に着くと、ここまで巻き戻して (内側のハンドラは EXCEPTION_UNWINDING で呼ばれる)、
//! 関数は FALSE と、例外の番号を RtlNtStatusToDosError で写したエラーで戻る (guest/enumres.golden の bad-proc・raising-proc)。

use crate::win::abi::{self, Guest};
use crate::win::api::{At, FALSE, unsupported};
use crate::win::ctx::Ctx;
use crate::win::error::status;
use crate::win::kernel32::cases::Kernel32Case;
use crate::win::kernel32::Kernel32;

use super::*;

/// 呼び出しを始めるときの ESP `esp` の下に積む登録 (次の登録、ハンドラの二つの語) の番地。
///
/// # 契約
/// - 後: `esp` より下の 4 バイトの境で、二つの語が `esp` を超えない @test(a_guard_sits_below_the_stack_pointer)
#[flux_rs::spec(fn(u32) -> u32)]
pub(in crate::win) const fn guard_at(esp: u32) -> u32 {
    (esp & !3).wrapping_sub(8)
}

impl Windows {
    /// 登録 `reg` を連なりから外す (呼び返しが普通に戻った)。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、またはスレッド環境を読み書きできなければ `End`
    /// - 後: 連なりの先頭を `reg` の次の登録にする。登録を読めなければ連なりの終わりにする @test(sake::guests enumres::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — スレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId, u32) -> Result<(), End>)]
    pub(in crate::win) fn guard_leave(&self, env: &mut Env<'_>, thread: ThreadId, reg: u32) -> Result<(), End> {
        let next = match abi::read_value::<u32>(self.core.process, env, Va::new(reg)).or_fault()? {
            Ok(next) => next,
            Err(MemFault { .. }) => NO_HANDLER,
        };
        self.set_exception_list(env, thread, next)
    }

    /// 例外の配送が呼び返しの登録 `block.current` に着いた: そこまで巻き戻す。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読み書きできない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 元の記録に EXCEPTION_UNWINDING を立てて、連なりの先頭からこの登録まで巻き戻す。置けなければ例外の番号で終える @test(sake::guests enumres::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, ExceptionRecord) -> Result<(), End>)]
    pub(super) fn guard_caught(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: ExceptionRecord) -> Result<(), End> {
        let local = at.wrapping_sub(RECORD_BYTES);
        let below = local.wrapping_sub(BLOCK_BYTES);
        let mut unwinding = record;
        unwinding.flags |= EXCEPTION_UNWINDING;
        let mut unwind = Block::new(Kind::Guard, local, block.context, block.current);
        unwind.origin = block.record;
        let pieces: [(u32, &[u8]); 2] = [(local, &unwinding.bytes()), (below, &unwind.bytes(below))];
        if abi::write_pieces(self.core.process, env, &pieces).or_fault()?.is_err() {
            return self.terminate(env, record);
        }
        let head = self.exception_list(env, thread)?;
        self.unwind_from(env, thread, below, unwind, unwinding, head)
    }

    /// 呼び返しの登録 `block.target` まで巻き戻した: 呼んだ関数を FALSE と例外の番号のエラーで戻す。
    ///
    /// # 契約
    /// - 前: `block` は [`Windows::guard_caught`] の巻き戻し @caller
    /// - 拒む: この登録を積んだ呼び出しが無い、またはスレッドを続けられなければ `End`
    /// - 後: この登録より内側の呼び出しを捨て、登録を外して、関数の呼び出し元へ FALSE と例外の番号のエラーで戻る @test(sake::guests enumres::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Block) -> Result<(), End>)]
    pub(super) fn guard_arrived(&mut self, env: &mut Env<'_>, thread: ThreadId, block: Block) -> Result<(), End> {
        let code = abi::read_value::<u32>(self.core.process, env, Va::new(block.record)).or_fault()?.map_err(|_| state("受け止めた例外の記録を読めない"))?;
        let error = status::dos_error(code).ok_or(unsupported("EnumResource", Kernel32Case::UnknownCallbackException))?;
        let frame = self.abandon_guarded(thread, block.target)?.ok_or(state("例外を受け止める呼び出しが無い"))?;
        self.guard_leave(env, thread, block.target)?;
        let at = At { thread, eip: frame.ret };
        let reply = Ctx::<Kernel32>::new(self, env, at).fail(error, FALSE)?;
        self.reply(env, thread, frame, reply)
    }

    /// ゲストが呼び返しの登録のハンドラを直接呼んだ (cdecl): ExceptionContinueSearch で戻る。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられなければ `End`
    /// - 後: 戻り先へ EAX = 1 (ExceptionContinueSearch) で戻る。戻り先を読めなければアクセス違反 @test(a_guard_sits_below_the_stack_pointer)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32) -> Result<(), End>)]
    pub(in crate::win) fn guard_called(&mut self, env: &mut Env<'_>, thread: ThreadId, gate: u32) -> Result<(), End> {
        let cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let esp = cpu.reg(Reg::Esp);
        let Ok(ret) = abi::read_value::<u32>(self.core.process, env, Va::new(esp)).or_fault()? else {
            return self.raise(env, thread, violation(gate, esp, Touch::Read));
        };
        self.resume(env, thread, Frame { ret, esp: esp.wrapping_add(4) }, 1)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::guard_at;

    proptest! {
        #[test]
        fn a_guard_sits_below_the_stack_pointer(esp in 16u32..) {
            let reg = guard_at(esp);
            prop_assert_eq!(reg % 4, 0);
            let end = reg.checked_add(8);
            let gap = end.and_then(|end| esp.checked_sub(end));
            prop_assert!(gap.is_some_and(|gap| gap < 4));
        }
    }
}
