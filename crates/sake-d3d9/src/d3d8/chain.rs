//! 裏の面の並びと、窓へ出すこと: Present・GetBackBuffer・追加のスワップチェーン。

use sake_save::Save;
use sake::guest::Va;
use sake::win::args::{ComObject, Index, ValueType};
use sake::win::args::Hwnd;
use super::image::{D16_LOCKABLE, Image, POOL_DEFAULT, Shape, Spot, USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET, get_words, load, put_words};
use super::object::{Kind, new_object, pin};
use super::resource::give;
use super::settle::{Frame, PRESENT, Purpose, Verdict, replaced_format, settle};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::host_len;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;

/// D3DERR_DEVICELOST。
pub(super) const DEVICELOST: u32 = 0x8876_0868;
/// 語の並びでの、裏の面の数の位置。
const COUNT: u32 = 3;
/// 頼みの語の中の裏の面の形式の位置。
const FORMAT: u32 = 2;

/// 裏の面の並び。
#[derive(Clone, Debug, Default, Save)]
pub(super) struct Chain {
    /// 裏の面。
    #[save(1)]
    pub(super) backs: Vec<u32>,
    /// 描く窓。
    #[save(2)]
    pub(super) window: u32,
    /// 表への出し方 (D3DSWAPEFFECT)。
    #[save(3)]
    swap: u32,
}

/// 装置 `device` に、頼み `frame` の裏の面の並びを作る。
///
/// # 契約
/// - 拒む: 窓が無い、クライアント領域が空、尽きた資源なら `api` の `End`
/// - 後: 装置を持ち主とする、見える参照の無い留めた面の並びと、面の形 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中の面まで作って止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, Frame) -> Result<(Chain, Shape), End>)]
pub(super) fn build(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, device: u32, focus: u32, frame: Frame) -> Result<(Chain, Shape), End> {
    let window = if frame.window == 0 { focus } else { frame.window };
    let client = super::needs::client_area(ctx, window).ok_or(unsupported(api, D3d8Case::WindowMissing))?;
    let or = |given: u32, other: u32| if given == 0 { other } else { given };
    let (width, height) = (or(frame.width, client.0), or(frame.height, client.1));
    if width == 0 || height == 0 {
        return Err(unsupported(api, D3d8Case::WindowMissing));
    }
    let shape = Shape { format: frame.format, usage: USAGE_RENDERTARGET, pool: POOL_DEFAULT, samples: frame.samples, width, height, depth: 1 };
    let mut backs = Vec::with_capacity(host_len(frame.count));
    for _ in 0..frame.count {
        backs.push(implicit(ctx, api, device, Image::hosted(shape)?)?);
    }
    Ok((Chain { backs, window, swap: frame.swap }, shape))
}

/// 裏の面 `shape` に合う、形式 `format` の自動の深度の面を作る。
///
/// # 契約
/// - 拒む: 尽きた資源なら `api` の `End`
/// - 後: 装置を持ち主とする、見える参照の無い留めた面 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Shape, u32) -> Result<u32, End>)]
pub(super) fn build_depth(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, device: u32, shape: Shape, format: u32) -> Result<u32, End> {
    let shape = Shape { format, usage: USAGE_DEPTHSTENCIL, ..shape };
    let image = if format == D16_LOCKABLE { super::surface::guest_image(ctx, shape)? } else { Image::buried(shape)? };
    implicit(ctx, api, device, image)
}

/// 装置 `device` と共にある面を作る。
///
/// # 契約
/// - 拒む: 尽きた資源なら `api` の `End`
/// - 後: 装置を持ち主とする、参照 0 で留めが一つの面 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Image) -> Result<u32, End>)]
fn implicit(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, device: u32, image: Image) -> Result<u32, End> {
    let made = new_object(ctx, 0, Some(device), Kind::Surface(image))?;
    pin(ctx.dll_mut(), api, made)?;
    Ok(made)
}

