//! 領域のうち、どの実体も置いたことの無い後ろの部分。
//!
//! [`sake_guestmem::region::Region::reserve`] は伸ばした部分を 0 にする。領域に書くのは置いた実体だけなので、
//! これまでに置いた実体の終わりの最大より後ろは 0 のまま。実体を置くときに 0 で埋め直すのは、前に置いてあった
//! 実体が書いたかもしれない、その最大より前の部分だけでよい (ヒープや VirtualAlloc の大きな確定が、まだ誰も
//! 使っていない領域を毎回もう一度 0 で埋めていた)。

/// 領域の中の、どの実体も置いたことの無い部分の始まり (そこから後ろは 0)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Untouched {
    /// 始まりの位置。
    from: u64,
}

impl Untouched {
    /// `[at, end)` に実体を置く (領域は `end` まで伸ばしてある)。0 で埋め直す要る部分 (位置と長さ) を返し、
    /// 置いたことのある部分を `end` まで広げる。
    ///
    /// # 契約
    /// - 前: 領域は `end` まで伸ばしてあり、`[at, end)` を返した部分だけ 0 で埋める @caller
    /// - 拒む: なし (どの区間も受け取る)
    /// - 後: `[at, end)` のうち始まりより前の部分 (無ければ `None`)。始まりは前と `end` の大きい方 @test(placing_zeroes_only_what_a_backing_touched_before)
    /// - 変える: self.from
    ///
    /// 篩型で絞らない: 位置はどの値でも (区間を比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Option<(u64, u64)>)]
    pub(super) fn claim(&mut self, at: u64, end: u64) -> Option<(u64, u64)> {
        let touched_end = end.min(self.from);
        self.from = self.from.max(end);
        touched_end.checked_sub(at).filter(|len| *len > 0).map(|len| (at, len))
    }
}
