//! つないだブロックの覚え (実行のたびに空にする)。

use crate::abi::Running;

/// つなぎの表の欄の数 ([`crate::abi::LINK_SLOTS`] を配列の長さにしたもの)。
const SLOTS: usize = 256;
const _: () = assert!(crate::abi::LINK_SLOTS == 256, "欄の表の長さはつなぎの表の欄の数");

/// つないだブロック: 先頭の EIP から、実行中のブロックの命令 ([`Running`])。実行器は、状態の記憶の
/// [`crate::abi::RUNNING`] でここを引いて、つないだ先のブロックの書き込みを照らす。
///
/// 実行のたびに空にするので、空にしても容量を手放さない並び (先頭の順の `Vec` と欄の表) で持つ。木の表は
/// 空にするたびに節を解放し、次の実行で確保し直した (API を呼ぶたびに確保していた)。
#[derive(Debug)]
pub struct Chain {
    /// つないだことのあるブロック (先頭の順。欄を後のブロックに取られても残す。書き込みを照らすのに使う)。
    running: Vec<(u32, Running)>,
    /// 欄ごとの、いま欄を持つブロックの先頭。
    slots: [Option<u32>; SLOTS],
    /// 埋めた欄 (空にするときに、この欄だけを空にする)。
    used: Vec<u32>,
}

impl Default for Chain {
    fn default() -> Chain {
        Chain::new()
    }
}

impl Chain {
    /// 何もつないでいない覚え。
    ///
    /// # 契約
    /// - 後: どの欄も空で、つないだブロックも無い @test(chained_calls_returns_and_jumps_match_at_every_budget)
    pub(super) const fn new() -> Chain {
        Chain { running: Vec::new(), slots: [None; SLOTS], used: Vec::new() }
    }

    /// 先頭が `start` のつないだブロックの命令。つないでいなければ `None`。
    ///
    /// # 契約
    /// - 拒む: この実行で先頭が `start` のブロックをつないでいなければ `None`
    /// - 後: 先頭が `start` のつないだブロックの命令 (欄を後のブロックに取られても残る) @test(a_chained_store_into_another_linked_block_unlinks_it)
    #[must_use]
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn(&Self, u32) -> Option<Running>)]
    pub fn running(&self, start: u32) -> Option<Running> {
        let at = self.running.binary_search_by_key(&start, |(known, _)| *known).ok()?;
        self.running.get(at).map(|(_, running)| *running)
    }

    /// 欄 `slot` をいま持つブロックの先頭。
    ///
    /// # 契約
    /// - 拒む: 欄が空か、欄の番号が表の外なら `None`
    /// - 後: 欄 `slot` に置いたブロックの先頭 @test(chained_calls_returns_and_jumps_match_at_every_budget)
    ///
    /// 篩型で絞らない: 欄はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<u32>)]
    pub(super) fn holder(&self, slot: u32) -> Option<u32> {
        self.slots.get(usize::try_from(slot).ok()?).copied().flatten()
    }

    /// 何もつないでいないか。
    ///
    /// # 契約
    /// - 後: どの欄も空なら `true` @test(chained_calls_returns_and_jumps_match_at_every_budget)
    pub(super) const fn is_empty(&self) -> bool {
        self.used.is_empty()
    }

    /// 欄 `slot` にブロック `start` (命令 `running`) をつないだと覚える。
    ///
    /// # 契約
    /// - 拒む: 欄の番号が表の外なら何もしない
    /// - 後: 欄 `slot` の持ち主を `start` にし、`start` の命令を `running` として覚える (先頭の順を保つ) @test(chained_calls_returns_and_jumps_match_at_every_budget)
    /// - 変える: self.running, self.slots, self.used
    ///
    /// 篩型で絞らない: 欄と番地はどの値でも (表へ置くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Running) -> ())]
    pub(super) fn insert(&mut self, slot: u32, start: u32, running: Running) {
        let Some(cell) = usize::try_from(slot).ok().and_then(|at| self.slots.get_mut(at)) else { return };
        if cell.replace(start).is_none() {
            self.used.push(slot);
        }
        match self.running.binary_search_by_key(&start, |(known, _)| *known) {
            Ok(at) => {
                if let Some(known) = self.running.get_mut(at) {
                    known.1 = running;
                }
            }
            Err(at) => self.running.insert(at, (start, running)),
        }
    }

    /// 何もつないでいない (並びの容量は手放さない)。
    ///
    /// # 契約
    /// - 後: 何もつないでいない @test(chained_calls_returns_and_jumps_match_at_every_budget)
    /// - 変える: self.running, self.slots, self.used
    pub(super) fn clear(&mut self) {
        for slot in self.used.drain(..) {
            if let Some(cell) = usize::try_from(slot).ok().and_then(|at| self.slots.get_mut(at)) {
                *cell = None;
            }
        }
        self.running.clear();
    }
}
