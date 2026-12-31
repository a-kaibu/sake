//! 転送: Blt・BltFast と塗りつぶし、主面への転送。旗と DDBLTFX から仕事を決める [`plan`] は `sake-ddraw-core` にあり、面とメモリは [`blt`] が扱う。

mod band;
mod clip;
mod host;
use band::read_origin;
use clip::{Clip, clip_of, read_fx, ends};
use host::{Sent, refused, hand_over};
pub(super) use band::{Band, read_band, read_surface_band, write_band};

use sake_num::{Absent, OrAbsent as _};
use sake_ddraw_core::blt::{Asked, DDBLTFAST_DESTCOLORKEY, DDBLTFAST_SRCCOLORKEY, Onto, Paint, SourceKey, Work, fast_key, needs_fx, plan};
use sake::win::args::{ComObject, Flags, Pixel};
use kome::ProcessId;

use super::api::*;
use sake_ddraw_core::between::{self, Fold, Refusal, Shape, Side, Way};
use sake_raster::surface::blit::{self, Means, Mirror, Source, Transfer, Within};
use sake_raster::surface::plane::{Plane, Rect};
use super::desc::{BltFx, Layout};
use sake_raster::surface::tint::Key;
use super::surface::{E_FAIL, pixels_of};
use super::screen::{present, shown, to_window};
use super::{Clipper, DDSCAPS_PRIMARYSURFACE, DDSCAPS_VIDEOMEMORY, DDSCAPS_ZBUFFER, Kind, Surface};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake_raster::geom::{Point, Size};
use sake::win::{Env, Reply, state};

/// 実機がどの組でも DDERR_INVALIDPARAMS で断る旗 (ddflags.golden)。
const REFUSED: u32 = 0x2000_0000;
const DDBLTFAST_DONOTWAIT: u32 = 0x20;
const DDERR_EXCEPTION: u32 = 0x8876_0037;

/// 転送に使えない面か: Lock しているか、DC を開いている (実機: 転送元でも転送先でも DDERR_SURFACEBUSY — dddc.golden の dc-blt、kikizake ddlock の lockedblt)。
///
/// # 契約
/// - 後: Lock か DC が残っていれば真 @test(sake::guests dddc::the_default_host_matches_windows)
const fn busy(surface: &Surface) -> bool {
    !surface.locks.is_empty() || surface.dc.is_some()
}

