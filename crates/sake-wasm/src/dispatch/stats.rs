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

/// 参照実行器へ落ちた理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fallback {
    /// まだ翻訳しない冷たい入口 ([`crate::emit::TargetProfile::translate_after`])。
    Cold,
    /// 入口から翻訳できない (最初の命令を訳せない、置き場に収まらない)。
    Unplaced,
    /// 翻訳したブロックが途中の命令を参照実行器に任せた (`Code::Interpret`)。
    Inside,
    /// ブロックが周の入口へ戻った (`Code::Short`)。
    Short,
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
