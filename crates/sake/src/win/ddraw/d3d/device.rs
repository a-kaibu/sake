//! IDirect3DDevice7 の生成と、レンダーステート・ビューポート・変換・描画先の管理。

use super::super::api::{DD_OK, DDERR_INVALIDPARAMS, adopt, drop_ref, new_object, read_in, read_rect, retain, surface, write_out};
use super::super::blit::Transfer;
use super::super::surface::copy as copy_surface;
use super::super::tables::{GUID_HAL, GUID_RGB, GUID_TNL, STATE_DEFAULTS};
use super::super::{Device7 as Device7State, Kind};
use super::{DDERR_INVALIDSURFACETYPE, DDERR_NO3D, E_INVALIDARG, d3d7_device, device7, device7_mut, mat_mul};
use crate::end::End;
use crate::win::api::{At, unsupported};
use crate::win::{Env, Reply, Windows, state};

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
pub(in crate::win::ddraw) fn create_device(win: &mut Windows, env: &mut Env<'_>, at: At, [this, guid, surface, out]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::CreateDevice";
    let device = d3d7_device(win, API, this)?;
    let wanted = match read_in(win, env, at, API, guid, 16)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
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
    // 実機: 装置の作成で IDirect3D7 の参照は増えない — 本体の持つ参照だけが残る
    // (d3dver.golden — 装置を作らなくても d3d7-rel は 1 を返す)。
    let mut states = core::array::from_fn(|index| STATE_DEFAULTS.get(index).copied().flatten().unwrap_or(0));
    // 実機: 深度の面が貼り付いた描画先では ZENABLE (7) は 1 になる (d3d7zbuf.golden の rs7)
    let has_zbuf = match win.ddraw.objects.get(&surface).map(|object| &object.kind) {
        Some(Kind::Surface(target)) => target.zbuf.is_some(),
        _ => false,
    };
    if has_zbuf && let Some(slot) = states.get_mut(7) {
        *slot = 1;
    }
    let viewport = initial_viewport(win, surface);
    let transforms = identity_transforms();
    let kind = Kind::Device7(Box::new(Device7State { device, d3d: this, surface, vertex_buffer: None, states, in_scene: false, viewport, transforms, textures: Vec::new(), texstates: Vec::new(), material: [0; 17], lights: Vec::new(), recording: None, state_blocks: Vec::new(), clip_status: (0x01fff000, [0x45000000, 0, 0x45000000, 0]), clip_planes: Vec::new() }));
    let addr = new_object(win, env, &super::super::vtables::IDIRECT3DDEVICE7, kind)?;
    adopt(win, API, device)?;
    if !write_out(win, env, API, out, &addr.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: 有効なステートなら書いて DD_OK。無効なステートは E_INVALIDARG、256 以上は何もせず DD_OK
///   (d3d7dev.golden の set999)
/// - 変える: win
/// - 失敗: 何も変えない
pub(in crate::win::ddraw) fn set_render_state(win: &mut Windows, _: &mut Env<'_>, _: At, [this, st, value]: [u32; 3]) -> Result<Reply, End> {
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
    let dev = device7_mut(win, API, this)?;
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
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: 有効なステートなら値を書いて DD_OK。無効なステートと 256 以上は E_INVALIDARG
///   (d3d7dev.golden の rgb rs*) @test(sake::d3d7dev d3d7dev::the_d3d7dev_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 出力先の検査で止まると値は残る
pub(in crate::win::ddraw) fn get_render_state(win: &mut Windows, env: &mut Env<'_>, _: At, [this, st, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetRenderState";
    let index = usize::try_from(st).unwrap_or(usize::MAX);
    if index >= 256 || STATE_DEFAULTS.get(index).copied().flatten().is_none() {
        device7(win, API, this)?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let dev = device7(win, API, this)?;
    let mut value = dev.states.get(index).copied().ok_or(state("レンダーステートの番号"))?;
    if index == 7 && surface(win, API, dev.surface)?.zbuf.is_none() {
        value = 0;
    }
    if !write_out(win, env, API, out, &value.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: シーンの外ならシーンに入って DD_OK。シーンの中なら D3DERR_SCENE_IN_SCENE
///   (d3d7draw.golden の beginscene-twice) @test(sake::d3d7draw d3d7draw::the_d3d7draw_scenario_matches_windows)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(in crate::win::ddraw) fn begin_scene(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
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
pub(in crate::win::ddraw) fn end_scene(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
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
pub(in crate::win::ddraw) fn get_render_target(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetRenderTarget";
    let target = device7(win, API, this)?.surface;
    retain(win, API, target)?;
    if !write_out(win, env, API, out, &target.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}


/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: D3DDEVICEDESC7 の 236 バイトを書く — このマシンで作れるのは RGB Emulation だけ
///   なので RGB の caps (d3d7rt.golden — 列挙の caps と同じ) @test(sake::d3d7rt d3d7rt::the_d3d7rt_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書き込みの途中で止まりうる
pub(in crate::win::ddraw) fn get_device_caps(win: &mut Windows, env: &mut Env<'_>, _: At, [this, caps]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetCaps";
    let _ = device7(win, API, this)?;
    if !write_out(win, env, API, caps, super::super::tables::RGB_CAPS)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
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
pub(in crate::win::ddraw) fn get_viewport(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetViewport";
    let viewport = device7(win, API, this)?.viewport;
    let mut bytes = Vec::with_capacity(24);
    for value in viewport {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    if !write_out(win, env, API, out, &bytes)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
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
pub(in crate::win::ddraw) fn set_viewport(win: &mut Windows, env: &mut Env<'_>, at: At, [this, viewport]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetViewport";
    let _ = device7(win, API, this)?;
    if viewport == 0 {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    let bytes = match read_in(win, env, at, API, viewport, 24)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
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
pub(in crate::win::ddraw) fn set_transform(win: &mut Windows, env: &mut Env<'_>, at: At, [this, st, matrix]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetTransform";
    let _ = device7(win, API, this)?;
    let bytes = match read_in(win, env, at, API, matrix, 64)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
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
pub(in crate::win::ddraw) fn get_transform(win: &mut Windows, env: &mut Env<'_>, _: At, [this, st, matrix]: [u32; 3]) -> Result<Reply, End> {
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
    if !write_out(win, env, API, matrix, &bytes)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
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
pub(in crate::win::ddraw) fn multiply_transform(win: &mut Windows, env: &mut Env<'_>, at: At, [this, st, matrix]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::MultiplyTransform";
    const E_INVALIDARG: u32 = 0x8007_0057;
    if matrix == 0 {
        return Err(unsupported(API, "NULL の行列"));
    }
    let _ = device7(win, API, this)?;
    if !(1..=6).contains(&st) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let bytes = match read_in(win, env, at, API, matrix, 64)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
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
    *cur = mat_mul(&arg, &current);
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
pub(in crate::win::ddraw) fn set_render_target(win: &mut Windows, env: &mut Env<'_>, at: At, [this, surface, _flags]: [u32; 3]) -> Result<Reply, End> {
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
/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: パスの数 1 を書いて DD_OK (実機: d3d7misc.golden の vd — 既定の状態では 1 パス)
/// - 変える: env
/// - 失敗: 変えうる env
pub(in crate::win::ddraw) fn validate_device(win: &mut Windows, env: &mut Env<'_>, _: At, [this, passes]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::ValidateDevice";
    let _ = device7(win, API, this)?;
    if !write_out(win, env, API, passes, &1u32.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: この装置を作った IDirect3D7 のオブジェクトを書いて DD_OK (実機: d3d7misc.golden の gd3d-same)
/// - 変える: env
/// - 失敗: 変えうる env
pub(in crate::win::ddraw) fn get_direct3d(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetDirect3D";
    let dev = device7(win, API, this)?;
    let d3d = dev.d3d;
    if !write_out(win, env, API, out, &d3d.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: DD_OK (実機: d3d7misc.golden の preload — NULL でも頂点バッファでも DD_OK)
/// - 変える: なし
pub(in crate::win::ddraw) fn pre_load(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _object]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::PreLoad";
    let _ = device7(win, API, this)?;
    Ok(Reply::Return(DD_OK))
}


/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、面でないポインタ、形式の違う面、読めない引数なら `End`
/// - 後: どちらかがテクスチャでない、上の面の大きさが違う、転送元の矩形が空か外、転送先が外なら
///   DDERR_INVALIDPARAMS。そうでなければ転送元の矩形を同じ大きさで転送先の点へ写す。point/rect が NULL なら
///   原点と面全体。flags は立体テクスチャでない面では検査しない (実機: d3d7load.golden)
///   @test(sake::d3d7load d3d7load::the_d3d7load_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 面の帯を読むために借りるか、書く途中で止まる
pub(in crate::win::ddraw) fn load(win: &mut Windows, env: &mut Env<'_>, at: At, [this, dst, point, src, rect, _flags]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::Load";
    let _ = device7(win, API, this)?;
    let (dst_plane, dst_texture) = {
        let surface = surface(win, API, dst)?;
        (surface.plane, surface.texture)
    };
    let (src_plane, src_texture) = {
        let surface = surface(win, API, src)?;
        (surface.plane, surface.texture)
    };
    if !dst_texture || !src_texture || dst_plane.width() != src_plane.width() || dst_plane.height() != src_plane.height() {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    if dst_plane.format() != src_plane.format() {
        return Err(unsupported(API, "形式の違うテクスチャの間の Load"));
    }
    let from = match read_rect(win, env, at, API, rect)? {
        Ok(Some(rect)) => rect,
        Ok(None) => src_plane.bounds(),
        Err(reply) => return Ok(reply),
    };
    if !src_plane.contains(from) {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let (x, y) = if point == 0 {
        (0, 0)
    } else {
        let bytes = match read_in(win, env, at, API, point, 8)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(reply),
        };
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
    let result = copy_surface(win, env, API, dst, src, Transfer { from, to, key: None })?;
    Ok(Reply::Return(result))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: flags 2・記憶した status・x/y の extents の 6 つの DWORD を書いて DD_OK。z の 2 つの DWORD は
///   書かない (EXTENTS2 だけ。実機: d3d7clip.golden の cs0)
/// - 変える: env
/// - 失敗: 変えうる env
pub(in crate::win::ddraw) fn get_clip_status(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetClipStatus";
    let dev = device7(win, API, this)?;
    let (status, extents) = dev.clip_status;
    let mut bytes = Vec::with_capacity(24);
    bytes.extend_from_slice(&2u32.to_le_bytes());
    bytes.extend_from_slice(&status.to_le_bytes());
    for value in extents {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    if !write_out(win, env, API, out, &bytes)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}


/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: size 0 は 0x88760082。それ以外は出力を 0 で埋め、info 1 から 3 は 1 (S_FALSE)、
///   他は E_FAIL (実機: d3d7load.golden — RGB エミュレーションでは texture manager の情報を持たない)
///   @test(sake::d3d7load d3d7load::the_d3d7load_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env
pub(in crate::win::ddraw) fn get_info(win: &mut Windows, env: &mut Env<'_>, _: At, [this, info, out, size]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetInfo";
    const E_FAIL: u32 = 0x8000_4005;
    const DDERR_INVALIDPARAMS_82: u32 = 0x8876_0082;
    let _ = device7(win, API, this)?;
    if size == 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS_82));
    }
    let zeros = vec![0u8; usize::try_from(size).unwrap_or(0)];
    if !write_out(win, env, API, out, &zeros)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if (1..=3).contains(&info) {
        Ok(Reply::Return(1))
    } else {
        Ok(Reply::Return(E_FAIL))
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、読めない入力なら `End`
/// - 後: flags に 0x3 の外のビットがあれば状態を変えず E_INVALIDARG。flags のビット 1 なら status を、
///   ビット 2 なら x/y の extents を記憶して DD_OK。flags 0 は何も変えない。順序の逆転・NaN もそのまま入る
///   (実機: d3d7clip.golden) @test(sake::d3d7clip d3d7clip::the_d3d7clip_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env
pub(in crate::win::ddraw) fn set_clip_status(win: &mut Windows, env: &mut Env<'_>, at: At, [this, ptr]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetClipStatus";
    let _ = device7(win, API, this)?;
    let first = match read_in(win, env, at, API, ptr, 8)? {
        Ok(first) => first,
        Err(reply) => return Ok(reply),
    };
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
        let rest = match read_in(win, env, at, API, ptr.saturating_add(8), 16)? {
            Ok(rest) => rest,
            Err(reply) => return Ok(reply),
        };
        for (index, slot) in extents.iter_mut().enumerate() {
            *slot = word(&rest, index);
        }
    }
    let dev = device7_mut(win, API, this)?;
    if flags & 1 != 0 {
        dev.clip_status.0 = status;
    }
    if flags & 2 != 0 {
        dev.clip_status.1 = extents;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、読めない入力なら `End`
/// - 後: index の面に 4 つの float のビットを記憶して DD_OK。実機は index を検査しない
///   (d3d7clip.golden の cp-set99) @test(sake::d3d7clip d3d7clip::the_d3d7clip_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env
pub(in crate::win::ddraw) fn set_clip_plane(win: &mut Windows, env: &mut Env<'_>, at: At, [this, index, ptr]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetClipPlane";
    let _ = device7(win, API, this)?;
    let bytes = match read_in(win, env, at, API, ptr, 16)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let mut plane = [0u32; 4];
    for (at, slot) in plane.iter_mut().enumerate() {
        let byte = at.checked_mul(4).unwrap_or(0);
        *slot = u32::from_le_bytes(bytes.get(byte..byte.saturating_add(4)).unwrap_or(&[0; 4]).try_into().unwrap_or([0; 4]));
    }
    let dev = device7_mut(win, API, this)?;
    if let Some(entry) = dev.clip_planes.iter_mut().find(|(at, _)| *at == index) {
        entry.1 = plane;
    } else {
        dev.clip_planes.push((index, plane));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: 記憶した index の面を書いて DD_OK。0 から 31 の未設定の面は 0 (実機: d3d7clip.golden の cpd*)。
///   32 以上の未設定の面は実機では初期化されていないメモリなので、ここでは 0 に倒す
/// - 変える: env
/// - 失敗: 変えうる env
pub(in crate::win::ddraw) fn get_clip_plane(win: &mut Windows, env: &mut Env<'_>, _: At, [this, index, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetClipPlane";
    let dev = device7(win, API, this)?;
    let plane = dev.clip_planes.iter().find(|(at, _)| *at == index).map(|(_, plane)| *plane).unwrap_or([0u32; 4]);
    let mut bytes = Vec::with_capacity(16);
    for value in plane {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    if !write_out(win, env, API, out, &bytes)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}
