//! 命令を実行する側: CPU の状態と、止まった理由の、Linux から見た意味。
//!
//! システムコールの番号と引数をどのレジスタで受けるか、CPU の例外がどのシグナルになるかは CPU ごとに違う。[`crate::run`] は
//! [`Machine`] だけを見る。

use sake_linux_core::userns::Ids;
use sake_linux_core::cpuinfo::Processor;
use kome::ThreadId;
use sake_core::host::Clock;
use sake_guestmem::region::Region;

use crate::abi::Abi;
use crate::calls::Request;
use crate::end::{End, Signal};
use crate::mman::{Failure, ProcessMemory};
use crate::signals::{AltStack, Caught, Cause};

mod arch_common;
mod arm64;
mod debuggee;
mod i386;
mod watching;
pub(crate) mod x64;

pub use self::arm64::Arm64;
pub use self::debuggee::{Debuggee, Interrupted, UserField};
pub(crate) use self::debuggee::{asm_generic_information, each_changed, information, placed};
pub use self::i386::I386;
pub use self::x64::X64;

/// `si_code`: 一命令ごとの実行の停止 (TRAP_TRACE)。
pub(crate) const TRAPPED_STEP: u32 = 2;
/// `si_code`: ハードウェアのブレークポイントか監視点の停止 (TRAP_HWBKPT)。
pub(crate) const TRAPPED_HARDWARE: u32 = 4;

/// 実行が止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// 実行量を使い切った。
    Budget,
    /// 命令の代わりを済ませた。続けてよい。
    Resume,
    /// カーネルを呼んだ。
    Call(Request),
    /// 触れられない番地に触れた。
    Fault {
        /// 番地。
        at: u64,
        /// 触れ方。
        access: kome::Access,
    },
    /// 命令が失敗した。
    Failed(Signal),
}

/// ゲストの関数へ移れたか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivered {
    /// 枠を置いて、次に実行するのは関数。
    Entered,
    /// 枠を置けない (Linux は SIGSEGV を送る)。
    Overflowed,
    /// この CPU では、この関数へ移れない。
    Refused,
}

/// 関数から戻るシステムコールの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Return {
    /// sigreturn。
    Plain,
    /// rt_sigreturn。
    Detailed,
}

/// 枠から戻した、CPU の外の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Restored {
    /// 止めるシグナル。
    pub blocked: u64,
    /// 別のスタック (rt_sigreturn だけが戻す)。
    pub stack: Option<AltStack>,
    /// 戻した後のスタックポインタ。
    pub pointer: u64,
}

/// 枠から戻れたか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resumed {
    /// 戻した。
    Whole(Restored),
    /// 枠を読めないか、戻せない値がある (Linux は SIGSEGV を送る)。
    Broken,
}

/// x86 のページの失敗の誤りの符号。利用者のアクセス (4) に、書き込み (2) と命令の取り出し (0x10)、在るページ (1) を足す。
fn page_error(present: bool, access: kome::Access) -> u8 {
    let write = if access == kome::Access::Write { 2 } else { 0 };
    let fetch = if access == kome::Access::Execute { 0x10 } else { 0 };
    4 | write | fetch | u8::from(present)
}

/// 実行ファイルの始まり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beginning {
    /// 入口の番地。
    pub entry: u64,
    /// スタックポインタ。
    pub pointer: u64,
}

/// 一つのスレッドの CPU と、その命令を実行するもの。
pub trait Machine {
    /// 実行ファイルの種類。
    const ABI: Abi;
    /// restart_syscall の番号。
    const RESTART_CALL: u32;
    /// ゲストの内容を置く所。
    type Region: Region;
    /// 一つのスレッドの CPU の状態。写せば、同じ所から同じように進むもう一つのスレッドになる。
    type Cpu: Clone + core::fmt::Debug;

    /// 内容を置く所を作り、実行を始める。
    fn begin(&mut self) -> Self::Region;

    /// CPU の機能の語 (AT_HWCAP)。
    ///
    /// # 契約
    /// - 後: 実行できる命令の組だけのビット @test(the_first_stack_is_the_one_linux_makes)
    fn features(&self) -> u64;

    /// `/proc/cpuinfo` に出す CPU。
    ///
    /// # 契約
    /// - 後: [`Machine::features`] と同じ機能を持つ CPU @test(processes_behave_like_linux)
    fn processor(&self) -> Processor;

    /// 実行ファイルを始める CPU の状態。
    ///
    /// # 契約
    /// - 拒む: CPU の番地の幅に収まらなければ内部の状態の誤り
    /// - 後: 入口から始まり、他のレジスタは 0 @test(the_first_stack_is_the_one_linux_makes) @test(running_programs_match_linux)
    #[flux_rs::spec(fn(Beginning) -> Result<Self::Cpu, End>)]
    fn start(first: Beginning) -> Result<Self::Cpu, End>;

    /// スタックポインタを `pointer` にする (clone の子)。
    ///
    /// # 契約
    /// - 拒む: CPU の番地の幅に収まらなければ内部の状態の誤り
    /// - 後: スタックポインタは `pointer` で、他は変わらない @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self::Cpu, u64) -> Result<(), End>)]
    fn set_pointer(cpu: &mut Self::Cpu, pointer: u64) -> Result<(), End>;

