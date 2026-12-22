//! つなぎの表の欄: 組の相方の式と、統括だけが作る欄の番号 ([`Slot`])。

use sake_isa::{Addr64, Address};

use super::LINK_SLOTS;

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

/// ブロックの先頭 `eip` を置くつなぎの表の欄 (乗算のハッシュの上の [`LINK_SLOTS`] のビット数だけ)。生成したコードも同じ式で
/// 引く。
///
/// # 契約
/// - 後: ブロックの先頭 `eip` を置くつなぎの表の欄 (`eip * LINK_HASH` の上位 log2(LINK_SLOTS) ビット。LINK_SLOTS より小さい) @test(chained_calls_returns_and_jumps_match_at_every_budget)
#[must_use]
///
/// 篩型で絞らない: 欄より小さいことはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u32) -> u32)]
pub const fn link_slot(eip: u32) -> u32 {
    eip.wrapping_mul(LINK_HASH) >> LINK_SHIFT
}

/// [`link_slot`] の乗数。
pub const LINK_HASH: u32 = 0x9E37_79B1;
/// [`link_slot`] のずらす幅 (32 − 欄の数のビット数)。
pub const LINK_SHIFT: u32 = 32 - LINK_SLOTS.trailing_zeros();

/// 64 ビットの番地の [`link_slot`] の乗数。
pub const WIDE_LINK_HASH: u64 = 0x9E37_79B9_7F4A_7C15;
/// 64 ビットの番地の [`link_slot`] のずらす幅 (64 − 欄の数のビット数)。
pub const WIDE_LINK_SHIFT: u32 = 64 - LINK_SLOTS.trailing_zeros();

/// つなぎの表の欄を引ける番地。生成したコード ([`crate::chain`]) も同じ式で引く。
pub trait Linked: Address {
    /// ブロックの先頭を置くつなぎの表の欄。
    ///
    /// # 契約
    /// - 後: 番地の型ごとの乗算のハッシュの上位 log2(LINK_SLOTS) ビット (LINK_SLOTS より小さい) @test(chained_calls_returns_and_jumps_match_at_every_budget)
    ///
    /// 篩型で絞らない: 欄より小さいことはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    #[flux_rs::spec(fn(Self) -> u32)]
    fn slot(self) -> u32;
}

impl Linked for u32 {
    ///
    /// 篩型で絞らない: 欄より小さいことはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    #[flux_rs::spec(fn(Self) -> u32)]
    fn slot(self) -> u32 {
        link_slot(self)
    }
}

impl Linked for Addr64 {
    ///
    /// 篩型で絞らない: 欄より小さいことはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    #[flux_rs::spec(fn(Self) -> u32)]
    fn slot(self) -> u32 {
        // 上の 12 ビットだけなので、下の 4 バイトに収まる。
        let [a, b, c, d, ..] = (self.get().wrapping_mul(WIDE_LINK_HASH) >> WIDE_LINK_SHIFT).to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }
}