/// # 契約
/// - 拒む: 面でないハンドル、読めない引数、`to_primary` の拒む主面への転送なら `End`。
///   ほかは次の順に最初に当たるエラー: `read_fx` の誤り、Lock か DC の残る面は DDERR_SURFACEBUSY、[`plan`] の誤り、リストの無いクリッパは DDERR_NOCLIPLIST、
///   転送先の空か面の外の矩形は DDERR_INVALIDRECT、転送元の無い鏡映は DDERR_EXCEPTION、転送元の空か面の外の矩形は DDERR_INVALIDRECT、
///   ほかは [`hand_over`] の答え
/// - 後: Lock も DC も残らない面なら、断るときも転送先の一意さの数を一つ増やす @test(sake::guests ddunique::the_default_host_matches_windows)。主面ならクリッパのウィンドウへ、オフスクリーンなら面へ、転送元の矩形を [`blit::stretch`] の規則で写すか、値で塗って DD_OK @test(sake::guests ddmix::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, ComObject, Va, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn blt(ctx: &mut Ctx<'_, '_, Ddraw>, (this, dest, source, from, flags, fx): (ComObject, Va, ComObject, Va, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    surface(ctx.dll(), API, this.0)?;
    let fx = match read_fx(ctx, API, flags.0, fx.get())? {
        Ok(fx) => fx,
        Err(error) => return Ok(Reply::Return(error)),
    };
    let (to, from) = (read_rect(ctx, API, dest.get())?, read_rect(ctx, API, from.get())?);
    let (target, origin) = ends(ctx.dll(), API, this, source)?;
    if busy(target) || origin.is_some_and(busy) {
        return Ok(Reply::Return(DDERR_SURFACEBUSY));
    }
    // 実機: 断る転送でも、使える面なら中身の変わった印が残る (guest/ddunique.golden の blt none・blt empty)。
    surface_mut(ctx.dll_mut(), API, this.0)?.rewritten();
    let (target, origin) = ends(ctx.dll(), API, this, source)?;
    let onto = Onto { depth: target.is(DDSCAPS_ZBUFFER), format: target.format() };
    let asked = Asked { flags: flags.0, effects: fx.effects, operation: fx.rop(), fill: fx.fill_color, source_key: fx.src_key.low };
    let work = match plan(&asked, onto, origin.map(|origin| SourceKey(origin.key))) {
        Ok(work) => work,
        Err(refusal) => return Ok(Reply::Return(refusal.code())),
    };
    let clip = clip_of(ctx.dll(), API, this.0)?;
    if matches!(clip, Clip::Unlisted) {
        return Ok(Reply::Return(DDERR_NOCLIPLIST));
    }
    let Some(to) = clip.target(target.plane, to) else { return Ok(Reply::Return(DDERR_INVALIDRECT)) };
    let Some(origin) = origin else {
        let value = match work {
            Work::Paint(value) => value,
            Work::MirrorOfNothing => return Ok(Reply::Return(DDERR_EXCEPTION)),
            Work::Copy { .. } => return Err(state("転送元の無い写し")),
        };
        return fill(ctx, this.0, to, value, &clip);
    };
    let from = from.absent(Absent::Omitted, origin.plane.bounds());
    if !origin.plane.contains(from) {
        return Ok(Reply::Return(DDERR_INVALIDRECT));
    }
    match work {
        Work::Copy { mirror, key } => hand_over(ctx, API, (this.0, source.0), Sent { from, to, mirror, key }, &clip),
        // 転送元を見ないラスター演算。転送元の矩形は確かめる。
        Work::Paint(value) => fill(ctx, this.0, to, value, &clip),
        Work::MirrorOfNothing => Err(state("転送元のある、転送元の無い鏡映")),
    }
}

/// 面 `this` の矩形 `to` を塗る。
///
/// # 契約
/// - 拒む: ビデオメモリの写しの面 (DuplicateSurface) は E_FAIL、[`between::painted`] の拒む形式のエラー、`paint` の拒むものなら `End`
/// - 後: `paint` で塗って DD_OK @test(sake::guests ddpaint::the_default_host_matches_windows) @test(sake::guests ddmix::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `paint` に従う
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, Rect, Paint, &Clip) -> Result<Reply, End>)]
fn fill(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, to: Rect, value: Paint, clip: &Clip) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    let target = surface(ctx.dll(), API, this)?;
    if lent(target) {
        return Ok(Reply::Return(E_FAIL));
    }
    let value = match between::painted(&Side::of(target), value.0) {
        Ok(value) => Paint(value),
        Err(refusal) => return refused(API, refusal),
    };
    paint(ctx, this, to, value, clip)?;
    Ok(Reply::Return(DD_OK))
}

/// 矩形の四隅が、どれも 4×4 画素のまとまりの角か。
///
/// # 契約
/// - 後: 四辺が全て 4 の倍数なら真 @test(sake::guests ddblocks::the_default_host_matches_windows)
const fn cornered(rect: Rect) -> bool {
    (rect.left | rect.top | rect.right | rect.bottom).trailing_zeros() >= 2
}

