//! つないだブロックの覚えと、実行をまたいでつなぎを残してよいかの印 ([`Seal`])。

use sake_cpu::exec::Gate;
use sake_guestmem::Page;
use sake_guestmem::backing::{Backing, MapId, Space};

use crate::abi::Running;

/// つなぎの表の欄の数 ([`crate::abi::LINK_SLOTS`] を配列の長さにしたもの)。
const SLOTS: usize = 4096;
const _: () = assert!(crate::abi::LINK_SLOTS == 4096, "欄の表の長さはつなぎの表の欄の数");

/// つないだブロック: 先頭の EIP から、実行中のブロックの命令 ([`Running`])。実行器は、状態の記憶の
/// [`crate::abi::RUNNING`] でここを引いて、つないだ先のブロックの書き込みを照らす。
///
/// つなぎは実行の終わりに封じ ([`Chain::seal`])、次の実行の始まりに印が保たれていれば ([`Chain::resume`]) そのまま
/// 残す (API の呼び出しや実行量の区切りでホストへ戻るたびに、つなぎ直さない)。外すたびに容量を手放さない並び
/// (先頭の順の `Vec` と欄の表) で持つ。
#[derive(Debug)]
pub struct Chain {
    /// つないだことのあるブロック (先頭の順。欄を後のブロックに取られても残す。書き込みを照らすのに使う)。
    running: Vec<(u32, Running)>,
    /// 欄ごとの、いま欄を持つブロックの先頭 (初めてつなぐときに [`SLOTS`] 欄を確保する。統括を作るだけでは確保しない)。
    slots: Vec<Option<u32>>,
    /// 埋めた欄 (空にするときに、この欄だけを空にする)。
    used: Vec<u32>,
    /// つないだことのあるブロックの頁と、翻訳したときのその頁の対応と保護 (頁の順、重ならない。同じ頁の
    /// ブロックがいくつあっても、対応が変わったときに確かめるのは頁ごとに一度)。
    pages: Vec<(Page, MapId)>,
    /// 前の実行の終わりに封じた印 (実行の間と、まだ封じていなければ `None`)。
    sealed: Option<Seal>,
}

/// 実行の終わりの、つなぎが頼るものの印。次の実行の始まりに同じなら、つないだブロックはどれも、入口で確かめる
/// ([`super::Translator`] の `current`) のと同じく古くなっていない:
///
/// - 同じメモリ ([`Backing::space`]) と同じ境界 (ブロックは境界で区切って訳してあり、境界の中へは移らない)。
/// - 見張りの世代 ([`Backing::watch_epoch`]) が同じ: つないだブロックの頁 (どれも見張っている) の内容は変わらず、
///   見張りの集まりも同じ (次の実行の書き込みも見張りで捕まる)。
/// - 対応の世代 ([`sake_guestmem::backing::Stamp::map`]) が同じか、変わっていてもつないだブロックの頁の対応と
///   保護 ([`Backing::mapping`]) がどれも翻訳したときのまま。頁の内容は数え直さない: 同じ実体の同じ所が見えて
///   いて、その実体の頁は見張っているので、内容が変われば見張りの世代が進んでいる。
///
/// 印を持たないメモリ ([`Backing::stamp`] が `None`) では封じない (つなぎを残さない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Seal {
    space: Space,
    gate: Option<Gate>,
    epoch: u64,
    map: (u64, u64),
}

impl Seal {
    /// `bus` の今の印 (境界 `gate`)。
    ///
    /// # 契約
    /// - 拒む: `bus` が印を持たなければ `None`
    /// - 後: `bus` の識別・見張りの世代・対応の世代と境界 `gate` @test(links_survive_between_runs_until_what_they_rely_on_changes)
    fn of<B: Backing>(bus: &B, gate: Option<Gate>) -> Option<Seal> {
        Some(Seal { space: bus.space(), gate, epoch: bus.watch_epoch(), map: bus.stamp()?.map })
    }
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
        Chain { running: Vec::new(), slots: Vec::new(), used: Vec::new(), pages: Vec::new(), sealed: None }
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
    /// - 後: 欄 `slot` の持ち主を `start` にし、`start` の命令を `running` として覚え (先頭の順を保つ)、その頁と対応と保護を頁の並びに足す (重ねない) @test(chained_calls_returns_and_jumps_match_at_every_budget) @test(a_remapped_linked_block_between_runs_runs_the_new_code)
    /// - 変える: self.pages, self.running, self.slots, self.used
    ///
    /// 篩型で絞らない: 欄と番地はどの値でも (表へ置くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Running) -> ())]
    pub(super) fn insert(&mut self, slot: u32, start: u32, running: Running) {
        if self.slots.is_empty() {
            self.slots.resize(SLOTS, None);
        }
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
        for mapping in running.watch.mappings() {
            if let Err(at) = self.pages.binary_search(&mapping) {
                self.pages.insert(at, mapping);
            }
        }
    }

    /// 実行の終わりに、つなぎが頼るものの印を封じる (印を持たないメモリでは封じない)。
    ///
    /// # 契約
    /// - 後: `bus` が印を持てば、その識別・見張りの世代・対応の世代と境界 `gate` を封じる。持たなければ封じない @test(links_survive_between_runs_until_what_they_rely_on_changes)
    /// - 変える: self.sealed
    pub(super) fn seal<B: Backing>(&mut self, bus: &B, gate: Option<Gate>) {
        self.sealed = Seal::of(bus, gate);
    }

    /// 実行の始まりに、封じた印 (一度だけ使う) が保たれていて、つなぎを残してよいか。
    ///
    /// # 契約
    /// - 拒む: 封じていない、メモリ・境界・見張りの世代が違う、`bus` が印を持たない、対応の世代が違ってつないだブロックのどれかの頁の対応か保護が変わったなら `false`
    /// - 後: 封じた印を外し、つないだブロックがどれも入口で確かめるのと同じく古くなっていなければ `true` @test(links_survive_between_runs_until_what_they_rely_on_changes) @test(a_host_write_to_a_linked_block_between_runs_runs_the_new_code) @test(a_remapped_linked_block_between_runs_runs_the_new_code) @test(a_gate_stops_chained_blocks)
    /// - 変える: self.sealed
    pub(super) fn resume<B: Backing>(&mut self, bus: &B, gate: Option<Gate>) -> bool {
        let Some(sealed) = self.sealed.take() else { return false };
        let Some(now) = Seal::of(bus, gate) else { return false };
        if (now.space, now.gate, now.epoch) != (sealed.space, sealed.gate, sealed.epoch) {
            return false;
        }
        // 対応が変わったら、つないだブロックの頁の対応と保護を頁ごとに一度確かめる (どこかの対応が変わるたびに
        // 外さない)。内容は見張りの世代が同じなので変わっていない。
        now.map == sealed.map || self.pages.iter().all(|(page, map)| bus.mapping(*page) == *map)
    }

    /// 何もつないでいない (並びの容量は手放さない)。
    ///
    /// # 契約
    /// - 後: 何もつないでいない @test(chained_calls_returns_and_jumps_match_at_every_budget)
    /// - 変える: self.pages, self.running, self.slots, self.used
    pub(super) fn clear(&mut self) {
        for slot in self.used.drain(..) {
            if let Some(cell) = usize::try_from(slot).ok().and_then(|at| self.slots.get_mut(at)) {
                *cell = None;
            }
        }
        self.running.clear();
        self.pages.clear();
    }
}
