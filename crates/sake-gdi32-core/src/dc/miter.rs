//! 留め継ぎの長さの限り。

use sake_save::Save;

/// 留め継ぎの長さの限り。1 より小さくない単精度の値で、値の並び (ビット) のまま持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent, valid = |limit: &MiterLimit| MiterLimit::of(limit.value()).is_some())]
pub struct MiterLimit(u32);

impl MiterLimit {
    /// 作ったときの限り、10。
    pub const INITIAL: MiterLimit = MiterLimit(10.0_f32.to_bits());

    /// `limit` の限り。1 より小さければ `None` (数でない値は受け取る)。
    ///
    /// # 契約
    /// - 後: あれば `limit` は 1 より小さくない @test(sake::guests gdipath::the_default_host_matches_windows)
    #[must_use]
    pub fn of(limit: f32) -> Option<MiterLimit> {
        if limit < 1.0 { None } else { Some(MiterLimit(limit.to_bits())) }
    }

    /// 限りの値。
    #[must_use]
    pub const fn value(self) -> f32 {
        f32::from_bits(self.0)
    }

    /// 限りの値の並び (ビット)。
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }
}
