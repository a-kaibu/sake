//! ビットマップ (ID2D1Bitmap) の作り方と、読む方法、写す方法 (guest/d2dbitmap.golden と、guest/d2dpaint.golden の bitmap.changed・child.* の行)。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::geom::Size;
use sake_save::Save;
use super::D2d1;
use super::factory::{E_INVALIDARG, raw, reals, refuse};
use super::form::{self, Format, LARGEST, count};
use super::image::{Area, Image};
use super::object::{Object, Thing, given, stranger, thing};
use super::state::structure;
use super::target::{RECREATE_TARGET, keep, optional, target};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, Span};
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake_vector::real::Real;

/// D2DERR_RENDER_TARGET_HAS_LAYER_OR_CLIPRECT。
const CLIPPED: u32 = 0x8899_0017;

/// ビットマップ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Bitmap {
    /// 画素。
    #[save(1)]
    pub(super) image: Image,
    /// 1/96 インチあたりの画素の数。
    #[save(2)]
    pub(super) scale: [Real; 2],
    /// 横と縦の一インチの点の数。
    #[save(3)]
    pub(super) dots: [Real; 2],
}

impl Bitmap {
    /// 画素 `image` を持ち、一インチの点の数が `dots` のビットマップ。
    pub(super) fn plain(image: Image, dots: [Real; 2]) -> Bitmap {
        Bitmap { image, scale: dots.map(|dots| dots / super::factory::DPI), dots }
    }
}

/// 方法 `api` を呼んだビットマップ `this`。
pub(super) fn bitmap<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<&'c Bitmap, End> {
    match thing(dll, api, this)?.1 {
        Thing::Bitmap(bitmap) => Ok(bitmap),
        Thing::Shared(_) => Err(unsupported(api, D2d1Case::SurfacePixels)),
        Thing::Target(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Stops(_) => Err(stranger(api)),
    }
}

/// ビットマップ `this` を変えるために借りる。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<&mut Bitmap, End>)]
pub(super) fn change<'c>(ctx: &'c mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<&'c mut Bitmap, End> {
    match ctx.dll_mut().objects.kind_mut(this) {
        Some(Object::Owned(_, Thing::Bitmap(bitmap))) => Ok(bitmap),
        Some(Object::Owned(_, Thing::Shared(_))) => Err(unsupported(api, D2d1Case::SurfacePixels)),
        _ => Err(stranger(api)),
    }
}

/// ビットマップの答える大きさと形式と点の数。面のビットマップにもある。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Look {
    pixels: [u32; 2],
    format: Format,
    /// 1/96 インチあたりの画素の数。合わせた描画先のビットマップでは、点の数から出した値と違うことがある。
    scale: [Real; 2],
    dots: [Real; 2],
}

/// 方法 `api` を呼んだビットマップ `this` の大きさと形式と点の数。
fn look(dll: &D2d1, api: &'static str, this: u32) -> Result<Look, End> {
    Ok(if let Thing::Shared(shared) = thing(dll, api, this)?.1 {
        Look { pixels: shared.pixels, format: shared.format, scale: shared.dots.map(|dots| dots / super::factory::DPI), dots: shared.dots }
    } else {
        let held = bitmap(dll, api, this)?;
        Look { pixels: held.image.pixels(), format: held.image.format(), scale: held.scale, dots: held.dots }
    })
}

/// ID2D1RenderTarget::CreateBitmap。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の記述か出力先か、測っていない形式か、画素を持てない大きさなら `End`
/// - 後: ビットマップを作り、元の画素があれば写して S_OK。点の数がどちらも 0 なら描画先の点の数。点の数の誤り、形式の誤り ([`form::bitmap_format`])、元の画素があるのに一行のバイト数が 0 か大き過ぎる誤り (E_INVALIDARG) の順に調べ、誤りなら NULL を書く @kani(d2d_bitmap_formats) @test(sake::guests d2dbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Span, Span, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_bitmap(ctx: &mut Ctx<'_, '_, D2d1>, (this, width, height, from, pitch, properties, out): (ComObject, Span, Span, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateBitmap";
    let default = target(ctx.dll(), API, this.0)?.dots;
    given(API, &[properties, out])?;
    let [code, alpha, across, down] = match ctx.read_or_raise::<[u32; 4]>(properties)? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    let pixels = [width.0, height.0];
    let Some(dots) = form::dots(reals([across, down]), default) else {
        return refuse(ctx, API, out, E_INVALIDARG);
    };
    let format = match form::bitmap_format(pixels, code, alpha).map_err(|case| unsupported(API, D2d1Case::from(case)))? {
        Ok(format) => format,
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    if (from.get() != 0 && pitch.0 == 0) || pixels.iter().any(|side| *side > LARGEST) {
        return refuse(ctx, API, out, E_INVALIDARG);
    }
    let mut image = Image::new(pixels, format).ok_or(unsupported(API, D2d1Case::HugeImage))?;
    if from.get() != 0
        && let Err(raised) = fill_rows(ctx, &mut image, Area::whole(pixels.into()), (from, pitch.0))?
    {
        return Ok(raised);
    }
    keep(ctx, API, this.0, Thing::Bitmap(Bitmap::plain(image, dots)), out)
}

