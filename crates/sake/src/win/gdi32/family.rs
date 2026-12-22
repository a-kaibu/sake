//! ハンドルの番号に入れる、オブジェクトの種類。消したオブジェクトへの答えを、消した記録を残さずに決める。

use super::{FIRST_HANDLE, Gdi, Hgdi, Object};

/// ハンドルの番号に入れる、オブジェクトの種類。Windows のハンドルも種類を持ち、消した後の答えを種類が決める (guest/gdigone.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Family {
    /// DC。
    Dc,
    /// ビットマップ。
    Bitmap,
    /// ブラシ。
    Brush,
    /// 論理パレット。
    Palette,
    /// 領域。
    Region,
    /// ペン・フォント・色空間。
    Other,
}

/// 一つの登録ごとに進む番号。種類の番号の 4 倍がこの中に収まる。
pub(super) const HANDLE_STEP: u32 = 32;

impl Family {
    /// ハンドルの中の種類の番号。
    ///
    /// # 契約
    /// - 後: 種類ごとに違う、[`HANDLE_STEP`] より小さい 4 の倍数 @kani(gdi_handle_families)
    #[flux_rs::spec(fn(Self) -> u32{v: v < 32})]
    pub(super) const fn bits(self) -> u32 {
        match self {
            Family::Dc => 0,
            Family::Bitmap => 4,
            Family::Brush => 8,
            Family::Palette => 12,
            Family::Region => 16,
            Family::Other => 20,
        }
    }

    /// 作ったハンドル `handle` の種類。
    ///
    /// # 契約
    /// - 拒む: 種類の番号でなければ `None`
    /// - 後: [`Family::bits`] の逆 @kani(gdi_handle_families)
    ///
    /// 篩型で絞らない: 番号はどの値でも (種類の番号でなければ None)
    #[flux_rs::spec(fn(Hgdi) -> Option<Self>)]
    pub(super) const fn from_handle(handle: Hgdi) -> Option<Family> {
        match handle.0 % HANDLE_STEP {
            0 => Some(Family::Dc),
            4 => Some(Family::Bitmap),
            8 => Some(Family::Brush),
            12 => Some(Family::Palette),
            16 => Some(Family::Region),
            20 => Some(Family::Other),
            _ => None,
        }
    }

    /// オブジェクト `object` の種類。
    ///
    /// # 契約
    /// - 後: オブジェクトの種類 @test(sake::guests gdigone::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Object) -> Self)]
    pub(super) const fn of(object: &Object) -> Family {
        match object {
            Object::Dc(_) => Family::Dc,
            Object::Bitmap(..) => Family::Bitmap,
            Object::Brush(_) => Family::Brush,
            Object::Palette(_) => Family::Palette,
            Object::Region(_) => Family::Region,
            Object::Pen(..) | Object::Font(..) | Object::ColorSpace(..) => Family::Other,
        }
    }
}

impl Gdi {
    /// 前に登録して、もう消したハンドルの種類。
    ///
    /// # 契約
    /// - 拒む: 在るオブジェクトか、登録で返したことの無い番号なら `None`
    /// - 後: 消したオブジェクトの種類 @test(sake::guests gdigone::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (範囲を見るだけ)
    #[flux_rs::spec(fn(&Self, Hgdi) -> Option<Family>)]
    pub(super) fn gone(&self, handle: Hgdi) -> Option<Family> {
        if self.objects.contains_key(&handle) || !(FIRST_HANDLE..self.next).contains(&handle.0) {
            return None;
        }
        Family::from_handle(handle)
    }

    /// DeleteDC で消した DC のハンドルか。
    ///
    /// # 契約
    /// - 後: `retire_dc` で消した DC のハンドルなら `true` @test(sake::guests fontselect::the_default_host_matches_windows)
    #[must_use]
    pub fn is_dead_dc(&self, handle: Hgdi) -> bool {
        self.dead_dcs.contains(&handle)
    }
}
