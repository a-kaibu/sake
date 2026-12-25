//! 上に作った物が絵の源に足す参照の数。

use sake_save::Save;

#[cfg(test)]
mod tests;

/// 絵の源の種類。上に作った物が源に足す参照の数は、これで決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// ビットマップ (写さないものと、遅れて写すものも)。
    #[save(1)]
    Bitmap,
    /// 切り抜き。
    #[save(2)]
    Clipper,
    /// 変換器・向きの変換・大きさの変換。
    #[save(3)]
    Filter,
}

impl Kind {
    /// 変換器が源に足す参照の数。`converts` は形式を変えるか。
    ///
    /// # 契約
    /// - 後: ビットマップの形式を変えるときだけ四つ、ほかは三つ @kani(wic_references_are_counted) @test(sake::guests wicscaler::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    pub const fn converter_holds(self, converts: bool) -> usize {
        if converts && matches!(self, Kind::Bitmap) { 4 } else { 3 }
    }

    /// 向きの変換が源に足す参照の数。`swaps` は縦と横を入れ替えるか。
    ///
    /// # 契約
    /// - 後: ビットマップは一つ (入れ替えるなら二つ)、切り抜きは一つ、ほかは二つ @kani(wic_references_are_counted) @test(sake::guests wicscaler::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    pub const fn turner_holds(self, swaps: bool) -> usize {
        match self {
            Kind::Bitmap if swaps => 2,
            Kind::Bitmap | Kind::Clipper => 1,
            Kind::Filter => 2,
        }
    }

    /// 大きさの変換が源に足す参照の数。`converts` は答える形式が源の形式と違うか。
    ///
    /// # 契約
    /// - 後: 形式がそのままならビットマップと切り抜きは二つでほかは三つ。変えるなら切り抜きは三つでほかは四つ @kani(wic_references_are_counted) @test(sake::guests wicscaler::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    pub const fn scaler_holds(self, converts: bool) -> usize {
        match (self, converts) {
            (Kind::Bitmap | Kind::Clipper, false) => 2,
            (Kind::Clipper, true) | (Kind::Filter, false) => 3,
            (Kind::Bitmap | Kind::Filter, true) => 4,
        }
    }
}
