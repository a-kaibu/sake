//! IDirect3DDevice7 の生成と、レンダーステート・ビューポート・変換・描画先の管理。

use crate::win::cases::DdrawCase;
use super::super::api::{DD_OK, DDERR_INVALIDPARAMS, adopt, drop_ref, new_object, read_in, read_rect, retain, surface, write_out};
use super::super::blit::Transfer;
use super::super::surface::copy as copy_surface;
use super::super::tables::{GUID_HAL, GUID_RGB, GUID_TNL, STATE_DEFAULTS};
use super::super::{Device7 as Device7State, Kind};
use super::{DDERR_INVALIDSURFACETYPE, DDERR_NO3D, E_INVALIDARG, d3d7_device, device7, device7_mut, mat_mul};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::api::unsupported;
use crate::win::{Reply, state};

/// # 契約
/// - 拒む: IDirect3D7 のオブジェクトでない、読めない GUID、描画先が DirectDraw のオブジェクトでない、
///   書けない出力先なら `End`。知らない GUID は E_INVALIDARG、HAL・T&L HAL は DDERR_NO3D、
///   DDSCAPS_3DDEVICE の無い面は DDERR_INVALIDSURFACETYPE
/// - 後: 面を描画先に持ちレンダーステートを既定にした装置を参照の数 1 で作り、面と IDirect3D7 の参照を
///   一つずつ増やして DirectDraw の子に数え、その番地を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置を作った後で書けずに止まる
/// - 順序: 面と IDirect3D7 の参照を増やしてから装置を作り、子に数え、番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn create_device(ctx: &mut Ctx<'_, '_, Ddraw>, (this, guid, surface, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::CreateDevice";
    let device = d3d7_device(ctx, API, this)?;
    let wanted = read_in(ctx, API, guid, 16)?;
    if wanted == GUID_HAL || wanted == GUID_TNL {
        // 実機: HAL・T&L HAL の装置はこのマシンでは作れない (測定マシンは古いハードウェアの加速を持たない)。
        return Ok(Reply::Return(DDERR_NO3D));
    }
    if wanted != GUID_RGB {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let surface_d3d = match ctx.dll().objects.get(&surface).map(|object| &object.kind) {
        Some(Kind::Surface(target)) => target.d3d,
        Some(_) => return Err(unsupported(API, DdrawCase::NotDirectDrawSurface)),
        None => return Err(unsupported(API, DdrawCase::NotDirectDrawObject)),
    };
    if !surface_d3d {
        return Ok(Reply::Return(DDERR_INVALIDSURFACETYPE));
    }
    retain(ctx, API, surface)?;
    // 実機: 装置の作成で IDirect3D7 の参照は増えない — 本体の持つ参照だけが残る
    // (d3dver.golden — 装置を作らなくても d3d7-rel は 1 を返す)。
    let mut states = core::array::from_fn(|index| STATE_DEFAULTS.get(index).copied().flatten().unwrap_or(0));
    // 実機: 深度の面が貼り付いた描画先では ZENABLE (7) は 1 になる (d3d7zbuf.golden の rs7)
    let has_zbuf = match ctx.dll().objects.get(&surface).map(|object| &object.kind) {
        Some(Kind::Surface(target)) => target.zbuf.is_some(),
        _ => false,
    };
    if has_zbuf && let Some(slot) = states.get_mut(7) {
        *slot = 1;
    }
    let viewport = initial_viewport(ctx, surface);
    let transforms = identity_transforms();
    let kind = Kind::Device7(Box::new(Device7State { device, d3d: this, surface, vertex_buffer: None, states, in_scene: false, viewport, transforms, textures: Vec::new(), texstates: Vec::new(), material: [0; 17], lights: Vec::new(), recording: None, state_blocks: Vec::new(), clip_status: (0x01fff000, [0x45000000, 0, 0x45000000, 0]), clip_planes: Vec::new() }));
    let addr = new_object(ctx, &super::super::vtables::IDIRECT3DDEVICE7, kind)?;
    adopt(ctx, API, device)?;
    write_out(ctx, API, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: 有効なステートなら書いて DD_OK。無効なステートは E_INVALIDARG、256 以上は何もせず DD_OK
///   (d3d7dev.golden の set999)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn set_render_state(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, value): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetRenderState";
    let index = usize::try_from(st).unwrap_or(usize::MAX);
    if index >= 256 {
        // 実機: 表より大きいステートへの書き込みは無視して DD_OK (d3d7dev.golden の set999)。
        device7(ctx.dll(), API, this)?;
        return Ok(Reply::Return(DD_OK));
    }
    if STATE_DEFAULTS.get(index).copied().flatten().is_none() {
        device7(ctx.dll(), API, this)?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let dev = device7_mut(ctx.dll_mut(), API, this)?;
    if let Some(recording) = dev.recording.as_mut() {
        // 実機: 録画の間は装置に効かずブロックにだけ録られる (d3d7sb.golden の sb-mid — 録画の最中も 0)
        if let Some((_, slot)) = recording.iter_mut().find(|(at, _)| *at == st) {
            *slot = value;
        } else {
            recording.push((st, value));
        }
        return Ok(Reply::Return(DD_OK));
    }
    let slot = dev.states.get_mut(index).ok_or(state("レンダーステートの番号"))?;
    *slot = value;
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn get_render_state(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetRenderState";
    let index = usize::try_from(st).unwrap_or(usize::MAX);
    if index >= 256 || STATE_DEFAULTS.get(index).copied().flatten().is_none() {
        device7(ctx.dll(), API, this)?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let dev = device7(ctx.dll(), API, this)?;
    let mut value = dev.states.get(index).copied().ok_or(state("レンダーステートの番号"))?;
    if index == 7 && surface(ctx.dll(), API, dev.surface)?.zbuf.is_none() {
        value = 0;
    }
    write_out(ctx, API, out, &value.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: シーンの外ならシーンに入って DD_OK。シーンの中なら D3DERR_SCENE_IN_SCENE
///   (d3d7draw.golden の beginscene-twice) @test(sake::guests d3d7draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn begin_scene(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::BeginScene";
    const D3DERR_SCENE_IN_SCENE: u32 = 0x8876_02f8;
    let dev = device7_mut(ctx.dll_mut(), API, this)?;
    if dev.in_scene {
        return Ok(Reply::Return(D3DERR_SCENE_IN_SCENE));
    }
    dev.in_scene = true;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: シーンの中ならシーンを出て DD_OK。シーンの外なら D3DERR_SCENE_NOT_IN_SCENE
///   (d3d7draw.golden の endscene-outside) @test(sake::guests d3d7draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn end_scene(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::EndScene";
    const D3DERR_SCENE_NOT_IN_SCENE: u32 = 0x8876_02f9;
    let dev = device7_mut(ctx.dll_mut(), API, this)?;
    if !dev.in_scene {
        return Ok(Reply::Return(D3DERR_SCENE_NOT_IN_SCENE));
    }
    dev.in_scene = false;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: 描画先の面の参照を一つ増やして書き、DD_OK (d3d7draw.golden の getrt) @test(sake::guests d3d7draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn get_render_target(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetRenderTarget";
    let target = device7(ctx.dll(), API, this)?.surface;
    retain(ctx, API, target)?;
    write_out(ctx, API, out, &target.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}


/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: D3DDEVICEDESC7 の 236 バイトを書く — このマシンで作れるのは RGB Emulation だけ
///   なので RGB の caps (d3d7rt.golden — 列挙の caps と同じ) @test(sake::guests d3d7rt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書き込みの途中で止まりうる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn get_device_caps(ctx: &mut Ctx<'_, '_, Ddraw>, (this, caps): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetCaps";
    let _ = device7(ctx.dll(), API, this)?;
    write_out(ctx, API, caps, super::super::tables::RGB_CAPS)?;
    Ok(Reply::Return(DD_OK))
}


/// 装置を作ったときのビューポート — 描画先いっぱいで z は 0 から 1 (d3d7vp.golden の vp)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 面の幅と高さのビューポート (面が無ければ 0)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, u32) -> [u32; 6])]
fn initial_viewport(ctx: &Ctx<'_, '_, Ddraw>, target: u32) -> [u32; 6] {
    let Some(Kind::Surface(surface)) = ctx.dll().objects.get(&target).map(|object| &object.kind) else {
        return [0, 0, 0, 0, 0, 0x3F80_0000];
    };
    [0, 0, surface.plane.width(), surface.plane.height(), 0, 0x3F80_0000]
}

/// 単位行列の並び (種類 1 から 6。0 は使わないが単位で埋める)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 7 個の単位行列
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn() -> [[u32; 16]; 7])]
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
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: ビューポート (x・y・幅・高さ・minz・maxz) の 24 バイトを書く
///   (d3d7vp.golden) @test(sake::guests d3d7vp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書き込みの途中で止まりうる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn get_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetViewport";
    let viewport = device7(ctx.dll(), API, this)?.viewport;
    let mut bytes = Vec::with_capacity(24);
    for value in viewport {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    write_out(ctx, API, out, &bytes)?;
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn set_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, viewport): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetViewport";
    let _ = device7(ctx.dll(), API, this)?;
    if viewport == 0 {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    let bytes = read_in(ctx, API, viewport, 24)?;
    let mut values = [0u32; 6];
    for (slot, chunk) in values.iter_mut().zip(bytes.as_chunks::<4>().0.iter()) {
        *slot = u32::from_le_bytes(*chunk);
    }
    let target = device7(ctx.dll(), API, this)?.surface;
    let plane = surface(ctx.dll(), API, target)?.plane;
    let fits = u64::from(values[0]).wrapping_add(u64::from(values[2])) <= u64::from(plane.width())
        && u64::from(values[1]).wrapping_add(u64::from(values[3])) <= u64::from(plane.height());
    if !fits {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    device7_mut(ctx.dll_mut(), API, this)?.viewport = values;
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn set_transform(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, matrix): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetTransform";
    let _ = device7(ctx.dll(), API, this)?;
    let bytes = read_in(ctx, API, matrix, 64)?;
    let mut values = [0u32; 16];
    for (slot, chunk) in values.iter_mut().zip(bytes.as_chunks::<4>().0.iter()) {
        *slot = u32::from_le_bytes(*chunk);
    }
    if (1..=6).contains(&st)
        && let Some(slot) = device7_mut(ctx.dll_mut(), API, this)?.transforms.get_mut(usize::try_from(st).unwrap_or(usize::MAX))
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn get_transform(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, matrix): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetTransform";
    let _ = device7(ctx.dll(), API, this)?;
    if !(1..=6).contains(&st) {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    let values = *device7(ctx.dll(), API, this)?.transforms.get(usize::try_from(st).unwrap_or(usize::MAX)).ok_or(state("変換の種類の番号"))?;
    let mut bytes = Vec::with_capacity(64);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    write_out(ctx, API, matrix, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、読めない入力なら `End`、
///   NULL の行列なら `End` (実機はクラッシュする)
/// - 後: 種類 1 から 6 なら行列を 引数×現在 の積で更新して DD_OK (積は逐次に単精度で丸める —
///   実機: d3d7xform.golden で全 16 要素がビット一致)。それ以外の種類は E_INVALIDARG。
///   単位行列との積は元のビットのまま
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn multiply_transform(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, matrix): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::MultiplyTransform";
    const E_INVALIDARG: u32 = 0x8007_0057;
    if matrix == 0 {
        return Err(unsupported(API, DdrawCase::NullMatrix));
    }
    let _ = device7(ctx.dll(), API, this)?;
    if !(1..=6).contains(&st) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let bytes = read_in(ctx, API, matrix, 64)?;
    let mut arg = [0u32; 16];
    for (slot, chunk) in arg.iter_mut().zip(bytes.as_chunks::<4>().0.iter()) {
        *slot = u32::from_le_bytes(*chunk);
    }
    let dev = device7_mut(ctx.dll_mut(), API, this)?;
    let Some(cur) = dev.transforms.get_mut(usize::try_from(st).unwrap_or(usize::MAX)) else {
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn set_render_target(ctx: &mut Ctx<'_, '_, Ddraw>, (this, surface, _flags): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "IDirect3DDevice7::SetRenderTarget";
    let _ = device7(ctx.dll(), API, this)?;
    if surface == 0 {
        return Ok(Reply::Return(DDERR_SETRT_NULL));
    }
    let surface_d3d = match ctx.dll().objects.get(&surface).map(|object| &object.kind) {
        Some(Kind::Surface(state)) => state.d3d,
        Some(_) => return Err(unsupported(API, DdrawCase::NotSurface)),
        None => return Err(unsupported(API, DdrawCase::NotDirectDrawObject)),
    };
    if !surface_d3d {
        return Ok(Reply::Return(DDERR_INVALIDSURFACETYPE));
    }
    retain(ctx, API, surface)?;
    let old = device7_mut(ctx.dll_mut(), API, this)?.surface;
    device7_mut(ctx.dll_mut(), API, this)?.surface = surface;
    let _ = drop_ref(ctx, old)?;
    let _ = at;
    Ok(Reply::Return(DD_OK))
}
/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: パスの数 1 を書いて DD_OK (実機: d3d7misc.golden の vd — 既定の状態では 1 パス)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn validate_device(ctx: &mut Ctx<'_, '_, Ddraw>, (this, passes): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::ValidateDevice";
    let _ = device7(ctx.dll(), API, this)?;
    write_out(ctx, API, passes, &1u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: この装置を作った IDirect3D7 のオブジェクトを書いて DD_OK (実機: d3d7misc.golden の gd3d-same)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn get_direct3d(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetDirect3D";
    let dev = device7(ctx.dll(), API, this)?;
    let d3d = dev.d3d;
    write_out(ctx, API, out, &d3d.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: DD_OK (実機: d3d7misc.golden の preload — NULL でも頂点バッファでも DD_OK)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn pre_load(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _object): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::PreLoad";
    let _ = device7(ctx.dll(), API, this)?;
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn load(ctx: &mut Ctx<'_, '_, Ddraw>, (this, dst, point, src, rect, _flags): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::Load";
    let _ = device7(ctx.dll(), API, this)?;
    let (dst_plane, dst_texture) = {
        let surface = surface(ctx.dll(), API, dst)?;
        (surface.plane, surface.texture)
    };
    let (src_plane, src_texture) = {
        let surface = surface(ctx.dll(), API, src)?;
        (surface.plane, surface.texture)
    };
    if !dst_texture || !src_texture || dst_plane.width() != src_plane.width() || dst_plane.height() != src_plane.height() {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    if dst_plane.format() != src_plane.format() {
        return Err(unsupported(API, DdrawCase::LoadMixedTextureFormats));
    }
    let from = match read_rect(ctx, API, rect)? {
        Some(rect) => rect,
        None => src_plane.bounds(),
    };
    if !src_plane.contains(from) {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let (x, y) = if point == 0 {
        (0, 0)
    } else {
        let bytes = read_in(ctx, API, point, 8)?;
        let mut words = [0u32; 2];
        for (word, part) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*part);
        }
        (i32::from_le_bytes(words[0].to_le_bytes()), i32::from_le_bytes(words[1].to_le_bytes()))
    };
    let width = match i32::try_from(from.width().unwrap_or(0)) {
        Ok(width) => width,
        Err(_) => return Ok(Reply::Return(DDERR_INVALIDPARAMS)),
    };
    let height = match i32::try_from(from.height().unwrap_or(0)) {
        Ok(height) => height,
        Err(_) => return Ok(Reply::Return(DDERR_INVALIDPARAMS)),
    };
    let (Some(right), Some(bottom)) = (x.checked_add(width), y.checked_add(height)) else {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    };
    let to = super::super::blit::Rect { left: x, top: y, right, bottom };
    if !dst_plane.contains(to) {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let result = copy_surface(ctx, API, dst, src, Transfer { from, to, key: None })?;
    Ok(Reply::Return(result))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: flags 2・記憶した status・x/y の extents の 6 つの DWORD を書いて DD_OK。z の 2 つの DWORD は
///   書かない (EXTENTS2 だけ。実機: d3d7clip.golden の cs0)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn get_clip_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetClipStatus";
    let dev = device7(ctx.dll(), API, this)?;
    let (status, extents) = dev.clip_status;
    let mut bytes = Vec::with_capacity(24);
    bytes.extend_from_slice(&2u32.to_le_bytes());
    bytes.extend_from_slice(&status.to_le_bytes());
    for value in extents {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    write_out(ctx, API, out, &bytes)?;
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn get_info(ctx: &mut Ctx<'_, '_, Ddraw>, (this, info, out, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetInfo";
    const E_FAIL: u32 = 0x8000_4005;
    const DDERR_INVALIDPARAMS_82: u32 = 0x8876_0082;
    let _ = device7(ctx.dll(), API, this)?;
    if size == 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS_82));
    }
    let zeros = vec![0u8; usize::try_from(size).unwrap_or(0)];
    write_out(ctx, API, out, &zeros)?;
    if (1..=3).contains(&info) {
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn set_clip_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, ptr): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetClipStatus";
    let _ = device7(ctx.dll(), API, this)?;
    let first = read_in(ctx, API, ptr, 8)?;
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
        let rest = read_in(ctx, API, ptr.saturating_add(8), 16)?;
        for (index, slot) in extents.iter_mut().enumerate() {
            *slot = word(&rest, index);
        }
    }
    let dev = device7_mut(ctx.dll_mut(), API, this)?;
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn set_clip_plane(ctx: &mut Ctx<'_, '_, Ddraw>, (this, index, ptr): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetClipPlane";
    let _ = device7(ctx.dll(), API, this)?;
    let bytes = read_in(ctx, API, ptr, 16)?;
    let mut plane = [0u32; 4];
    for (at, slot) in plane.iter_mut().enumerate() {
        let byte = at.checked_mul(4).unwrap_or(0);
        *slot = u32::from_le_bytes(bytes.get(byte..byte.saturating_add(4)).unwrap_or(&[0; 4]).try_into().unwrap_or([0; 4]));
    }
    let dev = device7_mut(ctx.dll_mut(), API, this)?;
    if let Some(entry) = dev.clip_planes.iter_mut().find(|(at, _)| *at == index) {
        entry.1 = plane;
    } else {
        dev.clip_planes.push((index, plane));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: 記憶した index の面を書いて DD_OK。0 から 31 の未設定の面は 0 (実機: d3d7clip.golden の cpd*)。
///   32 以上の未設定の面は実機では初期化されていないメモリなので、ここでは 0 に倒す
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn get_clip_plane(ctx: &mut Ctx<'_, '_, Ddraw>, (this, index, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetClipPlane";
    let dev = device7(ctx.dll(), API, this)?;
    let plane = dev.clip_planes.iter().find(|(at, _)| *at == index).map(|(_, plane)| *plane).unwrap_or([0u32; 4]);
    let mut bytes = Vec::with_capacity(16);
    for value in plane {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    write_out(ctx, API, out, &bytes)?;
    Ok(Reply::Return(DD_OK))
}
