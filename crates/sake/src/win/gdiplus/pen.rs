//! GDI+ の線を引くペン (GpPen) を作る関数と消す関数。どの関数も最後のエラーを変えない (guest/gdippen.golden)。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::graphics::page::{Page, Unit};
use crate::win::gdiplus::objects;
use crate::win::gdiplus::real::Real;
use crate::win::gdiplus::status::Status;

/// ペンの関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipCreatePen1", create_pen),
    api!(Gdiplus, "GdipDeletePen", delete_pen),
];

/// 線を引くペン。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Pen {
    /// 色 (ARGB)。
    color: u32,
    /// 太さ。確かめないので、負の数も NaN もある。
    width: Real,
    /// 太さの単位 (`GpUnit`)。
    unit: u32,
}

/// 描く先の長さの単位 (UnitWorld)。
const WORLD: u32 = 0;
/// 画素 (UnitPixel)。
const PIXEL: u32 = 2;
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
    #[flux_rs::spec(fn(u32, Real, u32) -> Option<Pen>)]
    const fn of(color: u32, width: Real, unit: u32) -> Option<Pen> {
        if unit <= LAST_UNIT && unit != DISPLAY { Some(Pen { color, width, unit }) } else { None }
    }

    /// 色 (ARGB)。
    ///
    /// # 契約
    /// - 後: 作ったときの色
    ///
    /// 篩型で絞らない: 色はゲストの値でどの値でも
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) const fn color(&self) -> u32 {
        self.color
    }

    /// 不透明か。
    ///
    /// # 契約
    /// - 後: 不透明度が 255 なら真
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
    ///
    /// # 契約
    /// - 後: UnitWorld なら真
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
        self.width() * Unit::of(self.unit).map_or(dots, |unit| Page { unit, scale: Real::ONE }.dots())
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, u32, Va)) -> Result<Reply, End>)]
fn create_pen(ctx: &mut Ctx<'_, '_, Gdiplus>, (color, width, unit, out): (u32, Real, u32, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreatePen1";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    match Pen::of(color, width, unit) {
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32,)) -> Result<Reply, End>)]
fn delete_pen(ctx: &mut Ctx<'_, '_, Gdiplus>, (pen,): (u32,)) -> Result<Reply, End> {
    objects::discard_object::<Pen>(ctx, "GdipDeletePen", pen)
}
