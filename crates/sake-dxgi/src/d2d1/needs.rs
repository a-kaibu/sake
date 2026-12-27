//! d2d1 が他の DLL に頼むこと。d2d1 の処理の関数が自分の状態 ([`super::D2d1`]) の外へ手を伸ばすのは、ここの関数を通すときだけ
//!。

use core::ops::Range;

use sake_gdi32::draw::{Lent, Sheet};
use sake_gdi32::{Gdi, Hgdi};
use sake_geom::{Point, Rect, Size};
use sake_d2d1_core::places::Pitch;
use super::D2d1;
use sake::end::End;
use sake::host::Shown;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use crate::d2d1::cases::D2d1Case;
use crate::d3d11::resource::Resource;
use sake_d3d11_core::resource::{Shape, Usage};
use crate::d3d11::{create::back_buffer, store};
use crate::d2d1::surface::SURFACE_REFS;
use crate::dxgi::object::place;
use sake_vector::image::Image;
use crate::d3d11::Kind as Child;
use crate::dxgi::object::{self, Kind};
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::lives::Id;
use sake::win::api::unsupported;
use crate::dxgi::private;
use sake::win::state;
use sake::win::args::Hwnd;

/// ウィンドウ `hwnd` のクライアント領域の大きさ (user32 のウィンドウの表)。無ければ `None`。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `None`
/// - 後: 今あるウィンドウのクライアント領域の幅と高さ @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub(super) fn client_size(ctx: &Ctx<'_, '_, D2d1>, hwnd: u32) -> Option<[u32; 2]> {
    let (width, height) = ctx.under().user.window(hwnd)?.client().size();
    Some([width, height])
}

/// ウィンドウ `hwnd` があって見えているか。
///
/// # 契約
/// - 後: 今ある、見えているウィンドウなら `true` @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub(super) fn window_shown(ctx: &Ctx<'_, '_, D2d1>, hwnd: u32) -> bool {
    ctx.under().user.window(hwnd).is_some_and(sake_user32::Window::visible)
}

/// ウィンドウ `hwnd` のクライアント領域の画素を `pixels` にしてホストへ見せる。
///
/// # 契約
/// - 前: `pixels` はクライアント領域の大きさの、青・緑・赤・0 の並び @caller
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: 見えていれば面は `pixels`。見えていなければ何も変わらない @test(sake::guests d2dpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, Vec<u8>) -> Result<(), End>)]
pub(super) fn show_on_window(ctx: &mut Ctx<'_, '_, D2d1>, hwnd: u32, pixels: Vec<u8>) -> Result<(), End> {
    if !ctx.under().user.window(hwnd).ok_or(state("画素を見せるウィンドウが無い"))?.visible() {
        return Ok(());
    }
    let (_, desk, _, env) = ctx.layers();
    desk.gdi.windows.hang_over(env, Hwnd(hwnd), Shown::Pixels(pixels))
}

/// Direct2D と分け合える Direct3D 11 の装置 `device` の番号 (dxgi のオブジェクトの表)。
///
/// # 契約
/// - 拒む: Direct3D 11 の装置のポインタでなければ `End`。D3D11_CREATE_DEVICE_BGRA_SUPPORT の無い装置は `Ok(None)`
/// - 後: 装置の番号 @test(sake::guests d2ddevice::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, ComObject) -> Result<Option<Id>, End>)]
pub(super) fn shared_device(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, device: ComObject) -> Result<Option<Id>, End> {
    let beside = ctx.beside();
    let (id, device) = beside.dll().device(api, device.0)?;
    Ok(device.draws_bgra().then_some(id))
}

/// 参照を持つ dxgi のオブジェクト (Direct3D 11 の装置か面の資源) `held` の参照を一つ増やす。
///
/// # 契約
/// - 拒む: 数があふれれば `End`
/// - 後: 見せる参照が一つ多い @test(sake::guests d2ddevice::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 持ち主の数を増やした後であふれる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Id) -> Result<(), End>)]
pub(super) fn keep_reference(ctx: &mut Ctx<'_, '_, D2d1>, held: Id) -> Result<(), End> {
    ctx.beside().dll_mut().retain(held).map(drop)
}