    /// `clone` の子のスレッドの局所の場所を `value` (`tls` の引数) にする。
    ///
    /// # 契約
    /// - 拒む: Linux が断れば errno、扱わない使い方なら `Unsupported`、kome の失敗なら `End`
    /// - 後: i386 は `value` の番地の user_desc の記述子、Arm64 は TPIDR_EL0 が `value` @test(threads_behave_like_linux)
    /// - 失敗: 変えうる memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self::Cpu, &mut ProcessMemory<Self::Region>, u64) -> Result<(), Failure>)]
    fn set_thread_local(cpu: &mut Self::Cpu, memory: &mut ProcessMemory<'_, Self::Region>, value: u64) -> Result<(), Failure>;

    /// `ptrace` で扱う状態。追う呼び出し (`ptrace`) の番号を持たない CPU は `None`。
    fn debuggee(cpu: &mut Self::Cpu) -> Option<&mut dyn Debuggee>;

    /// 次に実行する命令の番地。
    fn pc(cpu: &Self::Cpu) -> u64;

    /// スレッド `thread` で `left` 個までの命令を実行し、止まった理由と実行した数を返す。
    ///
    /// # 契約
    /// - 拒む: 実行器かメモリの経路の障害、kome の失敗、扱わない命令なら `End`
    /// - 後: 止まった理由と、実行した命令の数 @test(the_step_limit_stops_an_endless_program)
    /// - 失敗: 変えうる cpu, host, memory, self — 実行した後で止まる
    #[flux_rs::spec(fn<H>(&mut Self, &mut Self::Cpu, &mut ProcessMemory<Self::Region>, ThreadId, &mut H, u64) -> Result<(Stop, u64), End>)]
    fn turn<H: Clock>(&mut self, cpu: &mut Self::Cpu, memory: &mut ProcessMemory<'_, Self::Region>, thread: ThreadId, host: &mut H, left: u64) -> Result<(Stop, u64), End>;

    /// この CPU だけにあるシステムコールなら行う。
    ///
    /// # 契約
    /// - 拒む: Linux が断れば errno、扱わない使い方なら `Unsupported`、kome の失敗なら `End`
    /// - 後: この CPU だけのものなら成功の答え、他は `None` @test(thread_areas_match_linux)
    /// - 失敗: 変えうる cpu, memory — 前の部分を書いた後で断る
    #[flux_rs::spec(fn(&mut Self::Cpu, &mut ProcessMemory<Self::Region>, &Request) -> Result<Option<u64>, Failure>)]
    fn own_call(cpu: &mut Self::Cpu, memory: &mut ProcessMemory<'_, Self::Region>, request: &Request) -> Result<Option<u64>, Failure>;

    /// 内容を置けなかった番地 `at` への `access` を、例外として覚える。
    ///
    /// # 契約
    /// - 後: 次に配る SIGSEGV の枠は、この番地と触れ方を書く @test(handlers_run_like_linux)
    fn faulted(_: &mut Self::Cpu, _: &mut ProcessMemory<'_, Self::Region>, _: u64, _: kome::Access) -> Result<(), End> {
        // (枠に例外を書かない CPU は、覚えるものが無い)
        Ok(())
    }

    /// 枠を置いて、`caught` の関数から続ける。`cause` はシグナルの原因で、`None` は直前の命令の例外。
    ///
    /// # 契約
    /// - 拒む: kome の失敗と資源の上限なら `End`
    /// - 後: 置けたなら、CPU は Linux が関数へ入るときの状態 @test(handlers_run_like_linux)
    /// - 失敗: 変えうる cpu, memory — 枠の一部を書いた後で置けない
    fn deliver(_: &mut Self::Cpu, _: &mut ProcessMemory<'_, Self::Region>, _: &Caught, _: Option<Cause>, _: Ids) -> Result<Delivered, End> {
        Ok(Delivered::Refused)
    }

    /// システムコールの番号 `number` が関数から戻るものなら、その形。
    fn returning(number: u32) -> Option<Return>;

    /// 枠から、関数へ入る前の状態に戻す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗と資源の上限、扱わないセグメントなら `End`
    /// - 後: CPU の状態は枠のもの @test(handlers_run_like_linux)
    /// - 失敗: 変えうる cpu, memory — 一部を戻した後で断る
    fn resumed(cpu: &mut Self::Cpu, memory: &mut ProcessMemory<'_, Self::Region>, form: Return) -> Result<Resumed, End>;

    /// 中断した呼び出しを、戻ったらもう一度行うようにする。
    ///
    /// # 契約
    /// - 後: 次に実行するのは、同じ番号と引数のシステムコールの命令 @test(handlers_run_like_linux)
    fn restart(cpu: &mut Self::Cpu);

    /// システムコールの答えを戻す。
    ///
    /// # 契約
    /// - 後: 答えのレジスタは `value`、他はシステムコールの前のまま @test(sort_orders_like_linux)
    #[flux_rs::spec(fn(&mut Self::Cpu, u64))]
    fn answer(cpu: &mut Self::Cpu, value: u64);

    /// カーネルから命令へ戻る。
    ///
    /// # 契約
    /// - 後: 戻る命令が変える状態だけが変わる @test(empty_selectors_come_back_from_a_system_call_as_zero)
    fn returned(cpu: &mut Self::Cpu);
}
