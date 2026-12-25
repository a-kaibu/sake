//! Reset と TestCooperativeLevel。
//!
//! 実機 (guest/d3d8init.golden): 成功した Reset は裏の面と深度の面を作り直し、据えた物と状態を全て初めの値に戻し、描いている間を終える。
//! 失敗すると、成功するまで装置は D3DERR_DEVICENOTRESET。

use sake::guest::Va;
use sake::win::args::ComObject;
use super::screen::{self, Change, Finish};
use super::chain::{Chain, DEVICELOST, put_count, put_format};
use super::device::equip;
use super::image::{POOL_DEFAULT, get_words};
use super::object::{Kind, unpin};
use super::settle::{Frame, PRESENT, Purpose, Verdict, settle};
use super::state::{Values, release_values};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;

/// D3DERR_DEVICENOTRESET。
const DEVICENOTRESET: u32 = 0x8876_0869;

/// IDirect3DDevice8::TestCooperativeLevel。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: D3D_OK。Reset に失敗した後は D3DERR_DEVICENOTRESET @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn test_cooperative_level(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::TestCooperativeLevel";
    Ok(Reply::Return(if ctx.dll().device(API, this.0)?.lost { DEVICENOTRESET } else { D3D_OK }))
}

/// 種類 `kind` の物が DEFAULT に置かれているか。
///
/// # 契約
/// - 後: DEFAULT の面・テクスチャ・バッファと、スワップチェーンなら真 @test(sake::guests d3d8init::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn volatile(kind: &Kind) -> bool {
    match kind {
        Kind::Chain(_) => true,
        Kind::Surface(image) => image.shape.pool == POOL_DEFAULT,
        Kind::Texture(texture) => texture.first().is_some_and(|shape| shape.pool == POOL_DEFAULT),
        Kind::Vertices(buffer) | Kind::Indices(buffer) => buffer.pool == POOL_DEFAULT,
        Kind::Factory | Kind::Device(_) | Kind::Level(_) | Kind::Volume(_) => false,
    }
}

/// 装置 `this` の据えた物・裏の面・深度の面の留めを外す。
///
/// # 契約
/// - 拒む: 装置でないか、消せなければ `api` の `End`
/// - 後: 装置は面を持たず、状態は空 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで外して止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<Values, End>)]
pub(super) fn strip(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32) -> Result<Values, End> {
    let device = ctx.dll_mut().device_mut(api, this)?;
    let blocks = std::mem::take(&mut device.blocks);
    let state = std::mem::take(&mut device.state);
    let Chain { backs, .. } = std::mem::take(&mut device.chain);
    let (target, depth, auto_depth) = (std::mem::take(&mut device.target), device.depth.take(), device.auto_depth.take());
    let (kept, dropped): (Values, Values) = state.values.into_iter().partition(|(key, _)| key.survives());
    release_values(ctx, api, dropped.into_iter().chain(state.recording.into_iter().flatten()))?;
    for block in blocks.into_values() {
        release_values(ctx, api, block.values)?;
    }
    for surface in backs.into_iter().chain([target]).chain(depth).chain(auto_depth) {
        unpin(ctx, api, surface)?;
    }
    Ok(kept)
}

/// 頼み `frame` の Reset の前に、アプリの持つ物を確かめる。
///
/// # 契約
/// - 拒む: 装置でないか、裏の面・深度の面・スワップチェーン (実機の中が壊れる) を持っていれば `api` の `End`
/// - 後: DEFAULT の物を持っていれば真 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn held(d3d: &D3d8, api: &'static str, this: u32) -> Result<bool, End> {
    let device = d3d.device(api, this)?;
    for surface in device.chain.backs.iter().copied().chain(device.auto_depth) {
        if d3d.object(api, surface)?.is_held() {
            return Err(unsupported(api, D3d8Case::HeldBackBuffer));
        }
    }
    if d3d.any_held(this, |kind| matches!(kind, Kind::Chain(_))) {
        return Err(unsupported(api, D3d8Case::HeldBackBuffer));
    }
    Ok(d3d.any_held(this, volatile))
}

/// 拒む Reset の、答えの HRESULT と、書き戻す裏の面の数。
type Refusal = (u32, Option<u32>);

/// 頼みの語 `words` の Reset の答え。
///
/// # 契約
/// - 拒む: 測っていない頼みか、[`held`] の拒むものなら `api` の `End`
/// - 後: 受ければ頼み、拒めば HRESULT と書き戻す裏の面の数 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn decide(d3d: &D3d8, api: &'static str, this: u32, words: [u32; PRESENT]) -> Result<Result<Frame, Refusal>, End> {
    match settle(words, Purpose::Reset).map_err(|case| unsupported(api, case))? {
        Verdict::Refused => Ok(Err((INVALIDCALL, None))),
        Verdict::Corrected(count) => Ok(Err((INVALIDCALL, Some(count)))),
        Verdict::Unmoded => Err(unsupported(api, D3d8Case::FullScreen)),
        Verdict::Accepted(frame) => Ok(if held(d3d, api, this)? { Err((DEVICELOST, None)) } else { Ok(frame) }),
    }
}

/// IDirect3DDevice8::Reset。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない頼み、裏の面かスワップチェーンを持ったまま、窓が無い、尽きた資源、読めない引数なら `End`
/// - 後: 面を作り直し、[`Key::survives`] の他の状態を初めの値に戻し、状態の塊を捨てて D3D_OK。最後のエラーは変えない。拒む頼みは裏の面の数を直して INVALIDCALL、DEFAULT の資源を持っていれば D3DERR_DEVICELOST で、装置は D3DERR_DEVICENOTRESET になる @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の面を消した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn reset(ctx: &mut Ctx<'_, '_, D3d8>, (this, present): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::Reset";
    ctx.dll().device(API, this.0)?;
    let words = get_words(ctx, API, present.get())?;
    put_format(ctx, API, present.get(), words, settle(words, Purpose::Reset).map_err(|case| unsupported(API, case))?)?;
    let frame = match decide(ctx.dll(), API, this.0, words)? {
        Ok(frame) => frame,
        Err((answer, count)) => {
            ctx.dll_mut().device_mut(API, this.0)?.lost = true;
            if let Some(count) = count {
                put_count(ctx, API, present.get(), count)?;
            }
            return Ok(Reply::Return(answer));
        }
    };
    let current = ctx.dll().full.get(&this.0).copied();
    if frame.full {
        let chain_window = ctx.dll().device(API, this.0)?.chain.window;
        let window = if frame.window == 0 { chain_window } else { frame.window };
        let cover = screen::covering(ctx, API, window, current)?;
        let finish = Finish::Reset { device: this.0, frame, present: present.get() };
        return screen::run(ctx, Change::new(current, Some([frame.width, frame.height]), Some(cover), finish));
    }
    if let Some(full) = current {
        let finish = Finish::Reset { device: this.0, frame, present: present.get() };
        return screen::run(ctx, Change::new(Some(full), Some(screen::home(full)), None, finish));
    }
    let kept = strip(ctx, API, this.0)?;
    equip(ctx, API, this.0, frame, kept)?;
    put_count(ctx, API, present.get(), frame.count)?;
    Ok(Reply::Return(D3D_OK))
}
