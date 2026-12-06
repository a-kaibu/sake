//! 実行した命令の内訳と、参照実行器へ落ちた理由ごとの回数 (数のゲート sake-bench が読む)。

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
    /// 上限に届いて表を空にした回数。
    pub flushes: u64,
    /// 最適化の段で作り直したブロックの数。
    pub optimized: u64,
    /// 最適化の段のブロックが実行した命令の数 (`compiled` の内数)。一回の呼び出しの中でつないだ
    /// ブロックの段が混ざっても、命令を実行したブロックの段で数える。
    pub optimized_steps: u64,
    /// ブロックを呼んだ回数。
    pub calls: u64,
    /// 最適化の段で持ち上げたブロックのうち、重複ロードの削減が読み出しを除いた (簡約し直した) 数。
    pub deduped: u64,
    /// 参照実行器へ落ちた回数の、理由ごとの内訳。
    pub fallbacks: Fallbacks,
}

impl Stats {
    /// 名前を付けた数 (sake-bench の表の列とプロファイラーの記録の `stat` が同じ名前を使う)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 全ての欄と落ちた理由ごとの回数を、`jit.` か `fallback.` で始まる重ならない名前とともに @test(stats_are_named_once_each)
    #[must_use]
    pub const fn named(&self) -> [(&'static str, u64); 13] {
        let Stats { compiled, interpreted, translated, invalidated, flushes, optimized, optimized_steps, calls, deduped, fallbacks } = *self;
        [
            ("jit.compiled", compiled),
            ("jit.interpreted", interpreted),
            ("jit.translated", translated),
            ("jit.invalidated", invalidated),
            ("jit.flushes", flushes),
            ("jit.optimized", optimized),
            ("jit.optimized_steps", optimized_steps),
            ("jit.calls", calls),
            ("jit.deduped", deduped),
            ("fallback.cold", fallbacks.cold),
            ("fallback.unplaced", fallbacks.unplaced),
            ("fallback.inside", fallbacks.inside),
            ("fallback.short", fallbacks.short),
        ]
    }
}

/// 参照実行器へ落ちた理由 (計測器の枠と同じ型)。
pub use sake_meter::Fallback;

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
    /// - 前: なし
    /// - 後: `why` の欄だけが一つ増える (u64 の上限で止まる) @test(fallbacks_count_each_reason_once)
    /// - 変える: self.cold, self.inside, self.short, self.unplaced
    pub fn add(&mut self, why: Fallback) {
        let count = match why {
            Fallback::Cold => &mut self.cold,
            Fallback::Unplaced => &mut self.unplaced,
            Fallback::Inside => &mut self.inside,
            Fallback::Short => &mut self.short,
        };
        *count = count.saturating_add(1);
    }
}
