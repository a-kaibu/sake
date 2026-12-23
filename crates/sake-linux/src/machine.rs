//! 命令を実行する側: CPU の状態と、止まった理由の、Linux から見た意味。
//!
//! システムコールの番号と引数をどのレジスタで受けるか、CPU の例外がどのシグナルになるかは CPU ごとに違う。[`crate::run`] は
//! [`Machine`] だけを見る。

use sake::host::Clock;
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

    /// 内容を置く所を作り、実行を始める。
    ///
    /// # 契約
    /// - 後: 何も置いていない所
    /// - 変える: self
    fn begin(&mut self) -> Self::Region;

    /// CPU の機能の語 (AT_HWCAP)。
    ///
    /// # 契約
    /// - 後: 実行できる命令の組だけのビット @test(the_first_stack_is_the_one_linux_makes)
    ///
    /// 篩型で絞らない: 旗の組だけを返す
    #[flux_rs::spec(fn(&Self) -> u64)]
    fn features(&self) -> u64;

    /// 実行ファイルを始める状態にする。`pointer` はスタックポインタ。
    ///
    /// # 契約
    /// - 拒む: CPU の番地の幅に収まらなければ内部の状態の誤り
    /// - 後: `entry` から始まり、他のレジスタは 0 で、前の実行ファイルの状態は残らない @test(the_first_stack_is_the_one_linux_makes) @test(running_programs_match_linux)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (収まるかを確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), End>)]
    fn start(&mut self, entry: u64, pointer: u64) -> Result<(), End>;

    /// 次に実行する命令の番地。
    ///
    /// # 契約
    /// - 後: 命令の失敗で止まった後なら、その命令の番地
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(&Self) -> u64)]
    fn pc(&self) -> u64;

    /// `left` 個までの命令を実行し、止まった理由と実行した数を返す。
    ///
    /// # 契約
    /// - 拒む: 実行器かメモリの経路の障害、kome の失敗、扱わない命令なら `End`
    /// - 後: 止まった理由と、実行した命令の数 @test(the_step_limit_stops_an_endless_program)
    /// - 変える: host, memory, self
    /// - 失敗: 変えうる host, memory, self — 実行した後で止まる
    ///
    /// 篩型で絞らない: 実行量はどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn<H>(&mut Self, &mut ProcessMemory<Self::Region>, &mut H, u64) -> Result<(Stop, u64), End>)]
    fn turn<H: Clock>(&mut self, memory: &mut ProcessMemory<Self::Region>, host: &mut H, left: u64) -> Result<(Stop, u64), End>;

    /// この CPU だけにあるシステムコールなら行う。
    ///
    /// # 契約
    /// - 拒む: Linux が断れば errno、扱わない使い方なら `Unsupported`、kome の失敗なら `End`
    /// - 後: この CPU だけのものなら成功の答え、他は `None` @test(thread_areas_match_linux)
    /// - 変える: memory, self
    /// - 失敗: 変えうる memory, self — 前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, &mut ProcessMemory<Self::Region>, &Request) -> Result<Option<u64>, Failure>)]
    fn own_call(&mut self, memory: &mut ProcessMemory<Self::Region>, request: &Request) -> Result<Option<u64>, Failure>;

    /// システムコールの答えを戻す。
    ///
    /// # 契約
    /// - 後: 答えのレジスタは `value`、他はシステムコールの前のまま @test(sort_orders_like_linux)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 答えはどの値でも
    #[flux_rs::spec(fn(&mut Self, u64))]
    fn answer(&mut self, value: u64);

    /// カーネルから命令へ戻る。
    ///
    /// # 契約
    /// - 後: 戻る命令が変える状態だけが変わる @test(empty_selectors_come_back_from_a_system_call_as_zero)
    /// - 変える: self
    fn returned(&mut self);
}