/// Present の頼み: 元の矩形、行き先の矩形、窓、書き換えた領域。
pub(super) type Showing = [u32; 4];

/// 並び `chain` の初めの裏の面を窓へ出す。
///
/// # 契約
/// - 拒む: 並びを入れ替える出し方、写す出し方の矩形か領域、窓が無い、大きさの違う見えている窓なら `api` の `End`
/// - 後: 見えている窓のクライアント領域が裏の面の画素になり、最後のエラーが ERROR_INVALID_PARAMETER で D3D_OK。DISCARD の矩形か領域は INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 窓へ出した後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, &Chain, Showing) -> Result<Reply, End>)]
fn show(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, chain: &Chain, asked: Showing) -> Result<Reply, End> {
    let [source, target, over, region] = asked;
    if source != 0 || target != 0 || region != 0 {
        if chain.swap == super::settle::DISCARD && region == 0 {
            return Ok(Reply::Return(INVALIDCALL));
        }
        return Err(unsupported(api, D3d8Case::PresentFlip));
    }
    if chain.swap == 2 {
        return Err(unsupported(api, D3d8Case::PresentFlip));
    }
    let window = if over == 0 { chain.window } else { over };
    let mut full = false;
    for covering in ctx.dll_mut().full.values_mut().filter(|covering| covering.window == chain.window) {
        covering.presented = true;
        full = true;
    }
    if super::needs::shown(ctx, window).ok_or(unsupported(api, D3d8Case::WindowMissing))? {
        let back = *chain.backs.first().ok_or(state("裏の面の無い並び"))?;
        let shape = ctx.dll().image(api, back)?.shape;
        if !full && super::needs::client_area(ctx, window) != Some((shape.width, shape.height)) {
            return Err(unsupported(api, D3d8Case::PresentStretch));
        }
        let mut pixels = load(ctx, api, Spot::Object(back))?;
        for [_, _, _, unused] in pixels.as_chunks_mut::<4>().0 {
            *unused = 0;
        }
        super::needs::show(ctx, window, pixels)?;
    }
    ctx.set_last_error(if full { WinError::SUCCESS } else { WinError::INVALID_PARAMETER })?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::Present。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない出し方、窓が無いか大きさの違う見えている窓なら `End`
/// - 後: 裏の面を窓へ出して D3D_OK。DISCARD の矩形は INVALIDCALL、Reset に失敗した後は D3DERR_DEVICELOST @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 窓へ出した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va, Va, Hwnd, Va)) -> Result<Reply, End>)]
pub(super) fn present(ctx: &mut Ctx<'_, '_, D3d8>, (this, source, target, window, region): (ComObject, Va, Va, Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::Present";
    let device = ctx.dll().device(API, this.0)?;
    if device.lost {
        return Ok(Reply::Return(DEVICELOST));
    }
    let chain = device.chain.clone();
    show(ctx, API, &chain, [source.get(), target.get(), window.0, region.get()])
}

/// IDirect3DSwapChain8::Present。
///
/// # 契約
/// - 拒む: IDirect3DSwapChain8 でない、測っていない出し方、窓が無いか大きさの違う見えている窓なら `End`
/// - 後: 裏の面を窓へ出して D3D_OK。DISCARD の矩形は INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 窓へ出した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va, Va, Hwnd, Va)) -> Result<Reply, End>)]
pub(super) fn present_chain(ctx: &mut Ctx<'_, '_, D3d8>, (this, source, target, window, region): (ComObject, Va, Va, Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSwapChain8::Present";
    let chain = ctx.dll().chain(API, this.0)?.clone();
    show(ctx, API, &chain, [source.get(), target.get(), window.0, region.get()])
}

/// IDirect3DDevice8::GetBackBuffer。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 参照を増やした裏の面を書いて D3D_OK (種類は見ない)。無い番号は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn get_back_buffer(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, _kind, out): (ComObject, Index, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetBackBuffer";
    if let Some(back) = ctx.dll().device(API, this.0)?.chain.backs.get(host_len(index.0)).copied() {
        return give(ctx, API, back, out.get());
    }
    put_words(ctx, API, out.get(), &[0])?;
    Ok(Reply::Return(INVALIDCALL))
}

/// IDirect3DSwapChain8::GetBackBuffer。
///
/// # 契約
/// - 拒む: IDirect3DSwapChain8 でないか、書けない出力先なら `End`
/// - 後: 参照を増やした裏の面を書いて D3D_OK。無い番号は何も書かず INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn get_chain_back_buffer(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, _kind, out): (ComObject, Index, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSwapChain8::GetBackBuffer";
    match ctx.dll().chain(API, this.0)?.backs.get(host_len(index.0)).copied() {
        Some(back) => give(ctx, API, back, out.get()),
        None => Ok(Reply::Return(INVALIDCALL)),
    }
}

/// IDirect3DDevice8::CreateAdditionalSwapChain。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない頼み、窓が無い、尽きた資源、読めない引数、書けない出力先なら `End`
/// - 後: 裏の面の数を書き戻し、スワップチェーンを書いて D3D_OK。拒む頼みは NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_additional_swap_chain(ctx: &mut Ctx<'_, '_, D3d8>, (this, present, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreateAdditionalSwapChain";
    let focus = ctx.dll().device(API, this.0)?.chain.window;
    let words: [u32; PRESENT] = get_words(ctx, API, present.get())?;
    let frame = match settle(words, Purpose::Chain).map_err(|case| unsupported(API, case))? {
        Verdict::Accepted(frame) => frame,
        Verdict::Refused | Verdict::Unmoded => return refuse(ctx, API, None, present.get(), out.get()),
        Verdict::Corrected(count) => return refuse(ctx, API, Some(count), present.get(), out.get()),
    };
    let (chain, _) = build(ctx, API, this.0, focus, frame)?;
    let made = new_object(ctx, 1, Some(this.0), Kind::Chain(chain))?;
    put_count(ctx, API, present.get(), frame.count)?;
    put_words(ctx, API, out.get(), &[made])?;
    Ok(Reply::Return(D3D_OK))
}

