//! IDirect3D7 の列挙の呼び返し (EnumDevices) と、装置の texture 形式の列挙。

use crate::win::cases::DdrawCase;
use kome::ThreadId;

use super::super::api::DD_OK;
use super::super::tables::{DEVICES, FORMATS};
use super::super::Kind;
use super::{E_INVALIDARG, device7};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::api::unsupported;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::{Reply, state};

const API: &str = "IDirect3D7::EnumDevices";

/// `index` 番目の装置で呼び返しを呼ぶ。
///
/// # 契約
/// - 前: `index` は DEVICES の範囲
/// - 拒む: `index` が DEVICES の外なら `End` (前を破ったときだけ)
/// - 後: 装置の説明・名・caps とデータで呼び返しを呼び、続きは次の装置
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(ThreadId, u32, u32, usize) -> Result<Reply, End>)]
fn call_device(thread: ThreadId, target: u32, context: u32, index: usize) -> Result<Reply, End> {
    let dev = DEVICES.get(index).ok_or(state("列挙の装置の番号"))?;
    let args = vec![
        Arg::Block(dev.desc.to_vec()),
        Arg::Block(dev.name.to_vec()),
        Arg::Block(dev.caps.to_vec()),
        Arg::Value(context),
    ];
    let then = Then::D3dEnum { target, context, next: index.wrapping_add(1) };
    let _ = thread;
    Ok(Reply::Call(Callback { target, args, then }))
}

/// # 契約
/// - 拒む: IDirect3D7 のオブジェクトでなければ `End`
/// - 後: 最初の装置で呼び返しを呼ぶ。装置が無ければ (ありえない) DD_OK
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn enum_devices(ctx: &mut Ctx<'_, '_, Ddraw>, (this, target, context): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    require_d3d7(ctx.dll(), API, this)?;
    call_device(at.thread, target, context, 0)
}

/// 呼び返しが戻った後。0 でなければ次の装置、0 か最後なら DD_OK。
///
/// # 契約
/// - 拒む: `next` が DEVICES の外なら `End` (前を破ったときだけ)
/// - 後: 結果が 0 (D3DENUMRET_CANCEL) ならそこで止めて DD_OK、さもなければ次の装置を呼ぶか
///   (最後なら) DD_OK @test(sake::guests d3d7enum::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::guests d3d7enum::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(ThreadId, u32, u32, usize, u32) -> Result<Reply, End>)]
pub fn returned(thread: ThreadId, target: u32, context: u32, next: usize, result: u32) -> Result<Reply, End> {
    if result == 0 || next >= DEVICES.len() {
        return Ok(Reply::Return(DD_OK));
    }
    let _ = thread;
    call_device(thread, target, context, next)
}


/// 一つの形式で呼び返しを呼ぶ。
///
/// # 契約
/// - 前: `index` は FORMATS の中
/// - 拒む: `index` が外なら `End` (前を破ったときだけ)
/// - 後: 形式のブロックと context で呼び返しを呼ぶ
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(ThreadId, u32, u32, usize) -> Result<Reply, End>)]
fn call_format(thread: ThreadId, target: u32, context: u32, index: usize) -> Result<Reply, End> {
    let format = FORMATS.get(index).ok_or(state("列挙の形式の番号"))?;
    let args = vec![Arg::Block(format.to_vec()), Arg::Value(context)];
    let then = Then::D3dEnumFormats { target, context, next: index.wrapping_add(1) };
    let _ = thread;
    Ok(Reply::Call(Callback { target, args, then }))
}

const API_ENUM_FORMATS: &str = "IDirect3DDevice7::EnumTextureFormats";

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`。呼び返しが NULL なら E_INVALIDARG
///   @test(sake::guests d3d7fmt::the_default_host_matches_windows)
/// - 後: 最初の形式で呼び返しを呼ぶ @test(sake::guests d3d7fmt::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn enum_texture_formats(ctx: &mut Ctx<'_, '_, Ddraw>, (this, target, context): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    let _ = device7(ctx.dll(), API_ENUM_FORMATS, this)?;
    if target == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    call_format(at.thread, target, context, 0)
}

/// 呼び返しが戻った後。0 でなければ次の形式、0 か最後なら DD_OK。
///
/// # 契約
/// - 拒む: `next` が FORMATS の外なら `End` (前を破ったときだけ)
/// - 後: 結果が 0 (D3DENUMRET_CANCEL) ならそこで止めて DD_OK、さもなければ次の形式を呼ぶか
///   (最後なら) DD_OK @test(sake::guests d3d7fmt::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::guests d3d7fmt::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(ThreadId, u32, u32, usize, u32) -> Result<Reply, End>)]
pub fn returned_formats(thread: ThreadId, target: u32, context: u32, next: usize, result: u32) -> Result<Reply, End> {
    if result == 0 || next >= FORMATS.len() {
        return Ok(Reply::Return(DD_OK));
    }
    call_format(thread, target, context, next)
}

/// `this` が IDirect3D7 のオブジェクトであることを確かめる。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでないか、IDirect3D7 でなければ `End`
/// - 後: IDirect3D7 のオブジェクト
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<(), End>)]
fn require_d3d7(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<(), End> {
    let object = ddraw.objects.get(&this).ok_or(unsupported(api, DdrawCase::NotDirectDrawObject))?;
    if !matches!(object.kind, Kind::D3d7 { .. }) {
        return Err(unsupported(api, DdrawCase::NotDirect3d7));
    }
    Ok(())
}

/// 深度の形式 — このマシンの実機は 16 ビットのひとつだけ (d3d7zbuf.golden の zfmt)。
/// 8 個の DWORD: size 32・flags 0x400 (ZBUFFER)・fourcc 0・深さ 16・0・0xffff・0・0。
const ZFORMAT: [u32; 8] = [32, 0x400, 0, 16, 0, 0xffff, 0, 0];

/// # 契約
/// - 拒む: IDirect3D7 のオブジェクトでなければ `End`
/// - 後: 深度の形式ひとつで呼び返しを呼ぶ。結果に関わらず DD_OK (形式はひとつだけ)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn enum_zbuffer_formats(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _guid, target, context): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::EnumZBufferFormats";
    require_d3d7(ctx.dll(), API, this)?;
    let bytes: Vec<u8> = ZFORMAT.iter().flat_map(|dword| dword.to_le_bytes()).collect();
    let args = vec![Arg::Block(bytes), Arg::Value(context)];
    Ok(Reply::Call(Callback { target, args, then: Then::Value(DD_OK) }))
}

/// # 契約
/// - 拒む: IDirect3D7 のオブジェクトでなければ `End`
/// - 後: 管理テクスチャを持たない実装なので何もせず DD_OK (実機: d3d7load.golden の evict)
///   @test(sake::guests d3d7load::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn evict_managed_textures(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    const API_EVICT: &str = "IDirect3D7::EvictManagedTextures";
    require_d3d7(ctx.dll(), API_EVICT, this)?;
    Ok(Reply::Return(DD_OK))
}

