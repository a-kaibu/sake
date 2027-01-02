//! 確保したオブジェクトの参照の数と、自動解放の待ち行列。番地だけを扱う。

use sake_ordered::BTreeMap;

/// 一つのプロセスのオブジェクトの状態。
#[derive(Clone, Debug, Default)]
pub struct Objects {
    /// 生きているオブジェクトの参照の数。
    counts: BTreeMap<u64, u64>,
    /// 参照が無くなって片付けているオブジェクトと、次に `.cxx_destruct` を探すクラス。
    dying: BTreeMap<u64, Option<u64>>,
    /// 自動解放を待つオブジェクト。全ての入れ子の待ち行列を続けて持つ。
    pooled: Vec<u64>,
}

/// 送り先のオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Receiver {
    /// 番地。
    pub at: u64,
    /// クラス。
    pub class: u64,
}

impl Objects {
    /// クラス `class` のオブジェクトを `at` に作った。参照は一つ。
    ///
    /// # 契約
    /// - 後: 生きている @test(sake-mac-core objc::objects::tests::counts_match_the_model)
    pub fn create(&mut self, at: u64) {
        self.counts.insert(at, 1);
    }

    /// ここで作った生きているオブジェクトの参照の数。
    ///
    /// # 契約
    /// - 後: 作って足して引いた数 @test(sake-mac-core objc::objects::tests::counts_match_the_model)
    #[must_use]
    pub fn count(&self, at: u64) -> Option<u64> {
        self.counts.get(&at).copied()
    }

    /// 参照が無くなって片付けている途中か。
    ///
    /// # 契約
    /// - 後: 最後の `release` の後、`free` まで真 @test(sake-mac-core objc::objects::tests::counts_match_the_model)
    #[must_use]
    pub fn dying(&self, at: u64) -> bool {
        self.dying.contains_key(&at)
    }

    /// 参照を一つ足す。ここで作っていないもの (クラス・定数) と片付けているものは変わらない。
    ///
    /// # 契約
    /// - 後: 生きていれば数が一つ増える @test(sake-mac-core objc::objects::tests::counts_match_the_model)
    pub fn retain(&mut self, at: u64) {
        if let Some(count) = self.counts.get_mut(&at) {
            *count = count.saturating_add(1);
        }
    }

    /// 参照を一つ減らす。無くなれば真で、呼ぶ側は `dealloc` を送る。
    ///
    /// # 契約
    /// - 後: 最後の参照なら一度だけ真で、片付けている状態になる @test(sake-mac-core objc::objects::tests::counts_match_the_model)
    pub fn release(&mut self, Receiver { at, class }: Receiver) -> bool {
        let Some(count) = self.counts.get_mut(&at) else { return false };
        *count = count.saturating_sub(1);
        if *count > 0 {
            return false;
        }
        self.counts.remove(&at);
        self.dying.insert(at, Some(class));
        true
    }

    /// 片付けているオブジェクトの、次に `.cxx_destruct` を探すクラス。`find` はそのクラスから上で持つ実装と、その上のクラス。
    ///
    /// # 契約
    /// - 後: 呼ぶ実装。もう無ければ、また片付けていないものなら `None` @test(sake-mac-core objc::objects::tests::counts_match_the_model)
    pub fn destructor(&mut self, at: u64, find: impl FnOnce(u64) -> Option<(u64, Option<u64>)>) -> Option<u64> {
        let next = self.dying.get_mut(&at)?;
        let (imp, above) = find((*next)?)?;
        *next = above;
        Some(imp)
    }

    /// `at` を返す。ここで作ったものなら真で、呼ぶ側はメモリを返す。
    ///
    /// # 契約
    /// - 後: 生きているか片付けているものを忘れる @test(sake-mac-core objc::objects::tests::counts_match_the_model)
    pub fn free(&mut self, at: u64) -> bool {
        let alive = self.counts.remove(&at).is_some();
        let dying = self.dying.remove(&at).is_some();
        alive || dying
    }

    /// 自動解放の待ち行列に足す。
    ///
    /// # 契約
    /// - 後: 今の待ち行列の終わりに足す @test(sake-mac-core objc::objects::tests::counts_match_the_model)
    pub fn autorelease(&mut self, at: u64) {
        self.pooled.push(at);
    }

    /// 新しい待ち行列を始め、それを閉じるときの印を返す (0 でない)。
    ///
    /// # 契約
    /// - 後: 今の長さより一つ大きい印 @test(sake-mac-core objc::objects::tests::counts_match_the_model)
    #[must_use]
    pub fn push(&self) -> u64 {
        sake_num::len64(self.pooled.len()).saturating_add(1)
    }

    /// `token` の待ち行列 (とその内側) から、次に解放するものを取り出す。後に足したものから返し、無くなれば `None`。
    ///
    /// # 契約
    /// - 後: `token` より後に足したものだけを返す @test(sake-mac-core objc::objects::tests::counts_match_the_model)
    pub fn pop(&mut self, token: u64) -> Option<u64> {
        if sake_num::len64(self.pooled.len()) < token {
            return None;
        }
        self.pooled.pop()
    }
}

#[cfg(test)]
mod tests;
