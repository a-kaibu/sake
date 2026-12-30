//! IDirect3DSwapChain9: 裏の面の連なりと、装置に足すスワップチェーン。
//!
//! 実機 (guest/d3d9chain.golden): 装置は 0 番のスワップチェーンを見せる参照 0 で持ち、読めばいつも同じオブジェクトを返す。足した
//! スワップチェーンは装置の番号に現れず、裏の面は自分の参照を増やさない。

use sake_d3d9_core::d3d9::chain::{Backs, Chain, Flip};
use sake::guest::Va;
use sake::win::args::ComObject;
use super::adapter::TABLES;
use super::object::counts::{pin, retain};
use super::device::USAGE_RENDERTARGET;
use super::image::{POOL_DEFAULT, Shape, get_or_raise, hosted, put_words};
use super::object::{Kind, Surface, new_object};
use sake_d3d9_core::d3d9::present::{Defaults, Present, refused};
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;

/// 決めた設定 `settled` のスワップチェーンを、見せる参照 0 で作る。
///
/// # 契約
/// - 拒む: 描く先にできない大きさか、尽きた資源なら `End`
/// - 後: 装置 `device` の持つ、画素の全て 0 の裏の面を留めた新しいスワップチェーンの番地 @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 面を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Present) -> Result<u32, End>)]
pub(super) fn build_chain(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, settled: Present) -> Result<u32, End> {
    let made = ctx.com_object(&super::vtables::IDIRECT3DSWAPCHAIN9)?;
    let backs = build_backs(ctx, device, made, settled)?;
    let kept = backs.all();
    ctx.dll_mut().adopt(made, 0, Kind::SwapChain(Chain { device, settled, backs }));
    for surface in kept {
        pin(ctx.dll_mut(), api, surface)?;
    }
    Ok(made)
}

/// 決めた設定 `settled` のスワップチェーン `chain` の、画素の全て 0 の裏の面の連なりを作る。留めは呼ぶ側が付ける。
///
/// # 契約
/// - 拒む: 描く先にできない大きさか、尽きた資源なら `End`
/// - 後: 装置 `device` の新しい裏の面 @test(sake::guests d3d9chain::the_default_host_matches_windows) @test(sake::guests d3d9reset::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 面を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32, u32, Present) -> Result<Backs, End>)]
pub(super) fn build_backs(ctx: &mut Ctx<'_, '_, D3d9>, device: u32, chain: u32, settled: Present) -> Result<Backs, End> {
    let shape = Shape { format: settled.format, usage: USAGE_RENDERTARGET, pool: POOL_DEFAULT, width: settled.width, height: settled.height, depth: 1 };
    let back = |ctx: &mut Ctx<'_, '_, D3d9>| new_object(ctx, 0, Kind::Surface(Surface::Back { device, chain: Some(chain), image: hosted(shape)? }));
    let first = back(ctx)?;
    let mut later = Vec::new();
    for _ in 1..settled.count {
        later.push(back(ctx)?);
    }
    let flip = if later.is_empty() { None } else { Some(Flip { later, front: hosted(shape)?.pixels }) };
    Ok(Backs { first, flip })
}

/// 頼まれた設定 `asked` を、出す窓に合わせて決める。
///
/// # 契約
/// - 拒む: 出す窓が無ければ `api` の `End`
/// - 後: 出す窓 (設定の窓が 0 なら `fallback`) と、その窓のクライアント領域と今の表示モードで決めた設定。設定の窓は渡した語のまま @test(sake::guests d3d9chain::the_default_host_matches_windows)
pub(super) fn settle(ctx: &Ctx<'_, '_, D3d9>, api: &'static str, asked: Present, fallback: u32) -> Result<(u32, Present), End> {
    let window = if asked.window == 0 { fallback } else { asked.window };
    let client = super::needs::client_size(ctx, window).ok_or(unsupported(api, D3d9Case::WindowMissing))?;
    let [_, _, _, display] = TABLES.display_mode;
    Ok((window, asked.settled(Defaults { width: client.0, height: client.1, format: display })))
}

/// IDirect3DDevice9::CreateAdditionalSwapChain。
///
/// # 契約
/// - 拒む: 装置でない、測っていない設定、無い窓、書けない出力先、尽きた資源なら `End`
/// - 後: 決めた設定 (窓は渡した語のまま) を書き戻し、参照 1 の新しいスワップチェーン。窓が 0 なら装置の窓に出す。[`refused`] の設定は NULL を書いて INVALIDCALL で、設定は変わらない。読めない設定ならアクセス違反の例外 @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_additional_swap_chain(ctx: &mut Ctx<'_, '_, D3d9>, (this, present, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateAdditionalSwapChain";
    let device = ctx.dll().device(API, this.0)?.chain;
    let own = ctx.dll().chain(API, device)?.settled.window;
    let words = match get_or_raise(ctx, present.get())? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    if refused(&words) {
        put_words(ctx, API, out.get(), &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    let asked = Present::from_words(words).ok_or(unsupported(API, D3d9Case::PresentParameters))?;
    let (window, settled) = settle(ctx, API, asked, own)?;
    let made = build_chain(ctx, API, this.0, settled.onto(window))?;
    retain(ctx.dll_mut(), API, made)?;
    hand_made(ctx, API, (present, &settled), (out, made))
}

/// 決めた設定 `settled` を `present` へ書き戻し、作ったオブジェクト `made` を `out` へ書く。
///
/// # 契約
/// - 拒む: 書けない出力先なら `api` の `End`
/// - 後: 二つを書いて D3D_OK @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 設定を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, (Va, &Present), (Va, u32)) -> Result<Reply, End>)]
pub(super) fn hand_made(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, (present, settled): (Va, &Present), (out, made): (Va, u32)) -> Result<Reply, End> {
    put_words(ctx, api, present.get(), &settled.words())?;
    put_words(ctx, api, out.get(), &[made])?;
    Ok(Reply::Return(D3D_OK))
}