/// D3DPRESENT_PARAMETERS `present` の裏の面の数を書く。
///
/// # 契約
/// - 拒む: 書けなければ `api` の `End`
/// - 後: 数だけを書いた @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32) -> Result<(), End>)]
pub(super) fn put_count(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, present: u32, count: u32) -> Result<(), End> {
    put_words(ctx, api, present.wrapping_add(COUNT.wrapping_mul(4)), &[count])
}

/// 置き換える形式 ([`replaced_format`](super::settle::replaced_format)) があれば、拒む前に頼みの語へ書き戻す。
///
/// # 契約
/// - 拒む: 書けなければ `api` の `End`
/// - 後: 受ける頼みと画面の設定が無い頼みで、形式を書き戻す @test(sake::guests d3d8full::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, _, Verdict) -> Result<(), End>)]
pub(super) fn put_format(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, present: u32, words: [u32; PRESENT], verdict: Verdict) -> Result<(), End> {
    match (replaced_format(words), verdict) {
        (Some(format), Verdict::Accepted(_) | Verdict::Unmoded) => put_words(ctx, api, present.wrapping_add(FORMAT.wrapping_mul(4)), &[format]),
        _ => Ok(()),
    }
}

/// 裏の面の数 `count` を (あれば) 書き戻し、NULL を `out` へ書いて拒む。
///
/// # 契約
/// - 拒む: 書けなければ `api` の `End`
/// - 後: INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, Option<u32>, u32, u32) -> Result<Reply, End>)]
pub(super) fn refuse(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, count: Option<u32>, present: u32, out: u32) -> Result<Reply, End> {
    if let Some(count) = count {
        put_count(ctx, api, present, count)?;
    }
    put_words(ctx, api, out, &[0])?;
    Ok(Reply::Return(INVALIDCALL))
}
