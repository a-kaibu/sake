//! つないだブロックの覚えと、実行をまたいでつなぎを残してよいかの印 ([`Seal`])。



use crate::abi::Slot;

/// つなぎの表の欄の数 ([`crate::abi::LINK_SLOTS`] を配列の長さにしたもの)。
const SLOTS: usize = 16_384;
const _: () = assert!(crate::abi::LINK_SLOTS == 16_384, "欄の表の長さはつなぎの表の欄の数");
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

#[cfg(test)]
mod tests;

mod chain;
pub use self::chain::{Chain};