/// 一行 `pitch` バイトで番地 `from` から並ぶ画素を、`image` の範囲 `area` に写す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 範囲と画素の重なる所だけを行ごとに読んで写す。触れられなければ access violation の答え @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx, image
/// - 失敗: 変えうる ctx, image — 行の途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &mut Image, Area, (Va, u32)) -> Result<Result<(), Reply>, End>)]
fn fill_rows(ctx: &mut Ctx<'_, '_, D2d1>, image: &mut Image, area: Area, (from, pitch): (Va, u32)) -> Result<Result<(), Reply>, End> {
    let area = area.intersect(Area::whole(image.pixels().into()));
    let Size { width: across, height: down } = area.sides();
    if across == 0 {
        return Ok(Ok(()));
    }
    let mut bytes = vec![0; host_len(across).saturating_mul(image.format().bytes())];
    for row in 0..down {
        let (process, at) = (ctx.process(), ctx.at());
        if let Err(raised) = abi::read_into(process, ctx.env(), from.wrapping_add(row.wrapping_mul(pitch)), &mut bytes).or_raise(at)? {
            return Ok(Err(raised));
        }
        image.put_row(area.left, area.top.saturating_add(row), &bytes);
    }
    Ok(Ok(()))
}

/// NULL でもよい範囲 (D2D1_RECT_U) の番地 `from` を読む。NULL なら `pixels` の全て。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めれば範囲、触れられなければ access violation の答え @test(sake::guests d2dbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va, [u32; 2]) -> Result<Result<Area, Reply>, End>)]
fn area(ctx: &mut Ctx<'_, '_, D2d1>, from: Va, pixels: [u32; 2]) -> Result<Result<Area, Reply>, End> {
    Ok(optional::<4>(ctx, from)?.map(|area| area.map(|[left, top, right, bottom]| Area { left, top, right, bottom }).absent(Absent::Omitted, Area::whole(pixels.into()))))
}

/// ID2D1Bitmap::GetSize。
///
/// # 契約
/// - 拒む: ビットマップのポインタでないか、NULL の番地なら `End`
/// - 後: 1/96 インチの幅と高さを書いて、書いた番地 @test(sake::guests d2dbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_size(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Bitmap::GetSize";
    let held = look(ctx.dll(), API, this.0)?;
    let ([width, height], [across, down]) = (held.pixels.map(count), held.scale);
    structure(ctx, API, out, &raw([width / across, height / down]))
}

/// ID2D1Bitmap::GetPixelSize。
///
/// # 契約
/// - 拒む: ビットマップのポインタでないか、NULL の番地なら `End`
/// - 後: 画素の幅と高さを書いて、書いた番地 @test(sake::guests d2dbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_pixel_size(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Bitmap::GetPixelSize";
    let pixels = look(ctx.dll(), API, this.0)?.pixels;
    structure(ctx, API, out, &pixels)
}

/// ID2D1Bitmap::GetPixelFormat。
///
/// # 契約
/// - 拒む: ビットマップのポインタでないか、NULL の番地なら `End`
/// - 後: 形式と透けの扱いを書いて、書いた番地 @test(sake::guests d2dbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_pixel_format(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Bitmap::GetPixelFormat";
    let format = look(ctx.dll(), API, this.0)?.format;
    structure(ctx, API, out, &[format.code, format.alpha])
}

/// ID2D1Bitmap::GetDpi。
///
/// # 契約
/// - 拒む: ビットマップのポインタでないか、NULL の番地なら `End`
/// - 後: 横と縦の一インチの点の数を書く @test(sake::guests d2dbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_dpi(ctx: &mut Ctx<'_, '_, D2d1>, (this, across, down): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Bitmap::GetDpi";
    let dots = look(ctx.dll(), API, this.0)?.dots;
    super::state::write_dots(ctx, API, [across, down], dots)
}

