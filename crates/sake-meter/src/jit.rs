//! 翻訳の統括 (sake-wasm の `dispatch`) が計測器へ伝えるもの: 参照実行器へ落ちた理由と、翻訳した
//! ブロックの一回の呼び出し。
//!
//! 落ちた理由 ([`Fallback`]) は sake-wasm の数 (`dispatch::Fallbacks`) と記録の枠が同じ型を使う
//! (sake-wasm はこの型を再び公開する)。

/// 参照実行器へ落ちた理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Fallback {
    /// まだ翻訳しない冷たい入口。
    Cold,
    /// 入口から翻訳できない (最初の命令を訳せない、置き場に収まらない)。
    Unplaced,
    /// 翻訳したブロックが途中の命令を参照実行器に任せた。
    Inside,
    /// ブロックが周の入口へ戻った。
    Short,
}

impl Fallback {
    /// 全ての理由。
    pub const ALL: [Fallback; 4] = [Fallback::Cold, Fallback::Unplaced, Fallback::Inside, Fallback::Short];

    /// 書き出しに使う名前。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 理由ごとに違う名前 @test(frame_names_are_distinct_and_read_back)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Fallback::Cold => "冷たい入口",
            Fallback::Unplaced => "入口から訳せない",
            Fallback::Inside => "ブロックの途中の命令",
            Fallback::Short => "周の入口への戻り",
        }
    }
}

/// 翻訳したブロックが返った理由 (sake-wasm の `abi::Code` と一対一)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BlockExit {
    /// 実行量を使い切った。
    Budget,
    /// ブロック (とつないだブロック) の終わりまで実行した。
    Next,
    /// メモリのアクセスが失敗した。
    Fault,
    /// トラップ。
    Trap,
    /// 参照実行器が次の一命令を実行する。
    Interpret,
    /// 周の入口で返った。
    Short,
}

impl BlockExit {
    /// 全ての理由 (記録の欄の並び)。
    pub const ALL: [BlockExit; 6] = [BlockExit::Budget, BlockExit::Next, BlockExit::Fault, BlockExit::Trap, BlockExit::Interpret, BlockExit::Short];

    /// 書き出しに使う名前。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 理由ごとに違う名前 @test(frame_names_are_distinct_and_read_back)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            BlockExit::Budget => "予算",
            BlockExit::Next => "終わり",
            BlockExit::Fault => "アクセスの失敗",
            BlockExit::Trap => "トラップ",
            BlockExit::Interpret => "参照実行器へ",
            BlockExit::Short => "周の入口",
        }
    }

    /// [`BlockExit::ALL`] の中の位置。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: ALL の中のこの理由の位置 @test(block_runs_are_summed_per_entry_and_tier)
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            BlockExit::Budget => 0,
            BlockExit::Next => 1,
            BlockExit::Fault => 2,
            BlockExit::Trap => 3,
            BlockExit::Interpret => 4,
            BlockExit::Short => 5,
        }
    }
}

/// 翻訳したブロックの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    /// baseline の段。
    Baseline,
    /// 最適化の段。
    Optimized,
}

impl Tier {
    /// 書き出しに使う一文字 (`b`・`o`)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: baseline は `b`、最適化の段は `o` @test(any_profile_is_read_back_as_written)
    #[must_use]
    pub const fn letter(self) -> char {
        match self {
            Tier::Baseline => 'b',
            Tier::Optimized => 'o',
        }
    }

    /// 一文字から。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: `b`・`o` 以外は `None`
    /// - 後: [`Tier::letter`] の逆 @test(any_profile_is_read_back_as_written)
    #[must_use]
    pub const fn from_letter(letter: char) -> Option<Tier> {
        match letter {
            'b' => Some(Tier::Baseline),
            'o' => Some(Tier::Optimized),
            _ => None,
        }
    }
}

/// 翻訳したブロックの一回の呼び出し (入口のブロックで数える。つないだ先のブロックの命令も含む)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockRun {
    /// 入口のブロックのアドレス。
    pub entry: u32,
    /// 入口のブロックの段。
    pub tier: Tier,
    /// 実行した命令の数。
    pub steps: u64,
    /// 返った理由。
    pub exit: BlockExit,
}
