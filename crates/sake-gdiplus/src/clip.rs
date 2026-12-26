//! GDI+ の描く先の切り抜きの関数。
//!
//! 切り抜きは装置の画素の集まりで持つ (`sake_gdiplus_rules::clip`)。設定したときの変換と長さの単位で画素にし、
//! 後で変換を替えても動かない (guest/gdipclip.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Coord, EnumNumber, Extent, GpGraphics};
use sake::win::ctx::Ctx;
use sake_gdiplus_rules::clip::{Area, Block, Combine, bounds_of, placed};
use sake_vector::real::Real;
use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::bounds::PerUnit;
use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::graphics::{Graphics, Settings, Target};
use crate::image::sheet;
use crate::objects;
use crate::status::{Answer, Status};

/// 切り抜きの関数。
pub static APIS: [Api; 8] = [
    api!(Gdiplus, "GdipGetClipBounds", get_clip_bounds),
    api!(Gdiplus, "GdipGetVisibleClipBounds", get_visible_clip_bounds),
    api!(Gdiplus, "GdipIsClipEmpty", is_clip_empty),
    api!(Gdiplus, "GdipIsVisibleClipEmpty", is_visible_clip_empty),
    api!(Gdiplus, "GdipResetClip", reset_clip),
    api!(Gdiplus, "GdipSetClipRect", set_clip_rect),
    api!(Gdiplus, "GdipSetClipRectI", set_clip_rect_i),
    api!(Gdiplus, "GdipTranslateClip", translate_clip),
];

/// 描く先 `graphics` の切り抜きを `change` で替える。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`objects::held_mut`] と `change` の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、他は Ok @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
fn reclip<F: FnOnce(&Settings) -> Result<Area, End>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, graphics: u32, change: F) -> Result<Reply, End> {
    let settings = match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(held) => held.settings(),
        Err(status) => return Ok(status.reply()),
    };
    let clip = change(&settings)?;
    match objects::held_mut::<Graphics>(ctx, api, graphics)? {
        Ok(held) => {
            held.clip = clip;
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// 長方形 `rect` を組み合わせ方 `mode` で切り抜きに合わせる。
///
/// # 契約
/// - 拒む: [`reclip`] の拒むものと、回転か傾きのある変換の下か、幅か高さが負の長方形は `End`
/// - 後: 描く先が NULL か、組み合わせ方が 0 から 5 の外なら InvalidParameter、他は合わせて Ok @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
fn set_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, graphics: u32, rect: [Real; 4], mode: u32) -> Result<Reply, End> {
    let Some(how) = Combine::of(mode) else { return Ok(Status::InvalidParameter.reply()) };
    reclip(ctx, api, graphics, |settings| {
        let block = placed(rect, &settings.placing(), settings.page.dots()).ok_or_else(|| unsupported(api, GdiplusCase::UnmeasuredClip))?;
        Ok(settings.clip.combined(&Area::of(block), how))
    })
}

/// `GdipSetClipRect(描く先, 左, 上, 幅, 高さ, 組み合わせ方)`。
///
/// # 契約
/// - 拒む: [`set_rect`] の拒むもの
/// - 後: [`set_rect`] の答え @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Real, Real, Real, Real, EnumNumber)) -> Result<Reply, End>)]
fn set_clip_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, x, y, width, height, mode): (GpGraphics, Real, Real, Real, Real, EnumNumber)) -> Result<Reply, End> {
    set_rect(ctx, "GdipSetClipRect", graphics.0, [x, y, width, height], mode.0)
}

/// `GdipSetClipRectI(描く先, 左, 上, 幅, 高さ, 組み合わせ方)`。
///
/// # 契約
/// - 拒む: [`set_rect`] の拒むもの
/// - 後: 四つの値を単精度の数に直した [`set_rect`] の答え @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Coord, Coord, Extent, Extent, EnumNumber)) -> Result<Reply, End>)]
fn set_clip_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, x, y, width, height, mode): (GpGraphics, Coord, Coord, Extent, Extent, EnumNumber)) -> Result<Reply, End> {
    set_rect(ctx, "GdipSetClipRectI", graphics.0, [x.0, y.0, width.0, height.0].map(Real::from_int), mode.0)
}

/// `GdipResetClip(描く先)`。
///
/// # 契約
/// - 拒む: [`reclip`] の拒むもの
/// - 後: 限りの無い切り抜きにして Ok。入れ物の外の切り抜きは残る @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics,)) -> Result<Reply, End>)]
fn reset_clip(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics,): (GpGraphics,)) -> Result<Reply, End> {
    reclip(ctx, "GdipResetClip", graphics.0, |_| Ok(Area::everything()))
}

