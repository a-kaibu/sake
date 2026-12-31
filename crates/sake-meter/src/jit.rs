//! 翻訳の統括 (sake-wasm の `dispatch`) が計測器へ伝えるもの: 参照実行器へ落ちた理由と、翻訳した
//! ブロックの一回の呼び出し。
//!
//! 落ちた理由 ([`Fallback`]) は翻訳の統括の数 ([`Fallbacks`]・[`Stats`]) と記録の枠が同じ型を使う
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
    /// - 後: ALL の中のこの理由の位置 @test(block_runs_are_summed_per_entry_and_tier) @flux
    #[must_use]
    #[flux_rs::spec(fn(BlockExit) -> usize{v: v < 6})]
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
    pub entry: u64,
    /// 入口のブロックの段。
    pub tier: Tier,
    /// 実行した命令の数。
    pub steps: u64,
    /// 返った理由。
    pub exit: BlockExit,
}

/// 実行した命令の内訳。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// 翻訳したコードが実行した命令の数。
    pub compiled: u64,
    /// 参照実行器が実行した命令の数 (翻訳できない命令と、TF が立っているとき)。
    pub interpreted: u64,
    /// 翻訳したブロックの数。
    pub translated: u64,
    /// 世代が変わって捨てたブロックの数。
    pub invalidated: u64,
    /// 上限に届いてブロックを追い出した回数 (追い出した数ではなく、空きを作った回数)。
    pub flushes: u64,
    /// 最適化の段で作り直したブロックの数。
    pub optimized: u64,
    /// 最適化の段のブロックが実行した命令の数 (`compiled` の内数)。一回の呼び出しの中でつないだ
    /// ブロックの段が混ざっても、命令を実行したブロックの段で数える。
    pub optimized_steps: u64,
    /// ブロックを呼んだ回数。
    pub calls: u64,
    /// ブロックをつなぎの表の欄に置いた回数 (取り合いで入れ替えた分を含む)。
    pub links: u64,
    /// 最適化の段で持ち上げたブロックのうち、重複ロードの削減が読み出しを除いた (簡約し直した) 数。
    pub deduped: u64,
    /// 翻訳したブロックのうち、積和を実行器の一度丸めの命令にする仮定のもの。0 なら誤差の無い変形の道だけを通った。
    pub fused: u64,
    /// 参照実行器へ落ちた回数の、理由ごとの内訳。
    pub fallbacks: Fallbacks,
}

impl Stats {
    /// どれも 0 の内訳 (実行の統括の始まり。const fn から作れる [`Default`])。
    pub const ZERO: Stats = Stats { compiled: 0, interpreted: 0, translated: 0, invalidated: 0, flushes: 0, optimized: 0, optimized_steps: 0, calls: 0, links: 0, deduped: 0, fused: 0, fallbacks: Fallbacks { cold: 0, unplaced: 0, inside: 0, short: 0 } };

    /// 二つの内訳の和 (32 ビットと x64 の翻訳の統括を合わせて数える)。
    ///
    /// # 契約
    /// - 後: 全ての欄と落ちた理由ごとの回数の、上限で止まる和 @test(sake-meter plus_adds_every_field)
    #[must_use]
    pub const fn plus(&self, other: &Stats) -> Stats {
        Stats {
            compiled: self.compiled.saturating_add(other.compiled),
            interpreted: self.interpreted.saturating_add(other.interpreted),
            translated: self.translated.saturating_add(other.translated),
            invalidated: self.invalidated.saturating_add(other.invalidated),
            flushes: self.flushes.saturating_add(other.flushes),
            optimized: self.optimized.saturating_add(other.optimized),
            optimized_steps: self.optimized_steps.saturating_add(other.optimized_steps),
            calls: self.calls.saturating_add(other.calls),
            links: self.links.saturating_add(other.links),
            deduped: self.deduped.saturating_add(other.deduped),
            fused: self.fused.saturating_add(other.fused),
            fallbacks: Fallbacks {
                cold: self.fallbacks.cold.saturating_add(other.fallbacks.cold),
                unplaced: self.fallbacks.unplaced.saturating_add(other.fallbacks.unplaced),
                inside: self.fallbacks.inside.saturating_add(other.fallbacks.inside),
                short: self.fallbacks.short.saturating_add(other.fallbacks.short),
            },
        }
    }

    /// 名前を付けた数 (sake-bench の表の列とプロファイラーの記録の `stat` が同じ名前を使う)。
    ///
    /// # 契約
    /// - 後: 全ての欄と落ちた理由ごとの回数を、`jit.` か `fallback.` で始まる重ならない名前とともに @test(sake-wasm::differential metered::stats_are_named_once_each)
    #[must_use]
    pub const fn named(&self) -> [(&'static str, u64); 15] {
        let Stats { compiled, interpreted, translated, invalidated, flushes, optimized, optimized_steps, calls, links, deduped, fused, fallbacks } = *self;
        [
            ("jit.compiled", compiled),
            ("jit.interpreted", interpreted),
            ("jit.translated", translated),
            ("jit.invalidated", invalidated),
            ("jit.flushes", flushes),
            ("jit.optimized", optimized),
            ("jit.optimized_steps", optimized_steps),
            ("jit.calls", calls),
            ("jit.links", links),
            ("jit.deduped", deduped),
            ("jit.fused", fused),
            ("fallback.cold", fallbacks.cold),
            ("fallback.unplaced", fallbacks.unplaced),
            ("fallback.inside", fallbacks.inside),
            ("fallback.short", fallbacks.short),
        ]
    }
}

/// 参照実行器へ落ちた回数の、理由ごとの内訳。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fallbacks {
    /// 冷たい入口。
    pub cold: u64,
    /// 入口から翻訳できない。
    pub unplaced: u64,
    /// ブロックの途中の命令。
    pub inside: u64,
    /// 周の入口への戻り。
    pub short: u64,
}

impl Fallbacks {
    /// 理由 `why` の回数を一つ足す。
    ///
    /// # 契約
    /// - 後: `why` の欄だけが一つ増える (u64 の上限で止まる) @test(sake-wasm::differential cold::fallbacks_count_each_reason_once)
    pub const fn add(&mut self, why: Fallback) {
        let count = match why {
            Fallback::Cold => &mut self.cold,
            Fallback::Unplaced => &mut self.unplaced,
            Fallback::Inside => &mut self.inside,
            Fallback::Short => &mut self.short,
        };
        *count = count.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::Stats;

    #[test]
    fn plus_adds_every_field() {
        let mut one = Stats::ZERO;
        (one.compiled, one.interpreted, one.translated, one.invalidated, one.flushes) = (1, 2, 3, 4, 5);
        (one.optimized, one.optimized_steps, one.calls, one.links, one.deduped) = (6, 7, 8, 9, 10);
        (one.fallbacks.cold, one.fallbacks.unplaced, one.fallbacks.inside, one.fallbacks.short) = (11, 12, 13, 14);
        let twice = one.plus(&one).named().map(|(_, value)| value);
        assert_eq!(twice, one.named().map(|(_, value)| value * 2));
    }
}
