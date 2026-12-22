//! 画面へ出す鎖 (IDXGISwapChain3) の、作り方と説明と裏の面。
//!
//! 実機 (guest/d3d11swap.golden): 鎖は装置の見せる参照を一つ、工場の見せる参照を二つ持つ。裏の面は鎖が内に持ち、
//! 見せている間は鎖の見せる参照を一つ持つ。

pub(super) mod show;

pub(super) use self::show::{get_containing_output, get_frame_statistics, get_fullscreen_state, present, resize_buffers, resize_target, set_fullscreen_state};

use super::needs;
use super::object::{Face, Id, Kind, face, hand_out, place, put};
use super::{Dxgi, E_INVALIDARG, INVALID_CALL};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::DxgiCase;
use crate::win::ctx::Ctx;
use crate::win::d3d11::Kind as Child;
use crate::win::d3d11::create::back_buffer;
use crate::win::d3d11::formats::support;
use crate::win::error::WinError;
use crate::win::ole32::com::S_OK;
use crate::win::user32::Hwnd;

/// D3D11_FORMAT_SUPPORT_DISPLAY。
const DISPLAY: u32 = 0x8_0000;
/// DXGI_USAGE_SHADER_INPUT | DXGI_USAGE_RENDER_TARGET_OUTPUT。
const USAGE: u32 = 0x30;
/// 裏の面の数の上限 (DXGI_MAX_SWAP_CHAIN_BUFFERS)。
const MOST_BUFFERS: u32 = 16;
/// 全画面の説明を渡さないときの説明 (刷新の速さは 0/1、窓の中)。
const WINDOWED: [u32; 5] = [0, 1, 0, 0, 1];

/// 鎖の状態。
#[derive(Debug)]
pub(in crate::win) struct Chain {
    /// 出す先のウィンドウ。
    window: Hwnd,
    /// DXGI_SWAP_CHAIN_DESC1 の語。
    desc: [u32; 12],
    /// DXGI_SWAP_CHAIN_FULLSCREEN_DESC の語。
    full: [u32; 5],
    /// 出した数。
    presents: u32,
}

/// 裏の面の画素の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Order {
    /// 赤・緑・青・透け。
    Rgba,
    /// 青・緑・赤・透け。
    Bgra,
}

/// 鎖の説明の誤り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Flaw {
    /// 作り始める前に拒む (最後のエラーは変えない)。
    Early(u32),
    /// 作りかけて拒む (最後のエラーは ERROR_FILE_NOT_FOUND)。
    Late(u32),
    /// 測っていない組。
    Unmeasured(DxgiCase),
}

/// 裏の面の形 `format` の画素の並び。
///
/// # 契約
/// - 拒む: 画面へ出せない形は E_INVALIDARG、画素が 8 ビットずつの 4 つでない形は `Unmeasured`
/// - 後: 形の並び @test(sake::guests d3d11swap::the_default_host_matches_windows) @kani(dxgi_chain_formats)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Result<Order, Flaw>)]
pub(super) fn order(format: u32) -> Result<Order, Flaw> {
    if support(format) & DISPLAY == 0 {
        return Err(Flaw::Late(E_INVALIDARG));
    }
    match format {
        0x1C | 0x1D => Ok(Order::Rgba),
        0x57 | 0x5B => Ok(Order::Bgra),
        _ => Err(Flaw::Unmeasured(DxgiCase::ChainFormat)),
    }
}

/// 鎖の説明 (DXGI_SWAP_CHAIN_DESC1 の語) を確かめる。
///
/// # 契約
/// - 拒む: 実機の拒む説明はその答え、測っていない組は `Unmeasured`
/// - 後: 窓へ写す出し方 (DXGI_SWAP_EFFECT_DISCARD) の、標本が一つの説明 @test(sake::guests d3d11swap::the_default_host_matches_windows) @kani(dxgi_chain_descriptions)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
#[flux_rs::spec(fn([u32; _]) -> Result<(), Flaw>)]
pub(super) fn check(desc: [u32; 12]) -> Result<(), Flaw> {
    let [width, height, format, stereo, samples, quality, usage, buffers, scaling, effect, alpha, flags] = desc;
    match (effect, scaling) {
        (0, 0) => {}
        (2, _) | (0, 1) => return Err(Flaw::Early(INVALID_CALL)),
        (3, _) if buffers < 2 => return Err(Flaw::Early(INVALID_CALL)),
        _ => return Err(Flaw::Unmeasured(DxgiCase::ChainDesc)),
    }
    if stereo != 0 || quality != 0 || usage != USAGE || alpha != 0 || flags & !show::MODE_SWITCH != 0 || samples > 1 {
        return Err(Flaw::Unmeasured(DxgiCase::ChainDesc));
    }
    if samples == 0 {
        return Err(Flaw::Late(E_INVALIDARG));
    }
    if buffers == 0 || buffers > MOST_BUFFERS {
        return Err(Flaw::Late(INVALID_CALL));
    }
    order(format)?;
    if width == 0 || height == 0 { Err(Flaw::Unmeasured(DxgiCase::ZeroChain)) } else { Ok(()) }
}

