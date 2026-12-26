//! つないだブロックの覚えと、実行をまたいでつなぎを残してよいかの印 ([`Seal`])。

use sake_guestmem::Page;
use sake_guestmem::backing::{Backing, MapId, Space};

use sake_isa::Gate;

use crate::abi::{Linked, Running, Slot, link_partner};

/// つなぎの表の欄の数 ([`crate::abi::LINK_SLOTS`] を配列の長さにしたもの)。
const SLOTS: usize = 4096;
const _: () = assert!(crate::abi::LINK_SLOTS == 4096, "欄の表の長さはつなぎの表の欄の数");
/// 組の二つの欄を他のブロックが持つときに入れ替えた回数がこれに届くと、組は取り合われている (三つ以上の
/// ブロックが行き来する) とみなし、入れ替えを [`RETRY`] 回の求めに一度へ減らす。
const CONTENDED: u8 = 4;
/// 取り合われている組で、入れ替えを求められた何回に一度だけ入れ替えるか。入れ替えるたびに組の二つのブロックの
/// 一方がつながらなくなる (ホストへ返る) ので、毎回入れ替えると組の全てのブロックがホストへ返る。一度も入れ替えないと、
/// もう走らないブロックが欄を持ち続け、新しく熱いブロックがいつまでもつながらない。
const RETRY: u8 = 64;

/// 組ごとの入れ替えの覚え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Contention {
    /// 他のブロックから欄を取った回数 ([`CONTENDED`] で止める)。
    swaps: u8,
    /// 取り合われてから、入れ替えずに断った回数 ([`RETRY`] で入れ替えて 0 に戻す)。
    waits: u8,
    /// 下のビットは次に入れ替える欄、次のビットは `touched` に載せた印。
    flags: u8,
}

impl Contention {
    /// 覚えを書く前に、組 `set` を書いた組の並びに一度だけ載せる。
    ///
    /// # 契約
    /// - 後: まだ載せていなければ `set` を `touched` に足して載せた印を立てる。載せてあれば何もしない @test(three_blocks_on_one_set_swap_once_in_a_while)
    /// - 変える: self.flags, touched
    ///
    /// 篩型で絞らない: 組の番号はどの値でも (並びへ足すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Vec<u32>, u32) -> ())]
    fn note(&mut self, touched: &mut Vec<u32>, set: u32) {
        if self.flags & NOTED == 0 {
            self.flags |= NOTED;
            touched.push(set);
        }
    }
}

const OLDER: u8 = 1;
const NOTED: u8 = 2;

/// 番地を全部残し、組の覚えは偶数側の欄に置く。欄が空でも覚えは持てる。
#[derive(Clone, Copy, Debug, Default)]
struct SlotCell<A> {
    owner: A,
    occupied: bool,
    contention: Contention,
}

const _: () = assert!(core::mem::size_of::<SlotCell<u32>>() == core::mem::size_of::<Option<u32>>());

/// 欄を求めた答え ([`Chain::claim`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Claim {
    /// もう組のどちらかの欄にある (置き直さない)。
    Held,
    /// 取り合われている組なので、今回は入れ替えない (ブロックはつながずに呼ぶ)。
    Wait,
    /// この欄に置く (空いていた欄か、入れ替える欄)。
    Take(Slot),
}

/// 実行器がつなぎの表のどの欄にどの module (`M`) を置いたか。module を返すときに、その欄だけを空にするために使う
/// (一つの欄に置く module は一つ、一つの module を置く欄も一つ)。
#[derive(Clone, Debug)]
pub struct Placements<M> {
    modules: sake_ordered::BTreeMap<Slot, M>,
    slots: sake_ordered::BTreeMap<M, Slot>,
}

impl<M: Copy + Ord> Placements<M> {
    /// 何も置いていない覚え。
    ///
    /// # 契約
    /// - 後: 何も置いていない @test(placements_keep_one_slot_per_module)
    #[must_use]
    pub const fn new() -> Placements<M> {
        Placements { modules: sake_ordered::BTreeMap::new(), slots: sake_ordered::BTreeMap::new() }
    }

    /// 欄 `slot` に `module` を置いたと覚える。
    ///
    /// # 契約
    /// - 後: 欄 `slot` の module を `module` にする (欄にあった別の module は忘れる)。`module` が別の欄に残っていれば忘れて、その欄を返す (呼び出し側が空にする) @test(placements_keep_one_slot_per_module)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 欄も module もどの値でも (対応を覚えるだけ)
    #[must_use = "返した欄は空にする"]
    pub fn put(&mut self, slot: Slot, module: M) -> Option<Slot> {
        if let Some(evicted) = self.modules.insert(slot, module) {
            self.slots.remove(&evicted);
        }
        let other = self.slots.insert(module, slot).filter(|other| *other != slot)?;
        self.modules.remove(&other);
        Some(other)
    }