/// [`keep_reference`] で増やした参照を返す。
///
/// # 契約
/// - 拒む: オブジェクトが無いか、面を返せなければ `End`
/// - 後: 見せる参照が一つ少ない。最後の参照ならオブジェクトは無い @test(sake::guests d2ddevice::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Id) -> Result<(), End>)]
pub(super) fn return_reference(ctx: &mut Ctx<'_, '_, D2d1>, held: Id) -> Result<(), End> {
    object::release(&mut ctx.beside(), held).map(drop)
}

/// 処理の関数の後始末: 消えた Direct3D 11 の装置に付いていたゲストのオブジェクトを放してから、`reply` を返す。
///
/// # 契約
/// - 拒む: 値を返さない関数が装置を消したなら `End`
/// - 後: 放す物が無ければ `reply` のまま
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Reply) -> Result<Reply, End>)]
pub(crate) fn settle(ctx: &mut Ctx<'_, '_, D2d1>, reply: Reply) -> Result<Reply, End> {
    private::settle(&mut ctx.beside(), reply)
}

/// ビットマップにする面の資源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Surface {
    /// 資源の番号。
    pub(super) id: Id,
    /// 画素の幅と高さ。
    pub(super) pixels: [u32; 2],
    /// DXGI_FORMAT。
    pub(super) format: u32,
    /// 結び付け (D3D11_BIND_FLAG)。
    pub(super) bind: u32,
}

/// IDXGISurface のポインタ `surface` の資源。`source` は Direct2D の装置の元の Direct3D 11 の装置。
///
/// # 契約
/// - 拒む: 資源の IDXGISurface でないポインタ、`source` でない装置の面、1 段 1 枚で標本 1 つの DEFAULT の
///   CPU の触れない 2D のテクスチャでない資源は `End`
/// - 後: 資源の番号と大きさと形式と結び付け。鎖の裏の面も他の面と同じ @test(sake::guests d2dsurface::the_default_host_matches_windows) @test(sake::guests d2dchain::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, ComObject, Option<Id>) -> Result<Surface, End>)]
pub(super) fn surface(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, surface: ComObject, source: Option<Id>) -> Result<Surface, End> {
    let beside = ctx.beside();
    let dxgi = beside.dll();
    let id = dxgi.id(api, surface.0)?;
    let held = dxgi.object(id)?;
    if held.shown(Face::DxgiSurface) != Some(surface.0) {
        return Err(unsupported(api, D2d1Case::NotSurface));
    }
    let resource = dxgi.resource(api, surface.0)?.1;
    if source != Some(dxgi.device_of(id)?) {
        return Err(unsupported(api, D2d1Case::ForeignSurface));
    }
    let plain = resource.shape == Shape::Plane && resource.mips == 1 && resource.array == 1 && resource.samples == 1;
    let kept = resource.usage == Usage::Default && resource.cpu == 0 && resource.misc == 0;
    match resource.desc.as_slice() {
        [width, height, ..] if plain && kept => Ok(Surface { id, pixels: [*width, *height], format: resource.format, bind: resource.bind }),
        _ => Err(unsupported(api, D2d1Case::UnmeasuredSurface)),
    }
}

/// IDXGISurface のポインタ `surface` を持つ Direct3D 11 の装置の番号。
///
/// # 契約
/// - 拒む: dxgi のオブジェクトのポインタでなければ `End`。D3D11_CREATE_DEVICE_BGRA_SUPPORT の無い装置は `Ok(None)`
/// - 後: 装置の番号 @test(sake::guests d2dstraight::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, ComObject) -> Result<Option<Id>, End>)]
pub(super) fn surface_source(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, surface: ComObject) -> Result<Option<Id>, End> {
    let beside = ctx.beside();
    let dxgi = beside.dll();
    let device = dxgi.device_of(dxgi.id(api, surface.0)?)?;
    match &dxgi.object(device)?.kind {
        Kind::Device(held) => Ok(held.draws_bgra().then_some(device)),
        Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Child(_) => Err(unsupported(api, D2d1Case::NotSurface)),
    }
}

