//! 固定の計算の状態: 変換の行列・材質・光・切り取りの面・視野・切り取りの矩形・面の分け方・パレット。
//!
//! 実機 (guest/d3d9param.golden): 値は確かめずに覚える。据えていない光を読むと D3DERR_INVALIDCALL で、点けるか消すだけで既定の平行光が
//! 据わる。点いている印は 0x80。SetClipStatus だけはブロックの記録中も装置の値を変える (guest/d3d9block.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake::guest::Va;
use sake::win::args::{Bool32, ComObject, Index, SingleBits};
use super::image::{get_or_raise, get_words, put_words};
use sake_d3d9_core::d3d9::surface::Viewport;
use super::state::{Key, set_value};
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_d3d9_core::common::{DEFAULT_LIGHT, LIGHT, LIGHT_ON, is_transform};
use sake_raster::fixed3d::mat_mul;

/// 据えられる切り取りの面の数 (D3DCAPS9 の MaxUserClipPlanes)。
const PLANES: u32 = 6;
/// パレットの色の数。
const COLORS: usize = 256;

/// 装置 `this` の状態 `key` に、`from` から読んだ `N` 語を据える。
///
/// # 契約
/// - 拒む: 装置でないか、読めない引数なら `api` の `End`
/// - 後: 値は読んだ語で、答えは D3D_OK @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Key, u32) -> Result<Reply, End>)]
fn adopt<const N: usize>(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, key: Key, from: u32) -> Result<Reply, End> {
    ctx.dll().device(api, this)?;
    let words: [u32; N] = get_words(ctx, api, from)?;
    set_value(ctx, api, this, key, words.as_slice().into())?;
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` の状態 `key` の今の値を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `api` の `End`
/// - 後: 値を書いて D3D_OK。据えていなければ何も書かず INVALIDCALL @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Key, u32) -> Result<Reply, End>)]
pub(super) fn show(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, key: Key, out: u32) -> Result<Reply, End> {
    let Some(words) = ctx.dll().device(api, this)?.state.value(key).map(<[u32]>::to_vec) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    put_words(ctx, api, out, &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// 変換の番号 `index` の状態。
///
/// # 契約
/// - 拒む: Direct3D 9 に無い番号なら `api` の `End`
/// - 後: その番号の行列の状態 @test(sake::guests d3d9state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
fn matrix(api: &'static str, index: u32) -> Result<Key, End> {
    if is_transform(index) { Ok(Key::Transform(index)) } else { Err(unsupported(api, D3d9Case::TransformState)) }
}

/// IDirect3DDevice9::SetTransform。
///
/// # 契約
/// - 拒む: 装置でない、無い変換の番号、読めない行列なら `End`
/// - 後: 番号の行列は渡した値 @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn set_transform(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, from): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetTransform";
    adopt::<16>(ctx, API, this.0, matrix(API, index.0)?, from.get())
}

/// IDirect3DDevice9::GetTransform。
///
/// # 契約
/// - 拒む: 装置でない、無い変換の番号、書けない出力先なら `End`
/// - 後: 番号の行列 (設定していなければ単位行列) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_transform(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetTransform";
    show(ctx, API, this.0, matrix(API, index.0)?, out.get())
}

/// IDirect3DDevice9::MultiplyTransform。渡した行列を今の行列の左から掛ける。
///
/// # 契約
/// - 拒む: 装置でない、無い変換の番号、読めない行列、ブロックの記録中なら `End`
/// - 後: 番号の行列は (渡した行列)×(今の行列) で、掛けて足すごとに単精度に丸めた @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn multiply_transform(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, from): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::MultiplyTransform";
    let key = matrix(API, index.0)?;
    let state = &ctx.dll().device(API, this.0)?.state;
    let now = state.words(key).ok_or(sake::win::state("十六語でない変換の行列"))?;
    if state.recording.is_some() {
        return Err(unsupported(API, D3d9Case::RecordingCall));
    }
    let given = get_words(ctx, API, from.get())?;
    set_value(ctx, API, this.0, key, mat_mul(&given, &now).as_slice().into())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetMaterial。
///
/// # 契約
/// - 拒む: 装置でないか、読めない材質なら `End`
/// - 後: 材質は渡した語のまま @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_material(ctx: &mut Ctx<'_, '_, D3d9>, (this, material): (ComObject, Va)) -> Result<Reply, End> {
    adopt::<17>(ctx, "IDirect3DDevice9::SetMaterial", this.0, Key::Material, material.get())
}

/// IDirect3DDevice9::GetMaterial。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 今の材質 (設定していなければ全て 0) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_material(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    show(ctx, "IDirect3DDevice9::GetMaterial", this.0, Key::Material, out.get())
}

/// IDirect3DDevice9::SetLight。
///
/// # 契約
/// - 拒む: 装置でないか、読めない光なら `End`
/// - 後: 光は渡した語のまま。初めて据えた光は消えていて、前に据えた光の点き方は変わらない @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn set_light(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, light): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetLight";
    let known = ctx.dll().device(API, this.0)?.state.value(Key::LightOn(index.0)).is_some();
    let reply = adopt::<LIGHT>(ctx, API, this.0, Key::Light(index.0), light.get())?;
    if !known {
        set_value(ctx, API, this.0, Key::LightOn(index.0), 0.into())?;
    }
    Ok(reply)
}

/// IDirect3DDevice9::GetLight。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 据えた光。据えても点けてもいなければ何も書かず INVALIDCALL @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_light(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    show(ctx, "IDirect3DDevice9::GetLight", this.0, Key::Light(index.0), out.get())
}

/// IDirect3DDevice9::LightEnable。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 光は 0 でない `enable` で点き、0 で消える。据えていない光には既定の平行光が据わる @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Bool32)) -> Result<Reply, End>)]
pub(super) fn light_enable(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, enable): (ComObject, Index, Bool32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::LightEnable";
    if ctx.dll().device(API, this.0)?.state.value(Key::Light(index.0)).is_none() {
        set_value(ctx, API, this.0, Key::Light(index.0), DEFAULT_LIGHT.as_slice().into())?;
    }
    let mark = if enable.0 == 0 { 0 } else { LIGHT_ON };
    set_value(ctx, API, this.0, Key::LightOn(index.0), mark.into())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetLightEnable。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 点いていれば 0x80、消えていれば 0。据えても点けてもいなければ何も書かず INVALIDCALL @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_light_enable(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    show(ctx, "IDirect3DDevice9::GetLightEnable", this.0, Key::LightOn(index.0), out.get())
}

/// IDirect3DDevice9::SetClipPlane。
///
/// # 契約
/// - 拒む: 装置でない、据えられる数を超える番号、読めない面なら `End`
/// - 後: 面の式は渡した四語 @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn set_clip_plane(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, plane): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetClipPlane";
    if index.0 >= PLANES {
        return Err(unsupported(API, D3d9Case::PlaneIndex));
    }
    adopt::<4>(ctx, API, this.0, Key::Plane(index.0), plane.get())
}

/// IDirect3DDevice9::GetClipPlane。
///
/// # 契約
/// - 拒む: 装置でない、測っていない番号、書けない出力先なら `End`
/// - 後: 面の式 (据えていなければ 0)。6 番と 7 番も 0 で読める @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_clip_plane(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetClipPlane";
    if !Key::Plane(index.0).known() {
        return Err(unsupported(API, D3d9Case::PlaneIndex));
    }
    show(ctx, API, this.0, Key::Plane(index.0), out.get())
}

/// IDirect3DDevice9::SetClipStatus。
///
/// # 契約
/// - 拒む: 装置でないか、読めない引数なら `End`
/// - 後: 切り取りの結果は渡した二語。ブロックの記録中も装置の値が変わる @test(sake::guests d3d9param::the_default_host_matches_windows) @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_clip_status(ctx: &mut Ctx<'_, '_, D3d9>, (this, status): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetClipStatus";
    ctx.dll().device(API, this.0)?;
    let words = get_words(ctx, API, status.get())?;
    let device = ctx.dll_mut().device_mut(API, this.0)?;
    device.clip_status = words;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetClipStatus。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 切り取りの結果の二語 (設定していなければ 0 と 0xFFFFFFFF) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_clip_status(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetClipStatus";
    let words = ctx.dll().device(API, this.0)?.clip_status;
    put_words(ctx, API, out.get(), &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetViewport。
///
/// # 契約
/// - 拒む: 装置でないか、読めない引数なら `End`
/// - 後: 視野は渡した範囲で、浅い奥行きは [`Viewport::new`] が開く @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_viewport(ctx: &mut Ctx<'_, '_, D3d9>, (this, from): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetViewport";
    ctx.dll().device(API, this.0)?;
    let words = Viewport::new(get_words(ctx, API, from.get())?).words();
    set_value(ctx, API, this.0, Key::Viewport, words.as_slice().into())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetViewport。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 今の視野 @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_viewport(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    show(ctx, "IDirect3DDevice9::GetViewport", this.0, Key::Viewport, out.get())
}

/// IDirect3DDevice9::SetScissorRect。
///
/// # 契約
/// - 拒む: 装置でないか、読めない矩形なら `End`
/// - 後: 切り取りの矩形は渡した四語のまま (描く先の外でも、裏返っていても) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_scissor_rect(ctx: &mut Ctx<'_, '_, D3d9>, (this, rect): (ComObject, Va)) -> Result<Reply, End> {
    adopt::<4>(ctx, "IDirect3DDevice9::SetScissorRect", this.0, Key::Scissor, rect.get())
}

/// IDirect3DDevice9::GetScissorRect。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 今の切り取りの矩形 (設定していなければ描く先の全体) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_scissor_rect(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    show(ctx, "IDirect3DDevice9::GetScissorRect", this.0, Key::Scissor, out.get())
}

/// IDirect3DDevice9::SetNPatchMode。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 面の分け方の細かさは渡した値のまま @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, SingleBits)) -> Result<Reply, End>)]
pub(super) fn set_n_patch_mode(ctx: &mut Ctx<'_, '_, D3d9>, (this, segments): (ComObject, SingleBits)) -> Result<Reply, End> {
    set_value(ctx, "IDirect3DDevice9::SetNPatchMode", this.0, Key::Patch, segments.0.into())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetNPatchMode。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 今の細かさ (設定していなければ 0) を ST(0) で返す @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_n_patch_mode(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    let device = ctx.dll().device("IDirect3DDevice9::GetNPatchMode", this.0)?;
    Ok(Reply::ReturnSingle(device.state.word(Key::Patch).absent(Absent::Unset, 0)))
}

/// IDirect3DDevice9::SetSoftwareVertexProcessing。装置はいつも頂点をハードウェアで処理する振る舞いで作る。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 0 なら D3D_OK、他は INVALIDCALL @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Bool32)) -> Result<Reply, End>)]
pub(super) fn set_software_vertex_processing(ctx: &mut Ctx<'_, '_, D3d9>, (this, software): (ComObject, Bool32)) -> Result<Reply, End> {
    ctx.dll().device("IDirect3DDevice9::SetSoftwareVertexProcessing", this.0)?.hardware_vertices("IDirect3DDevice9::SetSoftwareVertexProcessing")?;
    Ok(Reply::Return(if software.0 == 0 { D3D_OK } else { INVALIDCALL }))
}

/// IDirect3DDevice9::GetSoftwareVertexProcessing。
///
/// # 契約
/// - 拒む: 装置でないか、測っていない振る舞いの装置なら `End`
/// - 後: 0 @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_software_vertex_processing(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetSoftwareVertexProcessing";
    ctx.dll().device(API, this.0)?.hardware_vertices(API)?;
    Ok(Reply::Return(0))
}

/// IDirect3DDevice9::SetPaletteEntries。
///
/// # 契約
/// - 拒む: 装置でないか、読めない色なら `End`
/// - 後: 番号のパレットは渡した 256 色のまま @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn set_palette_entries(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, entries): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetPaletteEntries";
    ctx.dll().device(API, this.0)?;
    let colors: [u32; COLORS] = get_words(ctx, API, entries.get())?;
    let device = ctx.dll_mut().device_mut(API, this.0)?;
    device.palettes.insert(index.0, Box::new(colors));
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetPaletteEntries。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 据えた 256 色を書いて D3D_OK。色を据えていない番号ならアクセス違反の例外 @test(sake::guests d3d9reset::the_default_host_matches_windows) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_palette_entries(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetPaletteEntries";
    let Some(colors) = ctx.dll().device(API, this.0)?.palettes.get(&index.0).cloned() else {
        // 実機の d3d9.dll は、色を据えていない番号の表を読むとアクセス違反を起こす。
        return get_or_raise::<1>(ctx, 0)?.err().ok_or(state("番地 0 が読めた"));
    };
    put_words(ctx, API, out.get(), colors.as_slice())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetCurrentTexturePalette。
///
/// # 契約
/// - 拒む: 装置でないか、色を決めていない番号 (実機ではプロセスが落ちる) なら `End`
/// - 後: 今のパレットは `index` 番 @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn set_current_texture_palette(ctx: &mut Ctx<'_, '_, D3d9>, (this, index): (ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetCurrentTexturePalette";
    if !ctx.dll().device(API, this.0)?.palettes.contains_key(&index.0) {
        return Err(unsupported(API, D3d9Case::PaletteUnset));
    }
    set_value(ctx, API, this.0, Key::Palette, index.0.into())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetCurrentTexturePalette。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 今のパレットの番号 (設定していなければ 0xFFFF) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_current_texture_palette(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    show(ctx, "IDirect3DDevice9::GetCurrentTexturePalette", this.0, Key::Palette, out.get())
}