/// `GdipTranslateClip(描く先, x, y)`。
///
/// # 契約
/// - 拒む: [`reclip`] の拒むものと、回転か傾きのある変換の下は `End`
/// - 後: 変換と長さの単位で画素にした量だけ切り抜きをずらして Ok。限りの無い切り抜きは変わらない @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Real, Real)) -> Result<Reply, End>)]
fn translate_clip(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, x, y): (GpGraphics, Real, Real)) -> Result<Reply, End> {
    const API: &str = "GdipTranslateClip";
    reclip(ctx, API, graphics.0, |settings| {
        let world = settings.placing();
        let [_, m12, m21, ..] = world.elements();
        if !(m12.equals(Real::ZERO) && m21.equals(Real::ZERO)) {
            return Err(unsupported(API, GdiplusCase::UnmeasuredClip));
        }
        let step = PerUnit(settings.page.dots()).step(&world, Point { x, y });
        Ok(settings.clip.moved(step.x, step.y))
    })
}

/// 描く先の切り抜きの範囲を `out` へ四つの REAL で書く。`visible` なら絵の中の描いてよい所の範囲。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`sheet::held_sheet`] の拒むものと、回転か傾きのある変換の下か、絵でない描く先の見える範囲は `End`
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は [`bounds_of`] を書いて Ok @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
fn tell_bounds(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (graphics, out): (u32, Va), visible: bool) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let (block, settings) = match seen(ctx, api, graphics, visible)? {
        Ok(found) => found,
        Err(status) => return Ok(status.reply()),
    };
    let bounds = bounds_of(block, &settings.placing(), settings.page.dots()).ok_or_else(|| unsupported(api, GdiplusCase::UnmeasuredClip))?;
    let bytes = bounds.map(|value| value.bits().to_le_bytes());
    Ok(Reply::after(ctx.write_or_raise(out, bytes.as_flattened())?, Status::Ok.reply()))
}

/// 切り抜き (`visible` なら絵の中の描いてよい画素) を含む長方形と、描く先の設定。
fn seen(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, graphics: u32, visible: bool) -> Result<Result<(Option<Block>, Settings), Status>, End> {
    let held = match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(held) => held,
        Err(status) => return Ok(Err(status)),
    };
    let settings = held.settings();
    if !visible {
        return Ok(Ok((settings.clip.bounds(), settings)));
    }
    let Target::Image(image) = held.target else { return Err(unsupported(api, GdiplusCase::PaintedDevice)) };
    Ok(sheet::held_sheet(ctx, api, image)?.map(|sheet| {
        let (width, height) = (sheet.plane.width.cast_signed(), sheet.plane.height.cast_signed());
        let inside = settings.seen().met(&Area::of(Block { left: 0, top: 0, right: width, bottom: height }));
        (inside.bounds(), settings)
    }))
}

/// `GdipGetClipBounds(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_bounds`] の拒むもの
/// - 後: 切り抜きの範囲の [`tell_bounds`] の答え @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn get_clip_bounds(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    tell_bounds(ctx, "GdipGetClipBounds", (graphics.0, out), false)
}

/// `GdipGetVisibleClipBounds(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_bounds`] の拒むもの
/// - 後: 見える範囲の [`tell_bounds`] の答え @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn get_visible_clip_bounds(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    tell_bounds(ctx, "GdipGetVisibleClipBounds", (graphics.0, out), true)
}

/// 切り抜き (`visible` なら絵の中の描いてよい画素) が空かを `out` へ書く。
///
/// # 契約
/// - 拒む: [`seen`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は空なら 1、他は 0 を書いて Ok @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
fn tell_empty(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (graphics, out): (u32, Va), visible: bool) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let empty = match seen(ctx, api, graphics, visible)? {
        Ok((block, _)) => u32::from(block.is_none()),
        Err(status) => return Ok(status.reply()),
    };
    Ok(Reply::after(ctx.write_or_raise(out, &empty.to_le_bytes())?, Status::Ok.reply()))
}

/// `GdipIsClipEmpty(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_empty`] の拒むもの
/// - 後: 切り抜きの [`tell_empty`] の答え @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn is_clip_empty(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    tell_empty(ctx, "GdipIsClipEmpty", (graphics.0, out), false)
}

/// `GdipIsVisibleClipEmpty(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_empty`] の拒むもの
/// - 後: 見える範囲の [`tell_empty`] の答え @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn is_visible_clip_empty(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    tell_empty(ctx, "GdipIsVisibleClipEmpty", (graphics.0, out), true)
}