/// 面の資源 `id` の参照を一つ増やして、IDXGISurface のポインタを返す。
///
/// # 契約
/// - 拒む: 資源が無いか、数か COM の区画が尽きれば `End`
/// - 後: 見せる参照が一つ多い、面のポインタ @test(sake::guests d2dsurface::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で区画を作れずに止まる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Id) -> Result<u32, End>)]
pub(super) fn hand_surface(ctx: &mut Ctx<'_, '_, D2d1>, id: Id) -> Result<u32, End> {
    let mut beside = ctx.beside();
    beside.dll_mut().retain(id)?;
    object::face(&mut beside, id, Face::DxgiSurface)
}

/// Direct3D 11 の装置 `device` に、中身が 0 の `pixels` の大きさの面を作り、ビットマップの持つ参照を付ける。
///
/// # 契約
/// - 拒む: 作れない大きさか形式、数があふれれば `End`
/// - 後: 参照 [`SURFACE_REFS`] の新しい資源の番号 @test(sake::guests d2dswitch::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 置いた後で参照を増やせずに止まる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Id, [u32; _], u32) -> Result<Id, End>)]
pub(super) fn own_surface(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, device: Id, pixels: [u32; 2], format: u32) -> Result<Id, End> {
    let resource = back_buffer(pixels, format).map_err(|_| unsupported(api, D2d1Case::HugeImage))?;
    let mut beside = ctx.beside();
    let id = place(beside.dll_mut(), Kind::Child(Child::Resource(Box::new(resource))), vec![device], Vec::new())?;
    for _ in 0..SURFACE_REFS {
        beside.dll_mut().retain(id)?;
    }
    Ok(id)
}

/// 面の資源の、行の歩幅。
fn pitch(resource: &Resource) -> Result<u32, End> {
    resource.part(0).map(|part| part.level.row).ok_or(state("面の段"))
}

/// 面の資源 `id` の画素を `image` (同じ大きさの 4 バイトの形式) に写す。
///
/// # 契約
/// - 前: `image` は面の大きさと形式 @caller
/// - 拒む: 読めなければ `End`
/// - 後: `image` は面の今の画素 @test(sake::guests d2dswitch::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Id, &mut Image) -> Result<(), End>)]
pub(super) fn load_pixels(ctx: &mut Ctx<'_, '_, D2d1>, id: Id, image: &mut Image) -> Result<(), End> {
    let mut beside = ctx.beside();
    let row = pitch(beside.dll().resource_of(id)?)?;
    let [width, height] = image.pixels();
    let wide = Pitch(4).offset(width);
    for y in 0..height {
        let bytes = store::read(&mut beside, id, Pitch(row).offset(y), wide)?;
        image.put_row(Point { x: 0, y }, &bytes);
    }
    Ok(())
}

/// [`load_pixels`] の逆。
///
/// # 契約
/// - 前: `image` は面の大きさと形式 @caller
/// - 拒む: 書けなければ `End`
/// - 後: 面の画素は `image` @test(sake::guests d2dswitch::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Id, &Image) -> Result<(), End>)]
pub(super) fn store_pixels(ctx: &mut Ctx<'_, '_, D2d1>, id: Id, image: &Image) -> Result<(), End> {
    let mut beside = ctx.beside();
    let row = pitch(beside.dll().resource_of(id)?)?;
    let [width, height] = image.pixels();
    for y in 0..height {
        let bytes = image.row(Point { x: 0, y }, width).ok_or(state("面の画素の行"))?;
        store::write(&mut beside, id, Pitch(row).offset(y), bytes)?;
    }
    Ok(())
}

