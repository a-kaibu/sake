//! スワップチェーンの画面への出し方 (Present)。

use super::*;

/// 並び `chain` の初めの裏の面を窓へ出し、FLIP なら表と裏の面の画素を回す。
///
/// # 契約
/// - 拒む: 窓が無い、面の画素か矩形が読めないなら `api` の `End`
/// - 後: 見えている窓の指した矩形が裏の面の指した矩形を引き伸ばした画素になり、最後のエラーが ERROR_INVALID_PARAMETER (全画面は 0) で D3D_OK。
///   矩形を使えない出し方の矩形、領域、空か逆向きの矩形は INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8flip::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 窓へ出した後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, &Chain, Showing) -> Result<Reply, End>)]
fn show(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, chain: &Chain, asked: Showing) -> Result<Reply, End> {
    let [source, target, over, region] = asked;
    let rects = source != 0 || target != 0;
    if region != 0 || (rects && !takes_rects(chain.swap, chain.backs.len())) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let source = rect(ctx, api, source)?;
    let target = rect(ctx, api, target)?;
    let window = if over == 0 { chain.window } else { over };
    let back = *chain.backs.first().ok_or(state("裏の面の無い並び"))?;
    let shape = ctx.dll().image(api, back)?.shape;
    let surface = (shape.width, shape.height);
    let client = crate::d3d8::needs::client_area(ctx, window).ok_or(unsupported(api, D3d8Case::WindowMissing))?;
    let Some(axes) = placed(Presented { source, target, surface: Size { width: surface.0, height: surface.1 }, client: Size { width: client.0, height: client.1 } }) else { return Ok(Reply::Return(INVALIDCALL)) };
    let mut full = false;
    for covering in ctx.dll_mut().full.values_mut().filter(|covering| covering.window == chain.window) {
        covering.presented = true;
        full = true;
    }
    if crate::d3d8::needs::shown(ctx, window).ok_or(unsupported(api, D3d8Case::WindowMissing))?
    {
        let mut pixels = load(ctx, api, Spot::Object(back))?;
        if !rects && client == surface {
            for [_, _, _, unused] in pixels.as_chunks_mut::<4>().0 {
                *unused = 0;
            }
            crate::d3d8::needs::show(ctx, window, pixels)?;
        } else {
            crate::d3d8::needs::draw(ctx, window, |canvas| stretch(&pixels, Size { width: surface.0, height: surface.1 }, axes, Window { pixels: canvas, width: client.0 }))?;
        }
    }
    if chain.front != 0 {
        flip(ctx, api, chain)?;
    }
    ctx.set_last_error(if full { WinError::SUCCESS } else { WinError::INVALID_PARAMETER })?;
    Ok(Reply::Return(D3D_OK))
}

/// 番地 `at` の矩形 (左・上・右・下)。0 なら `None`。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 番地の 4 語 @test(sake::guests d3d8flip::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<Option<[i32; 4]>, End>)]
fn rect(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, at: u32) -> Result<Option<[i32; 4]>, End> {
    if at == 0 {
        return Ok(None);
    }
    let words: [u32; 4] = get_words(ctx, api, at)?;
    Ok(Some(words.map(u32::cast_signed)))
}

/// 表の面と裏の面の画素を一つずつ前へ回す (表は初めの裏の面の画素になり、最後の裏の面は前の表の画素になる)。面そのものは変わらない。
///
/// # 契約
/// - 拒む: 面の画素が読めないか書けなければ `api` の `End`
/// - 後: 表と裏の面の画素が一つずつ順に回った @test(sake::guests d3d8flip::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中の面まで書いて止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, &Chain) -> Result<(), End>)]
fn flip(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, chain: &Chain) -> Result<(), End> {
    let ring: Vec<u32> = std::iter::once(chain.front).chain(chain.backs.iter().copied()).collect();
    let mut pixels = Vec::with_capacity(ring.len());
    for &surface in &ring {
        pixels.push(load(ctx, api, Spot::Object(surface))?);
    }
    turn(&mut pixels);
    for (&surface, pixels) in ring.iter().zip(pixels) {
        store(ctx, api, Spot::Object(surface), pixels)?;
    }
    Ok(())
}

/// IDirect3DDevice8::Present。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、窓が無いなら `End`
/// - 後: 裏の面を窓へ出して D3D_OK。使えない矩形と領域は INVALIDCALL、Reset に失敗した後は D3DERR_DEVICELOST @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 窓へ出した後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va, Va, Hwnd, Va)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn present(ctx: &mut Ctx<'_, '_, D3d8>, (this, source, target, window, region): (ComObject, Va, Va, Hwnd, Va)) -> Result<Reply, End> {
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
/// - 拒む: IDirect3DSwapChain8 でない、窓が無いなら `End`
/// - 後: 裏の面を窓へ出して D3D_OK。使えない矩形と領域は INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 窓へ出した後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va, Va, Hwnd, Va)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn present_chain(ctx: &mut Ctx<'_, '_, D3d8>, (this, source, target, window, region): (ComObject, Va, Va, Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSwapChain8::Present";
    let chain = ctx.dll().chain(API, this.0)?.clone();
    show(ctx, API, &chain, [source.get(), target.get(), window.0, region.get()])
}
