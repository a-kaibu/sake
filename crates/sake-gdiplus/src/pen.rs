//! GDI+ の線を引くペン (GpPen) を作る関数と消す関数。どの関数も最後のエラーを変えない (guest/gdippen.golden)。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{Color, EnumNumber, GpPen};
use sake::win::ctx::Ctx;
use crate::Gdiplus;
use sake_gdiplus_rules::page::{Page, Unit};
use crate::objects;
use sake_vector::real::Real;
use sake_gdiplus_rules::stroke::Nib;
use crate::status::{Answer, Status};

/// ペンの関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipCreatePen1", create_pen),
    api!(Gdiplus, "GdipDeletePen", delete_pen),
];

/// 線を引くペン。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Pen {
    /// 色 (ARGB)。
    #[save(1)]
    color: u32,
    /// 太さ。確かめないので、負の数も NaN もある。
    #[save(2)]
    width: Real,
    /// 太さの単位 (`GpUnit`)。
    #[save(3)]
    unit: u32,
}

/// 描く先の長さの単位 (UnitWorld)。
const WORLD: u32 = 0;
/// 画素 (UnitPixel)。
pub(super) const PIXEL: u32 = 2;
/// 画面の点 (UnitDisplay)。ペンの太さには使えない。
const DISPLAY: u32 = 1;
/// 単位の番号の最大 (UnitMillimeter)。
const LAST_UNIT: u32 = 6;

impl Pen {
    /// 太さの単位が `unit` のペン。
    ///
    /// # 契約
    /// - 拒む: 単位が 1 (UnitDisplay) か 6 より大きければ `None` @kani(gdiplus_pen_units)
    /// - 後: 色と太さをそのまま持つ @test(sake::guests gdippen::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色と番号はゲストの値でどの値でも
    pub(super) const fn of(color: u32, width: Real, unit: u32) -> Option<Pen> {
        if unit <= LAST_UNIT && unit != DISPLAY { Some(Pen { color, width, unit }) } else { None }
    }

    /// 長さ 1 が `dots` 画素の描く先で、線の形を決める値。
    ///
    /// # 契約
    /// - 後: 太さは [`Pen::dots`] と [`Pen::width`]、他はペンの単位と色の性質 @test(sake::guests gdipdraw::the_default_host_matches_windows)
    pub(super) fn nib(&self, dots: Real) -> Nib {
        Nib { thickness: self.dots(dots), width: self.width(), scales: self.scales(), opaque: self.is_opaque(), widens: self.widens() }
    }

    /// 色 (ARGB)。
    pub(super) const fn color(&self) -> u32 {
        self.color
    }

    /// 不透明か。
    pub(super) const fn is_opaque(&self) -> bool {
        self.color >> 24 == 255
    }

    /// 線に使う太さ。
    ///
    /// # 契約
    /// - 後: 負の太さは 1。他はそのまま (NaN も) @test(sake::guests gdipdraw::the_default_host_matches_windows)
    pub(super) const fn width(&self) -> Real {
        if self.width.below(Real::ZERO) { Real::ONE } else { self.width }
    }

    /// 太さが、描く先の長さの単位に従うか。
    pub(super) const fn scales(&self) -> bool {
        self.unit == WORLD
    }

    /// 1.5 画素より太い線を描けるか。
    ///
    /// # 契約
    /// - 後: UnitWorld か UnitPixel なら真。Windows は、他の単位の太い線を何も描かずに Ok で終える @test(sake::guests gdipdraw::the_default_host_matches_windows)
    pub(super) const fn widens(&self) -> bool {
        self.unit <= PIXEL
    }

    /// 長さ 1 が `dots` 画素の面での、画素で表した太さ。
    ///
    /// # 契約
    /// - 後: UnitWorld なら [`Pen::width`] の `dots` 倍、他は単位だけで決まる画素の数を掛けた値 @test(sake::guests gdipdraw::the_default_host_matches_windows)
    pub(super) fn dots(&self, dots: Real) -> Real {
        self.width() * Unit::of(self.unit).map(|unit| Page { unit, scale: Real::ONE }.dots()).absent(Absent::NotFound, dots)
    }
}

/// `GdipCreatePen1(色, 太さ, 単位, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL か [`Pen::of`] が拒めば InvalidParameter で出力先に触れない。他はペンのポインタを書いて Ok @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Color, Real, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_pen(ctx: &mut Ctx<'_, '_, Gdiplus>, (color, width, unit, out): (Color, Real, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreatePen1";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    match Pen::of(color.0, width, unit.0) {
        Some(pen) => objects::give_object(ctx, API, pen, out),
        None => Ok(Status::InvalidParameter.reply()),
    }
}

/// `GdipDeletePen(ペン)`。
///
/// # 契約
/// - 拒む: [`objects::discard_object`] の拒むもの
/// - 後: ペンが NULL なら InvalidParameter、他は消して Ok @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPen,)) -> Result<Reply, End>)]
fn delete_pen(ctx: &mut Ctx<'_, '_, Gdiplus>, (pen,): (GpPen,)) -> Result<Reply, End> {
    objects::discard_object::<Pen>(ctx, "GdipDeletePen", pen.0)
}