    /// 欄 `slot` を空にしたと覚える。
    ///
    /// # 契約
    /// - 後: 欄 `slot` に置いた module を忘れる @test(placements_keep_one_slot_per_module)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 欄はどの値でも (対応を忘れるだけ)
    pub fn empty(&mut self, slot: Slot) {
        if let Some(module) = self.modules.remove(&slot) {
            self.slots.remove(&module);
        }
    }

    /// `module` を置いた欄を忘れて返す。
    ///
    /// # 契約
    /// - 拒む: どの欄にも置いていなければ `None`
    /// - 後: `module` を置いた欄を忘れて、その欄 @test(placements_keep_one_slot_per_module)
    /// - 変える: self
    ///
    /// 篩型で絞らない: module はどの値でも (対応を引くだけ)
    #[must_use = "返した欄は空にする"]
    pub fn remove(&mut self, module: M) -> Option<Slot> {
        let slot = self.slots.remove(&module)?;
        self.modules.remove(&slot);
        Some(slot)
    }

    /// 全ての欄を空にしたと覚える。
    ///
    /// # 契約
    /// - 後: 何も置いていない @test(placements_keep_one_slot_per_module)
    /// - 変える: self
    pub fn clear(&mut self) {
        self.modules.clear();
        self.slots.clear();
    }
}

impl<M: Copy + Ord> Default for Placements<M> {
    fn default() -> Placements<M> {
        Placements::new()
    }
}

/// つないだブロック: 先頭の EIP から、実行中のブロックの命令 ([`Running`])。実行器は、状態の記憶の
/// [`crate::abi::RUNNING`] でここを引いて、つないだ先のブロックの書き込みを照らす。
///
/// つなぎは実行の終わりに封じ ([`Chain::seal`])、次の実行の始まりに印が保たれていれば ([`Chain::resume`]) そのまま
/// 残す (API の呼び出しや実行量の区切りでホストへ戻るたびに、つなぎ直さない)。外すたびに容量を手放さない並び
/// (先頭の順の `Vec` と欄の表) で持つ。
#[derive(Debug)]
pub struct Chain<A = u32, P = Page> {
    /// つないだことのあるブロック (先頭の順。欄を後のブロックに取られても残す。書き込みを照らすのに使う)。
    running: Vec<(A, Running<A, P>)>,
    /// 欄ごとの、いま欄を持つブロックの先頭 (初めてつなぐときに [`SLOTS`] 欄を確保する。統括を作るだけでは確保しない)。
    /// 偶数側には組の覚えも置く。同じ欄の表に収め、別の配列は確保しない。
    slots: Vec<SlotCell<A>>,
    /// 埋めた欄 (空にするときに、この欄だけを空にする)。
    used: Vec<u32>,
    /// 入れ替えの覚えを書いた組 (空にするときに、この組だけを戻す)。
    touched: Vec<u32>,
    /// つないだことのあるブロックの頁と、翻訳したときのその頁の対応と保護 (頁の順、重ならない。同じ頁の
    /// ブロックがいくつあっても、対応が変わったときに確かめるのは頁ごとに一度)。
    pages: Vec<(P, MapId)>,
    /// 前の実行の終わりに封じた印 (実行の間と、まだ封じていなければ `None`)。
    sealed: Option<Seal<A>>,
}

/// 実行の終わりの、つなぎが頼るものの印。次の実行の始まりに同じなら、つないだブロックはどれも、入口で確かめる
/// (`Cache::current`) のと同じく古くなっていない:
///
/// - 同じメモリ ([`Backing::space`]) と同じ境界 (ブロックは境界で区切って訳してあり、境界の中へは移らない)。
/// - 見張りの世代 ([`Backing::watch_epoch`]) が同じ: つないだブロックの頁 (どれも見張っている) の内容は変わらず、
///   見張りの集まりも同じ (次の実行の書き込みも見張りで捕まる)。
/// - 対応の世代 ([`sake_guestmem::backing::Stamp::map`]) が同じか、変わっていてもつないだブロックの頁の対応と
///   保護 ([`Backing::mapping`]) がどれも翻訳したときのまま。頁の内容は数え直さない: 同じ実体の同じ所が見えて
///   いて、その実体の頁は見張っているので、内容が変われば見張りの世代が進んでいる。
///
/// 印を持たないメモリ ([`Backing::stamp`] が `None`) では封じない (つなぎを残さない)。
#[derive(Debug, PartialEq, Eq)]
struct Seal<A> {
    space: Space,
    gate: Option<Gate<A>>,
    epoch: u64,
    map: (u64, u64),
}