/// 画素のまとまりのバイトを、矩形 `from` から同じ大きさの矩形 `to` へ写す。
///
/// # 契約
/// - 前: 二つの面の形式は同じ。二つの矩形はまとまりの角にあり、それぞれの面の中にある
/// - 拒む: 面でない、主面、読み書きできない画素なら `End`
/// - 後: まとまりのバイトを写した @test(sake::guests ddblocks::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (u32, u32), Rect, Rect) -> Result<(), End>)]
fn units(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (this, source): (u32, u32), from: Rect, to: Rect) -> Result<(), End> {
    let origin = read_surface_band(ctx, api, source, from)?;
    let mut target = read_surface_band(ctx, api, this, to)?;
    blit::copy_units(&mut target.bytes, target.plane, target.rect, &origin.bytes, origin.plane, origin.rect).ok_or(state("確かめた転送ができない"))?;
    write_band(ctx, &target)
}

/// ビデオメモリの、画素を他の面に借りる写し (DuplicateSurface) か (実機: 転送のどちら側でも E_FAIL)。
///
/// # 契約
/// - 後: ビデオメモリの写しなら真 @test(sake::guests ddcopies::the_default_host_matches_windows)
const fn lent(surface: &Surface) -> bool {
    !surface.owns_backing && surface.is(DDSCAPS_VIDEOMEMORY)
}

/// オフスクリーン面からオフスクリーン面への転送。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32, Transfer, &Clip) -> Result<(), End>)]
fn copy(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, source: u32, transfer: Transfer, clip: &Clip) -> Result<(), End> {
    let target = surface(ctx.dll(), api, this)?;
    let plane = target.plane;
    let shared = pixels_of(target, api)? == pixels_of(surface(ctx.dll(), api, source)?, api)?;
    let within = if shared && transfer.means == Means::Processor {
        blit::within(plane.format(), transfer.from, transfer.to, transfer.key.is_none() && transfer.mirror == Mirror::default())
    } else {
        Within::default()
    };
    let transfer = Transfer { within, ..transfer };
    let Some(rows) = transfer.to.overlap(plane.bounds()) else { return Ok(()) };
    let origin = read_origin(ctx, api, source, transfer)?;
    let mut target = read_surface_band(ctx, api, this, rows)?;
    let moved = Transfer { from: origin.band.rect, ..transfer };
    blit::stretch(&mut target.bytes, target.plane, Point { x: 0, y: rows.top }, origin.source(), moved, clip.rects()).ok_or(state("確かめた転送ができない"))?;
    write_band(ctx, &target)
}

/// 同じ大きさの面の間の、クリップも拡大も無い転送 (IDirect3DDevice7::Load)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32, Rect, Rect) -> Result<(), End>)]
pub(super) fn load(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, source: u32, from: Rect, to: Rect) -> Result<(), End> {
    copy(ctx, api, this, source, Transfer::plain(from, to), &Clip::Free)
}

/// 主面への転送: 転送元の矩形を、付けたクリッパのウィンドウへ写す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, u32, Transfer) -> Result<(), End>)]
fn to_primary(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, source: u32, transfer: Transfer) -> Result<(), End> {
    let Some(shown) = shown(ctx, this, transfer.to)? else { return Ok(()) };
    let origin = read_origin(ctx, "IDirectDrawSurface7::Blt", source, transfer)?;
    let moved = Transfer { from: origin.band.rect, ..transfer };
    // 転送先の矩形は画面よりどれだけ大きくてもよいので、クライアントに重なる画素だけを計算する。
    to_window(ctx, shown, |pixels| blit::stretch(pixels, shown.face, shown.corner, origin.source(), moved, None))
}

