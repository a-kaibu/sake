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

mod pipeline;

pub(in crate::d3d9) use pipeline::*;

/// 据えられる切り取りの面の数 (D3DCAPS9 の MaxUserClipPlanes)。
const PLANES: u32 = 6;
/// パレットの色の数。
const COLORS: usize = 256;

/// 装置 `this` の状態 `key` に、`from` から読んだ `N` 語を据える。
///
/// # 契約
/// - 拒む: 装置でないか、読めない引数なら `api` の `End`
/// - 後: 値は読んだ語で、答えは D3D_OK @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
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
fn matrix(api: &'static str, index: u32) -> Result<Key, End> {
    if is_transform(index) { Ok(Key::Transform(index)) } else { Err(unsupported(api, D3d9Case::TransformState)) }
}

/// IDirect3DDevice9::SetTransform。
///
/// # 契約
/// - 拒む: 装置でない、無い変換の番号、読めない行列なら `End`
/// - 後: 番号の行列は渡した値 @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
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
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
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
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_material(ctx: &mut Ctx<'_, '_, D3d9>, (this, material): (ComObject, Va)) -> Result<Reply, End> {
    adopt::<17>(ctx, "IDirect3DDevice9::SetMaterial", this.0, Key::Material, material.get())
}

/// IDirect3DDevice9::GetMaterial。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 今の材質 (設定していなければ全て 0) @test(sake::guests d3d9param::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_material(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    show(ctx, "IDirect3DDevice9::GetMaterial", this.0, Key::Material, out.get())
}

/// IDirect3DDevice9::SetLight。
///
/// # 契約
/// - 拒む: 装置でないか、読めない光なら `End`
/// - 後: 光は渡した語のまま。初めて据えた光は消えていて、前に据えた光の点き方は変わらない @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_light(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    show(ctx, "IDirect3DDevice9::GetLight", this.0, Key::Light(index.0), out.get())
}

/// IDirect3DDevice9::LightEnable。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 光は 0 でない `enable` で点き、0 で消える。据えていない光には既定の平行光が据わる @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_light_enable(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    show(ctx, "IDirect3DDevice9::GetLightEnable", this.0, Key::LightOn(index.0), out.get())
}
