//! スワップチェーンに尋ねる方法と窓の関係。
use super::*;

/// IDXGISwapChain::GetBuffer。
///
/// # 契約
/// - 拒む: 鎖でない、二枚目からの裏の面、測っていない IID、書けない出力先なら `End`
/// - 後: 0 番は裏の面の、`iid` に答える面で S_OK。答えなければ E_NOINTERFACE、番号が数より大きければ DXGI_ERROR_INVALID_CALL で、どちらも NULL を書く @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn get_buffer(ctx: &mut Ctx<'_, '_, Dxgi>, (this, index, iid, out): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::GetBuffer";
    let (id, chain) = ctx.dll().chain(API, this.0)?;
    let [.., buffers, _, _, _, _] = chain.desc;
    if index.0 >= buffers {
        return refuse(ctx, API, out.get(), INVALID_CALL);
    }
    if index.0 != 0 {
        return Err(unsupported(API, DxgiCase::LaterBuffer));
    }
    let buffer = ctx.dll().kept(id)?;
    hand_out(ctx, API, buffer, (iid, out))
}

/// IDXGISwapChain::GetDesc。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先なら `End`
/// - 後: 今の大きさと形、作ったときの刷新の速さ・走査・伸ばし方・標本・使い道・数・窓・出し方・旗を書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn chain_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::GetDesc";
    let (_, chain) = ctx.dll().chain(API, this.0)?;
    let [width, height, format, _, samples, quality, usage, buffers, _, effect, _, flags] = chain.desc;
    let [numerator, denominator, lines, scaling, windowed] = chain.full;
    let words = [width, height, numerator, denominator, format, lines, scaling, samples, quality, usage, buffers, chain.window.0, windowed, effect, flags];
    answer(ctx, API, out.get(), &words)
}

/// IDXGISwapChain1::GetDesc1。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先なら `End`
/// - 後: 今の説明を書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn chain_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain1::GetDesc1";
    let words = ctx.dll().chain(API, this.0)?.1.desc;
    answer(ctx, API, out.get(), &words)
}

/// IDXGISwapChain1::GetFullscreenDesc。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先なら `End`
/// - 後: 作ったときの全画面の説明を書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn chain_full_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain1::GetFullscreenDesc";
    let words = ctx.dll().chain(API, this.0)?.1.full;
    answer(ctx, API, out.get(), &words)
}

/// IDXGISwapChain1::GetHwnd。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先なら `End`
/// - 後: 出す先のウィンドウを書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn chain_window(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain1::GetHwnd";
    let window = ctx.dll().chain(API, this.0)?.1.window.0;
    answer(ctx, API, out.get(), &[window])
}

/// IDXGISwapChain::GetLastPresentCount。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先なら `End`
/// - 後: 出した数を書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn get_last_present_count(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::GetLastPresentCount";
    let presents = ctx.dll().chain(API, this.0)?.1.presents;
    answer(ctx, API, out.get(), &[presents])
}

/// IDXGIFactory::MakeWindowAssociation。
///
/// # 契約
/// - 拒む: 工場でないか、窓が無ければ `End`
/// - 後: DXGI_MWA_NO_WINDOW_CHANGES・NO_ALT_ENTER・NO_PRINT_SCREEN だけの旗は S_OK、他の旗は DXGI_ERROR_INVALID_CALL @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Hwnd, Flags)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn make_window_association(ctx: &mut Ctx<'_, '_, Dxgi>, (this, hwnd, flags): (ComObject, Hwnd, Flags)) -> Result<Reply, End> {
    const API: &str = "IDXGIFactory::MakeWindowAssociation";
    ctx.dll().factory(API, this.0)?;
    needs::window_face(ctx, hwnd).ok_or(unsupported(API, DxgiCase::ChainWindow))?;
    Ok(Reply::Return(if flags.0 & !7 == 0 { S_OK } else { INVALID_CALL }))
}

/// IDXGIFactory::GetWindowAssociation。
///
/// # 契約
/// - 拒む: 工場でないか、書けない出力先なら `End`
/// - 後: 結び付けた後でも NULL を書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn get_window_association(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIFactory::GetWindowAssociation";
    ctx.dll().factory(API, this.0)?;
    answer(ctx, API, out.get(), &[0])
}

/// IDXGIFactory2::IsWindowedStereoEnabled。
///
/// # 契約
/// - 拒む: 工場でなければ `End`
/// - 後: 偽 @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn is_windowed_stereo_enabled(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().factory("IDXGIFactory2::IsWindowedStereoEnabled", this.0)?;
    Ok(Reply::Return(0))
}

/// `words` を続けて書いて S_OK。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 語の並びを書く @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, &[u32]) -> Result<Reply, End>)]
pub(super) fn answer(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, out: u32, words: &[u32]) -> Result<Reply, End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    put(ctx, api, out, &bytes)?;
    Ok(Reply::Return(S_OK))
}
