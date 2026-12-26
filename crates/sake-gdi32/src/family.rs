//! ハンドルの番号に入れる、オブジェクトの種類。消したオブジェクトへの答えを、消した記録を残さずに決める。

use sake_save::Save;
use super::{FIRST_HANDLE, Gdi, Hgdi, Life, Object};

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
    /// ペン・フォント・色空間。消して表から無くなるのは、このうちペンだけ (フォントと色空間は消した印で残る)。
    Other,
    /// ExtCreatePen で作った、PS_NULL でないペン。
    ExtPen,
    /// 閉じたメタファイル。
    Metafile,
}

/// 一つの登録ごとに進む番号。種類の番号の 4 倍がこの中に収まる。
pub(super) const HANDLE_STEP: u32 = 32;

/// 次に返すハンドルの番号。番号の作り方をこの型の中に閉じ、ハンドルを先に知る呼び手も同じ番号を読む。
#[derive(Debug, Save)]
pub(super) struct Handles {
    /// 次の登録の番号 (種類の番号を足す前)。
    #[save(1)]
    next: u32,
}

impl Handles {
    /// 何も登録していない番号。
    ///
    /// # 契約
    /// - 後: 次の番号は [`FIRST_HANDLE`] @test(the_gdi_scenario_matches_windows)
    pub(super) const FIRST: Handles = Handles { next: FIRST_HANDLE };

    /// 種類 `family` のオブジェクトを次に登録したときのハンドル。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きていれば `None`
    /// - 後: 次の番号に種類の番号を足したハンドル @kani(gdi_handle_families)
    pub(super) const fn coming(&self, family: Family) -> Option<Hgdi> {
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
    pub(super) const fn advanced(&self) -> Option<Handles> {
        match self.next.checked_add(HANDLE_STEP) {
            Some(next) => Some(Handles { next }),
            None => None,
        }
    }

    /// 前に返したことのあるハンドルの範囲にあるか。
    ///
    /// # 契約
    /// - 後: 最初の番号から次の番号の前までなら `true` @test(sake::guests gdigone::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (範囲を見るだけ)
    pub(super) const fn covers(&self, handle: Hgdi) -> bool {
        handle.0 >= FIRST_HANDLE && handle.0 < self.next
    }
}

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
            Family::ExtPen => 24,
            Family::Metafile => 28,
        }
    }

    /// 作ったハンドル `handle` の種類。
    ///
    /// # 契約
    /// - 拒む: 種類の番号でなければ `None`
    /// - 後: [`Family::bits`] の逆 @kani(gdi_handle_families)
    ///
    /// 篩型で絞らない: 番号はどの値でも (種類の番号でなければ None)
    pub(super) const fn from_handle(handle: Hgdi) -> Option<Family> {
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

    /// オブジェクト `object` の種類。
    ///
    /// # 契約
    /// - 後: オブジェクトの種類 @test(sake::guests gdigone::the_default_host_matches_windows)
    pub(super) const fn of(object: &Object) -> Family {
        match object {
            Object::Dc(_) | Object::MetaDc(_) => Family::Dc,
            Object::Metafile(_) => Family::Metafile,
            Object::Bitmap(..) => Family::Bitmap,
            Object::Brush(_) => Family::Brush,
            Object::Palette(..) => Family::Palette,
            Object::Region(_) => Family::Region,
            Object::Pen(pen) if pen.ext => Family::ExtPen,
            Object::Pen(_) | Object::Font(..) | Object::ColorSpace(..) => Family::Other,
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
    pub(super) fn gone(&self, handle: Hgdi) -> Option<Family> {
        if self.objects.contains_key(&handle) || !self.handles.covers(handle) {
            return None;
        }
        Family::from_handle(handle)
    }

    /// DeleteObject で消し、もう無いオブジェクトのハンドルか。選んだまま消したものは、まだ在る。
    ///
    /// # 契約
    /// - 後: 前に作って消した、DC でないオブジェクトか、どの DC にも選んでいない消したフォントなら `true` @test(sake::guests gdirandom::the_default_host_matches_windows)
    pub(super) fn is_deleted(&self, handle: Hgdi) -> bool {
        match self.get(handle) {
            Some(Object::Font(_, Life::Deleted)) => !self.in_use(handle),
            Some(_) => false,
            None => self.gone(handle).is_some_and(|family| family != Family::Dc),
        }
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