/// 転送先の矩形 `to` を `value` の画素に収まるビットで塗る。
///
/// # 契約
/// - 拒む: 主面で [`shown`] の拒むクリッパか、読み書きできない画素なら `End`
/// - 後: 矩形のうち面とクリッパの矩形に入る画素を塗った。主面ならクリッパのウィンドウの見えるクライアントを塗った @test(sake::guests ddpaint::the_default_host_matches_windows)
/// - 順序: 帯を読んでから塗り、書き戻す
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, Rect, Paint, &Clip) -> Result<(), End>)]
fn paint(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, to: Rect, value: Paint, clip: &Clip) -> Result<(), End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    if matches!(clip, Clip::Window) {
        let Some(shown) = shown(ctx, this, to)? else { return Ok(()) };
        return to_window(ctx, shown, |pixels| blit::fill(pixels, shown.face, shown.part, value.0));
    }
    let plane = surface(ctx.dll(), API, this)?.plane;
    let Some(area) = to.overlap(plane.bounds()) else { return Ok(()) };
    let mut band = read_surface_band(ctx, API, this, area)?;
    let whole = [area];
    for rect in clip.rects().absent(Absent::Unset, &whole) {
        let Some(part) = area.overlap(*rect) else { continue };
        let part = part.moved_back(Point { x: 0, y: area.top }).ok_or(state("帯の中の矩形"))?;
        blit::fill(&mut band.bytes, band.plane, part, value.0).ok_or(state("確かめた塗りつぶしができない"))?;
    }
    write_band(ctx, &band)
}

/// # 契約
/// - 拒む: 主面、読めない引数なら `End`。ほかは次の順に最初に当たるエラー: WAIT・DONOTWAIT・SRCCOLORKEY・DESTCOLORKEY のほかの旗は DDERR_INVALIDPARAMS、
///   矩形が空か面の外なら DDERR_INVALIDRECT、`fast_key` のエラー、宛先にクリッパがあれば DDERR_BLTFASTCANTCLIP、
///   Lock か DC の残る面は DDERR_SURFACEBUSY、ほかは [`hand_over`] の答え
/// - 後: Lock も DC も残らない面なら、旗のほかで断るときも転送先の一意さの数を一つ増やす @test(sake::guests ddunique::the_default_host_matches_windows)。転送元の矩形を (x, y) へ等倍で、キーを指せば色のキーを除いて写し、DD_OK
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Pixel, Pixel, ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn blt_fast(ctx: &mut Ctx<'_, '_, Ddraw>, (this, x, y, source, from, flags): (ComObject, Pixel, Pixel, ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::BltFast";
    if flags.0 & !(DDBLTFAST_WAIT | DDBLTFAST_DONOTWAIT | DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY) != 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let from = read_rect(ctx, API, from.get())?;
    let (target, origin) = (surface(ctx.dll(), API, this.0)?, surface(ctx.dll(), API, source.0)?);
    pixels_of(target, API)?;
    let held = busy(target) || busy(origin);
    if !held {
        // 実機: 断る転送でも、使える面なら中身の変わった印が残る (guest/ddunique.golden の fast past)。
        surface_mut(ctx.dll_mut(), API, this.0)?.rewritten();
    }
    let (target, origin) = (surface(ctx.dll(), API, this.0)?, surface(ctx.dll(), API, source.0)?);
    // 矩形 → 色のキー → クリッパ の順 (kikizake #669 の Windows 実測)。面の外へ出る位置は切り詰めない。
    let from = from.absent(Absent::Omitted, origin.plane.bounds());
    if !origin.plane.contains(from) {
        return Ok(Reply::Return(DDERR_INVALIDRECT));
    }
    let (width, height) = from.size();
    let Some(to) = Rect::at(Point { x: x.0, y: y.0 }, Size { width, height }).filter(|to| target.plane.contains(*to)) else { return Ok(Reply::Return(DDERR_INVALIDRECT)) };
    let Some(key) = fast_key(flags.0, origin.key) else { return Ok(Reply::Return(DDERR_INVALIDPARAMS)) };
    if target.clipper.is_some() {
        return Ok(Reply::Return(DDERR_BLTFASTCANTCLIP));
    }
    if held {
        return Ok(Reply::Return(DDERR_SURFACEBUSY));
    }
    hand_over(ctx, API, (this.0, source.0), Sent { from, to, mirror: Mirror::default(), key }, &Clip::Free)
}
