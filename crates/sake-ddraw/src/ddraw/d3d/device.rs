//! IDirect3DDevice7 の生成と、レンダーステート・ビューポート・変換・描画先の管理。

use sake_raster::fixed3d::mat_mul;
use sake_num::Clamped;
use sake::guest::Va;
use sake::win::args::{ComObject, DataLength, Flags, Index, Number, ValueType};
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, DDERR_INVALIDPARAMS, DDERR_NOPALETTEATTACHED, read_in, read_rect, read_words, surface, write_out, write_words};
use super::super::refs::{draw_version, drop_ref, lend, new_object, owned, retain};
use super::super::transfer::load as load_surface;
use super::super::tables::{GUID_HAL, GUID_MMX, GUID_NULL, GUID_REF, GUID_RGB, GUID_TNL, HAL_DEVICE_CAPS, MMX_DEVICE_CAPS, RGB_CAPS, state_default};
use super::super::{Device7 as Device7State, Kind, Rasterizer, Surface};
use super::{DDERR_INVALIDSURFACETYPE, DDERR_NO3D, E_INVALIDARG, E_NOINTERFACE, any_device7, any_device7_mut, d3d7_owner, device7, device7_mut, measured7};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake_raster::surface::plane::{Plane, Rect};
use sake::win::api::unsupported;
use sake::win::{Reply, state};

/// 装置の GUID が指す描く仕組みと、作れないときの答え。
///
/// # 契約
/// - 拒む: 参照の装置と NULL の装置は E_NOINTERFACE、知らない GUID は E_INVALIDARG
/// - 後: GUID の描く仕組み @test(sake::guests d3d7hal::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (比べるだけ)
fn rasterizer_of(guid: &[u8]) -> Result<Rasterizer, u32> {
    match guid {
        _ if guid == GUID_RGB => Ok(Rasterizer::Rgb),
        _ if guid == GUID_MMX => Ok(Rasterizer::Mmx),
        _ if guid == GUID_HAL => Ok(Rasterizer::Hal),
        _ if guid == GUID_TNL => Ok(Rasterizer::Tnl),
        _ if guid == GUID_REF || guid == GUID_NULL => Err(E_NOINTERFACE),
        _ => Err(E_INVALIDARG),
    }
}

/// 描画先 `target` と描く仕組みで装置を作れない理由。
///
/// # 契約
/// - 拒む: なし
/// - 後: DDSCAPS_3DDEVICE の無い面は DDERR_INVALIDSURFACETYPE、ビデオメモリに無い面の HAL・T&L HAL は DDERR_NO3D、色表の無い 8 ビットの面は DDERR_NOPALETTEATTACHED、作れれば `None` @test(sake::guests d3d7hal::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
///
/// 篩型で絞らない: 状態を見るだけ
const fn unusable_target(target: &Surface, rasterizer: Rasterizer) -> Option<u32> {
    let in_video = target.is(super::super::DDSCAPS_VIDEOMEMORY);
    match (target.is(super::super::DDSCAPS_3DDEVICE), rasterizer, in_video) {
        (false, _, _) => Some(DDERR_INVALIDSURFACETYPE),
        (true, Rasterizer::Hal | Rasterizer::Tnl, false) => Some(DDERR_NO3D),
        (true, Rasterizer::Hal | Rasterizer::Tnl, true) | (true, Rasterizer::Rgb | Rasterizer::Mmx, _) => {
            // 色表の要る面に色表が無い (kikizake の D3D7.DEVICE)
            if matches!(target.plane.format(), sake_raster::surface::plane::Format::Indexed8) && target.palette.is_none() { Some(DDERR_NOPALETTEATTACHED) } else { None }
        }
    }
}

