//! どの命令をどの段が実行したかの記録 (意味の差分の試験のため。レビュー ada52fb7 §4)。

use std::collections::{BTreeMap, BTreeSet};

/// 命令を実行した段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// 参照実行器。
    Reference,
    /// baseline のブロック。
    Baseline,
    /// 最適化の段のブロック。
    Optimized,
}

/// どの命令をどの段が実行したかの記録 ([`Translator::with_coverage`] で取る。意味の差分の試験が、狙った
/// 命令を狙った段で実行したことを確かめるため。レビュー ada52fb7 §4)。
///
/// 記録を取る間はブロックをつながない: つないで移ったブロックは統括から見えないので、どのブロックが
/// 実行したかを分けられない。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    /// 参照実行器が実行した命令の番地。
    pub(super) interpreted: BTreeSet<u32>,
    /// 命令を一つ以上実行したブロックの (先頭, 段) と、そのバイト数。
    pub(super) called: BTreeMap<(u32, Stage), u32>,
}

impl Coverage {
    /// 番地 `pc` の命令を実行しえた段: 参照実行器が実行したか、`pc` を含むブロックが命令を実行した段。
    ///
    /// # 契約
    /// - 後: 参照実行器が `pc` を実行したなら Reference、`pc` を含み命令を一つ以上実行したブロックの段 (先頭からの距離がバイト数未満) @test(every_instruction_runs_in_the_stage_it_is_forced_to)
    #[must_use]
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn(&Self, u32) -> BTreeSet<Stage>)]
    pub fn stages(&self, pc: u32) -> BTreeSet<Stage> {
        let mut stages = BTreeSet::new();
        if self.interpreted.contains(&pc) {
            stages.insert(Stage::Reference);
        }
        for (&(start, stage), &bytes) in &self.called {
            if pc.wrapping_sub(start) < bytes {
                stages.insert(stage);
            }
        }
        stages
    }

    /// 参照実行器が番地 `eip` の命令を実行した。
    ///
    /// # 契約
    /// - 後: `eip` を参照実行器が実行した番地に加える
    /// - 変える: self.interpreted
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(super) fn interpret(&mut self, eip: u32) {
        self.interpreted.insert(eip);
    }
}