/// `dc` が DC か。
///
/// # 契約
/// - 後: gdi32 の DC なら `true` @test(sake::guests d2ddc::the_default_host_matches_windows)
pub(super) fn is_dc(ctx: &Ctx<'_, '_, D2d1>, dc: u32) -> bool {
    ctx.under().gdi.dc_ref(Hgdi(dc)).is_some()
}

/// DC `dc` の論理の座標から装置の座標への平行移動。
///
/// # 契約
/// - 拒む: DC でないか、平行移動でない座標か、向きを変えた DC は `UnmeasuredTarget`
/// - 後: 足す量 @test(sake::guests d2ddc::the_default_host_matches_windows)
pub(super) fn dc_shift(ctx: &Ctx<'_, '_, D2d1>, api: &'static str, dc: u32) -> Result<Point<i64>, End> {
    let state = ctx.under().gdi.dc_ref(Hgdi(dc)).filter(|state| state.attributes.layout == 0);
    state.and_then(|state| state.place().map().shift()).ok_or(unsupported(api, D2d1Case::UnmeasuredTarget))
}

/// DC `dc` の描く画素を借りる。
///
/// # 契約
/// - 拒む: gdi32 が描けない DC と、32 ビットの色でない面は `End`
/// - 後: 画素と塗ってよい所 @test(sake::guests d2ddc::the_default_host_matches_windows)
fn lent(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, dc: u32) -> Result<Lent, End> {
    let lent = sake_gdi32::draw::lend(&ctx.on::<Gdi>(), api, Sheet::Dc(Hgdi(dc)))?;
    if lent.colored() { Ok(lent) } else { Err(unsupported(api, D2d1Case::UnmeasuredTarget)) }
}

/// DC `dc` の面の大きさ。
///
/// # 契約
/// - 拒む: [`lent`] の拒むもの
/// - 後: 面の幅と高さ @test(sake::guests d2ddc::the_default_host_matches_windows)
pub(super) fn dc_size(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, dc: u32) -> Result<Size<u32>, End> {
    let sheet = Sheet::Dc(Hgdi(dc));
    sake_gdi32::draw::lend(&ctx.on::<Gdi>(), api, sheet).map(|lent| lent.size())
}

/// DC `dc` の塗ってよい所の、左、上、右、下。
///
/// # 契約
/// - 拒む: [`lent`] の拒むもの
/// - 後: 重ならない長方形 @test(sake::guests d2ddc::the_default_host_matches_windows)
pub(super) fn dc_clip(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, dc: u32) -> Result<Vec<Rect<i64>>, End> {
    let lent = lent(ctx, api, dc)?;
    Ok(lent.clip().iter().map(|area| Rect { left: area.left, top: area.top, right: area.right, bottom: area.bottom }).collect())
}

/// DC `dc` の面の行 `rows` の画素。
///
/// # 契約
/// - 拒む: [`lent`] と [`Lent::read`] の拒むもの
/// - 後: 幅 × 行の数の画素の値 @test(sake::guests d2ddc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(super) fn read_dc(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, dc: u32, rows: Range<u32>) -> Result<Vec<u32>, End> {
    let lent = lent(ctx, api, dc)?;
    lent.read(&mut ctx.on::<Gdi>(), rows)
}

/// DC `dc` の面の行 `rows` を `values` にする。
///
/// # 契約
/// - 拒む: [`lent`] と [`Lent::write`] の拒むもの
/// - 後: [`Lent::write`] の結果 @test(sake::guests d2ddc::the_default_host_matches_windows)
pub(super) fn write_dc(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, dc: u32, rows: Range<u32>, values: &[u32]) -> Result<(), End> {
    let lent = lent(ctx, api, dc)?;
    lent.write(&mut ctx.on::<Gdi>(), rows, values)
}
