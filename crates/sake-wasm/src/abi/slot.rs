//! つなぎの表の欄: 組の相方の式と、統括だけが作る欄の番号 ([`Slot`])。

/// 欄 `slot` と組になる欄 (下のビットだけが違う)。つなぎの module は、EIP の欄の印が違えばこの欄の印を見る。
///
/// # 契約
/// - 後: `slot` と最も下のビットだけが違う欄 (LINK_SLOTS より小さい欄なら、その相方も LINK_SLOTS より小さい。相方の相方は `slot`) @test(two_blocks_on_one_slot_both_stay_linked)
#[must_use]
///
/// 篩型で絞らない: 欄の番号はどの値でも (最も下のビットを反すだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub const fn link_partner(slot: u32) -> u32 {
    slot ^ 1
}

/// つなぎの表の欄の番号。統括 (`Chain::claim`) だけが作り、実行器 ([`crate::dispatch::Engine::link`]) は渡された欄に置く
/// (実行器が自分で欄を決めると、統括が覚えた欄の持ち主と表が食い違う)。
///
/// ```compile_fail,E0603
/// let slot = sake_wasm::abi::Slot(3);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Slot(u32);

impl Slot {
    /// 欄 `index`。
    ///
    /// # 契約
    /// - 前: `index` は LINK_SLOTS より小さい @caller
    /// - 後: 欄 `index` @test(chained_calls_returns_and_jumps_match_at_every_budget)
    #[must_use]
    ///
    /// 篩型で絞らない: 欄の番号はどの値でも (包むだけ)
    #[flux_rs::spec(fn(u32) -> Slot)]
    pub(crate) const fn new(index: u32) -> Slot {
        Slot(index)
    }

    /// 欄の番号 (表の位置。印は状態の記憶の [`super::LINK_TAGS`] + 4 × 番号)。
    ///
    /// # 契約
    /// - 後: 欄の番号 @test(chained_calls_returns_and_jumps_match_at_every_budget)
    #[must_use]
    ///
    /// 篩型で絞らない: 欄の番号はどの値でも (返すだけ)
    #[flux_rs::spec(fn(Slot) -> u32)]
    pub const fn index(self) -> u32 {
        self.0
    }
}
