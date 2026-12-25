//! 命令を実行する側: CPU の状態と、止まった理由の、Linux から見た意味。
//!
//! システムコールの番号と引数をどのレジスタで受けるか、CPU の例外がどのシグナルになるかは CPU ごとに違う。[`crate::run`] は
//! [`Machine`] だけを見る。

use kome::ThreadId;
use sake_core::host::Clock;
use sake_guestmem::region::Region;

use crate::abi::Abi;
use crate::calls::Request;
use crate::end::{End, Signal};
use crate::mman::{Failure, ProcessMemory};

mod arm64;
mod i386;

pub use self::arm64::Arm64;
pub use self::i386::I386;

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

/// 一つのスレッドの CPU と、その命令を実行するもの。
pub trait Machine {
    /// 実行ファイルの種類。
    const ABI: Abi;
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
    ///
    /// 篩型で絞らない: 旗の組だけを返す
    fn features(&self) -> u64;

    /// 実行ファイルを始める CPU の状態。`pointer` はスタックポインタ。
    ///
    /// # 契約
    /// - 拒む: CPU の番地の幅に収まらなければ内部の状態の誤り
    /// - 後: `entry` から始まり、他のレジスタは 0 @test(the_first_stack_is_the_one_linux_makes) @test(running_programs_match_linux)
    ///
    /// 篩型で絞らない: 番地はどの値でも (収まるかを確かめる)
    #[flux_rs::spec(fn(u64, u64) -> Result<Self::Cpu, End>)]
    fn start(entry: u64, pointer: u64) -> Result<Self::Cpu, End>;

    /// スタックポインタを `pointer` にする (clone の子)。
    ///
    /// # 契約
    /// - 拒む: CPU の番地の幅に収まらなければ内部の状態の誤り
    /// - 後: スタックポインタは `pointer` で、他は変わらない @test(processes_behave_like_linux)
    /// - 変える: cpu
    ///
    /// 篩型で絞らない: 番地はどの値でも (収まるかを確かめる)
    #[flux_rs::spec(fn(&mut Self::Cpu, u64) -> Result<(), End>)]
    fn set_pointer(cpu: &mut Self::Cpu, pointer: u64) -> Result<(), End>;

    /// 次に実行する命令の番地。
    fn pc(cpu: &Self::Cpu) -> u64;

    /// スレッド `thread` で `left` 個までの命令を実行し、止まった理由と実行した数を返す。
    ///
    /// # 契約
    /// - 拒む: 実行器かメモリの経路の障害、kome の失敗、扱わない命令なら `End`
    /// - 後: 止まった理由と、実行した命令の数 @test(the_step_limit_stops_an_endless_program)
    /// - 変える: cpu, host, memory, self
    /// - 失敗: 変えうる cpu, host, memory, self — 実行した後で止まる
    ///
    /// 篩型で絞らない: 実行量はどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn<H>(&mut Self, &mut Self::Cpu, &mut ProcessMemory<Self::Region>, ThreadId, &mut H, u64) -> Result<(Stop, u64), End>)]
    fn turn<H: Clock>(&mut self, cpu: &mut Self::Cpu, memory: &mut ProcessMemory<'_, Self::Region>, thread: ThreadId, host: &mut H, left: u64) -> Result<(Stop, u64), End>;

    /// この CPU だけにあるシステムコールなら行う。
    ///
    /// # 契約
    /// - 拒む: Linux が断れば errno、扱わない使い方なら `Unsupported`、kome の失敗なら `End`
    /// - 後: この CPU だけのものなら成功の答え、他は `None` @test(thread_areas_match_linux)
    /// - 変える: cpu, memory
    /// - 失敗: 変えうる cpu, memory — 前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self::Cpu, &mut ProcessMemory<Self::Region>, &Request) -> Result<Option<u64>, Failure>)]
    fn own_call(cpu: &mut Self::Cpu, memory: &mut ProcessMemory<'_, Self::Region>, request: &Request) -> Result<Option<u64>, Failure>;

    /// システムコールの答えを戻す。
    ///
    /// # 契約
    /// - 後: 答えのレジスタは `value`、他はシステムコールの前のまま @test(sort_orders_like_linux)
    /// - 変える: cpu
    ///
    /// 篩型で絞らない: 答えはどの値でも
    #[flux_rs::spec(fn(&mut Self::Cpu, u64))]
    fn answer(cpu: &mut Self::Cpu, value: u64);

    /// カーネルから命令へ戻る。
    ///
    /// # 契約
    /// - 後: 戻る命令が変える状態だけが変わる @test(empty_selectors_come_back_from_a_system_call_as_zero)
    /// - 変える: cpu
    fn returned(cpu: &mut Self::Cpu);
}
