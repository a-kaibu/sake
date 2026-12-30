//! ハンドルの番号の作り方と、番号に入れるオブジェクトの種類。

use sake_save::Save;

use crate::dc::Hgdi;

#[cfg(kani)]
mod proofs;

/// 標準のオブジェクトのハンドルの基 (GetStockObject の番号 i は基 + 4 (i + 1))。
pub const STOCK_BASE: u32 = 0x0090_0000;
/// システムの色のブラシのハンドルの基 (色の番号 i は基 + 4 i)。
pub const SYSTEM_BRUSH_BASE: u32 = 0x0091_0000;
/// 作ったオブジェクトの最初のハンドル。
pub const FIRST_HANDLE: u32 = 0x0100_0000;

/// 標準のオブジェクトの番号のハンドル。
#[must_use]
pub const fn stock(index: u32) -> Hgdi {
    Hgdi(STOCK_BASE.wrapping_add(index.wrapping_add(1).wrapping_mul(4)))
}

/// システムの色 `index` の消えないブラシのハンドル。
///
/// # 契約
/// - 後: 標準のオブジェクトのハンドルの範囲の中の、番号ごとに違うハンドル @kani(gdi_system_brush_handles)
#[must_use]
pub const fn system_brush_handle(index: u8) -> Hgdi {
    Hgdi(SYSTEM_BRUSH_BASE.wrapping_add(u32::from_le_bytes([index, 0, 0, 0]).wrapping_mul(4)))
}

/// ハンドルの番号に入れる、オブジェクトの種類。Windows のハンドルも種類を持ち、消した後の答えを種類が決める (guest/gdigone.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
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
    /// ペン・フォント・色空間。消して表から無くなるのは、このうちペンだけ (フォントと色空間は消した印で残る)。
    Other,
    /// ExtCreatePen で作った、PS_NULL でないペン。
    ExtPen,
    /// 閉じたメタファイル。
    Metafile,
}

/// 一つの登録ごとに進む番号。種類の番号の 4 倍がこの中に収まる。
pub const HANDLE_STEP: u32 = 32;

/// 次に返すハンドルの番号。番号の作り方をこの型の中に閉じ、ハンドルを先に知る呼び手も同じ番号を読む。
#[derive(Debug, Save)]
pub struct Handles {
    /// 次の登録の番号 (種類の番号を足す前)。
    next: u32,
}

impl Handles {
    /// 何も登録していない番号。
    ///
    /// # 契約
    /// - 後: 次の番号は [`FIRST_HANDLE`] @test(sake_gdi32::the_gdi_scenario_matches_windows)
    pub const FIRST: Handles = Handles { next: FIRST_HANDLE };

    /// 種類 `family` のオブジェクトを次に登録したときのハンドル。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きていれば `None`
    /// - 後: 次の番号に種類の番号を足したハンドル @kani(gdi_handle_families)
    #[must_use]
    pub const fn coming(&self, family: Family) -> Option<Hgdi> {
        match self.next.checked_add(family.bits()) {
            Some(handle) => Some(Hgdi(handle)),
            None => None,
        }
    }

    /// 次の登録の番号へ進んだもの。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きれば `None`
    /// - 後: 前のどのハンドルとも重ならない番号 @kani(gdi_handle_families)
    #[must_use]
    pub const fn advanced(&self) -> Option<Handles> {
        match self.next.checked_add(HANDLE_STEP) {
            Some(next) => Some(Handles { next }),
            None => None,
        }
    }

    /// 前に返したことのあるハンドルの範囲にあるか。
    ///
    /// # 契約
    /// - 後: 最初の番号から次の番号の前までなら `true` @test(sake::guests gdigone::the_default_host_matches_windows)
    #[must_use]
    pub const fn covers(&self, handle: Hgdi) -> bool {
        handle.0 >= FIRST_HANDLE && handle.0 < self.next
    }
}

impl Family {
    /// ハンドルの中の種類の番号。
    ///
    /// # 契約
    /// - 後: 種類ごとに違う、[`HANDLE_STEP`] より小さい 4 の倍数 @kani(gdi_handle_families)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v < 32})]
    pub const fn bits(self) -> u32 {
        match self {
            Family::Dc => 0,
            Family::Bitmap => 4,
            Family::Brush => 8,
            Family::Palette => 12,
            Family::Region => 16,
            Family::Other => 20,
            Family::ExtPen => 24,
            Family::Metafile => 28,
        }
    }

    /// 作ったハンドル `handle` の種類。
    ///
    /// # 契約
    /// - 拒む: 種類の番号でなければ `None`
    /// - 後: [`Family::bits`] の逆 @kani(gdi_handle_families)
    #[must_use]
    pub const fn from_handle(handle: Hgdi) -> Option<Family> {
        match handle.0 % HANDLE_STEP {
            0 => Some(Family::Dc),
            4 => Some(Family::Bitmap),
            8 => Some(Family::Brush),
            12 => Some(Family::Palette),
            16 => Some(Family::Region),
            20 => Some(Family::Other),
            24 => Some(Family::ExtPen),
            28 => Some(Family::Metafile),
            _ => None,
        }
    }
}
