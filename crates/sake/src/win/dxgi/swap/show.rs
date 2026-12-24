//! 画面へ出す鎖の、出すことと、大きさ・全画面・出力の方法。
//!
//! 実機 (guest/d3d11swap.golden・guest/d3d11output.golden): 裏の面か、それを見る見え方をゲストが持っていれば大きさは
//! 変わらない。文脈に結び付いただけの見え方は外れる。

use crate::win::args::{Bool32, ComObject, DxgiFormat, Flags, Number, Span};
use super::{DISPLAY, Order, answer, back, order};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::DxgiCase;
use crate::win::ctx::Ctx;
use crate::win::d3d11::Kind as Child;
use crate::win::d3d11::bind::unbind;
use crate::win::d3d11::formats::support;
use crate::win::d3d11::store::read;
use crate::win::dxgi::adapter;
use crate::win::dxgi::needs::{self, WindowFace};
use crate::win::dxgi::object::{Id, Kind, let_go, make, put};
use crate::win::dxgi::{Dxgi, E_INVALIDARG, INVALID_CALL, UNSUPPORTED};
use crate::win::error::WinError;
use crate::win::ole32::com::S_OK;
use crate::win::state;

/// DXGI_PRESENT_TEST。
const TEST: u32 = 1;
/// 待つ垂直の帰線の数の上限。
const MOST_INTERVAL: u32 = 4;
/// DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH。
pub(super) const MODE_SWITCH: u32 = 2;

/// 画素の並び `order` の 1 画素を、ウィンドウの面の並び (青・緑・赤・0) にする。
///
/// # 契約
/// - 後: 色はそのまま、透けは 0 @kani(dxgi_window_pixels)
///
/// 篩型で絞らない: 画素はどの値でも (並べ替えるだけ)
pub(in crate::win::dxgi) const fn shown(order: Order, [first, green, third, _]: [u8; 4]) -> [u8; 4] {
    match order {
        Order::Rgba => [third, green, first, 0],
        Order::Bgra => [first, green, third, 0],
    }
}

/// IDXGISwapChain::Present。
///
/// # 契約
/// - 拒む: 鎖でない、測っていない旗、垂直の帰線を待つ、見えるウィンドウの中の寸法が裏の面と違う、ウィンドウが無いなら `End`
/// - 後: 待つ数が 4 より大きければ DXGI_ERROR_INVALID_CALL、DXGI_PRESENT_TEST は何もせず S_OK (どちらも最後のエラーを変えない)。他は見えるウィンドウなら裏の面の画素を見せ、出した数を一つ増やして S_OK、最後のエラーは 0。裏の面の中身と結び付けは残る @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見せる途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Number, Flags)) -> Result<Reply, End>)]
pub(in crate::win::dxgi) fn present(ctx: &mut Ctx<'_, '_, Dxgi>, (this, interval, flags): (ComObject, Number, Flags)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::Present";
    let (id, chain) = ctx.dll().chain(API, this.0)?;
    let (window, [width, height, format, ..]) = (chain.window, chain.desc);
    if flags.0 & !TEST != 0 {
        return Err(unsupported(API, DxgiCase::PresentFlags));
    }
    if interval.0 > MOST_INTERVAL {
        return Ok(Reply::Return(INVALID_CALL));
    }
    if flags.0 == TEST {
        return Ok(Reply::Return(S_OK));
    }
    if interval.0 != 0 {
        return Err(unsupported(API, DxgiCase::VerticalWait));
    }
    match needs::window_face(ctx, window).ok_or(unsupported(API, DxgiCase::ChainWindow))? {
        WindowFace::Hidden(_) => {}
        WindowFace::Shown(size) if size == [width, height] => {
            let order = order(format).map_err(|_| state("鎖の裏の面の形"))?;
            let buffer = ctx.dll().kept(id)?;
            let part = ctx.dll().resource_of(buffer)?.part(0).ok_or(state("鎖の裏の面の番"))?;
            let bytes = read(ctx, buffer, part.offset, part.level.slice)?;
            let pixels = bytes.as_chunks::<4>().0.iter().flat_map(|pixel| shown(order, *pixel)).collect();
            needs::show_on_window(ctx, window, pixels)?;
        }
        WindowFace::Shown(_) => return Err(unsupported(API, DxgiCase::ChainStretch)),
    }
    let chain = ctx.dll_mut().chain_mut(API, this.0)?;
    chain.presents = chain.presents.wrapping_add(1);
    ctx.fail(WinError::SUCCESS, S_OK)
}

