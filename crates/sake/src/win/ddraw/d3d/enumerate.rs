//! IDirect3D7 の列挙の呼び返し (EnumDevices) と、装置の texture 形式の列挙。

use kome::ThreadId;

use super::super::api::DD_OK;
use super::super::tables::{DEVICES, FORMATS};
use super::super::Kind;
use super::{E_INVALIDARG, device7};
use crate::end::End;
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
pub(in crate::win::ddraw) fn enum_devices(win: &mut Windows, _: &mut Env<'_>, at: At, [this, target, ctx]: [u32; 3]) -> Result<Reply, End> {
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
pub(in crate::win::ddraw) fn enum_texture_formats(win: &mut Windows, _: &mut Env<'_>, at: At, [this, target, ctx]: [u32; 3]) -> Result<Reply, End> {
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

/// 深度の形式 — このマシンの実機は 16 ビットのひとつだけ (d3d7zbuf.golden の zfmt)。
/// 8 個の DWORD: size 32・flags 0x400 (ZBUFFER)・fourcc 0・深さ 16・0・0xffff・0・0。
const ZFORMAT: [u32; 8] = [32, 0x400, 0, 16, 0, 0xffff, 0, 0];

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3D7 のオブジェクトでなければ `End`
/// - 後: 深度の形式ひとつで呼び返しを呼ぶ。結果に関わらず DD_OK (形式はひとつだけ)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(in crate::win::ddraw) fn enum_zbuffer_formats(win: &mut Windows, _: &mut Env<'_>, at: At, [this, _guid, target, ctx]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::EnumZBufferFormats";
    let object = win.ddraw.objects.get(&this).ok_or(unsupported(API, "DirectDraw のオブジェクトでないポインタ"))?;
    if !matches!(object.kind, Kind::D3d7 { .. }) {
        return Err(unsupported(API, "IDirect3D7 のオブジェクトでないポインタ"));
    }
    let bytes: Vec<u8> = ZFORMAT.iter().flat_map(|dword| dword.to_le_bytes()).collect();
    let args = vec![Arg::Block(bytes), Arg::Value(ctx)];
    let _ = at;
    Ok(Reply::Call(Callback { target, args, then: Then::Value(DD_OK) }))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3D7 のオブジェクトでなければ `End`
/// - 後: 管理テクスチャを持たない実装なので何もせず DD_OK (実機: d3d7load.golden の evict)
///   @test(sake::d3d7load d3d7load::the_d3d7load_scenario_matches_windows)
/// - 変える: なし
pub(in crate::win::ddraw) fn evict_managed_textures(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    const API_EVICT: &str = "IDirect3D7::EvictManagedTextures";
    let object = win.ddraw.objects.get(&this).ok_or(unsupported(API_EVICT, "DirectDraw のオブジェクトでないポインタ"))?;
    if !matches!(object.kind, Kind::D3d7 { .. }) {
        return Err(unsupported(API_EVICT, "IDirect3D7 のオブジェクトでないポインタ"));
    }
    Ok(Reply::Return(DD_OK))
}

