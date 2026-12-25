//! d2d1 が他の DLL に頼むこと。d2d1 の処理の関数が自分の状態 ([`super::D2d1`]) の外へ手を伸ばすのは、ここの関数を通すときだけ
//!。

use super::D2d1;
use sake::end::End;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use crate::d2d1::cases::D2d1Case;
use crate::d3d11::resource::{Shape, Usage};
use crate::dxgi::object::{self, Face, Id, Kind};
use sake::win::api::unsupported;
use crate::dxgi::private;
use sake::win::state;
use sake::win::args::Hwnd;

/// ウィンドウ `hwnd` のクライアント領域の大きさ (user32 のウィンドウの表)。無ければ `None`。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `None`
/// - 後: 今あるウィンドウのクライアント領域の幅と高さ @test(sake::guests d2dtarget::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn client_size(ctx: &Ctx<'_, '_, D2d1>, hwnd: u32) -> Option<[u32; 2]> {
    let (width, height) = ctx.under().user.window(hwnd)?.client().size();
    Some([width, height])
}

/// ウィンドウ `hwnd` があって見えているか。
///
/// # 契約
/// - 後: 今ある、見えているウィンドウなら `true` @test(sake::guests d2dtarget::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn window_shown(ctx: &Ctx<'_, '_, D2d1>, hwnd: u32) -> bool {
    ctx.under().user.window(hwnd).is_some_and(sake_user32::Window::visible)
}

/// ウィンドウ `hwnd` のクライアント領域の画素を `pixels` にしてホストへ見せる。
///
/// # 契約
/// - 前: `pixels` はクライアント領域の大きさの、青・緑・赤・0 の並び @caller
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: 見えていれば面は `pixels`。見えていなければ何も変わらない @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を書き換えた後でホストへ見せる途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, Vec<u8>) -> Result<(), End>)]
pub(super) fn show_on_window(ctx: &mut Ctx<'_, '_, D2d1>, hwnd: u32, pixels: Vec<u8>) -> Result<(), End> {
    if !ctx.under().user.window(hwnd).ok_or(state("画素を見せるウィンドウが無い"))?.visible() {
        return Ok(());
    }
    let (_, desk, _, env) = ctx.layers();
    desk.gdi.windows.draw_over(env, Hwnd(hwnd), |surface| {
        *surface = pixels;
        Ok(())
    })
}

/// Direct2D と分け合える Direct3D 11 の装置 `device` の番号 (dxgi のオブジェクトの表)。
///
/// # 契約
/// - 拒む: Direct3D 11 の装置のポインタでなければ `End`。D3D11_CREATE_DEVICE_BGRA_SUPPORT の無い装置は `Ok(None)`
/// - 後: 装置の番号 @test(sake::guests d2ddevice::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で区画を返す途中で止まる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Id) -> Result<(), End>)]
pub(super) fn return_reference(ctx: &mut Ctx<'_, '_, D2d1>, held: Id) -> Result<(), End> {
    object::release(&mut ctx.beside(), held).map(drop)
}

/// 処理の関数の後始末: 消えた Direct3D 11 の装置に付いていたゲストのオブジェクトを放してから、`reply` を返す。
///
/// # 契約
/// - 拒む: 値を返さない関数が装置を消したなら `End`
/// - 後: 放す物が無ければ `reply` のまま
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 放す途中で止まる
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
/// - 拒む: 資源の IDXGISurface でないポインタ、鎖の裏の面、`source` でない装置の面、1 段 1 枚で標本 1 つの DEFAULT の
///   CPU の触れない 2D のテクスチャでない資源は `End`
/// - 後: 資源の番号と大きさと形式と結び付け @test(sake::guests d2dsurface::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
    if matches!(dxgi.object(dxgi.parent(id)?)?.kind, Kind::SwapChain(_)) {
        return Err(unsupported(api, D2d1Case::ChainSurface));
    }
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

/// 面の資源 `id` の参照を一つ増やして、IDXGISurface のポインタを返す。
///
/// # 契約
/// - 拒む: 資源が無いか、数か COM の区画が尽きれば `End`
/// - 後: 見せる参照が一つ多い、面のポインタ @test(sake::guests d2dsurface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で区画を作れずに止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Id) -> Result<u32, End>)]
pub(super) fn hand_surface(ctx: &mut Ctx<'_, '_, D2d1>, id: Id) -> Result<u32, End> {
    let mut beside = ctx.beside();
    beside.dll_mut().retain(id)?;
    object::face(&mut beside, id, Face::DxgiSurface)
}
