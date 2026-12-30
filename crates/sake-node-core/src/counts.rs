//! 翻訳の数と、残りの命令の数。

use sake_meter::jit::Stats;

/// 翻訳した実行の数と、置いているブロックの大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Counts {
    /// 翻訳の数。
    pub stats: Stats,
    /// 置いているブロックの数。
    pub blocks: usize,
    /// 置いているブロックの Wasm のバイト数。
    pub bytes: usize,
}

impl Counts {
    /// 二つの実行器の和。
    ///
    /// # 契約
    /// - 後: 各々の数の和 (型の終わりで止まる) @test(two_translators_are_counted_together)
    #[must_use]
    pub const fn plus(&self, other: &Counts) -> Counts {
        Counts { stats: self.stats.plus(&other.stats), blocks: self.blocks.saturating_add(other.blocks), bytes: self.bytes.saturating_add(other.bytes) }
    }
}

/// 実行した命令の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Steps(pub u64);

impl Steps {
    /// 命令の数が `goal` に達するまでに残る命令の数。
    ///
    /// # 契約
    /// - 後: `goal` までの差。もう達していれば 0 @test(the_steps_left_reach_the_goal)
    #[must_use]
    pub const fn left_to(self, goal: Steps) -> u64 {
        goal.0.saturating_sub(self.0)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn two_translators_are_counted_together(first in any::<(usize, usize)>(), second in any::<(usize, usize)>()) {
            let one = |(blocks, bytes)| Counts { stats: Stats::default(), blocks, bytes };
            let sum = one(first).plus(&one(second));
            prop_assert_eq!((sum.blocks, sum.bytes), (first.0.saturating_add(second.0), first.1.saturating_add(second.1)));
        }

        #[test]
        fn the_steps_left_reach_the_goal(done in any::<u64>(), goal in any::<u64>()) {
            prop_assert_eq!(done.saturating_add(Steps(done).left_to(Steps(goal))), done.max(goal));
        }
    }
}