impl Dxgi {
    /// 裏の面 `buffer` か、それを見る見え方を、ゲストが持っているか。
    ///
    /// # 契約
    /// - 拒む: 裏の面が無ければ内部の不変条件の違反
    /// - 後: 見せる参照があれば真 @test(sake::guests d3d11swap::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    fn outstanding(&self, buffer: Id) -> Result<bool, End> {
        let mut owned = self.object(buffer)?.visible();
        for id in self.ids() {
            let object = self.object(id)?;
            owned |= object.visible() && matches!(&object.kind, Kind::Child(Child::View(view)) if view.resource == buffer);
        }
        Ok(owned)
    }
}

/// IDXGISwapChain::ResizeBuffers。
///
/// # 契約
/// - 拒む: 鎖でない、測っていない旗か裏の面の数か形、寸法が 0 でウィンドウの中も 0 なら `End`
/// - 後: ゲストが裏の面か見え方を持てば DXGI_ERROR_INVALID_CALL、画面へ出せない形は E_INVALIDARG で、どちらも変えない。他は文脈に結び付いた見え方を外し、中身が 0 の新しい裏の面にして S_OK。0 の数と形は前のまま、0 の寸法はウィンドウの中の寸法。最後のエラーは変えない @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい裏の面を作った後で前の面を消せずに止まる
/// - 順序: 新しい裏の面を持たせてから前の面を手放す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Number, Span, Span, DxgiFormat, Flags)) -> Result<Reply, End>)]
pub(in crate::win::dxgi) fn resize_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, width, height, format, flags): (ComObject, Number, Span, Span, DxgiFormat, Flags)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::ResizeBuffers";
    let (id, chain) = ctx.dll().chain(API, this.0)?;
    let (window, mut desc) = (chain.window, chain.desc);
    let old = ctx.dll().kept(id)?;
    if ctx.dll().outstanding(old)? {
        return Ok(Reply::Return(INVALID_CALL));
    }
    if count.0 > super::MOST_BUFFERS || flags.0 & !MODE_SWITCH != 0 {
        return Err(unsupported(API, DxgiCase::ResizeFlags));
    }
    if format.0 != 0 {
        if support(format.0) & DISPLAY == 0 {
            return Ok(Reply::Return(E_INVALIDARG));
        }
        order(format.0).map_err(|_| unsupported(API, DxgiCase::ChainFormat))?;
        desc[2] = format.0;
    }
    let (WindowFace::Hidden([wide, high]) | WindowFace::Shown([wide, high])) = needs::window_face(ctx, window).ok_or(unsupported(API, DxgiCase::ChainWindow))?;
    let size = [if width.0 == 0 { wide } else { width.0 }, if height.0 == 0 { high } else { height.0 }];
    if size.contains(&0) {
        return Err(unsupported(API, DxgiCase::ZeroChain));
    }
    [desc[0], desc[1]] = size;
    desc[11] = flags.0;
    if count.0 != 0 {
        desc[7] = count.0;
    }
    let new = match back(ctx.dll_mut(), API, id, size, desc[2])? {
        Ok(new) => new,
        Err(code) => return Ok(Reply::Return(code)),
    };
    unbind(ctx, old)?;
    ctx.dll_mut().exchange(id, new)?;
    let_go(ctx, old)?;
    ctx.dll_mut().chain_mut(API, this.0)?.desc = desc;
    Ok(Reply::Return(S_OK))
}

