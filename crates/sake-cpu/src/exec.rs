//! 参照実行器: 命令を一つずつ、明示的なメモリアクセス ([`Bus`]) を通して実行する。

use crate::inst::Trap;
use crate::segment::SegmentLoad;
use crate::state::Cpu;

mod execute;
mod ops;
pub mod x87;
mod sse;
pub mod cpuid;
mod returned;

pub use self::returned::{load_single, store_single};

pub use sake_isa::{Access, Bus, Cause, Gate, MemFault};

mod context;
use self::context::{Store, Saved, StoreFault, Done, Ctx, segment_base, address_of};
pub(crate) use self::context::{offset_of, load_value};
mod step;
pub use self::step::{fetch_decode, reported, step, Decoded, decode_at, step_decoded, step_inst};
pub(crate) use self::step::{fetch};

/// 実行器が扱わない命令に当たったときの記録。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unsupported {
    /// 命令のアドレス。
    pub eip: u32,
    /// 命令の先頭から読めたバイト列。
    pub bytes: [u8; 15],
    /// `bytes` のうち読めた数。
    pub len: u8,
}

/// 実行が止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// 実行量を使い切った。
    Budget,
    /// EIP が境界の範囲 ([`Gate`]) に入った。値はそのアドレス。
    Gate(u32),
    /// メモリアクセスが失敗した。状態は命令の前のままである。
    Fault(MemFault),
    /// CPU の例外、またはソフトウェア割り込み。
    Trap(Trap),
    /// この実行器が扱わない命令。ゲストの誤りではない。状態は命令の前のままである。
    Unsupported(Unsupported),
    /// RDTSC (2 バイト) に当たった。時計は実行器の外にあるので、状態は命令の前のままで、実行の統括が EDX:EAX を書いて
    /// EIP を 2 進める。
    TimeStamp,
    /// セグメントレジスタへの MOV に当たった。セレクタは読めているが、記述子の表は実行器の外にあるので、状態は命令の
    /// 前のままで、実行の統括が記述子を調べて [`Cpu::load_segment`] で命令を終える。
    LoadSegment(SegmentLoad),
}

/// 一つのブロックに入れる命令の数の上限 (1 以上 [`BlockLimit::MAX`] 以下)。参照実行器でまとめて走らせる区切り、
/// baseline の翻訳、最適化の段の持ち上げは、どれも同じ値を受け取る (段ごとに別の上限を持てない)。
/// 範囲は篩型の不変条件が守る (0 や上限を越える値を作れない)。
#[flux_rs::refined_by(n: int)]
#[flux_rs::invariant(1 <= n && n <= 64)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockLimit(#[flux_rs::field(usize[n])] usize);

impl BlockLimit {
    /// 一命令だけのブロック。
    pub const ONE: BlockLimit = BlockLimit(1);
    /// 上限の最大 (既定の翻訳の形はこれを使う)。
    pub const MAX: BlockLimit = BlockLimit(64);

    /// 命令 `count` 個までのブロック。0 か [`BlockLimit::MAX`] を越えるなら `None`。
    ///
    /// # 契約
    /// - 拒む: 0 か 64 を越えるなら `None` @flux
    /// - 後: 命令 `count` 個までの上限 @flux @test(a_block_limit_is_reached_at_its_count) @test(every_block_limit_holds_in_every_tier)
    #[flux_rs::sig(fn(count: usize) -> Option<BlockLimit[count]>)]
    #[must_use]
    pub const fn new(count: usize) -> Option<BlockLimit> {
        if 1 <= count && count <= 64 { Some(BlockLimit(count)) } else { None }
    }

    /// 命令の数の上限。
    ///
    /// # 契約
    /// - 後: 上限の命令の数 (1 以上 64 以下) @flux @test(a_block_limit_is_reached_at_its_count) @test(every_block_limit_holds_in_every_tier)
    #[flux_rs::sig(fn(BlockLimit[@n]) -> usize[n])]
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }

    /// 命令を `count` 個入れたブロックが上限に届いたか。
    ///
    /// # 契約
    /// - 後: `count` が上限以上なら `true` @flux @test(a_block_limit_is_reached_at_its_count) @test(every_block_limit_holds_in_every_tier)
    #[flux_rs::sig(fn(BlockLimit[@n], count: usize) -> bool[count >= n])]
    #[must_use]
    pub const fn reached(self, count: usize) -> bool {
        count >= self.0
    }
}

/// [`run`] の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran {
    /// 止まった理由。
    pub exit: Exit,
    /// 完了した命令の数。
    pub steps: u64,
}

/// 完了した一つの命令についての情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stepped {
    /// この命令が書いたフラグのうち、仕様が値を定めていないビット。
    pub undefined: u32,
}


/// [`step`] が `exit` で止まったとき、その命令を完了した数に数えるか (命令の後のトラップは 1、
/// 命令の前の状態のまま止まったものは 0)。
///
/// # 契約
/// - 後: 命令の後のトラップなら 1、命令の前の状態のまま止まったものは 0 @test(the_budget_counts_instructions_and_rep_iterations)
#[must_use]
#[flux_rs::spec(fn(Exit) -> u64{v: v <= 1})]
pub const fn completed(exit: Exit) -> u64 {
    match exit {
        Exit::Trap(Trap::Breakpoint | Trap::Overflow | Trap::Interrupt(_) | Trap::SingleStep | Trap::Int1) => 1,
        Exit::Trap(Trap::DivideError(_) | Trap::InvalidOpcode | Trap::Privileged | Trap::TooLong | Trap::FloatError(_) | Trap::SimdError(_) | Trap::Protection)
        | Exit::Budget
        | Exit::Gate(_)
        | Exit::Fault(_)
        | Exit::Unsupported(_)
        | Exit::TimeStamp
        | Exit::LoadSegment(_) => 0,
    }
}

/// 止まる理由が生じるまで、最大 `budget` 個の命令を実行する。
///
/// `gate` があれば、EIP がその範囲に入った時点で、その命令を読まずに止まる。
///
/// # 契約
/// - 後: 境界 `gate` に入るか (その命令を読まずに)、`budget` 個の命令を完了するか、命令が止まるまで実行し、止まった理由と完了した命令の数 @test(a_gate_stops_before_running_anything_there) @test(the_budget_counts_instructions_and_rep_iterations) @test(the_reference_interpreter_matches_the_real_cpu)
#[flux_rs::spec(fn(&mut Cpu, &mut B, Option<Gate>, u64) -> Ran)]
pub fn run<B: Bus>(cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64) -> Ran {
    let mut steps = 0u64;
    loop {
        if gate.is_some_and(|gate| gate.contains(cpu.eip)) {
            return Ran { exit: Exit::Gate(cpu.eip), steps };
        }
        if steps >= budget {
            return Ran { exit: Exit::Budget, steps };
        }
        match step(cpu, bus) {
            Ok(_) => steps = steps.saturating_add(1),
            Err(exit) => return Ran { exit, steps: steps.saturating_add(completed(exit)) },
        }
    }
}
