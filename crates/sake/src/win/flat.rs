//! 32 ビットでないプログラム (16 ビットと x64) が、アプリから見えない 32 ビットのスタックで 32 ビットの関数を呼ぶ所。

use kome::ThreadId;
use sake_cpu::Reg;

use super::env::abi::{self, Guest};
use super::{Env, GateTarget, Windows, state};
use crate::end::End;
use crate::guest::{PageLen, Va};

/// 32 ビットの形の、最初のスレッド。
pub(super) struct First {
    /// kome のスレッド。
    pub(super) thread: ThreadId,
    /// Windows の番号。
    pub(super) id: u32,
    /// スタックの長さ。
    pub(super) stack: PageLen,
    /// 32 ビットのスタック。
    pub(super) esp: u32,
}

impl Windows {
    /// 32 ビットの初めの仕事 (DLL の知らせ) の後で入口 `back` へ来る、最初のスレッドを作る。
    ///
    /// # 契約
    /// - 前: `environment` は置いたプロセス環境 @caller
    /// - 拒む: 資源が尽きるか kome の失敗なら `End`
    /// - 後: 実行待ちのスレッド @test(sake::win16 a_task_starts_with_its_registers) @test(sake::guests x64call::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックを取った後で止まる (後片付けは実行統括がプロセスごと行う)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, GateTarget, Va) -> Result<First, End>)]
    pub(super) fn first_flat(&mut self, env: &mut Env<'_>, back: GateTarget, environment: Va) -> Result<First, End> {
        let entry = self.gate_address(back).ok_or(state("プログラムの形へ戻る入口"))?;
        let (id, stack) = self.first_thread(env, Va::new(entry), environment)?;
        let thread = self.core.records.thread(id).ok_or(state("作ったばかりのスレッド"))?;
        Ok(First { thread, id, stack, esp: self.flat_stack(thread)? })
    }

    /// スレッドの 32 ビットのスタックポインタ。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無ければ `End`
    /// - 後: ESP @test(sake::win16 a_task_starts_with_its_registers)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, ThreadId) -> Result<u32, End>)]
    pub(super) fn flat_stack(&self, thread: ThreadId) -> Result<u32, End> {
        Ok(self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu.reg(Reg::Esp))
    }

    /// 32 ビットのスタックの `top` の下の 8 の倍数の番地へ `bytes` を写す。
    ///
    /// # 契約
    /// - 前: `top` はこのプロセスの 32 ビットのスタックの中 @caller
    /// - 拒む: スタックへ書けないか、kome の失敗なら `End`
    /// - 後: 写した番地 @test(sake::win64 every_listed_function_is_called)
    /// - 変える: env
    /// - 失敗: 変えうる env — 一部を書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, u32, &[u8]) -> Result<u32, End>)]
    pub(super) fn place_flat(&self, env: &mut Env<'_>, top: u32, bytes: &[u8]) -> Result<u32, End> {
        let len = u32::try_from(bytes.len()).map_err(|_| state("写しの長さ"))?;
        let at = top.wrapping_sub(len) & !7;
        abi::write_bytes(self.core.process, env, Va::new(at), bytes).or_fault()?.map_err(|_| state("32 ビットのスタックへ書けない"))?;
        Ok(at)
    }

    /// 戻り先と引数 `words` を `top` の下に積み、スレッドを `entry` から続ける。
    ///
    /// # 契約
    /// - 前: `top` はこのプロセスの 32 ビットのスタックの中 @caller
    /// - 拒む: スタックへ書けないか、スレッドを続けられなければ `End`
    /// - 後: `words` の初めの語 (戻り先) が ESP の指す所にある @test(sake::win64 every_listed_function_is_called) @test(sake::win16 a_task_starts_with_its_registers)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 積んだ後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, (u32, &[u32])) -> Result<(), End>)]
    pub(super) fn enter_flat(&mut self, env: &mut Env<'_>, thread: ThreadId, entry: u32, (top, words): (u32, &[u32])) -> Result<(), End> {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let top = top.wrapping_sub(u32::try_from(bytes.len()).map_err(|_| state("引数の数"))?);
        abi::write_bytes(self.core.process, env, Va::new(top), &bytes).or_fault()?.map_err(|_| state("32 ビットのスタックへ書けない"))?;
        let cpu = &mut self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        cpu.set_reg(Reg::Esp, top);
        cpu.eip = entry;
        env.kernel.continue_thread(thread)?;
        Ok(())
    }
}
