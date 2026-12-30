//! 呼び出しの木の節と、ブロックごとの数。

use super::*;

/// 翻訳したブロックの入口と段ごとの数。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct BlockStat {
    pub(super) calls: u64,
    pub(super) steps: u64,
    pub(super) exits: [u64; 6],
}

/// 木の節の番号 (0 が根)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct NodeId(pub(super) usize);

/// 根。
pub(super) const ROOT: NodeId = NodeId(0);

/// 木の節。
#[derive(Debug)]
pub(super) struct Node {
    /// 枠 (根は `None`)。
    pub(super) frame: Option<Frame>,
    /// 親 (根は自分)。
    pub(super) parent: NodeId,
    pub(super) children: BTreeMap<Frame, NodeId>,
    /// 内側の枠を含む時間。
    pub(super) total_ns: u64,
    /// 入った回数。
    pub(super) calls: u64,
    /// この節で実行したゲストの命令 (内側の枠を含まない)。
    pub(super) steps: u64,
    /// 内側の枠を含む確保。
    pub(super) allocated: Allocated,
}

impl Node {
    /// 親が `parent` の、何も数えていない枠 `frame` の節。
    pub(super) const fn new(frame: Option<Frame>, parent: NodeId) -> Node {
        Node { frame, parent, children: BTreeMap::new(), total_ns: 0, calls: 0, steps: 0, allocated: Allocated { count: 0, bytes: 0 } }
    }
}

/// 先頭の番地ごとの、ブロックの呼び出しの数え。段ごとに分けて持つ (番地と段の組を鍵にすると、鍵が 16 バイトになる)。
#[derive(Debug, Default)]
pub(super) struct Blocks {
    baseline: BTreeMap<u64, BlockStat>,
    optimized: BTreeMap<u64, BlockStat>,
}

impl Blocks {
    /// # 契約
    /// - 後: 段 `tier` の数え @test(block_runs_are_summed_per_entry_and_tier)
    #[flux_rs::spec(fn(&mut Self, Tier) -> &mut BTreeMap<u64, BlockStat>)]
    pub(super) const fn of(&mut self, tier: Tier) -> &mut BTreeMap<u64, BlockStat> {
        match tier {
            Tier::Baseline => &mut self.baseline,
            Tier::Optimized => &mut self.optimized,
        }
    }

    /// # 契約
    /// - 後: 全ての段と、その数え @test(block_runs_are_summed_per_entry_and_tier)
    pub(super) const fn tiers(&self) -> [(Tier, &BTreeMap<u64, BlockStat>); 2] {
        [(Tier::Baseline, &self.baseline), (Tier::Optimized, &self.optimized)]
    }
}