/// # 契約
/// - 拒む: IDirect3D7 のオブジェクトでない、読めない GUID、描画先が DirectDraw の面でない、
///   書けない出力先なら `End`。IDirectDraw・2 から求めた IDirect3D7 と知らない GUID は E_INVALIDARG、参照の装置と NULL の装置は E_NOINTERFACE、
///   DDSCAPS_3DDEVICE の無い面は DDERR_INVALIDSURFACETYPE、ビデオメモリに無い面の HAL・T&L HAL は DDERR_NO3D で、
///   知らない GUID の他は出力先に NULL を書く @test(sake::guests d3d7hal::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
/// - 後: 面を描画先に持ちレンダーステートを既定にした装置を参照の数 1 で作り、渡された版の面の参照を一つと、IDirect3D7 の持ち主の参照を
///   [`Rasterizer::holds`] だけ増やし、その番地を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置を作った後で書けずに止まる
/// - 順序: 面と IDirect3D7 の持ち主の参照を増やしてから装置を作り、番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_device(ctx: &mut Ctx<'_, '_, Ddraw>, (this, guid, target, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::CreateDevice";
    let maker = d3d7_owner(ctx, API, this.0)?;
    if !draw_version(ctx.dll(), API, maker)?.held() {
        write_out(ctx, API, out.get(), &[0; 4])?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = read_in(ctx, API, guid.get(), 16)?;
    let rasterizer = match rasterizer_of(&wanted) {
        Ok(rasterizer) => rasterizer,
        Err(E_INVALIDARG) => return Ok(Reply::Return(E_INVALIDARG)),
        Err(error) => {
            write_out(ctx, API, out.get(), &[0; 4])?;
            return Ok(Reply::Return(error));
        }
    };
    let drawn = surface(ctx.dll(), API, target.get())?;
    let has_depth = drawn.zbuf().is_some();
    let viewport = initial_viewport(&drawn.plane);
    if let Some(error) = unusable_target(drawn, rasterizer) {
        write_out(ctx, API, out.get(), &[0; 4])?;
        return Ok(Reply::Return(error));
    }
    retain(ctx, API, target.get())?;
    let owner = owned(ctx, API, maker, rasterizer.holds())?;
    let mut states = core::array::from_fn(|index| state_default(rasterizer, index).unwrap_or(0));
    // 実機: 深度の面が貼り付いた描画先では ZENABLE (7) は 1 になる (d3d7zbuf.golden の rs7)
    if has_depth && let Some(slot) = states.get_mut(7) {
        *slot = 1;
    }
    let transforms = identity_transforms();
    let kind = Kind::Device7(Box::new(Device7State { rasterizer, owner, d3d: this.0, surface: target.get(), vertex_buffer: None, states, in_scene: false, viewport, transforms, textures: Vec::new(), texstates: Vec::new(), material: [0; 17], lights: Vec::new(), recording: None, state_blocks: Vec::new(), clip_status: (0x01ff_f000, [0x4500_0000, 0, 0x4500_0000, 0]), clip_planes: Vec::new() }));
    let addr = new_object(ctx, &super::super::vtables::IDIRECT3DDEVICE7, kind)?;
    write_out(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// 有効なステートなら書いて DD_OK。無効なステートは E_INVALIDARG、256 以上は何もせず DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_render_state(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, value): (ComObject, ValueType, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetRenderState";
    let index = usize::clamped(st.0);
    if index >= 256 {
        // 実機: 表より大きいステートへの書き込みは無視して DD_OK (d3d7dev.golden の set999)。
        measured7(ctx.dll(), API, this.0)?;
        return Ok(Reply::Return(DD_OK));
    }
    if state_default(measured7(ctx.dll(), API, this.0)?.rasterizer, index).is_none() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let dev = any_device7_mut(ctx.dll_mut(), API, this.0)?;
    if let Some(recording) = dev.recording.as_mut() {
        // 実機: 録画の間は装置に効かずブロックにだけ録られる (d3d7sb.golden の sb-mid — 録画の最中も 0)
        if let Some((_, slot)) = recording.iter_mut().find(|(at, _)| *at == st.0) {
            *slot = value.0;
        } else {
            recording.push((st.0, value.0));
        }
        return Ok(Reply::Return(DD_OK));
    }
    let slot = dev.states.get_mut(index).ok_or(state("レンダーステートの番号"))?;
    *slot = value.0;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: 有効なステートなら値を書いて DD_OK。無効なステートと 256 以上は E_INVALIDARG
///   (d3d7dev.golden の rgb rs*) @test(sake::guests d3d7dev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先の検査で止まると値は残る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_render_state(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, out): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetRenderState";
    let index = usize::clamped(st.0);
    let dev = measured7(ctx.dll(), API, this.0)?;
    if state_default(dev.rasterizer, index).is_none() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let value = dev.states.get(index).copied().ok_or(state("レンダーステートの番号"))?;
    write_out(ctx, API, out.get(), &value.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// シーンの中か `inside` から、BeginScene (`begin`) か EndScene の後にシーンの中かと、答え。
///
/// # 契約
/// - 後: 中と外が変わるなら DD_OK、変わらなければ D3DERR_SCENE_IN_SCENE か D3DERR_SCENE_NOT_IN_SCENE。いつも `begin` の側になる @kani(ddraw_scenes_open_and_close)
///
/// 篩型で絞らない: 四つの組のどれでも (選ぶだけ)
pub(in crate::ddraw) const fn scene(inside: bool, begin: bool) -> (bool, u32) {
    const D3DERR_SCENE_IN_SCENE: u32 = 0x8876_02f8;
    const D3DERR_SCENE_NOT_IN_SCENE: u32 = 0x8876_02f9;
    let answer = match (inside, begin) {
        (true, true) => D3DERR_SCENE_IN_SCENE,
        (false, false) => D3DERR_SCENE_NOT_IN_SCENE,
        (true, false) | (false, true) => DD_OK,
    };
    (begin, answer)
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: シーンの外ならシーンに入って DD_OK。シーンの中なら D3DERR_SCENE_IN_SCENE
///   (d3d7draw.golden の beginscene-twice) @test(sake::guests d3d7draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn begin_scene(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::BeginScene";
    measured7(ctx.dll(), API, this.0)?;
    let dev = any_device7_mut(ctx.dll_mut(), API, this.0)?;
    let (inside, answer) = scene(dev.in_scene, true);
    dev.in_scene = inside;
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: シーンの中ならシーンを出て DD_OK。シーンの外なら D3DERR_SCENE_NOT_IN_SCENE
///   (d3d7draw.golden の endscene-outside) @test(sake::guests d3d7draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn end_scene(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::EndScene";
    measured7(ctx.dll(), API, this.0)?;
    let dev = any_device7_mut(ctx.dll_mut(), API, this.0)?;
    let (inside, answer) = scene(dev.in_scene, false);
    dev.in_scene = inside;
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: 描画先の面の参照を一つ増やして書き、DD_OK (d3d7draw.golden の getrt) @test(sake::guests d3d7draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_render_target(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetRenderTarget";
    let target = device7(ctx.dll(), API, this.0)?.surface;
    lend(ctx, API, out.get(), target)?;
    Ok(Reply::Return(DD_OK))
}


/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でないか、値を測っていない MMX Emulation・T&L HAL か、書けない出力先なら `End`
/// - 後: D3DDEVICEDESC7 の 236 バイトを書く。RGB Emulation は列挙の値と同じ (d3d7rt.golden)、MMX Emulation は [`MMX_DEVICE_CAPS`] (d3d7mmx.golden)、HAL は
///   [`HAL_DEVICE_CAPS`] @test(sake::guests d3d7rt::the_default_host_matches_windows) @test(sake::guests d3d7hal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書き込みの途中で止まりうる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_device_caps(ctx: &mut Ctx<'_, '_, Ddraw>, (this, caps): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetCaps";
    let bytes = match any_device7(ctx.dll(), API, this.0)?.rasterizer {
        Rasterizer::Rgb => RGB_CAPS,
        Rasterizer::Mmx => MMX_DEVICE_CAPS.as_slice(),
        Rasterizer::Hal => HAL_DEVICE_CAPS.as_slice(),
        Rasterizer::Tnl => return Err(unsupported(API, DdrawCase::HardwareDevice)),
    };
    write_out(ctx, API, caps.get(), bytes)?;
    Ok(Reply::Return(DD_OK))
}


/// 装置を作ったときのビューポート — 描画先いっぱいで z は 0 から 1 (d3d7vp.golden の vp)。
const fn initial_viewport(plane: &Plane) -> [u32; 6] {
    [0, 0, plane.width(), plane.height(), 0, 0x3F80_0000]
}

/// 単位行列の並び (種類 1 から 6。0 は使わないが単位で埋める)。
fn identity_transforms() -> [[u32; 16]; 7] {
    let mut transforms = [[0u32; 16]; 7];
    for slot in &mut transforms {
        slot[0] = 0x3F80_0000;
        slot[5] = 0x3F80_0000;
        slot[10] = 0x3F80_0000;
        slot[15] = 0x3F80_0000;
    }
    transforms
}

const E_INVALIDARG_VP: u32 = 0x8007_0057;

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: ビューポート (x・y・幅・高さ・minz・maxz) の 24 バイトを書く
///   (d3d7vp.golden) @test(sake::guests d3d7vp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書き込みの途中で止まりうる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetViewport";
    let viewport = device7(ctx.dll(), API, this.0)?.viewport;
    write_words(ctx, API, out.get(), &viewport)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、読めない入力なら `End`
/// - 後: NULL なら E_INVALIDARG。x・y・幅・高さが描画先からはみ出す (幅・高さ 0 は入る) なら
///   E_INVALIDARG。さもなければビューポートを写す
///   (d3d7vp.golden) @test(sake::guests d3d7vp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, viewport): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetViewport";
    let _ = device7(ctx.dll(), API, this.0)?;
    if viewport.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    let values: [u32; 6] = read_words(ctx, API, viewport.get())?;
    let target = device7(ctx.dll(), API, this.0)?.surface;
    let plane = surface(ctx.dll(), API, target)?.plane;
    let fits = u64::from(values[0]).wrapping_add(u64::from(values[2])) <= u64::from(plane.width())
        && u64::from(values[1]).wrapping_add(u64::from(values[3])) <= u64::from(plane.height());
    if !fits {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    device7_mut(ctx.dll_mut(), API, this.0)?.viewport = values;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、読めない入力なら `End`
/// - 後: 種類 1 から 6 なら行列を写す。どんな種類でも DD_OK (実機は未知の種類の書き込みを
///   拒まない — d3d7vp.golden の settr-99・settr-0・settr-256)
///   @test(sake::guests d3d7vp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_transform(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, matrix): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetTransform";
    let _ = device7(ctx.dll(), API, this.0)?;
    let values: [u32; 16] = read_words(ctx, API, matrix.get())?;
    if (1..=6).contains(&st.0)
        && let Some(slot) = device7_mut(ctx.dll_mut(), API, this.0)?.transforms.get_mut(usize::clamped(st.0))
    {
        *slot = values;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: 種類 1 から 6 なら行列 (ビットそのまま — 正規化しない) を書いて DD_OK、それ以外の
///   種類なら E_INVALIDARG (d3d7vp.golden) @test(sake::guests d3d7vp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書き込みの途中で止まりうる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_transform(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, matrix): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetTransform";
    let _ = device7(ctx.dll(), API, this.0)?;
    if !(1..=6).contains(&st.0) {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    let values = *device7(ctx.dll(), API, this.0)?.transforms.get(usize::clamped(st.0)).ok_or(state("変換の種類の番号"))?;
    write_words(ctx, API, matrix.get(), &values)?;
    Ok(Reply::Return(DD_OK))
}

/// 種類 1 から 6 なら行列を 引数×現在 の積で更新して DD_OK (積は逐次に単精度で丸める —。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn multiply_transform(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, matrix): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::MultiplyTransform";
    const E_INVALIDARG: u32 = 0x8007_0057;
    if matrix.get() == 0 {
        return Err(unsupported(API, DdrawCase::NullMatrix));
    }
    let _ = device7(ctx.dll(), API, this.0)?;
    if !(1..=6).contains(&st.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let arg: [u32; 16] = read_words(ctx, API, matrix.get())?;
    let dev = device7_mut(ctx.dll_mut(), API, this.0)?;
    let Some(cur) = dev.transforms.get_mut(usize::clamped(st.0)) else {
        return Ok(Reply::Return(E_INVALIDARG));
    };
    // 積は 引数×現在 — 各演算を単精度で丸めながら左から順に足す (実機: d3d7xform.golden。
    // 拡張精度の蓄積ではない — 16 要素全部が逐次丸めでだけ一致する)
    let current = *cur;
    *cur = mat_mul(&arg, &current);
    Ok(Reply::Return(DD_OK))
}

/// 実機: NULL の描画先 (d3d7rt.golden の setrt-null)。
const DDERR_SETRT_NULL: u32 = 0x8876_0082;

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`。面が DirectDraw の
///   オブジェクトでなければ `End`
/// - 後: NULL なら 0x88760082、DDSCAPS_3DDEVICE の無い面なら DDERR_INVALIDSURFACETYPE。
///   さもなければ描画先を差し替える — フラグは見ない (実機は 1 でも 99 でも DD_OK)。
///   新しい面に参照を一つ足し、古い面の参照を落とす
///   (d3d7rt.golden) @test(sake::guests d3d7rt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい面の参照を足した後で古い面を落とす途中で止まりうる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_render_target(ctx: &mut Ctx<'_, '_, Ddraw>, (this, target, _flags): (ComObject, ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetRenderTarget";
    let _ = device7(ctx.dll(), API, this.0)?;
    if target.0 == 0 {
        return Ok(Reply::Return(DDERR_SETRT_NULL));
    }
    if !surface(ctx.dll(), API, target.0)?.is(super::super::DDSCAPS_3DDEVICE) {
        return Ok(Reply::Return(DDERR_INVALIDSURFACETYPE));
    }
    retain(ctx, API, target.0)?;
    let old = device7_mut(ctx.dll_mut(), API, this.0)?.surface;
    device7_mut(ctx.dll_mut(), API, this.0)?.surface = target.0;
    drop_ref(ctx, old)?;
    Ok(Reply::Return(DD_OK))
}
/// パスの数 1 を書いて DD_OK (実機: d3d7misc.golden の vd — 既定の状態では 1 パス)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn validate_device(ctx: &mut Ctx<'_, '_, Ddraw>, (this, passes): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::ValidateDevice";
    let _ = device7(ctx.dll(), API, this.0)?;
    write_out(ctx, API, passes.get(), &1u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// この装置を作った IDirect3D7 のオブジェクトを書いて DD_OK (実機: d3d7misc.golden の gd3d-same)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_direct3d(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetDirect3D";
    let d3d = device7(ctx.dll(), API, this.0)?.d3d;
    lend(ctx, API, out.get(), d3d)?;
    Ok(Reply::Return(DD_OK))
}

/// DD_OK (実機: d3d7misc.golden の preload — NULL でも頂点バッファでも DD_OK)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn pre_load(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _object): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::PreLoad";
    let _ = device7(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(DD_OK))
}


/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、面でないポインタ、形式の違う面、読めない引数なら `End`
/// - 後: どちらかがテクスチャでない、上の面の大きさが違う、転送元の矩形が空か外、転送先が外なら
///   DDERR_INVALIDPARAMS。そうでなければ転送元の矩形を同じ大きさで転送先の点へ写す。point/rect が NULL なら
///   原点と面全体。flags は立体テクスチャでない面では検査しない (実機: d3d7load.golden)
///   @test(sake::guests d3d7load::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面の帯を読むために借りるか、書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Va, ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn load(ctx: &mut Ctx<'_, '_, Ddraw>, (this, dst, point, src, rect, _flags): (ComObject, ComObject, Va, ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::Load";
    let _ = device7(ctx.dll(), API, this.0)?;
    let (dst_plane, dst_format, dst_texture) = {
        let surface = surface(ctx.dll(), API, dst.0)?;
        (surface.plane, surface.described, surface.is(super::super::DDSCAPS_TEXTURE))
    };
    let (src_plane, src_format, src_texture) = {
        let surface = surface(ctx.dll(), API, src.0)?;
        (surface.plane, surface.described, surface.is(super::super::DDSCAPS_TEXTURE))
    };
    if !dst_texture || !src_texture || dst_plane.width() != src_plane.width() || dst_plane.height() != src_plane.height() {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    if !dst_format.same(&src_format) || !dst_plane.format().is_flat() {
        return Err(unsupported(API, DdrawCase::LoadMixedTextureFormats));
    }
    let from = match read_rect(ctx, API, rect.get())? {
        Some(rect) => rect,
        None => src_plane.bounds(),
    };
    if !src_plane.contains(from) {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let (x, y) = if point.get() == 0 {
        (0, 0)
    } else {
        let words: [u32; 2] = read_words(ctx, API, point.get())?;
        (i32::from_le_bytes(words[0].to_le_bytes()), i32::from_le_bytes(words[1].to_le_bytes()))
    };
    let Ok(width) = i32::try_from(from.width().unwrap_or(0)) else { return Ok(Reply::Return(DDERR_INVALIDPARAMS)) };
    let Ok(height) = i32::try_from(from.height().unwrap_or(0)) else { return Ok(Reply::Return(DDERR_INVALIDPARAMS)) };
    let (Some(right), Some(bottom)) = (x.checked_add(width), y.checked_add(height)) else {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    };
    let to = Rect { left: x, top: y, right, bottom };
    if !dst_plane.contains(to) {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    load_surface(ctx, API, dst.0, src.0, from, to)?;
    Ok(Reply::Return(DD_OK))
}

/// flags 2・記憶した status・x/y の extents の 6 つの DWORD を書いて DD_OK。z の 2 つの DWORD は。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_clip_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetClipStatus";
    let dev = device7(ctx.dll(), API, this.0)?;
    let (status, extents) = dev.clip_status;
    let [x1, x2, y1, y2] = extents;
    write_words(ctx, API, out.get(), &[2, status, x1, x2, y1, y2])?;
    Ok(Reply::Return(DD_OK))
}


/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: size 0 は 0x88760082。それ以外は出力を 0 で埋め、info 1 から 3 は 1 (S_FALSE)、
///   他は E_FAIL (実機: d3d7load.golden — RGB エミュレーションでは texture manager の情報を持たない)
///   @test(sake::guests d3d7load::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_info(ctx: &mut Ctx<'_, '_, Ddraw>, (this, info, out, size): (ComObject, ValueType, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetInfo";
    const E_FAIL: u32 = 0x8000_4005;
    const DDERR_INVALIDPARAMS_82: u32 = 0x8876_0082;
    let _ = device7(ctx.dll(), API, this.0)?;
    if size.0 == 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS_82));
    }
    let zeros = vec![0u8; sake::guest::host_len(size.0)];
    write_out(ctx, API, out.get(), &zeros)?;
    if (1..=3).contains(&info.0) {
        Ok(Reply::Return(1))
    } else {
        Ok(Reply::Return(E_FAIL))
    }
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、読めない入力なら `End`
/// - 後: flags に 0x3 の外のビットがあれば状態を変えず E_INVALIDARG。flags のビット 1 なら status を、
///   ビット 2 なら x/y の extents を記憶して DD_OK。flags 0 は何も変えない。順序の逆転・NaN もそのまま入る
///   (実機: d3d7clip.golden) @test(sake::guests d3d7clip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_clip_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, ptr): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetClipStatus";
    let _ = device7(ctx.dll(), API, this.0)?;
    let first = read_in(ctx, API, ptr.get(), 8)?;
    let word = |bytes: &[u8], index: usize| {
        let at = index.saturating_mul(4);
        u32::from_le_bytes(bytes.get(at..at.saturating_add(4)).unwrap_or(&[0; 4]).try_into().unwrap_or([0; 4]))
    };
    let flags = word(&first, 0);
    let status = word(&first, 1);
    if flags & !3 != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let mut extents = [0u32; 4];
    if flags & 2 != 0 {
        let rest = read_in(ctx, API, ptr.get().saturating_add(8), 16)?;
        for (index, slot) in extents.iter_mut().enumerate() {
            *slot = word(&rest, index);
        }
    }
    let dev = device7_mut(ctx.dll_mut(), API, this.0)?;
    if flags & 1 != 0 {
        dev.clip_status.0 = status;
    }
    if flags & 2 != 0 {
        dev.clip_status.1 = extents;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、読めない入力なら `End`
/// - 後: index の面に 4 つの float のビットを記憶して DD_OK。実機は index を検査しない
///   (d3d7clip.golden の cp-set99) @test(sake::guests d3d7clip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_clip_plane(ctx: &mut Ctx<'_, '_, Ddraw>, (this, index, ptr): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetClipPlane";
    let _ = device7(ctx.dll(), API, this.0)?;
    let bytes = read_in(ctx, API, ptr.get(), 16)?;
    let mut plane = [0u32; 4];
    for (at, slot) in plane.iter_mut().enumerate() {
        let byte = at.checked_mul(4).unwrap_or(0);
        *slot = u32::from_le_bytes(bytes.get(byte..byte.saturating_add(4)).unwrap_or(&[0; 4]).try_into().unwrap_or([0; 4]));
    }
    let dev = device7_mut(ctx.dll_mut(), API, this.0)?;
    if let Some(entry) = dev.clip_planes.iter_mut().find(|(at, _)| *at == index.0) {
        entry.1 = plane;
    } else {
        dev.clip_planes.push((index.0, plane));
    }
    Ok(Reply::Return(DD_OK))
}

/// 記憶した index の面を書いて DD_OK。0 から 31 の未設定の面は 0 (実機: d3d7clip.golden の cpd*)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_clip_plane(ctx: &mut Ctx<'_, '_, Ddraw>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetClipPlane";
    let dev = device7(ctx.dll(), API, this.0)?;
    let plane = dev.clip_planes.iter().find(|(at, _)| *at == index.0).map_or([0u32; 4], |(_, plane)| *plane);
    write_words(ctx, API, out.get(), &plane)?;
    Ok(Reply::Return(DD_OK))
}