/// IDXGISwapChain::ResizeTarget。
///
/// # 契約
/// - 拒む: 鎖でない、読めない説明、測っていないウィンドウの形なら `End`
/// - 後: 説明が NULL なら DXGI_ERROR_INVALID_CALL。他はウィンドウの中の寸法が説明の大きさになるように SetWindowPos と同じ列でウィンドウを置いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::win::dxgi) fn resize_target(ctx: &mut Ctx<'_, '_, Dxgi>, (this, mode): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::ResizeTarget";
    let window = ctx.dll().chain(API, this.0)?.1.window;
    if mode.get() == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    let [width, height, ..]: [u32; 7] = abi::read_value(ctx.process(), ctx.env(), mode).or_unsupported(API, DxgiCase::BadPointer)?;
    needs::resize_window(ctx, API, window, [width, height])
}

/// IDXGISwapChain::SetFullscreenState。
///
/// # 契約
/// - 拒む: 鎖でない、全画面にする、出力を渡したなら `End`
/// - 後: 窓の中のまま S_OK。最後のエラーは変えない @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Bool32, ComObject)) -> Result<Reply, End>)]
pub(in crate::win::dxgi) fn set_fullscreen_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, full, output): (ComObject, Bool32, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::SetFullscreenState";
    ctx.dll().chain(API, this.0)?;
    if full.0 != 0 || output.0 != 0 {
        return Err(unsupported(API, DxgiCase::ChainFullscreen));
    }
    Ok(Reply::Return(S_OK))
}

/// IDXGISwapChain::GetFullscreenState。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先なら `End`
/// - 後: 窓の中 (0) と NULL の出力を書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::win::dxgi) fn get_fullscreen_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, full, output): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::GetFullscreenState";
    ctx.dll().chain(API, this.0)?;
    answer(ctx, API, full.get(), &[0])?;
    answer(ctx, API, output.get(), &[0])
}

/// 面 `this` の鎖の装置のアダプタ。
///
/// # 契約
/// - 拒む: 鎖でなければ `End`
/// - 後: 出力のあるアダプタだけ。無ければ `None` @test(sake::guests d3d11output::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
fn screen(dxgi: &Dxgi, api: &'static str, this: u32) -> Result<Option<Id>, End> {
    let (id, _) = dxgi.chain(api, this)?;
    let owner = dxgi.parent(dxgi.device_of(id)?)?;
    Ok(if adapter::shows(dxgi, owner)? { Some(owner) } else { None })
}

/// IDXGISwapChain::GetContainingOutput。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先なら `End`
/// - 後: 装置のアダプタに出力があれば、尋ねるごとに新しい、アダプタの参照を一つ持つ出力で S_OK。無ければ NULL を書いて DXGI_ERROR_UNSUPPORTED。最後のエラーは変えない @test(sake::guests d3d11output::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::win::dxgi) fn get_containing_output(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::GetContainingOutput";
    let Some(owner) = screen(ctx.dll(), API, this.0)? else {
        put(ctx, API, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(UNSUPPORTED));
    };
    let made = make(ctx, Kind::Output, vec![owner], Vec::new())?;
    put(ctx, API, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IDXGISwapChain::GetFrameStatistics。
///
/// # 契約
/// - 拒む: 鎖でないか、出力のあるアダプタの装置の鎖なら `End`
/// - 後: 出力の無いアダプタの装置の鎖は DXGI_ERROR_UNSUPPORTED で何も書かない @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::win::dxgi) fn get_frame_statistics(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::GetFrameStatistics";
    if screen(ctx.dll(), API, this.0)?.is_some() { Err(unsupported(API, DxgiCase::FrameStatistics)) } else { Ok(Reply::Return(UNSUPPORTED)) }
}
