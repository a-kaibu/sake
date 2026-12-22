//! 固定の計算の状態: 変換の行列、材質、光、切り取りの面、ビューポート、パレット。
//!
//! 実機 (guest/d3d8state.golden): 変換の番号は D3DTS_VIEW・D3DTS_PROJECTION・D3DTS_TEXTURE0 から 7・D3DTS_WORLDMATRIX(0 から 255)。
//! MultiplyTransform は渡した行列を今の行列の左から掛ける。点けただけの光は既定の平行光で、点いている印は 0x80。

use super::image::{get_words, put_words};
use super::state::{Key, ONE, set_value};
use super::{D3D_OK, D3d8, INVALIDCALL};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::ctx::Ctx;
use crate::win::ddraw::d3d::mat_mul;

/// 切り取りの面の数 (実機が受けた番号)。
const PLANES: u32 = 7;
/// D3DLIGHT8 の語の数。
const LIGHT: usize = 26;
/// 点けた印。
const LIGHT_ON: u32 = 0x80;
/// 据えずに点けた光: 白い平行光 (D3DLIGHT_DIRECTIONAL) で、向きは +z。
const DEFAULT_LIGHT: [u32; LIGHT] = [3, ONE, ONE, ONE, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, ONE, 0, 0, 0, 0, 0, 0, 0];
/// 遠い方の奥行が近い方以下のときに、近い方に足す奥行 (0.001)。
const DEPTH_STEP: f32 = 0.001;

/// 変換の番号 (D3DTRANSFORMSTATETYPE) か。
///
/// # 契約
/// - 後: 実機が受けた番号なら真 @test(sake::guests d3d8state::the_default_host_matches_windows) @kani(d3d8_transforms)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn is_transform(state: u32) -> bool {
    matches!(state, 2 | 3 | 16..=23 | 256..=511)
}

/// IDirect3DDevice8::SetTransform。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、変換でない番号、読めない行列なら `End`
/// - 後: 行列を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_transform(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, matrix): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetTransform";
    ctx.dll().device(API, this)?;
    if !is_transform(index) {
        return Err(unsupported(API, D3d8Case::StateNumber));
    }
    let words: [u32; 16] = get_words(ctx, API, matrix)?;
    set_value(ctx, API, this, Key::Transform(index), words.to_vec())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::MultiplyTransform。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、変換でない番号、読めない行列なら `End`
