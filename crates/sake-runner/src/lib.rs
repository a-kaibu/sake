//! 試験の実行の入口: 偽のホストの上で、ゲストを終わるまで動かす。
//!
//! sake の実行統括と互換層は、ホストと実行器の型ごとに作られる。試験の実行ファイルが `sake::run::run_program` を直に呼ぶと、
//! 一つ一つが sake の全体を最適化つきで作り直す (約 60 本で、試験のビルドの時間の大半だった)。ここの実装は型の引数を持たないので、
//! この crate で一度だけ作る。

use sake::run::{Drives, Options, Outcome, Program, Reference, run_program};
use sake::win::leaf::Leaves;
use sake_host_fake::FakeHost;

/// 翻訳したブロックを wasmi で動かす実行器。
pub type Jit = sake_jit::Jit<sake_wasmi::Wasmi>;

/// wasmi の上の x64 のブロックの実行器。
pub type WideWasmi = sake_wasmi::wide::Wasmi<sake_ssa::x64::X64>;

/// 32 ビットと x64 のブロックを wasmi で動かす実行器。
pub type Dual = sake_jit::Dual<sake_wasmi::Wasmi, WideWasmi>;

/// 偽のホストの上でゲストを動かせる実行器。
pub trait Runner {
    /// `program` を `host` の上で、葉の DLL `leaves` を入れて終わるまで実行する ([`run_program`] と同じ)。
    fn run_on(&mut self, host: &mut FakeHost, leaves: &mut dyn Leaves, program: Program<'_>, options: Options) -> Outcome;
}

impl Runner for Reference {
    fn run_on(&mut self, host: &mut FakeHost, leaves: &mut dyn Leaves, program: Program<'_>, options: Options) -> Outcome {
        host.drive(leaves, program, options)
    }
}

/// 翻訳する実行器の [`Runner`] の実装 (型ごとに一度だけ sake を作り、呼び出し側へ inline しない)。
macro_rules! translating {
    ($($executor:ty),+) => {$(
        impl Runner for $executor {
            #[inline(never)]
            fn run_on(&mut self, host: &mut FakeHost, leaves: &mut dyn Leaves, program: Program<'_>, options: Options) -> Outcome {
                run_program(leaves, host, self, program, options)
            }
        }
    )+};
}

translating!(Jit, Dual);