/// ID2D1Bitmap::CopyFromBitmap。
///
/// # 契約
/// - 拒む: ビットマップのポインタでなければ `End`
/// - 後: 元の範囲 (NULL なら全て) を位置 (NULL なら左上) へ写し、どちらかの画素の外は写さずに S_OK。自分自身か、形式の違うビットマップからは E_INVALIDARG @test(sake::guests d2dbitmap::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn copy_from_bitmap(ctx: &mut Ctx<'_, '_, D2d1>, (this, point, from, source): (ComObject, Va, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Bitmap::CopyFromBitmap";
    bitmap(ctx.dll(), API, this.0)?;
    let image = bitmap(ctx.dll(), API, from.0)?.image.clone();
    if this == from {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    copy(ctx, API, (this.0, point), &image, source)
}

/// 画素 `image` の範囲 `source` を、ビットマップ `this` の位置 `point` へ写す。
///
/// # 契約
/// - 拒む: ビットマップのポインタでなければ `End`
/// - 後: 重なる所だけを写して S_OK。形式が違えば E_INVALIDARG @test(sake::guests d2dbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, (u32, Va), &Image, Va) -> Result<Reply, End>)]
fn copy(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, point): (u32, Va), image: &Image, source: Va) -> Result<Reply, End> {
    let point = match optional::<2>(ctx, point)? {
        Ok(point) => point.absent(Absent::Omitted, [0, 0]),
        Err(raised) => return Ok(raised),
    };
    let area = match area(ctx, source, image.pixels())? {
        Ok(area) => area,
        Err(raised) => return Ok(raised),
    };
    let held = change(ctx, api, this)?;
    if held.image.format() != image.format() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    held.image.copy(point, image, area);
    Ok(Reply::Return(S_OK))
}

/// ID2D1Bitmap::CopyFromRenderTarget。
///
/// # 契約
/// - 拒む: ビットマップか描画先のポインタでなければ `End`
/// - 後: 描画先の溜めた命令を画素にし、その範囲を写して S_OK。描画先が誤りを覚えていれば、画素にはしてその HRESULT。この一枚の切り抜きを積んでいれば、画素にせずに D2DERR_RENDER_TARGET_HAS_LAYER_OR_CLIPRECT。描く先の無い文脈からは D2DERR_RECREATE_TARGET (誤りとしては覚えない)。形式が違えば E_INVALIDARG @test(sake::guests d2dbitmap::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn copy_from_render_target(ctx: &mut Ctx<'_, '_, D2d1>, (this, point, from, source): (ComObject, Va, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Bitmap::CopyFromRenderTarget";
    bitmap(ctx.dll(), API, this.0)?;
    let scene = &target(ctx.dll(), API, from.0)?.scene;
    let (fault, depth) = (scene.fault(), scene.depth());
    if fault.is_none() && depth != 0 {
        return Ok(Reply::Return(CLIPPED));
    }
    super::draw::settle(ctx, API, from.0)?;
    if let Some(fault) = fault {
        return Ok(Reply::Return(fault.code));
    }
    let Some(drawn) = super::target::surface(ctx, API, from.0)? else { return Ok(Reply::Return(RECREATE_TARGET)) };
    let image = bitmap(ctx.dll(), API, drawn)?.image.clone();
    copy(ctx, API, (this.0, point), &image, source)
}

/// ID2D1Bitmap::CopyFromMemory。
///
/// # 契約
/// - 拒む: ビットマップのポインタでないか、NULL の画素なら `End`
/// - 後: 番地からの画素を範囲 (NULL なら全て) の左上から写し、ビットマップの外は読まずに S_OK @test(sake::guests d2dbitmap::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn copy_from_memory(ctx: &mut Ctx<'_, '_, D2d1>, (this, place, from, pitch): (ComObject, Va, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "ID2D1Bitmap::CopyFromMemory";
    given(API, &[from])?;
    let pixels = bitmap(ctx.dll(), API, this.0)?.image.pixels();
    let area = match area(ctx, place, pixels)? {
        Ok(area) => area,
        Err(raised) => return Ok(raised),
    };
    let mut image = change(ctx, API, this.0)?.image.take();
    let loaded = fill_rows(ctx, &mut image, area, (from, pitch.0));
    change(ctx, API, this.0)?.image = image;
    Ok(Reply::after(loaded?, Reply::Return(S_OK)))
}