/// - 後: 渡した行列と今の行列の積を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn multiply_transform(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, matrix): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::MultiplyTransform";
    ctx.dll().device(API, this)?;
    if !is_transform(index) {
        return Err(unsupported(API, D3d8Case::StateNumber));
    }
    let given = get_words(ctx, API, matrix)?;
    let now = transform(ctx.dll(), API, this, index)?;
    set_value(ctx, API, this, Key::Transform(index), mat_mul(&given, &now).to_vec())?;
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` の変換 `index` の今の行列。
///
/// # 契約
/// - 拒む: 装置でなければ `api` の `End`
/// - 後: 据えた行列か単位行列 @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&D3d8, &str, u32, u32) -> Result<[u32; 16], End>)]
fn transform(d3d: &D3d8, api: &'static str, this: u32, index: u32) -> Result<[u32; 16], End> {
    let state = &d3d.device(api, this)?.state;
    Ok(std::array::from_fn(|at| state.word(Key::Transform(index), at)))
}

/// IDirect3DDevice8::GetTransform。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 行列を書いて D3D_OK。変換でない番号は何も書かず INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_transform(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetTransform";
    ctx.dll().device(API, this)?;
    if !is_transform(index) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let matrix = transform(ctx.dll(), API, this, index)?;
    put_words(ctx, API, out, &matrix)?;
    Ok(Reply::Return(D3D_OK))
}

/// 状態 `key` の今の値を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でないか、書けなければ `api` の `End`
/// - 後: 値を書いて D3D_OK。初めの無い状態を据えていなければ何も書かず INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Key, u32) -> Result<Reply, End>)]
fn give_value(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, key: Key, out: u32) -> Result<Reply, End> {
    let Some(words) = ctx.dll().device(api, this)?.state.value(key).map(<[u32]>::to_vec) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    put_words(ctx, api, out, &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::SetMaterial。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めない材質なら `End`
/// - 後: 材質を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_material(ctx: &mut Ctx<'_, '_, D3d8>, (this, material): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetMaterial";
    ctx.dll().device(API, this)?;
    let words: [u32; 17] = get_words(ctx, API, material)?;
    set_value(ctx, API, this, Key::Material, words.to_vec())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetMaterial。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 材質を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_material(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetMaterial";
    give_value(ctx, API, this, Key::Material, out)
}

/// IDirect3DDevice8::SetLight。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めない光なら `End`
/// - 後: 光を据えて D3D_OK。初めて据えた光は消えている @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_light(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, light): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetLight";
    let known = ctx.dll().device(API, this)?.state.value(Key::LightOn(index)).is_some();
    let words: [u32; LIGHT] = get_words(ctx, API, light)?;
    set_value(ctx, API, this, Key::Light(index), words.to_vec())?;
    if !known {
        set_value(ctx, API, this, Key::LightOn(index), vec![0])?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetLight。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 光を書いて D3D_OK。据えても点けてもいない番号は何も書かず INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_light(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetLight";
    give_value(ctx, API, this, Key::Light(index), out)
}

/// IDirect3DDevice8::LightEnable。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: 光を点けるか消して D3D_OK。据えていない光は既定の光になる @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 灯りを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn light_enable(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, enable): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::LightEnable";
    if ctx.dll().device(API, this)?.state.value(Key::Light(index)).is_none() {
        set_value(ctx, API, this, Key::Light(index), DEFAULT_LIGHT.to_vec())?;
    }
    set_value(ctx, API, this, Key::LightOn(index), vec![if enable == 0 { 0 } else { LIGHT_ON }])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetLightEnable。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 点いていれば 0x80、消えていれば 0 を書いて D3D_OK。据えても点けてもいない番号は何も書かず INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_light_enable(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetLightEnable";
    give_value(ctx, API, this, Key::LightOn(index), out)
}

/// IDirect3DDevice8::SetClipPlane。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない番号、読めない面なら `End`
/// - 後: 切り取りの面を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_clip_plane(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, plane): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetClipPlane";
    ctx.dll().device(API, this)?;
    if index >= PLANES {
        return Err(unsupported(API, D3d8Case::PlaneIndex));
    }
    let words: [u32; 4] = get_words(ctx, API, plane)?;
    set_value(ctx, API, this, Key::Plane(index), words.to_vec())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetClipPlane。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない番号、書けない出力先なら `End`
/// - 後: 切り取りの面を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_clip_plane(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetClipPlane";
    ctx.dll().device(API, this)?;
    if index >= PLANES {
        return Err(unsupported(API, D3d8Case::PlaneIndex));
    }
    give_value(ctx, API, this, Key::Plane(index), out)
}

/// IDirect3DDevice8::SetClipStatus。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めない引数なら `End`
/// - 後: 二つの語を覚えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_clip_status(ctx: &mut Ctx<'_, '_, D3d8>, (this, status): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetClipStatus";
    ctx.dll().device(API, this)?;
    let words = get_words(ctx, API, status)?;
    ctx.dll_mut().device_mut(API, this)?.clip_status = words;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetClipStatus。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 覚えた二つの語 (初めは 0 と全ての桁) を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_clip_status(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetClipStatus";
    let words = ctx.dll().device(API, this)?.clip_status;
    put_words(ctx, API, out, &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// 大きさ `size` の描く先に据えるビューポート。
///
/// # 契約
/// - 拒む: 描く先の外へ出る矩形なら `None`
/// - 後: 遠い方の奥行が近い方以下なら、近い方に 0.001 を足した奥行にした語 @test(sake::guests d3d8state::the_default_host_matches_windows) @kani(d3d8_views)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn([u32; 6], (u32, u32)) -> Option<[u32; 6]>)]
pub(super) fn settled_view(words: [u32; 6], size: (u32, u32)) -> Option<[u32; 6]> {
    let [x, y, width, height, near, far] = words;
    let inside = x.checked_add(width)? <= size.0 && y.checked_add(height)? <= size.1;
    let far = if f32::from_bits(near) >= f32::from_bits(far) { (f32::from_bits(near) + DEPTH_STEP).to_bits() } else { far };
    inside.then_some([x, y, width, height, near, far])
}

/// IDirect3DDevice8::SetViewport。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めないビューポートなら `End`
/// - 後: ビューポートを据えて D3D_OK。描く先の外へ出れば何も変えず INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_viewport(ctx: &mut Ctx<'_, '_, D3d8>, (this, view): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetViewport";
    let target = ctx.dll().device(API, this)?.target;
    let shape = ctx.dll().image(API, target)?.shape;
    let words = get_words(ctx, API, view)?;
    let Some(view) = settled_view(words, (shape.width, shape.height)) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    set_value(ctx, API, this, Key::Viewport, view.to_vec())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetViewport。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: ビューポートを書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_viewport(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetViewport";
    give_value(ctx, API, this, Key::Viewport, out)
}

/// IDirect3DDevice8::SetPaletteEntries。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めないパレットなら `End`
/// - 後: パレットを覚えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_palette_entries(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, entries): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetPaletteEntries";
    ctx.dll().device(API, this)?;
    let words: [u32; 256] = get_words(ctx, API, entries)?;
    ctx.dll_mut().device_mut(API, this)?.palettes.insert(index, words.to_vec());
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetPaletteEntries。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、据えていないパレット (実機は落ちる)、書けない出力先なら `End`
/// - 後: パレットを書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_palette_entries(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetPaletteEntries";
    let entries = ctx.dll().device(API, this)?.palettes.get(&index).cloned().ok_or(unsupported(API, D3d8Case::PaletteUnset))?;
    put_words(ctx, API, out, &entries)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::SetCurrentTexturePalette。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: 番号を据えて D3D_OK (パレットを据えていない番号も) @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を据える途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_current_texture_palette(ctx: &mut Ctx<'_, '_, D3d8>, (this, index): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetCurrentTexturePalette";
    ctx.dll().device(API, this)?;
    set_value(ctx, API, this, Key::Palette, vec![index])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetCurrentTexturePalette。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 番号 (初めは 0xffff) を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_current_texture_palette(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetCurrentTexturePalette";
    give_value(ctx, API, this, Key::Palette, out)
}