impl Dxgi {
    /// 面 `this` の鎖の番号と状態。
    ///
    /// # 契約
    /// - 拒む: 鎖の面でなければ `End`
    /// - 後: 鎖
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<(Id, &Chain), End>)]
    fn chain(&self, api: &'static str, this: u32) -> Result<(Id, &Chain), End> {
        let id = self.id(api, this)?;
        let Kind::SwapChain(chain) = &self.object(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotChain));
        };
        Ok((id, chain))
    }

    /// [`Dxgi::chain`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: 鎖の面でなければ `End`
    /// - 後: 鎖 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Chain, End>)]
    fn chain_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Chain, End> {
        let id = self.id(api, this)?;
        let Kind::SwapChain(chain) = &mut self.object_mut(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotChain));
        };
        Ok(chain)
    }

    /// 面 `this` が工場であることを確かめる。
    ///
    /// # 契約
    /// - 拒む: 工場の面でなければ `End`
    /// - 後: 工場の番号
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<Id, End>)]
    fn factory(&self, api: &'static str, this: u32) -> Result<Id, End> {
        let id = self.id(api, this)?;
        let Kind::Factory { .. } = self.object(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotFactory));
        };
        Ok(id)
    }
}

/// 鎖 `chain` の裏の面を、説明の大きさと形で作る。鎖の内の参照を一つ持つ。
///
/// # 契約
/// - 拒む: 測っていない大きさなら `End`
/// - 後: 中身が 0 の裏の面。大きさが尽きれば HRESULT @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: dxgi
/// - 失敗: 変えうる dxgi — 置いた後で鎖に持たせられずに止まる
///
/// 篩型で絞らない: 寸法と形はどの値でも (資源の作り方が確かめる)
#[flux_rs::spec(fn(&mut Dxgi, &str, Id, [u32; _], u32) -> Result<Result<Id, u32>, End>)]
fn back(dxgi: &mut Dxgi, api: &'static str, chain: Id, size: [u32; 2], format: u32) -> Result<Result<Id, u32>, End> {
    match back_buffer(size, format) {
        Ok(resource) => place(dxgi, Kind::Child(Child::Resource(Box::new(resource))), vec![chain], Vec::new()).map(Ok),
        Err(refused) => refused.code(api).map(Err),
    }
}

/// IDXGIFactory2::CreateSwapChainForHwnd。
///
/// # 契約
/// - 拒む: 工場でない、出力を渡した、全画面の、測っていない説明か窓、読み書きできない番地なら `End`
/// - 後: 装置・窓・説明のどれかが無ければ、出力先に触らず DXGI_ERROR_INVALID_CALL。誤った説明は NULL を書いてその答え。他は参照 1 の鎖を書いて S_OK。作りかけて拒めば最後のエラーは ERROR_FILE_NOT_FOUND、他は変えない @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_swap_chain_for_hwnd(ctx: &mut Ctx<'_, '_, Dxgi>, (this, device, hwnd, desc, full, output, out): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDXGIFactory2::CreateSwapChainForHwnd";
    let factory = ctx.dll().factory(API, this)?;
    if device == 0 || hwnd == 0 || desc == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    let owner = ctx.dll().id(API, device)?;
    let Kind::Device(_) = ctx.dll().object(owner)?.kind else {
        return Ok(Reply::Return(INVALID_CALL));
    };
    if output != 0 {
        return Err(unsupported(API, DxgiCase::ChainOutput));
    }
    let desc: [u32; 12] = abi::read_value(ctx.process(), ctx.env(), Va::new(desc)).or_unsupported(API, DxgiCase::BadPointer)?;
    let full = if full == 0 { WINDOWED } else { abi::read_value(ctx.process(), ctx.env(), Va::new(full)).or_unsupported(API, DxgiCase::BadPointer)? };
    let window = Hwnd(hwnd);
    if full[4] != 1 {
        return Err(unsupported(API, DxgiCase::ChainFullscreen));
    }
    needs::window_face(ctx, window).ok_or(unsupported(API, DxgiCase::ChainWindow))?;
    match check(desc) {
        Ok(()) => {}
        Err(Flaw::Unmeasured(case)) => return Err(unsupported(API, case)),
        Err(Flaw::Early(code)) => return refuse(ctx, API, out, code),
        Err(Flaw::Late(code)) => {
            ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
            return refuse(ctx, API, out, code);
        }
    }
    let [width, height, format, ..] = desc;
    let chain = Chain { window, desc, full, presents: 0 };
    let id = place(ctx.dll_mut(), Kind::SwapChain(Box::new(chain)), vec![owner, factory, factory], Vec::new())?;
    let buffer = match back(ctx.dll_mut(), API, id, [width, height], format)? {
        Ok(buffer) => buffer,
        Err(code) => return refuse(ctx, API, out, code),
    };
    ctx.dll_mut().keep(id, buffer)?;
    ctx.dll_mut().retain(id)?;
    let addr = face(ctx, id, Face::Main)?;
    put(ctx, API, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// 作らずに答える。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: `out` へ NULL を書いて `code` @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, u32) -> Result<Reply, End>)]
fn refuse(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, out: u32, code: u32) -> Result<Reply, End> {
    put(ctx, api, out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(code))
}

/// IDXGISwapChain::GetBuffer。
///
/// # 契約
/// - 拒む: 鎖でない、二枚目からの裏の面、測っていない IID、書けない出力先なら `End`
/// - 後: 0 番は裏の面の、`iid` に答える面で S_OK。答えなければ E_NOINTERFACE、番号が数より大きければ DXGI_ERROR_INVALID_CALL で、どちらも NULL を書く @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_buffer(ctx: &mut Ctx<'_, '_, Dxgi>, (this, index, iid, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::GetBuffer";
    let (id, chain) = ctx.dll().chain(API, this)?;
    let [.., buffers, _, _, _, _] = chain.desc;
    if index >= buffers {
        return refuse(ctx, API, out, INVALID_CALL);
    }
    if index != 0 {
        return Err(unsupported(API, DxgiCase::LaterBuffer));
    }
    let buffer = ctx.dll().kept(id)?;
    hand_out(ctx, API, buffer, (iid, out))
}