impl<A> Seal<A> {
    /// `bus` の今の印 (境界 `gate`)。
    ///
    /// # 契約
    /// - 拒む: `bus` が印を持たなければ `None`
    /// - 後: `bus` の識別・見張りの世代・対応の世代と境界 `gate` @test(links_survive_between_runs_until_what_they_rely_on_changes)
    fn of<P, B: Backing<A, P>>(bus: &B, gate: Option<Gate<A>>) -> Option<Seal<A>> {
        Some(Seal { space: bus.space(), gate, epoch: bus.watch_epoch(), map: bus.stamp()?.map })
    }
}

impl<A: Linked, P: Copy + Ord> Default for Chain<A, P> {
    fn default() -> Chain<A, P> {
        Chain::new()
    }
}

impl<A: Linked, P: Copy + Ord> Chain<A, P> {
    /// 何もつないでいない覚え。
    ///
    /// # 契約
    /// - 後: どの欄も空で、つないだブロックも無い @test(chained_calls_returns_and_jumps_match_at_every_budget)
    pub(crate) const fn new() -> Chain<A, P> {
        Chain { running: Vec::new(), slots: Vec::new(), used: Vec::new(), touched: Vec::new(), pages: Vec::new(), sealed: None }
    }

    /// 先頭が `start` のつないだブロックの命令。つないでいなければ `None`。
    ///
    /// # 契約
    /// - 拒む: この実行で先頭が `start` のブロックをつないでいなければ `None`
    /// - 後: 先頭が `start` のつないだブロックの命令 (欄を後のブロックに取られても残る) @test(a_chained_store_into_another_linked_block_unlinks_it)
    #[must_use]
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    pub fn running(&self, start: A) -> Option<Running<A, P>> {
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
    fn holder(&self, slot: u32) -> Option<A> {
        let cell = self.slots.get(usize::try_from(slot).ok()?)?;
        if cell.occupied { Some(cell.owner) } else { None }
    }

    /// 先頭が `start` のブロックを置く欄を求める。組 (`start` の欄 [`Linked::slot`] と相方 [`link_partner`]) のどちらかに
    /// もうあれば置き直さない。空いた欄があればそこ (`start` の欄を先に)。二つとも他のブロックが持てば、先に置いた方を
    /// 入れ替える。ただし組で [`CONTENDED`] 回入れ替えた後は (三つ以上のブロックが組を取り合っている)、[`RETRY`] 回の求めに
    /// 一度だけ入れ替える: 組の二つのブロックは互いにつながったまま走り、もう走らないブロックも [`RETRY`] 回で欄を明け渡す
    /// (Ekuma のインラインキャッシュが多くの形を見た所で 64 回に一度だけ入れ替えるのと同じ)。
    ///
    /// # 契約
    /// - 後: 組のどちらかの欄が `start` なら Held。空いた欄があれば (`start` の欄を先に) その欄の Take。二つとも他のブロックが持てば、組の入れ替えが CONTENDED 回より少ないか、取り合われてから断った回数が RETRY に届けば、先に置いた方の欄の Take。それ以外は Wait @test(two_blocks_on_one_slot_both_stay_linked) @test(three_blocks_on_one_set_swap_once_in_a_while) @test(a_block_that_stopped_running_gives_its_slot_up)
    /// - 変える: self.slots, self.touched
    ///
    /// 篩型で絞らない: 番地はどの値でも (欄の式で引くだけ)
    #[flux_rs::spec(fn(&mut Self, A) -> Claim)]
    pub(crate) fn claim(&mut self, start: A) -> Claim {
        let primary = start.slot();
        let partner = link_partner(primary);
        let (first, second) = (self.holder(primary), self.holder(partner));
        if first == Some(start) || second == Some(start) {
            return Claim::Held;
        }
        if first.is_none() {
            return Claim::Take(Slot::new(primary));
        }
        if second.is_none() {
            return Claim::Take(Slot::new(partner));
        }
        let set = primary >> 1;
        let Some(cell) = usize::try_from(primary & !1).ok().and_then(|at| self.slots.get_mut(at)) else { return Claim::Wait };
        let contention = &mut cell.contention;
        contention.note(&mut self.touched, set);
        if contention.swaps < CONTENDED {
            contention.swaps = contention.swaps.saturating_add(1);
        } else {
            contention.waits = contention.waits.saturating_add(1);
            if contention.waits < RETRY {
                return Claim::Wait;
            }
            contention.waits = 0;
        }
        Claim::Take(Slot::new((primary & !1) | u32::from(contention.flags & OLDER)))
    }

    /// 何もつないでいないか。
    ///
    /// # 契約
    /// - 後: どの欄も空なら `true` @test(chained_calls_returns_and_jumps_match_at_every_budget)
    pub(crate) const fn is_empty(&self) -> bool {
        self.used.is_empty()
    }

    /// 先頭が `start` のブロックが欄を持てば、その欄を空けたと覚える。
    ///
    /// # 契約
    /// - 拒む: 組のどちらの欄も `start` が持たなければ `None`
    /// - 後: `start` の持つ欄を空にして、その欄。書き込みを照らす命令の覚えは残す @test(a_released_slot_is_taken_again)
    /// - 変える: self.slots, self.used
    ///
    /// 篩型で絞らない: 番地はどの値でも (欄の式で引くだけ)
    #[flux_rs::spec(fn(&mut Self, A) -> Option<Slot>)]
    pub(crate) fn release(&mut self, start: A) -> Option<Slot> {
        let primary = start.slot();
        let slot = [primary, link_partner(primary)].into_iter().find(|slot| self.holder(*slot) == Some(start))?;
        let cell = usize::try_from(slot).ok().and_then(|at| self.slots.get_mut(at))?;
        cell.occupied = false;
        cell.owner = A::default();
        if let Some(at) = self.used.iter().position(|used| *used == slot) {
            self.used.swap_remove(at);
        }
        Some(Slot::new(slot))
    }

    /// 欄 `slot` にブロック `start` (命令 `running`) をつないだと覚える。
    ///
    /// # 契約
    /// - 拒む: 欄の番号が表の外なら何もしない
    /// - 後: 欄 `slot` の持ち主を `start` にし、組で次に入れ替える欄を組のもう一方にし、`start` の命令を `running` として覚え (先頭の順を保つ)、その頁と対応と保護を頁の並びに足す (重ねない) @test(chained_calls_returns_and_jumps_match_at_every_budget) @test(a_remapped_linked_block_between_runs_runs_the_new_code) @test(three_blocks_on_one_set_swap_once_in_a_while)
    /// - 変える: self.pages, self.running, self.slots, self.touched, self.used
    ///
    /// 篩型で絞らない: 欄と番地はどの値でも (表へ置くだけ)
    #[flux_rs::spec(fn(&mut Self, Slot, A, Running<A, P>) -> ())]
    pub(crate) fn insert(&mut self, slot: Slot, start: A, running: Running<A, P>) {
        let slot = slot.index();
        if self.slots.is_empty() {
            self.slots.resize(SLOTS, SlotCell::default());
        }
        let Some(cell) = usize::try_from(slot).ok().and_then(|at| self.slots.get_mut(at)) else { return };
        if !cell.occupied {
            self.used.push(slot);
        }
        cell.owner = start;
        cell.occupied = true;
        // 次に入れ替えるのは、組のもう一方 (今置いた欄より先に置いた方)。
        if let Some(first) = usize::try_from(slot & !1).ok().and_then(|at| self.slots.get_mut(at)) {
            let contention = &mut first.contention;
            contention.note(&mut self.touched, slot >> 1);
            contention.flags = (contention.flags & !OLDER) | u8::from(slot & 1 == 0);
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
    pub(crate) fn seal<B: Backing<A, P>>(&mut self, bus: &B, gate: Option<Gate<A>>) {
        self.sealed = Seal::of(bus, gate);
    }

    /// 実行の始まりに、封じた印 (一度だけ使う) が保たれていて、つなぎを残してよいか。
    ///
    /// # 契約
    /// - 拒む: 封じていない、メモリ・境界・見張りの世代が違う、`bus` が印を持たない、対応の世代が違ってつないだブロックのどれかの頁の対応か保護が変わったなら `false`
    /// - 後: 封じた印を外し、つないだブロックがどれも入口で確かめるのと同じく古くなっていなければ `true` @test(links_survive_between_runs_until_what_they_rely_on_changes) @test(a_host_write_to_a_linked_block_between_runs_runs_the_new_code) @test(a_remapped_linked_block_between_runs_runs_the_new_code) @test(a_gate_stops_chained_blocks)
    /// - 変える: self.sealed
    pub(crate) fn resume<B: Backing<A, P>>(&mut self, bus: &B, gate: Option<Gate<A>>) -> bool {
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
    /// - 後: 何もつないでいず、どの組の入れ替えの覚えも初めのまま @test(chained_calls_returns_and_jumps_match_at_every_budget) @test(three_blocks_on_one_set_swap_once_in_a_while)
    /// - 変える: self.pages, self.running, self.slots, self.touched, self.used
    pub(crate) fn clear(&mut self) {
        for slot in self.used.drain(..) {
            if let Some(cell) = usize::try_from(slot).ok().and_then(|at| self.slots.get_mut(at)) {
                cell.occupied = false;
                cell.owner = A::default();
            }
        }
        for set in self.touched.drain(..) {
            if let Some(first) = usize::try_from(set << 1).ok().and_then(|at| self.slots.get_mut(at)) {
                first.contention = Contention::default();
            }
        }
        self.running.clear();
        self.pages.clear();
    }
}

#[cfg(test)]
mod tests;
