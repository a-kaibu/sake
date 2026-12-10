//! IDirect3D7 — Direct3D 7 のインターフェイス。装置の列挙 (EnumDevices) を実装する。
//!
//! 列挙する装置と D3DDEVICEDESC7 (caps) はこのマシンの実機測定 (target/handoff/d3d7enum-measure.txt)。
//! RGB Emulation はマシンに依らず、HAL・T&L HAL はハードウェアに依る値で、sake は測定したマシンの
//! ふるまいを真似る。呼び返しはゲストの手続きで、装置ごとに順に呼び、0 (D3DENUMRET_CANCEL) でなければ
//! 次へ進む。

use kome::ThreadId;

use super::api::{DD_OK, adopt, new_object, read_in, retain, surface, write_out, drop_ref};
use super::blit::{self, Rect};
use super::blit::Format;
use super::raster::{self, Vertex, rasterize, vertex};
use super::tables::{DEVICES, GUID_HAL, GUID_RGB, GUID_TNL, STATE_DEFAULTS, FORMATS};
use super::surface::{read_band, write_band};
use super::{Device7 as Device7State, Kind};
use crate::end::End;
use crate::guest::{PAGE, align_up};
use crate::win::api::{At, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::{Env, Reply, Windows, state};

const API: &str = "IDirect3D7::EnumDevices";

/// `index` 番目の装置で呼び返しを呼ぶ。
///
/// # 契約
/// - 前: `index` は DEVICES の範囲
/// - 拒む: `index` が DEVICES の外なら `End` (前を破ったときだけ)
/// - 後: 装置の説明・名・caps とデータで呼び返しを呼び、続きは次の装置
/// - 変える: なし
/// - 失敗: 何も変えない
fn call_device(thread: ThreadId, target: u32, ctx: u32, index: usize) -> Result<Reply, End> {
    let dev = DEVICES.get(index).ok_or(state("列挙の装置の番号"))?;
    let args = vec![
        Arg::Block(dev.desc.to_vec()),
        Arg::Block(dev.name.to_vec()),
        Arg::Block(dev.caps.to_vec()),
        Arg::Value(ctx),
    ];
    let then = Then::D3dEnum { target, ctx, next: index.wrapping_add(1) };
    let _ = thread;
    Ok(Reply::Call(Callback { target, args, then }))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3D7 のオブジェクトでなければ `End`
/// - 後: 最初の装置で呼び返しを呼ぶ。装置が無ければ (ありえない) DD_OK
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn enum_devices(win: &mut Windows, _: &mut Env<'_>, at: At, [this, target, ctx]: [u32; 3]) -> Result<Reply, End> {
    let object = win.ddraw.objects.get(&this).ok_or(unsupported(API, "DirectDraw のオブジェクトでないポインタ"))?;
    if !matches!(object.kind, Kind::D3d7 { .. }) {
        return Err(unsupported(API, "IDirect3D7 のオブジェクトでないポインタ"));
    }
    call_device(at.thread, target, ctx, 0)
}

/// 呼び返しが戻った後。0 でなければ次の装置、0 か最後なら DD_OK。
///
/// # 契約
/// - 前: なし
/// - 拒む: `next` が DEVICES の外なら `End` (前を破ったときだけ)
/// - 後: 結果が 0 (D3DENUMRET_CANCEL) ならそこで止めて DD_OK、さもなければ次の装置を呼ぶか
///   (最後なら) DD_OK @test(sake::d3d7enum d3d7enum::the_d3d7enum_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::d3d7enum d3d7enum::the_d3d7enum_scenario_matches_windows)
pub fn returned(_win: &mut Windows, _env: &mut Env<'_>, thread: ThreadId, target: u32, ctx: u32, next: usize, result: u32) -> Result<Reply, End> {
    if result == 0 || next >= DEVICES.len() {
        return Ok(Reply::Return(DD_OK));
    }
    let _ = thread;
    call_device(thread, target, ctx, next)
}


/// 一つの形式で呼び返しを呼ぶ。
///
/// # 契約
/// - 前: `index` は FORMATS の中
/// - 拒む: `index` が外なら `End` (前を破ったときだけ)
/// - 後: 形式のブロックと ctx で呼び返しを呼ぶ
/// - 失敗: 何も変えない
fn call_format(thread: ThreadId, target: u32, ctx: u32, index: usize) -> Result<Reply, End> {
    let format = FORMATS.get(index).ok_or(state("列挙の形式の番号"))?;
    let args = vec![Arg::Block(format.to_vec()), Arg::Value(ctx)];
    let then = Then::D3dEnumFormats { target, ctx, next: index.wrapping_add(1) };
    let _ = thread;
    Ok(Reply::Call(Callback { target, args, then }))
}

const API_ENUM_FORMATS: &str = "IDirect3DDevice7::EnumTextureFormats";

/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`。呼び返しが NULL なら E_INVALIDARG
///   @test(sake::d3d7fmt d3d7fmt::the_d3d7fmt_scenario_matches_windows)
/// - 後: 最初の形式で呼び返しを呼ぶ @test(sake::d3d7fmt d3d7fmt::the_d3d7fmt_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn enum_texture_formats(win: &mut Windows, _: &mut Env<'_>, at: At, [this, target, ctx]: [u32; 3]) -> Result<Reply, End> {
    let _ = device7(win, API_ENUM_FORMATS, this)?;
    if target == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    call_format(at.thread, target, ctx, 0)
}

/// 呼び返しが戻った後。0 でなければ次の形式、0 か最後なら DD_OK。
///
/// # 契約
/// - 前: なし
/// - 拒む: `next` が FORMATS の外なら `End` (前を破ったときだけ)
/// - 後: 結果が 0 (D3DENUMRET_CANCEL) ならそこで止めて DD_OK、さもなければ次の形式を呼ぶか
///   (最後なら) DD_OK @test(sake::d3d7fmt d3d7fmt::the_d3d7fmt_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::d3d7fmt d3d7fmt::the_d3d7fmt_scenario_matches_windows)
pub fn returned_formats(_win: &mut Windows, _env: &mut Env<'_>, thread: ThreadId, target: u32, ctx: u32, next: usize, result: u32) -> Result<Reply, End> {
    if result == 0 || next >= FORMATS.len() {
        return Ok(Reply::Return(DD_OK));
    }
    call_format(thread, target, ctx, next)
}

const E_INVALIDARG: u32 = 0x8007_0057;

/// 実機: HAL・T&L HAL の装置はこのマシンでは作れない (d3d7dev.golden の dev-hal・dev-tnl)。
const DDERR_NO3D: u32 = 0x8876_02EB;

/// 実機: DDSCAPS_3DDEVICE の無い面では装置を作れない (d3d7dev.golden の dev-plain)。
const DDERR_INVALIDSURFACETYPE: u32 = 0x8876_0064;

/// IDirect3DDevice7 のオブジェクトを読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`
/// - 後: 装置の状態への参照
/// - 失敗: 何も変えない
pub(super) fn device7<'a>(win: &'a Windows, api: &'static str, this: u32) -> Result<&'a Device7State, End> {
    match win.ddraw.objects.get(&this).map(|object| &object.kind) {
        Some(Kind::Device7(state)) => Ok(state),
        Some(_) => Err(unsupported(api, "IDirect3DDevice7 のオブジェクトでないポインタ")),
        None => Err(unsupported(api, "DirectDraw のオブジェクトでないポインタ")),
    }
}

/// IDirect3DDevice7 のオブジェクトを書き換える。
///
/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`
/// - 後: 装置の状態への可変の参照
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn device7_mut<'a>(win: &'a mut Windows, api: &'static str, this: u32) -> Result<&'a mut Device7State, End> {
    match win.ddraw.objects.get_mut(&this).map(|object| &mut object.kind) {
        Some(Kind::Device7(state)) => Ok(state),
        Some(_) => Err(unsupported(api, "IDirect3DDevice7 のオブジェクトでないポインタ")),
        None => Err(unsupported(api, "DirectDraw のオブジェクトでないポインタ")),
    }
}

/// IDirect3D7 のオブジェクトが持つ DirectDraw の装置の番号。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw のオブジェクトでない、または IDirect3D7 のオブジェクトでないなら `End`
/// - 後: DirectDraw の装置の番号
/// - 変える: なし
/// - 失敗: 何も変えない
fn d3d7_device(win: &Windows, api: &'static str, this: u32) -> Result<u32, End> {
    match win.ddraw.objects.get(&this).map(|object| &object.kind) {
        Some(Kind::D3d7 { device }) => Ok(*device),
        Some(_) => Err(unsupported(api, "IDirect3D7 のオブジェクトでないポインタ")),
        None => Err(unsupported(api, "DirectDraw のオブジェクトでないポインタ")),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3D7 のオブジェクトでない、読めない GUID、描画先が DirectDraw のオブジェクトでない、
///   書けない出力先なら `End`。知らない GUID は E_INVALIDARG、HAL・T&L HAL は DDERR_NO3D、
///   DDSCAPS_3DDEVICE の無い面は DDERR_INVALIDSURFACETYPE
/// - 後: 面を描画先に持ちレンダーステートを既定にした装置を参照の数 1 で作り、面と IDirect3D7 の参照を
///   一つずつ増やして DirectDraw の子に数え、その番地を書いて DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 装置を作った後で書けずに止まる
/// - 順序: 面と IDirect3D7 の参照を増やしてから装置を作り、子に数え、番地を書く
pub(super) fn create_device(win: &mut Windows, env: &mut Env<'_>, _: At, [this, guid, surface, out]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::CreateDevice";
    let device = d3d7_device(win, API, this)?;
    let wanted = read_in(win, env, API, guid, 16)?;
    if wanted == GUID_HAL || wanted == GUID_TNL {
        // 実機: HAL・T&L HAL の装置はこのマシンでは作れない (測定マシンは古いハードウェアの加速を持たない)。
        return Ok(Reply::Return(DDERR_NO3D));
    }
    if wanted != GUID_RGB {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let surface_d3d = match win.ddraw.objects.get(&surface).map(|object| &object.kind) {
        Some(Kind::Surface(target)) => target.d3d,
        Some(_) => return Err(unsupported(API, "DirectDraw の面でないポインタ")),
        None => return Err(unsupported(API, "DirectDraw のオブジェクトでないポインタ")),
    };
    if !surface_d3d {
        return Ok(Reply::Return(DDERR_INVALIDSURFACETYPE));
    }
    retain(win, API, surface)?;
    retain(win, API, this)?;
    let states = core::array::from_fn(|index| STATE_DEFAULTS.get(index).copied().flatten().unwrap_or(0));
    let viewport = initial_viewport(win, surface);
    let transforms = identity_transforms();
    let kind = Kind::Device7(Box::new(Device7State { device, surface, states, in_scene: false, viewport, transforms, textures: Vec::new(), texstates: Vec::new(), material: [0; 17], lights: Vec::new() }));
    let addr = new_object(win, env, &super::vtables::IDIRECT3DDEVICE7, kind)?;
    adopt(win, API, device)?;
    write_out(win, env, API, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: 有効なステートなら書いて DD_OK。無効なステートは E_INVALIDARG、256 以上は何もせず DD_OK
///   (d3d7dev.golden の set999)
/// - 変える: win
/// - 失敗: 何も変えない
pub(super) fn set_render_state(win: &mut Windows, _: &mut Env<'_>, _: At, [this, st, value]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetRenderState";
    let index = usize::try_from(st).unwrap_or(usize::MAX);
    if index >= 256 {
        // 実機: 表より大きいステートへの書き込みは無視して DD_OK (d3d7dev.golden の set999)。
        device7(win, API, this)?;
        return Ok(Reply::Return(DD_OK));
    }
    if STATE_DEFAULTS.get(index).copied().flatten().is_none() {
        device7(win, API, this)?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let slot = device7_mut(win, API, this)?.states.get_mut(index).ok_or(state("レンダーステートの番号"))?;
    *slot = value;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: 有効なステートなら値を書いて DD_OK。無効なステートと 256 以上は E_INVALIDARG
///   (d3d7dev.golden の rgb rs*) @test(sake::d3d7dev d3d7dev::the_d3d7dev_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 出力先の検査で止まると値は残る
pub(super) fn get_render_state(win: &mut Windows, env: &mut Env<'_>, _: At, [this, st, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetRenderState";
    let index = usize::try_from(st).unwrap_or(usize::MAX);
    if index >= 256 || STATE_DEFAULTS.get(index).copied().flatten().is_none() {
        device7(win, API, this)?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let value = device7(win, API, this)?.states.get(index).copied().ok_or(state("レンダーステートの番号"))?;
    write_out(win, env, API, out, &value.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: シーンの外ならシーンに入って DD_OK。シーンの中なら D3DERR_SCENE_IN_SCENE
///   (d3d7draw.golden の beginscene-twice) @test(sake::d3d7draw d3d7draw::the_d3d7draw_scenario_matches_windows)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn begin_scene(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::BeginScene";
    const D3DERR_SCENE_IN_SCENE: u32 = 0x8876_02f8;
    let dev = device7_mut(win, API, this)?;
    if dev.in_scene {
        return Ok(Reply::Return(D3DERR_SCENE_IN_SCENE));
    }
    dev.in_scene = true;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: シーンの中ならシーンを出て DD_OK。シーンの外なら D3DERR_SCENE_NOT_IN_SCENE
///   (d3d7draw.golden の endscene-outside) @test(sake::d3d7draw d3d7draw::the_d3d7draw_scenario_matches_windows)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn end_scene(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::EndScene";
    const D3DERR_SCENE_NOT_IN_SCENE: u32 = 0x8876_02f9;
    let dev = device7_mut(win, API, this)?;
    if !dev.in_scene {
        return Ok(Reply::Return(D3DERR_SCENE_NOT_IN_SCENE));
    }
    dev.in_scene = false;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: 描画先の面の参照を一つ増やして書き、DD_OK (d3d7draw.golden の getrt) @test(sake::d3d7draw d3d7draw::the_d3d7draw_scenario_matches_windows)
/// - 変える: env, win.ddraw
/// - 失敗: 変えうる env
pub(super) fn get_render_target(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetRenderTarget";
    let target = device7(win, API, this)?.surface;
    retain(win, API, target)?;
    write_out(win, env, API, out, &target.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}


/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: D3DDEVICEDESC7 の 236 バイトを書く — このマシンで作れるのは RGB Emulation だけ
///   なので RGB の caps (d3d7rt.golden — 列挙の caps と同じ) @test(sake::d3d7rt d3d7rt::the_d3d7rt_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書き込みの途中で止まりうる
pub(super) fn get_device_caps(win: &mut Windows, env: &mut Env<'_>, _: At, [this, caps]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetCaps";
    let _ = device7(win, API, this)?;
    write_out(win, env, API, caps, super::tables::RGB_CAPS)?;
    Ok(Reply::Return(DD_OK))
}


/// 装置を作ったときのビューポート — 描画先いっぱいで z は 0 から 1 (d3d7vp.golden の vp)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 面の幅と高さのビューポート (面が無ければ 0)
fn initial_viewport(win: &Windows, target: u32) -> [u32; 6] {
    let Some(Kind::Surface(surface)) = win.ddraw.objects.get(&target).map(|object| &object.kind) else {
        return [0, 0, 0, 0, 0, 0x3F80_0000];
    };
    [0, 0, surface.plane.width(), surface.plane.height(), 0, 0x3F80_0000]
}

/// 単位行列の並び (種類 1 から 6。0 は使わないが単位で埋める)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 7 個の単位行列
fn identity_transforms() -> [[u32; 16]; 7] {
    let mut transforms = [[0u32; 16]; 7];
    for slot in transforms.iter_mut() {
        slot[0] = 0x3F80_0000;
        slot[5] = 0x3F80_0000;
        slot[10] = 0x3F80_0000;
        slot[15] = 0x3F80_0000;
    }
    transforms
}

const E_INVALIDARG_VP: u32 = 0x8007_0057;

/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: ビューポート (x・y・幅・高さ・minz・maxz) の 24 バイトを書く
///   (d3d7vp.golden) @test(sake::d3d7vp d3d7vp::the_d3d7vp_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書き込みの途中で止まりうる
pub(super) fn get_viewport(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetViewport";
    let viewport = device7(win, API, this)?.viewport;
    let mut bytes = Vec::with_capacity(24);
    for value in viewport {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    write_out(win, env, API, out, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、読めない入力なら `End`
/// - 後: NULL なら E_INVALIDARG。x・y・幅・高さが描画先からはみ出す (幅・高さ 0 は入る) なら
///   E_INVALIDARG。さもなければビューポートを写す
///   (d3d7vp.golden) @test(sake::d3d7vp d3d7vp::the_d3d7vp_scenario_matches_windows)
/// - 変える: win.ddraw, env
/// - 失敗: 変えうる env
pub(super) fn set_viewport(win: &mut Windows, env: &mut Env<'_>, _: At, [this, viewport]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetViewport";
    let _ = device7(win, API, this)?;
    if viewport == 0 {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    let bytes = read_in(win, env, API, viewport, 24)?;
    let mut values = [0u32; 6];
    for (slot, chunk) in values.iter_mut().zip(bytes.as_chunks::<4>().0.iter()) {
        *slot = u32::from_le_bytes(*chunk);
    }
    let target = device7(win, API, this)?.surface;
    let plane = surface(win, API, target)?.plane;
    let fits = u64::from(values[0]).wrapping_add(u64::from(values[2])) <= u64::from(plane.width())
        && u64::from(values[1]).wrapping_add(u64::from(values[3])) <= u64::from(plane.height());
    if !fits {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    device7_mut(win, API, this)?.viewport = values;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、読めない入力なら `End`
/// - 後: 種類 1 から 6 なら行列を写す。どんな種類でも DD_OK (実機は未知の種類の書き込みを
///   拒まない — d3d7vp.golden の settr-99・settr-0・settr-256)
///   @test(sake::d3d7vp d3d7vp::the_d3d7vp_scenario_matches_windows)
/// - 変える: win.ddraw, env
/// - 失敗: 変えうる env
pub(super) fn set_transform(win: &mut Windows, env: &mut Env<'_>, _: At, [this, st, matrix]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetTransform";
    let _ = device7(win, API, this)?;
    let bytes = read_in(win, env, API, matrix, 64)?;
    let mut values = [0u32; 16];
    for (slot, chunk) in values.iter_mut().zip(bytes.as_chunks::<4>().0.iter()) {
        *slot = u32::from_le_bytes(*chunk);
    }
    if (1..=6).contains(&st)
        && let Some(slot) = device7_mut(win, API, this)?.transforms.get_mut(usize::try_from(st).unwrap_or(usize::MAX))
    {
        *slot = values;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: 種類 1 から 6 なら行列 (ビットそのまま — 正規化しない) を書いて DD_OK、それ以外の
///   種類なら E_INVALIDARG (d3d7vp.golden) @test(sake::d3d7vp d3d7vp::the_d3d7vp_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書き込みの途中で止まりうる
pub(super) fn get_transform(win: &mut Windows, env: &mut Env<'_>, _: At, [this, st, matrix]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetTransform";
    let _ = device7(win, API, this)?;
    if !(1..=6).contains(&st) {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    let values = *device7(win, API, this)?.transforms.get(usize::try_from(st).unwrap_or(usize::MAX)).ok_or(state("変換の種類の番号"))?;
    let mut bytes = Vec::with_capacity(64);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    write_out(win, env, API, matrix, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、読めない入力なら `End`、
///   NULL の行列なら `End` (実機はクラッシュする)
/// - 後: 種類 1 から 6 なら行列を 引数×現在 の積で更新して DD_OK (積は逐次に単精度で丸める —
///   実機: d3d7xform.golden で全 16 要素がビット一致)。それ以外の種類は E_INVALIDARG。
///   単位行列との積は元のビットのまま
/// - 変える: win.ddraw, env
/// - 失敗: 変えうる env
pub(super) fn multiply_transform(win: &mut Windows, env: &mut Env<'_>, _: At, [this, st, matrix]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::MultiplyTransform";
    const E_INVALIDARG: u32 = 0x8007_0057;
    if matrix == 0 {
        return Err(unsupported(API, "NULL の行列"));
    }
    let _ = device7(win, API, this)?;
    if !(1..=6).contains(&st) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let bytes = read_in(win, env, API, matrix, 64)?;
    let mut arg = [0u32; 16];
    for (slot, chunk) in arg.iter_mut().zip(bytes.as_chunks::<4>().0.iter()) {
        *slot = u32::from_le_bytes(*chunk);
    }
    let dev = device7_mut(win, API, this)?;
    let Some(cur) = dev.transforms.get_mut(usize::try_from(st).unwrap_or(usize::MAX)) else {
        return Ok(Reply::Return(E_INVALIDARG));
    };
    // 積は 引数×現在 — 各演算を単精度で丸めながら左から順に足す (実機: d3d7xform.golden。
    // 拡張精度の蓄積ではない — 16 要素全部が逐次丸めでだけ一致する)
    let current = *cur;
    let mut collected = Vec::with_capacity(16);
    for row in arg.as_chunks::<4>().0 {
        for j in 0..4usize {
            let mut acc = 0.0f32;
            let column = current.iter().skip(j).step_by(4);
            for (a, c) in row.iter().zip(column) {
                acc += f32::from_bits(*a) * f32::from_bits(*c);
            }
            collected.push(acc.to_bits());
        }
    }
    let mut out = [0u32; 16];
    for (slot, value) in out.iter_mut().zip(collected.iter()) {
        *slot = *value;
    }
    *cur = out;
    Ok(Reply::Return(DD_OK))
}

/// 実機: NULL の描画先 (d3d7rt.golden の setrt-null)。
const DDERR_SETRT_NULL: u32 = 0x8876_0082;

/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`。面が DirectDraw の
///   オブジェクトでなければ `End`
/// - 後: NULL なら 0x88760082、DDSCAPS_3DDEVICE の無い面なら DDERR_INVALIDSURFACETYPE。
///   さもなければ描画先を差し替える — フラグは見ない (実機は 1 でも 99 でも DD_OK)。
///   新しい面に参照を一つ足し、古い面の参照を落とす
///   (d3d7rt.golden) @test(sake::d3d7rt d3d7rt::the_d3d7rt_scenario_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 新しい面の参照を足した後で古い面を落とす途中で止まりうる
pub(super) fn set_render_target(win: &mut Windows, env: &mut Env<'_>, at: At, [this, surface, _flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetRenderTarget";
    let _ = device7(win, API, this)?;
    if surface == 0 {
        return Ok(Reply::Return(DDERR_SETRT_NULL));
    }
    let surface_d3d = match win.ddraw.objects.get(&surface).map(|object| &object.kind) {
        Some(Kind::Surface(state)) => state.d3d,
        Some(_) => return Err(unsupported(API, "面でないオブジェクト")),
        None => return Err(unsupported(API, "DirectDraw のオブジェクトでないポインタ")),
    };
    if !surface_d3d {
        return Ok(Reply::Return(DDERR_INVALIDSURFACETYPE));
    }
    retain(win, API, surface)?;
    let old = device7_mut(win, API, this)?.surface;
    device7_mut(win, API, this)?.surface = surface;
    let _ = drop_ref(win, env, old)?;
    let _ = at;
    Ok(Reply::Return(DD_OK))
}

/// FVF の頂点一つの大きさ (バイト)。位置は XYZ (0x2) が 12・XYZRHW (0x4) が 16、
/// NORMAL (0x10) は 12・DIFFUSE (0x40) は 4・SPECULAR (0x80) は 4、テクスチャは組ごとに 8。
/// 分からない位置の形は 0 とする (実機は FVF 0 のバッファも作れる — d3d7vb.golden の cvb-fvf0)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: その FVF の頂点の大きさ
/// - 変える: なし
/// - 失敗: 何も変えない
fn fvf_stride(fvf: u32) -> u32 {
    let position: u32 = match fvf & 0x0e {
        0x02 => 12,
        0x04 => 16,
        _ => 0,
    };
    let normal: u32 = if fvf & 0x10 != 0 { 12 } else { 0 };
    let diffuse: u32 = if fvf & 0x40 != 0 { 4 } else { 0 };
    let specular: u32 = if fvf & 0x80 != 0 { 4 } else { 0 };
    let textures = fvf.checked_shr(8).unwrap_or(0) & 0x0f;
    position
        .saturating_add(normal)
        .saturating_add(diffuse)
        .saturating_add(specular)
        .saturating_add(textures.saturating_mul(8))
}

/// IDirect3DVertexBuffer7 のオブジェクトの状態。
///
/// # 契約
/// - 前: なし
/// - 拒む: Direct3D の頂点バッファでなければ `End`
/// - 後: そのバッファの状態
/// - 失敗: 何も変えない
fn vertex_buffer<'a>(win: &'a Windows, api: &'static str, this: u32) -> Result<&'a super::VertexBuffer7, End> {
    match win.ddraw.objects.get(&this).map(|object| &object.kind) {
        Some(Kind::VertexBuffer7(state)) => Ok(state),
        Some(_) => Err(unsupported(api, "IDirect3DVertexBuffer7 のオブジェクトでないポインタ")),
        None => Err(unsupported(api, "DirectDraw のオブジェクトでないポインタ")),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3D7 のオブジェクトでない、読めない desc、作れないメモリなら `End`
/// - 後: 頂点バッファを参照の数 2 で作って番地を書く。頂点の数 0 は E_INVALIDARG、FVF 0・大きすぎる desc も
///   通る (実機: d3d7vb.golden)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 作る途中で止まる。オブジェクトは覚えない
/// - 順序: メモリを用意してからオブジェクトを覚える
pub(super) fn create_vertex_buffer(win: &mut Windows, env: &mut Env<'_>, _: At, [this, desc, out, unused]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::CreateVertexBuffer";
    let device = d3d7_device(win, API, this)?;
    let bytes = read_in(win, env, API, desc, 16)?;
    let numverts = crate::win::api::le_i32_at(&bytes, 3).cast_unsigned();
    let fvf = crate::win::api::le_i32_at(&bytes, 2).cast_unsigned();
    if numverts == 0 {
        return Ok(Reply::Return(E_INVALIDARG_VB));
    }
    let stride = fvf_stride(fvf);
    let size = stride.checked_mul(numverts).ok_or(unsupported(API, "大きすぎる頂点バッファ"))?;
    let reserved = align_up(size.max(1), PAGE).ok_or(unsupported(API, "大きすぎる頂点バッファ"))?;
    let base = win.allocate(env, reserved, crate::win::vm::Origin::Surface)?.map_err(End::Limit)?;
    let kind = Kind::VertexBuffer7(super::VertexBuffer7 { device, fvf, numverts, memory: base.get() });
    let addr = new_object(win, env, &super::vtables::IDIRECT3DVERTEXBUFFER7, kind)?;
    // 実機: 頂点バッファは作られた時点で参照の数が 2 (d3d7vb.golden — AddRef は 3 を返す)。
    retain(win, API, addr)?;
    adopt(win, API, device)?;
    write_out(win, env, API, out, &addr.to_le_bytes())?;
    let _ = unused;
    Ok(Reply::Return(DD_OK))
}

const E_INVALIDARG_VB: u32 = 0x8007_0057;

/// # 契約
/// - 前: なし
/// - 拒む: 頂点バッファでない、書けない出力なら `End`
/// - 後: バッファのメモリの番地と大きさ (頂点の数×大きさ) を書く。実機は重ねてロックしても
///   DD_OK (d3d7vb.golden の lock-twice) — 状態は持たない
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn vb_lock(win: &mut Windows, env: &mut Env<'_>, _: At, [this, flags, data, size]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::Lock";
    let vb = vertex_buffer(win, API, this)?;
    let memory = vb.memory;
    let total = fvf_stride(vb.fvf).saturating_mul(vb.numverts);
    write_out(win, env, API, data, &memory.to_le_bytes())?;
    write_out(win, env, API, size, &total.to_le_bytes())?;
    let _ = flags;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 頂点バッファでなければ `End`
/// - 後: なし — 実機はロックしていなくても DD_OK (d3d7vb.golden の unlock-bare)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn vb_unlock(win: &mut Windows, _env: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::Unlock";
    vertex_buffer(win, API, this)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 頂点バッファでない、書けない desc なら `End`
/// - 後: caps・fvf・頂点の数を書く — size は書かない (実機: d3d7vb.golden の getdesc、
///   0 のまま残る)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn vb_get_desc(win: &mut Windows, env: &mut Env<'_>, _: At, [this, desc]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::GetVertexBufferDesc";
    let vb = vertex_buffer(win, API, this)?;
    let mut bytes = [0u8; 12];
    let fields = [0u32, vb.fvf, vb.numverts];
    for (chunk, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(fields.iter()) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    let addr = desc.checked_add(4).ok_or(state("desc の番地"))?;
    write_out(win, env, API, addr, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// 頂点バッファの描画に入る前の検査の結果。
enum VbDraw {
    /// 描ける: (頂点の数, メモリの番地)。
    Ready(u32, u32),
    /// すぐ返す HRESULT。
    Reply(u32),
}

/// 頂点バッファの描画に共通の検査。`items` は頂点か索引の数。
///
/// # 契約
/// - 前: なし
/// - 拒む: 装置か頂点バッファの種類が違う、NULL のバッファ、D3DFVF_TLVERTEX でないなら `End`
/// - 後: 描けるならバッファの値。未知の種類は E_FAIL、数 0 は DD_OK
/// - 変える: なし
/// - 失敗: 何も変えない
fn vb_draw_parts(win: &Windows, api: &'static str, this: u32, vb: u32, primtype: u32, items: u32) -> Result<VbDraw, End> {
    const D3DPT_LINELIST: u32 = 2;
    const D3DPT_LINESTRIP: u32 = 3;
    const D3DPT_TRIANGLELIST: u32 = 4;
    const D3DPT_TRIANGLESTRIP: u32 = 5;
    const D3DFVF_TLVERTEX: u32 = 0x1c4;
    const E_FAIL: u32 = 0x8000_4005;
    let _ = device7(win, api, this)?;
    if vb == 0 {
        return Err(unsupported(api, "NULL の頂点バッファ (実機はクラッシュする)"));
    }
    let buffer = vertex_buffer(win, api, vb)?;
    let (fvf, numverts, memory) = (buffer.fvf, buffer.numverts, buffer.memory);
    if primtype != D3DPT_TRIANGLELIST && primtype != D3DPT_TRIANGLESTRIP && primtype != D3DPT_LINELIST && primtype != D3DPT_LINESTRIP {
        return Ok(VbDraw::Reply(E_FAIL));
    }
    if items == 0 {
        return Ok(VbDraw::Reply(DD_OK));
    }
    if fvf != D3DFVF_TLVERTEX {
        return Err(unsupported(api, "D3DFVF_TLVERTEX でない頂点バッファの描画"));
    }
    Ok(VbDraw::Ready(numverts, memory))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、頂点バッファでないポインタ、
///   D3DFVF_TLVERTEX でないバッファ (描くとき)、読めない頂点なら `End`。NULL のバッファは
///   実機でクラッシュするので `End`
/// - 後: バッファの開始から数えた頂点で描く — DrawPrimitive と同じ規則。未知の種類は
///   E_FAIL (DrawPrimitive の DD_OK とは違う — d3d7vb.golden の drawvb-badtype)。
///   頂点の数 0 や範囲の外れも DD_OK で、はみ出す分は描かない
///   (d3d7vb.golden の drawvb-zero・drawvb-overrun)
/// - 変える: env, win
/// - 失敗: 変えうる env — 頂点の読み書きの途中で止まる
pub(super) fn draw_primitive_vb(win: &mut Windows, env: &mut Env<'_>, _: At, [this, primtype, vb, start, count, flags]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawPrimitiveVB";
    let (numverts, memory) = match vb_draw_parts(win, API, this, vb, primtype, count)? {
        VbDraw::Ready(numverts, memory) => (numverts, memory),
        VbDraw::Reply(code) => return Ok(Reply::Return(code)),
    };
    let available = numverts.saturating_sub(start);
    let drawing = count.min(available);
    if drawing == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    let first = memory.checked_add(start.checked_mul(32).ok_or(state("頂点の番号"))?).ok_or(state("頂点の番地"))?;
    let bytes_len = drawing.checked_mul(32).ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(win, env, API, first, bytes_len)?;
    let verts = parse_vertices(&bytes, drawing)?;
    let _ = flags;
    render(win, env, API, this, primtype, &verts)
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、頂点バッファでないポインタ、
///   D3DFVF_TLVERTEX でないバッファ (描くとき)、頂点の数を超える索引なら `End`。
///   NULL のバッファは実機でクラッシュするので `End`
/// - 後: 索引の示すバッファの頂点で描く — 索引はバッファの先頭からの絶対の位置。
///   未知の種類は E_FAIL。索引の数 0 は DD_OK (d3d7vb.golden)
/// - 変える: env, win
/// - 失敗: 変えうる env — 頂点か索引の読み書きの途中で止まる
pub(super) fn draw_indexed_primitive_vb(win: &mut Windows, env: &mut Env<'_>, _: At, [this, primtype, vb, start, count, indices, index_count, flags]: [u32; 8]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawIndexedPrimitiveVB";
    let (numverts, memory) = match vb_draw_parts(win, API, this, vb, primtype, index_count)? {
        VbDraw::Ready(numverts, memory) => (numverts, memory),
        VbDraw::Reply(code) => return Ok(Reply::Return(code)),
    };
    let bytes_len = numverts.checked_mul(32).ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(win, env, API, memory, bytes_len)?;
    let idx_len = index_count.checked_mul(2).ok_or(state("索引の大きさ"))?;
    let idx_bytes = read_in(win, env, API, indices, idx_len)?;
    let verts = parse_vertices(&bytes, numverts)?;
    let remapped = remap_by_indices(API, &idx_bytes, index_count, &verts)?;
    let _ = (start, count, flags);
    render(win, env, API, this, primtype, &remapped)
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、D3DCLEAR_TARGET・ZBUFFER・STENCIL 以外のフラグ、
///   ステンシルの消去、対応しない形式の描画先、読めない矩形なら `End`
/// - 後: フラグ 0 なら E_INVALIDARG、ZBUFFER (z の面は付かない) なら D3DERR_ZBUFFER_NOTPRESENT。
///   TARGET なら矩形の数だけ色で塗る — 数 0 は描画先の全体。矩形は面で切り詰める
///   (d3d7draw.golden) @test(sake::d3d7draw d3d7draw::the_d3d7draw_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 帯を読んだり書いたりする途中で止まる
pub(super) fn clear(win: &mut Windows, env: &mut Env<'_>, _: At, [this, count, rects, flags, color, _z, _stencil]: [u32; 7]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::Clear";
    const D3DCLEAR_TARGET: u32 = 1;
    const D3DCLEAR_ZBUFFER: u32 = 2;
    const D3DCLEAR_STENCIL: u32 = 4;
    const D3DERR_ZBUFFER_NOTPRESENT: u32 = 0x8876_0816;
    if flags & !(D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER | D3DCLEAR_STENCIL) != 0 {
        return Err(unsupported(API, "D3DCLEAR_TARGET・ZBUFFER・STENCIL 以外のフラグ"));
    }
    if flags & D3DCLEAR_STENCIL != 0 {
        return Err(unsupported(API, "ステンシルの消去"));
    }
    let dev = device7(win, API, this)?;
    if flags & D3DCLEAR_ZBUFFER != 0 {
        return Ok(Reply::Return(D3DERR_ZBUFFER_NOTPRESENT));
    }
    if flags & D3DCLEAR_TARGET == 0 {
        // 実機: フラグ 0 は E_INVALIDARG (d3d7draw.golden の clear-noflags)。
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let surface_id = dev.surface;
    let target = surface(win, API, surface_id)?;
    let plane = target.plane;
    let bounds = plane.bounds();
    let raw = raster::clear_raw(target.format(), color).ok_or(unsupported(API, "対応しない形式の描画先の消去"))?;
    let mut areas = Vec::new();
    if count == 0 {
        // 実機: 矩形の数 0 は描画先の全体を塗る (d3d7draw.golden の clear-zero)。
        areas.push(bounds);
    } else {
        let bytes = read_in(win, env, API, rects, count.checked_mul(16).ok_or(crate::win::state("矩形の大きさ"))?)?;
        for index in 0..usize::try_from(count).unwrap_or(usize::MAX) {
            let at = index.checked_mul(16).ok_or(crate::win::state("矩形の番号"))?;
            let mut sixteen = [0u8; 16];
            sixteen.copy_from_slice(bytes.get(at..at.checked_add(16).ok_or(crate::win::state("矩形の大きさ"))?).ok_or(crate::win::state("矩形の読み"))?);
            let rect = Rect::from_bytes(sixteen);
            let clipped = Rect {
                left: rect.left.max(bounds.left),
                top: rect.top.max(bounds.top),
                right: rect.right.min(bounds.right),
                bottom: rect.bottom.min(bounds.bottom),
            };
            if clipped.left < clipped.right && clipped.top < clipped.bottom {
                areas.push(clipped);
            }
        }
    }
    for area in areas {
        let mut band = read_band(win, env, API, surface(win, API, surface_id)?, area)?;
        blit::fill(&mut band.bytes, band.plane, band.rect, raw).ok_or(crate::win::state("確かめた塗りつぶしができない"))?;
        write_band(win, env, &band)?;
    }
    Ok(Reply::Return(DD_OK))
}





/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、D3DFVF_TLVERTEX でない FVF (0 は E_FAIL を返す)、
///   0 でないフラグ、読めない頂点、主面の描画先なら `End`
/// - 後: 三角形リスト (4) とストリップ (5) は頂点を読んで描画先へ三角形を塗る — 画素の中心は整数で、
///   中か境界の上なら灯る。カリング (ステート 22) は既定の 3 なら時計回りを描かない。
///   それ以外の種類 (未知の 99 を含む) は何もせず DD_OK。頂点の数が足りなければ描ける分だけ。
///   シーンの外でも描く (d3d7tri.golden)
/// - 変える: env, win
/// - 失敗: 変えうる env — 頂点か帯の読み書きの途中で止まる
pub(super) fn draw_primitive(win: &mut Windows, env: &mut Env<'_>, _: At, [this, primtype, fvf, vertices, count, flags]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawPrimitive";
    const D3DPT_LINELIST: u32 = 2;
    const D3DPT_LINESTRIP: u32 = 3;
    const D3DPT_TRIANGLELIST: u32 = 4;
    const D3DPT_TRIANGLESTRIP: u32 = 5;
    const D3DFVF_TLVERTEX: u32 = 0x1c4;
    const E_FAIL: u32 = 0x8000_4005;
    if fvf == 0 {
        device7(win, API, this)?;
        return Ok(Reply::Return(E_FAIL));
    }
    if fvf != D3DFVF_TLVERTEX {
        return draw_primitive_xyz(win, env, this, DrawArgs { primtype, fvf, vertices, count, flags });
    }
    if flags != 0 {
        return Err(unsupported(API, "0 でないフラグ"));
    }
    let _ = device7(win, API, this)?;
    if primtype != D3DPT_TRIANGLELIST && primtype != D3DPT_TRIANGLESTRIP && primtype != D3DPT_LINELIST && primtype != D3DPT_LINESTRIP {
        // 実機: 未知の種類 99 は何もせず DD_OK (d3d7tri.golden の draw-badtype)。
        return Ok(Reply::Return(DD_OK));
    }
    let bytes_len = count.checked_mul(32).ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(win, env, API, vertices, bytes_len)?;
    let verts = parse_vertices(&bytes, count)?;
    render(win, env, API, this, primtype, &verts)
}

/// 行列の積 — 引数×現在 の順で、各演算を単精度で丸めながら左から順に足す
/// (MultiplyTransform と同じ規則 — 実機: d3d7xform.golden)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: a × b の 16 個のビット
/// - 変える: なし
/// - 失敗: 何も変えない
fn mat_mul(a: &[u32; 16], b: &[u32; 16]) -> [u32; 16] {
    let mut collected = Vec::with_capacity(16);
    for row in a.as_chunks::<4>().0 {
        for j in 0..4usize {
            let mut acc = 0.0f32;
            let column = b.iter().skip(j).step_by(4);
            for (x, y) in row.iter().zip(column) {
                acc += f32::from_bits(*x) * f32::from_bits(*y);
            }
            collected.push(acc.to_bits());
        }
    }
    let mut out = [0u32; 16];
    for (slot, value) in out.iter_mut().zip(collected.iter()) {
        *slot = *value;
    }
    out
}

/// 描画の引数の束 — 頂点の形と場所と数。
struct DrawArgs {
    primtype: u32,
    fvf: u32,
    vertices: u32,
    count: u32,
    flags: u32,
}

/// XYZ 系の頂点ひとつ — 変換前の座標と色と uv。
struct XyzVertex {
    x: u32,
    y: u32,
    z: u32,
    nx: u32,
    ny: u32,
    nz: u32,
    color: u32,
    tu: u32,
    tv: u32,
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、法線のある頂点でライティングが有効、
///   読めない頂点、0 でないフラグなら `End`
/// - 後: XYZ 系の頂点を world・view・projection の順に写し、w で割ってビューポートに写して描く。
///   ライティング (137) が有効で法線が無ければ黒 (実機: d3d7vert.golden)。
///   DIFFUSE が無ければ白。未知の種類は何もせず DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env — 頂点の読み書きの途中で止まる
fn draw_primitive_xyz(win: &mut Windows, env: &mut Env<'_>, this: u32, args: DrawArgs) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawPrimitive";
    const D3DPT_LINELIST: u32 = 2;
    const D3DPT_LINESTRIP: u32 = 3;
    const D3DPT_TRIANGLELIST: u32 = 4;
    const D3DPT_TRIANGLESTRIP: u32 = 5;
    let DrawArgs { primtype, fvf, vertices, count, flags } = args;
    if flags != 0 {
        return Err(unsupported(API, "0 でないフラグ"));
    }
    // 位置の形は XYZ (0x2) だけ — XYZRHW は TLVERTEX 経路、それ以外は扱えない
    if fvf & 0x0e != 0x02 {
        return Err(unsupported(API, "D3DFVF_XYZ でない位置の形"));
    }
    let dev = device7(win, API, this)?;
    let lighting = dev.states.get(137).copied().unwrap_or(1) != 0;

    if primtype != D3DPT_TRIANGLELIST && primtype != D3DPT_TRIANGLESTRIP && primtype != D3DPT_LINELIST && primtype != D3DPT_LINESTRIP {
        return Ok(Reply::Return(DD_OK));
    }
    let stride = fvf_stride(fvf);
    let bytes_len = count.checked_mul(stride).ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(win, env, API, vertices, bytes_len)?;
    let verts = xyz_vertices(win, API, this, &bytes, fvf, lighting)?;
    render(win, env, API, this, primtype, &verts)
}

/// XYZ 系の頂点を読んで変換し、画面の固定小数点の頂点にする — DrawPrimitive と
/// DrawIndexedPrimitive で共有。
///
/// # 契約
/// - 前: bytes は頂点のストライド幅の列。this は IDirect3DDevice7 のオブジェクト
/// - 拒む: 失敗しない
/// - 後: 変換の済んだ頂点の列 — w が 0 か有限でない頂点は落ちる
/// - 変える: なし
fn xyz_vertices(win: &Windows, api: &'static str, this: u32, bytes: &[u8], fvf: u32, lighting: bool) -> Result<Vec<raster::Vertex>, End> {
    let stride = fvf_stride(fvf);
    // 頂点を読む — x・y・z、法線は読み飛ばし、diffuse・specular・uv の順
    let mut raw_verts = Vec::new();
    let has_diffuse = fvf & 0x40 != 0;
    let tex_pairs = fvf.checked_shr(8).unwrap_or(0) & 0x0f;
    for chunk in bytes.as_chunks::<4>().0.chunks(usize::try_from(stride).unwrap_or(1) / 4) {
        let bits = |index: usize| chunk.get(index).copied().map(u32::from_le_bytes).unwrap_or(0);
        let normal_skip = if fvf & 0x10 != 0 { 3usize } else { 0 };
        let diffuse_at = 3usize.saturating_add(normal_skip);
        let specular_skip = if fvf & 0x80 != 0 { 1usize } else { 0 };
        let uv_at = diffuse_at.saturating_add(if has_diffuse { 1 } else { 0 }).saturating_add(specular_skip);
        let color = if has_diffuse { bits(diffuse_at) } else { 0xffff_ffff };
        let has_normal = fvf & 0x10 != 0;
        raw_verts.push(XyzVertex { x: bits(0), y: bits(1), z: bits(2), nx: if has_normal { bits(3) } else { 0 }, ny: if has_normal { bits(4) } else { 0 }, nz: if has_normal { bits(5) } else { 0 }, color, tu: if tex_pairs > 0 { bits(uv_at) } else { 0 }, tv: if tex_pairs > 0 { bits(uv_at.saturating_add(1)) } else { 0 } });
    }
    // 変換 — world (1) × view (2) × projection (3) の合成行列を掛ける
    let dev = device7(win, api, this)?;
    let world = dev.transforms.get(1).copied().unwrap_or([0u32; 16]);
    let view = dev.transforms.get(2).copied().unwrap_or([0u32; 16]);
    let proj = dev.transforms.get(3).copied().unwrap_or([0u32; 16]);
    let total = mat_mul(&mat_mul(&world, &view), &proj);
    // 法線は world×view の 3x3 の逆行列で変換する (実機: d3d7light.golden の lit-ztwo —
    // z を 2 倍にすると法線の z は 0.5 になる。正規化はしない)
    let wv = mat_mul(&world, &view);
    let normal_matrix = invert3([wv[0], wv[1], wv[2], wv[4], wv[5], wv[6], wv[8], wv[9], wv[10]]);
    let viewport = dev.viewport;
    let mut verts = Vec::new();
    for rv in &raw_verts {
        // 行ベクトル×行列 — clip[j] = x·m[0][j] + y·m[1][j] + z·m[2][j] + 1·m[3][j]
        let mut clip = [0.0f32; 4];
        for (j, slot) in clip.iter_mut().enumerate() {
            let mut acc = 0.0f32;
            for (i, component) in [rv.x, rv.y, rv.z, 0x3f80_0000].iter().enumerate() {
                let row = i.checked_mul(4).unwrap_or(0);
                acc += f32::from_bits(*component) * f32::from_bits(total.get(row.saturating_add(j)).copied().unwrap_or(0));
            }
            *slot = acc;
        }
        let w = clip.get(3).copied().unwrap_or(1.0);
        if !w.is_finite() || w == 0.0 {
            continue;
        }
        let ndc_x = clip.first().copied().unwrap_or(0.0) / w;
        let ndc_y = clip.get(1).copied().unwrap_or(0.0) / w;
        // ビューポート — x は [vpx, vpx+vpw] に [-1,1]、y は上下が反転
        let vpx = small_f32(viewport.first().copied().unwrap_or(0));
        let vpy = small_f32(viewport.get(1).copied().unwrap_or(0));
        let vpw = small_f32(viewport.get(2).copied().unwrap_or(0));
        let vph = small_f32(viewport.get(3).copied().unwrap_or(0));
        let sx = vpx + (ndc_x + 1.0) * vpw / 2.0;
        let sy = vpy + (1.0 - ndc_y) * vph / 2.0;
        // ライティングが有効なら灯す — 法線が無ければ黒 (実機: d3d7vert.golden)。
        // 法線があれば方向光の拡散と環境光を足す (d3d7light.golden)
        let color = if lighting { light_vertex(win, api, this, rv, normal_matrix)? } else { rv.color };
        let (Some(fx), Some(fy)) = (raster::fixed(sx.to_bits()), raster::fixed(sy.to_bits())) else {
            continue;
        };
        verts.push(raster::Vertex { x: fx, y: fy, color, tu: raster::fixed(rv.tu).unwrap_or(0), tv: fixed_or_zero(rv.tv) });
    }
    Ok(verts)
}

/// 小さい正の整数を正確に浮動小数点へ — u16 に収まらなければ 0。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない (大きければ 0)
/// - 後: 値の等しい f32
/// - 変える: なし
fn small_f32(value: u32) -> f32 {
    u16::try_from(value).map(f32::from).unwrap_or(0.0)
}

/// 0 なら 0、さもなければ固定小数点 — 失敗すれば 0。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない (NaN・無限なら 0)
/// - 後: 2^32 を 1 とする固定小数点の値
/// - 変える: なし
fn fixed_or_zero(bits: u32) -> i128 {
    raster::fixed(bits).unwrap_or(0)
}

/// 3x3 の逆行列 — 余因子の展開で、各演算は単精度で丸める。行列は行優先の 9 個。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない (零行列なら零を返す)
/// - 後: 逆行列の 9 個のビット
/// - 変える: なし
fn invert3(m: [u32; 9]) -> [u32; 9] {
    // 標準の並び: m = [[a,b,c],[d,e,f],[g,h,i]] — 行優先
    let f = |index: usize| f32::from_bits(m.get(index).copied().unwrap_or(0));
    let (a, b, c) = (f(0), f(1), f(2));
    let (d, e, ff) = (f(3), f(4), f(5));
    let (g, h, ii) = (f(6), f(7), f(8));
    let det = a * (e * ii - ff * h) - b * (d * ii - ff * g) + c * (d * h - e * g);
    if det == 0.0 || !det.is_finite() {
        return [0u32; 9];
    }
    let inv_det = 1.0 / det;
    let cofactors = [
        e * ii - ff * h,
        c * h - b * ii,
        b * ff - c * e,
        ff * g - d * ii,
        a * ii - c * g,
        c * d - a * ff,
        d * h - e * g,
        b * g - a * h,
        a * e - b * d,
    ];
    let mut out = [0u32; 9];
    for (slot, cofactor) in out.iter_mut().zip(cofactors.iter()) {
        *slot = (cofactor * inv_det).to_bits();
    }
    out
}

/// 8 ビットのチャンネルを 0 から 1 の浮動小数点に。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: value / 255
/// - 変える: なし
fn channel_f32(value: u32) -> f32 {
    small_f32(value & 0xff) / small_f32(255)
}

/// 0 から 1 の浮動小数点を 8 ビットのチャンネルに — ×256 の切り捨てで 255 に被える
/// (実機: d3d7light.golden — 0.5 は 128、1/√2 は 181)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 0 から 255 のチャンネル
/// - 変える: なし
fn channel_u8(value: f32) -> u32 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    let scaled = value * 256.0;
    if scaled >= 256.0 {
        return 255;
    }
    // fixed は値 × 2^32 の切り捨て — さらに 32 落とすと整数部だけ残る
    let fixed = raster::fixed(scaled.to_bits()).unwrap_or(0);
    u32::try_from(fixed.checked_shr(32).unwrap_or(0)).unwrap_or(255)
}

/// 法線のある頂点を灯す — 灯いている方向光それぞれで max(0, n・-d) の拡散を足し、
/// 環境光 (ステート 139 × 材料の ambient) を足す。拡散の源はステート 145 — 1 (COLOR1)
/// なら頂点の diffuse、0 なら材料の diffuse (実機: d3d7light.golden)。
/// 法線は正規化せず生の内積を被えずに使い、光の方向は正規化する。
///
/// # 契約
/// - 前: rv は法線のある頂点
/// - 拒む: 方向光でない灯った光があるなら `End`
/// - 後: 灯した色 (alpha は頂点のもの)
/// - 変える: なし
fn light_vertex(win: &Windows, api: &'static str, this: u32, rv: &XyzVertex, normal_matrix: [u32; 9]) -> Result<u32, End> {
    let dev = device7(win, api, this)?;
    // 法線を逆行列で変換 — n' = n × M⁻¹ の行ベクトル。正規化はしない (実機: lit-nzhalf)
    let (bx, by, bz) = (f32::from_bits(rv.nx), f32::from_bits(rv.ny), f32::from_bits(rv.nz));
    let mf = |index: usize| f32::from_bits(normal_matrix.get(index).copied().unwrap_or(0));
    let nx = bx * mf(0) + by * mf(3) + bz * mf(6);
    let ny = bx * mf(1) + by * mf(4) + bz * mf(7);
    let nz = bx * mf(2) + by * mf(5) + bz * mf(8);
    // 拡散の源 — ステート 145 は 1 (COLOR1) が既定で頂点の diffuse
    let source_vertex = dev.states.get(145).copied().unwrap_or(1) != 0;
    let mut acc = [0.0f32; 3];
    for (_, data, enabled) in &dev.lights {
        if !enabled {
            continue;
        }
        let light_type = data.first().copied().unwrap_or(0);
        if light_type != 3 && light_type != 1 {
            return Err(unsupported(api, "方向光でも点光でもない光"));
        }
        // 光の向きと減衰 — 方向光 (3) は direction を正規化、点光 (1) は頂点への
        // ベクトルを正規化し距離で減衰する (実機: d3d7light.golden の pl- 系列)
        let (ux, uy, uz, attenuation) = if light_type == 3 {
            let dx = f32::from_bits(data.get(16).copied().unwrap_or(0));
            let dy = f32::from_bits(data.get(17).copied().unwrap_or(0));
            let dz = f32::from_bits(data.get(18).copied().unwrap_or(0));
            let len = (dx * dx + dy * dy + dz * dz).sqrt();
            if len == 0.0 {
                continue;
            }
            (dx / len, dy / len, dz / len, 1.0)
        } else {
            let px = f32::from_bits(data.get(13).copied().unwrap_or(0));
            let py = f32::from_bits(data.get(14).copied().unwrap_or(0));
            let pz = f32::from_bits(data.get(15).copied().unwrap_or(0));
            let vx = f32::from_bits(rv.x) - px;
            let vy = f32::from_bits(rv.y) - py;
            let vz = f32::from_bits(rv.z) - pz;
            let dist = (vx * vx + vy * vy + vz * vz).sqrt();
            let range = f32::from_bits(data.get(19).copied().unwrap_or(0));
            if dist > range {
                continue;
            }
            let att0 = f32::from_bits(data.get(21).copied().unwrap_or(0));
            let att1 = f32::from_bits(data.get(22).copied().unwrap_or(0));
            let att2 = f32::from_bits(data.get(23).copied().unwrap_or(0));
            let denom = att0 + att1 * dist + att2 * dist * dist;
            if denom == 0.0 || dist == 0.0 {
                continue;
            }
            (vx / dist, vy / dist, vz / dist, 1.0 / denom)
        };
        let dot = nx * -ux + ny * -uy + nz * -uz;
        if dot <= 0.0 {
            continue;
        }
        let dot = dot * attenuation;
        // 光の diffuse は 1 から 4 (r,g,b,a)
        for (channel, slot) in acc.iter_mut().enumerate() {
            let shift = [16u32, 8, 0].get(channel).copied().unwrap_or(0);
            let src = if source_vertex { channel_f32(rv.color.checked_shr(shift).unwrap_or(0)) } else { f32::from_bits(dev.material.get(channel).copied().unwrap_or(0)) };
            let light_at = [1usize, 2, 3].get(channel).copied().unwrap_or(1);
            let light_color = f32::from_bits(data.get(light_at).copied().unwrap_or(0));
            *slot += src * light_color * dot;
        }
    }
    // 環境光 — ステート 139 の色 × 材料の ambient (4 から 7)
    let ambient = dev.states.get(139).copied().unwrap_or(0);
    for (channel, slot) in acc.iter_mut().enumerate() {
        let shift = [16u32, 8, 0].get(channel).copied().unwrap_or(0);
        let state_channel = channel_f32(ambient.checked_shr(shift).unwrap_or(0));
        let ambient_at = [4usize, 5, 6].get(channel).copied().unwrap_or(4);
        let mat_ambient = f32::from_bits(dev.material.get(ambient_at).copied().unwrap_or(0));
        *slot += state_channel * mat_ambient;
    }
    let r = channel_u8(acc.first().copied().unwrap_or(0.0));
    let g = channel_u8(acc.get(1).copied().unwrap_or(0.0));
    let b = channel_u8(acc.get(2).copied().unwrap_or(0.0));
    Ok((rv.color & 0xff00_0000) | r.checked_shl(16).unwrap_or(0) | g.checked_shl(8).unwrap_or(0) | b)
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、読めない引数なら `End`
/// - 後: 材料の 17 個のビットを据えて DD_OK
/// - 変える: win.ddraw, env
/// - 失敗: 変えうる env
pub(super) fn set_material(win: &mut Windows, env: &mut Env<'_>, _: At, [this, data]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetMaterial";
    let bytes = read_in(win, env, API, data, 68)?;
    let mut bits = [0u32; 17];
    for (slot, four) in bits.iter_mut().zip(bytes.as_chunks::<4>().0.iter()) {
        *slot = u32::from_le_bytes(*four);
    }
    device7_mut(win, API, this)?.material = bits;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力なら `End`
/// - 後: 材料の 17 個のビットを写して DD_OK
/// - 変える: env
/// - 失敗: 変えうる env
pub(super) fn get_material(win: &mut Windows, env: &mut Env<'_>, _: At, [this, data]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetMaterial";
    let material = device7(win, API, this)?.material;
    let mut bytes = Vec::with_capacity(68);
    for bits in material {
        bytes.extend_from_slice(&bits.to_le_bytes());
    }
    write_out(win, env, API, data, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、読めない引数なら `End`
/// - 後: 光を据える。方向光 (type 3) で方向が零なら E_INVALIDARG (d3d7light.golden の
///   setlight — 最初のプローブで方向の位置を間違えた時に零になって弾かれた)
/// - 変える: win.ddraw, env
/// - 失敗: 変えうる env
pub(super) fn set_light(win: &mut Windows, env: &mut Env<'_>, _: At, [this, idx, data]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetLight";
    const E_INVALIDARG: u32 = 0x8007_0057;
    let bytes = read_in(win, env, API, data, 104)?;
    let mut bits = [0u32; 26];
    for (slot, four) in bits.iter_mut().zip(bytes.as_chunks::<4>().0.iter()) {
        *slot = u32::from_le_bytes(*four);
    }
    // 方向光で方向が零なら弾く
    if bits.first().copied().unwrap_or(0) == 3 && bits.get(16).copied().unwrap_or(0) == 0 && bits.get(17).copied().unwrap_or(0) == 0 && bits.get(18).copied().unwrap_or(0) == 0 {
        let _ = device7(win, API, this)?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let dev = device7_mut(win, API, this)?;
    let was_enabled = dev.lights.iter().any(|(number, _, lit)| *number == idx && *lit);
    dev.lights.retain(|(number, _, _)| *number != idx);
    dev.lights.push((idx, bits, was_enabled));
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力なら `End`
/// - 後: 据えた光を写して DD_OK。無ければ零
/// - 変える: env
/// - 失敗: 変えうる env
pub(super) fn get_light(win: &mut Windows, env: &mut Env<'_>, _: At, [this, idx, data]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetLight";
    let dev = device7(win, API, this)?;
    let found = dev.lights.iter().find(|(number, _, _)| *number == idx).map(|(_, bits, _)| *bits).unwrap_or([0u32; 26]);
    let mut bytes = Vec::with_capacity(104);
    for bits in found {
        bytes.extend_from_slice(&bits.to_le_bytes());
    }
    write_out(win, env, API, data, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: 光の番号を灯すか消すかにして DD_OK (d3d7light.golden の en)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn light_enable(win: &mut Windows, _: &mut Env<'_>, _: At, [this, idx, enable]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::LightEnable";
    let dev = device7_mut(win, API, this)?;
    if let Some(entry) = dev.lights.iter_mut().find(|(number, _, _)| *number == idx) {
        entry.2 = enable != 0;
    } else {
        dev.lights.push((idx, [0u32; 26], enable != 0));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力なら `End`
/// - 後: 灯いていれば 0x80、消えていれば 0 を書く — 実機の RGB エミュレーションは
///   1 でなく 0x80 を返す (d3d7light.golden の geten)
/// - 変える: env
/// - 失敗: 変えうる env
pub(super) fn get_light_enable(win: &mut Windows, env: &mut Env<'_>, _: At, [this, idx, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetLightEnable";
    let dev = device7(win, API, this)?;
    let enabled = dev.lights.iter().any(|(number, _, lit)| *number == idx && *lit);
    write_out(win, env, API, out, &u32::from(enabled).checked_mul(0x80).unwrap_or(0).to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}



/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、D3DFVF_TLVERTEX でない FVF (0 は E_FAIL を返す)、
///   0 でないフラグ、読めない頂点か索引、頂点の数を超える索引なら `End`
/// - 後: 索引の示す頂点で描く — 並べ替えた頂点の列の DrawPrimitive と同じ。索引の数が 3 の
///   倍数でなければ描ける分だけ。それ以外の種類 (未知の 99 を含む) は何もせず DD_OK
///   (d3d7idx.golden) @test(sake::d3d7idx d3d7idx::the_d3d7idx_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 頂点か索引か帯の読み書きの途中で止まる
pub(super) fn draw_indexed_primitive(win: &mut Windows, env: &mut Env<'_>, _: At, [this, primtype, fvf, vertices, count, indices, index_count, flags]: [u32; 8]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawIndexedPrimitive";
    const D3DPT_TRIANGLELIST: u32 = 4;
    const D3DPT_TRIANGLESTRIP: u32 = 5;
    const D3DPT_LINELIST: u32 = 2;
    const D3DPT_LINESTRIP: u32 = 3;
    const D3DFVF_TLVERTEX: u32 = 0x1c4;
    const E_FAIL: u32 = 0x8000_4005;
    if fvf == 0 {
        device7(win, API, this)?;
        return Ok(Reply::Return(E_FAIL));
    }
    let xyz = fvf != D3DFVF_TLVERTEX;
    if xyz && fvf & 0x0e != 0x02 {
        return Err(unsupported(API, "D3DFVF_XYZ でない位置の形"));
    }
    if flags != 0 {
        return Err(unsupported(API, "0 でないフラグ"));
    }
    let lighting = device7(win, API, this)?.states.get(137).copied().unwrap_or(1) != 0;

    if primtype != D3DPT_TRIANGLELIST && primtype != D3DPT_TRIANGLESTRIP && primtype != D3DPT_LINELIST && primtype != D3DPT_LINESTRIP {
        // 実機: 未知の種類 99 は何もせず DD_OK (d3d7idx.golden の badtype)。
        return Ok(Reply::Return(DD_OK));
    }
    let stride = if xyz { fvf_stride(fvf) } else { 32 };
    let bytes_len = count.checked_mul(stride).ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(win, env, API, vertices, bytes_len)?;
    let idx_len = index_count.checked_mul(2).ok_or(state("索引の大きさ"))?;
    let idx_bytes = read_in(win, env, API, indices, idx_len)?;
    let verts = if xyz { xyz_vertices(win, API, this, &bytes, fvf, lighting)? } else { parse_vertices(&bytes, count)? };
    let remapped = remap_by_indices(API, &idx_bytes, index_count, &verts)?;
    render(win, env, API, this, primtype, &remapped)
}

/// 索引で頂点を並べ替える — 実機は範囲外の索引で落ちるので、超える索引は扱えない使い方とする。
///
/// # 契約
/// - 前: なし
/// - 拒む: 頂点の数を超える索引なら `End`
/// - 後: 索引の示す頂点の列 — i 番目は verts[indices[i]]
/// - 変える: なし
/// - 失敗: 何も変えない
fn remap_by_indices(api: &'static str, idx_bytes: &[u8], index_count: u32, verts: &[Vertex]) -> Result<Vec<Vertex>, End> {
    let mut remapped = Vec::new();
    for at in 0..usize::try_from(index_count).unwrap_or(usize::MAX) {
        let low = at.checked_mul(2).ok_or(state("索引の番号"))?;
        let pair = idx_bytes.get(low..low.checked_add(2).ok_or(state("索引の大きさ"))?).ok_or(state("索引の読み"))?;
        let mut two = [0u8; 2];
        two.copy_from_slice(pair);
        let pick = usize::from(u16::from_le_bytes(two));
        remapped.push(*verts.get(pick).ok_or(unsupported(api, "頂点の数を超える索引"))?);
    }
    Ok(remapped)
}


/// 頂点のバイト列を count 個の TLVERTEX として読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: バイトが足りなければ内部の不変条件の違反 (`End`)
/// - 後: 読んだ頂点の列
/// - 変える: なし
fn parse_vertices(bytes: &[u8], count: u32) -> Result<Vec<Vertex>, End> {
    let mut verts = Vec::new();
    for index in 0..usize::try_from(count).unwrap_or(usize::MAX) {
        let at = index.checked_mul(32).ok_or(state("頂点の番号"))?;
        let slice = bytes.get(at..at.checked_add(32).ok_or(state("頂点の大きさ"))?).ok_or(state("頂点の読み"))?;
        verts.push(vertex(slice).ok_or(state("頂点の読み"))?);
    }
    Ok(verts)
}

/// 頂点の列を種類にしたがって帯へ描く。DrawPrimitive と DrawIndexedPrimitive の共有の尾部。
///
/// # 契約
/// - 前: なし
/// - 拒む: 主面の描画先なら `End`
/// - 後: 描画先へプリミティブを塗る
/// - 変える: env, win
/// - 失敗: 変えうる env — 帯の読み書きの途中で止まる
fn render(win: &mut Windows, env: &mut Env<'_>, api: &'static str, this: u32, primtype: u32, verts: &[Vertex]) -> Result<Reply, End> {
    const D3DPT_TRIANGLELIST: u32 = 4;
    const D3DPT_TRIANGLESTRIP: u32 = 5;
    const D3DPT_LINELIST: u32 = 2;
    const D3DPT_LINESTRIP: u32 = 3;
    let dev = device7(win, api, this)?;
    let cull = dev.states.get(22).copied().unwrap_or(3);
    let surface_id = dev.surface;
    // BOTHSRCALPHA (12)・BOTHINVSRCALPHA (13) を src に据えると dst の因子は据えた値に関わらず
    // 連動する (実機: d3d7blend.golden の bothsrc — dst に ZERO を据えても INVSRCALPHA で混ざる)
    let srcblend = dev.states.get(19).copied().unwrap_or(2);
    let dstblend = dev.states.get(20).copied().unwrap_or(1);
    let (srcblend, dstblend) = match srcblend {
        12 => (5, 6),
        13 => (6, 5),
        other => (other, dstblend),
    };
    let blend = raster::Blend {
        enable: dev.states.get(27).copied().unwrap_or(0) != 0,
        src: srcblend,
        dst: dstblend,
        atest: (
            dev.states.get(15).copied().unwrap_or(0) != 0,
            dev.states.get(25).copied().unwrap_or(8),
            dev.states.get(24).copied().unwrap_or(0),
        ),
    };
    // テクスチャのステージの設定 (段 0) — 書いたもの、無ければ既定
    let tss = |index: u32| dev.texstates.iter().find(|(at, st, _)| *at == 0 && *st == index).map(|(_, _, v)| *v).unwrap_or_else(|| super::texstate_default(0, index));
    let stage_cfg = ((tss(1), tss(2), tss(3)), (tss(4), tss(5), tss(6)), (tss(13), tss(14)), tss(16) == 2);
    let mut segments: Vec<[Vertex; 2]> = Vec::new();
    if primtype == D3DPT_LINELIST {
        for pair in verts.as_chunks::<2>().0 {
            segments.push(*pair);
        }
    } else if primtype == D3DPT_LINESTRIP {
        for window in verts.windows(2) {
            if let [va, vb] = window {
                segments.push([*va, *vb]);
            }
        }
    }
    let mut triangles: Vec<[Vertex; 3]> = Vec::new();
    if primtype == D3DPT_TRIANGLELIST {
        for triple in verts.as_chunks::<3>().0 {
            triangles.push(*triple);
        }
    } else if primtype == D3DPT_TRIANGLESTRIP && verts.len() >= 3 {
        for window in verts.windows(3) {
            // ストリップ: 奇数の三角形は巻きを保つため後ろの二つを入れ替える
            let odd = triangles.len() % 2 == 1;
            if let [va, vb, vc] = window {
                if odd {
                    triangles.push([*va, *vc, *vb]);
                } else {
                    triangles.push([*va, *vb, *vc]);
                }
            }
        }
    }
    let tex_handle = dev.textures.iter().find(|(at, _)| *at == 0).map(|(_, h)| *h).unwrap_or(0);
    let key_enabled = dev.states.get(41).copied().unwrap_or(0) != 0;
    let mut tex_band = None;
    if tex_handle != 0
        && let Ok(texsurf) = surface(win, api, tex_handle)
        && texsurf.format() != Format::Indexed8
    {
        // 実機: COLORKEYENABLE (41) が立っていて面にキーがあれば、合うテクセルは透ける (d3d7ckey.golden)
        let key = if key_enabled { texsurf.key } else { None };
        tex_band = read_band(win, env, api, texsurf, texsurf.plane.bounds()).ok().map(|texband| (texband, texsurf.plane, texsurf.format(), key));
    }
    let target = surface(win, api, surface_id)?;
    let plane = target.plane;
    let format = target.format();
    let bounds = plane.bounds();
    let mut band = read_band(win, env, api, target, bounds)?;
    for pair in &segments {
        raster::rasterize_line(&mut band.bytes, band.plane, format, &pair[0], &pair[1]);
    }
    for triple in &triangles {
        let [t0, t1, t2] = *triple;
        let first = match t1.x.checked_sub(t0.x).and_then(|dx| t2.y.checked_sub(t0.y).and_then(|dy| dx.checked_mul(dy))) {
            Some(first) => first,
            None => continue,
        };
        let second = match t2.x.checked_sub(t0.x).and_then(|dx| t1.y.checked_sub(t0.y).and_then(|dy| dx.checked_mul(dy))) {
            Some(second) => second,
            None => continue,
        };
        let area = match first.checked_sub(second) {
            Some(area) => area,
            None => continue,
        };
        if area == 0 {
            continue;
        }
        // 実機: 既定のカリング (3) では面積が負 (時計回り) を描かない (d3d7tri.golden の intcw)
        let draw = match cull {
            1 => true,
            2 => area < 0,
            _ => area > 0,
        };
        if draw {
            let view = tex_band.as_ref().map(|(texband, texplane, texformat, key)| raster::Texture {
                bytes: texband.bytes.as_slice(),
                plane: *texplane,
                format: *texformat,
                colorop: stage_cfg.0,
                alphaop: stage_cfg.1,
                address: stage_cfg.2,
                linear: stage_cfg.3,
                key: *key,
            });
            rasterize(&mut band.bytes, band.plane, format, triple, area, view.as_ref(), blend);
        }
    }
    write_band(win, env, &band)?;
    Ok(Reply::Return(DD_OK))
}