/// `words` を続けて書いて S_OK。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 語の並びを書く @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, &[u32]) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, out: u32, words: &[u32]) -> Result<Reply, End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    put(ctx, api, out, &bytes)?;
    Ok(Reply::Return(S_OK))
}

/// IDXGISwapChain::GetDesc。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先なら `End`
/// - 後: 今の大きさと形、作ったときの刷新の速さ・走査・伸ばし方・標本・使い道・数・窓・出し方・旗を書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn chain_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::GetDesc";
    let (_, chain) = ctx.dll().chain(API, this)?;
    let [width, height, format, _, samples, quality, usage, buffers, _, effect, _, flags] = chain.desc;
    let [numerator, denominator, lines, scaling, windowed] = chain.full;
    let words = [width, height, numerator, denominator, format, lines, scaling, samples, quality, usage, buffers, chain.window.0, windowed, effect, flags];
    answer(ctx, API, out, &words)
}

/// IDXGISwapChain1::GetDesc1。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先なら `End`
/// - 後: 今の説明を書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn chain_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain1::GetDesc1";
    let words = ctx.dll().chain(API, this)?.1.desc;
    answer(ctx, API, out, &words)
}

/// IDXGISwapChain1::GetFullscreenDesc。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先なら `End`
/// - 後: 作ったときの全画面の説明を書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn chain_full_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain1::GetFullscreenDesc";
    let words = ctx.dll().chain(API, this)?.1.full;
    answer(ctx, API, out, &words)
}

/// IDXGISwapChain1::GetHwnd。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先なら `End`
/// - 後: 出す先のウィンドウを書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn chain_window(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain1::GetHwnd";
    let window = ctx.dll().chain(API, this)?.1.window.0;
    answer(ctx, API, out, &[window])
}

/// IDXGISwapChain::GetLastPresentCount。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先なら `End`
/// - 後: 出した数を書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_last_present_count(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::GetLastPresentCount";
    let presents = ctx.dll().chain(API, this)?.1.presents;
    answer(ctx, API, out, &[presents])
}

/// IDXGIFactory::MakeWindowAssociation。
///
/// # 契約
/// - 拒む: 工場でないか、窓が無ければ `End`
/// - 後: DXGI_MWA_NO_WINDOW_CHANGES・NO_ALT_ENTER・NO_PRINT_SCREEN だけの旗は S_OK、他の旗は DXGI_ERROR_INVALID_CALL @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn make_window_association(ctx: &mut Ctx<'_, '_, Dxgi>, (this, hwnd, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDXGIFactory::MakeWindowAssociation";
    ctx.dll().factory(API, this)?;
    needs::window_face(ctx, Hwnd(hwnd)).ok_or(unsupported(API, DxgiCase::ChainWindow))?;
    Ok(Reply::Return(if flags & !7 == 0 { S_OK } else { INVALID_CALL }))
}

/// IDXGIFactory::GetWindowAssociation。
///
/// # 契約
/// - 拒む: 工場でないか、書けない出力先なら `End`
/// - 後: 結び付けた後でも NULL を書いて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_window_association(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDXGIFactory::GetWindowAssociation";
    ctx.dll().factory(API, this)?;
    answer(ctx, API, out, &[0])
}

/// IDXGIFactory2::IsWindowedStereoEnabled。
///
/// # 契約
/// - 拒む: 工場でなければ `End`
/// - 後: 偽 @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn is_windowed_stereo_enabled(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll().factory("IDXGIFactory2::IsWindowedStereoEnabled", this)?;
    Ok(Reply::Return(0))
}
