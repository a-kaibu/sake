//! 画面へ出す鎖の、出すことと、大きさ・全画面・出力の方法。
//!
//! 実機 (guest/d3d11swap.golden・guest/d3d11output.golden): 裏の面か、それを見る見え方をゲストが持っていれば大きさは
//! 変わらない。文脈に結び付いただけの見え方は外れる。

use sake::win::args::{ComObject, DxgiFormat, Flags, Number, Span};
use super::spec::MODE_SWITCH;
use super::{DISPLAY, back, order};
use sake::end::End;
use sake::guest::Va;
use sake_raster::shown::Shaded;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::dxgi::cases::DxgiCase;
use sake::win::ctx::Ctx;
use crate::d3d11::Kind as Child;
use crate::d3d11::bind::unbind;
use sake_d3d11_core::formats::support;
use crate::d3d11::store::contents;
use crate::dxgi::needs::{self, WindowFace};
use crate::dxgi::object::{Kind, exchange};
use sake_d3d11_core::lives::{Id, Object};
use crate::dxgi::{Dxgi, E_INVALIDARG, INVALID_CALL};
use sake::win::error::WinError;
use sake::win::ole32::com::S_OK;
use sake::win::state;

/// DXGI_PRESENT_TEST。
const TEST: u32 = 1;
/// 待つ垂直の帰線の数の上限。
const MOST_INTERVAL: u32 = 4;

/// IDXGISwapChain::Present。
///
/// # 契約
/// - 拒む: 鎖でない、測っていない旗、垂直の帰線を待つ、見えるウィンドウの中の寸法が裏の面と違う、ウィンドウが無いなら `End`
/// - 後: 待つ数が 4 より大きければ DXGI_ERROR_INVALID_CALL、DXGI_PRESENT_TEST は何もせず S_OK (どちらも最後のエラーを変えない)。他は見えるウィンドウなら裏の面の画素を見せ、出した数を一つ増やして S_OK、最後のエラーは 0。裏の面の中身と結び付けは残る @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Number, Flags)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn present(ctx: &mut Ctx<'_, '_, Dxgi>, (this, interval, flags): (ComObject, Number, Flags)) -> Result<Reply, End> {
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
            let face = Shaded::new(contents(ctx, buffer)?, order);
            needs::show_on_window(ctx, window, face)?;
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
    fn outstanding(&self, buffer: Id) -> Result<bool, End> {
        let seen = |object: &Object<Kind>| object.visible() && matches!(&object.kind, Kind::Child(Child::View(view)) if view.resource == buffer);
        Ok(self.object(buffer)?.visible() || self.find(seen).is_some())
    }
}

/// IDXGISwapChain::ResizeBuffers。
///
/// # 契約
/// - 拒む: 鎖でない、測っていない旗か裏の面の数か形、寸法が 0 でウィンドウの中も 0 なら `End`
/// - 後: ゲストが裏の面か見え方を持てば DXGI_ERROR_INVALID_CALL、画面へ出せない形は E_INVALIDARG で、どちらも変えない。他は文脈に結び付いた見え方を外し、中身が 0 の新しい裏の面にして S_OK。0 の数と形は前のまま、0 の寸法はウィンドウの中の寸法。最後のエラーは変えない @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 新しい裏の面を作った後で前の面を消せずに止まる
/// - 順序: 新しい裏の面を持たせてから前の面を手放す
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Number, Span, Span, DxgiFormat, Flags)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn resize_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, width, height, format, flags): (ComObject, Number, Span, Span, DxgiFormat, Flags)) -> Result<Reply, End> {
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
    let new = match back(ctx.dll_mut(), API, id, &desc)? {
        Ok(new) => new,
        Err(code) => return Ok(Reply::Return(code)),
    };
    unbind(ctx, old)?;
    exchange(ctx, id, new)?;
    ctx.dll_mut().chain_mut(API, this.0)?.desc = desc;
    Ok(Reply::Return(S_OK))
}

/// IDXGISwapChain::ResizeTarget。
///
/// # 契約
/// - 拒む: 鎖でない、読めない説明、測っていないウィンドウの形なら `End`
/// - 後: 説明が NULL なら DXGI_ERROR_INVALID_CALL。他はウィンドウの中の寸法が説明の大きさになるように SetWindowPos と同じ列でウィンドウを置いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn resize_target(ctx: &mut Ctx<'_, '_, Dxgi>, (this, mode): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::ResizeTarget";
    let window = ctx.dll().chain(API, this.0)?.1.window;
    if mode.get() == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    let [width, height, ..]: [u32; 7] = abi::read_value(ctx.process(), ctx.env(), mode).or_unsupported(API, DxgiCase::BadPointer)?;
    needs::resize_window(ctx, API, window, [width, height])
}
