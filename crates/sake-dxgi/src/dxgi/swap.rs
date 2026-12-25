//! 画面へ出す鎖 (IDXGISwapChain3) の、作り方と説明と裏の面。
//!
//! 実機 (guest/d3d11swap.golden): 鎖は装置の見せる参照を一つ、工場の見せる参照を二つ持つ。裏の面は鎖が内に持ち、
//! 見せている間は鎖の見せる参照を一つ持つ。

pub(super) mod show;
pub(crate) mod spec;

pub(super) use self::show::{get_containing_output, get_frame_statistics, get_fullscreen_state, present, resize_buffers, resize_target, set_fullscreen_state};

use sake_save::Save;
use sake::win::args::{ComObject, Flags, Index};
use super::needs;
use super::object::{Face, Id, Kind, face, hand_out, place, put};
use super::{Dxgi, E_INVALIDARG, INVALID_CALL};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::dxgi::cases::DxgiCase;
use sake::win::ctx::Ctx;
use crate::d3d11::Kind as Child;
use crate::d3d11::create::{chain_buffer, code};
use self::spec::{ALPHA_IGNORE, ALPHA_UNSPECIFIED, Legacy, check, flips, legacy, sized, usage_bind};
use super::needs::WindowFace;
use sake_d3d11_core::formats::support;
use sake::win::error::WinError;
use sake::win::ole32::com::S_OK;
use sake::win::args::Hwnd;

/// D3D11_FORMAT_SUPPORT_DISPLAY。
const DISPLAY: u32 = 0x8_0000;
/// 裏の面の数の上限 (DXGI_MAX_SWAP_CHAIN_BUFFERS)。
const MOST_BUFFERS: u32 = 16;
/// 全画面の説明を渡さないときの説明 (刷新の速さは 0/1、窓の中)。
const WINDOWED: [u32; 5] = [0, 1, 0, 0, 1];

/// 鎖の状態。
#[derive(Debug, Save)]
pub(crate) struct Chain {
    /// 出す先のウィンドウ。
    #[save(1)]
    window: Hwnd,
    /// DXGI_SWAP_CHAIN_DESC1 の語。
    #[save(2)]
    desc: [u32; 12],
    /// DXGI_SWAP_CHAIN_FULLSCREEN_DESC の語。
    #[save(3)]
    full: [u32; 5],
    /// 出した数。
    #[save(4)]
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
pub(crate) enum Flaw {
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

impl Dxgi {
    /// 面 `this` の鎖の番号と状態。
    fn chain(&self, api: &'static str, this: u32) -> Result<(Id, &Chain), End> {
        let id = self.id(api, this)?;
        let Kind::SwapChain(chain) = &self.object(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotChain));
        };
        Ok((id, chain))
    }

    /// [`Dxgi::chain`] の書き換えられる形。
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Chain, End>)]
    fn chain_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Chain, End> {
        let id = self.id(api, this)?;
        let Kind::SwapChain(chain) = &mut self.object_mut(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotChain));
        };
        Ok(chain)
    }

    /// 面 `this` が工場であることを確かめる。
    fn factory(&self, api: &'static str, this: u32) -> Result<Id, End> {
        let id = self.id(api, this)?;
        let Kind::Factory { .. } = self.object(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotFactory));
        };
        Ok(id)
    }
}

/// 鎖 `chain` の裏の面を、説明の大きさ・形・使い道・標本で作る。鎖の内の参照は呼び出し側が持たせる。
///
/// # 契約
/// - 拒む: 測っていない大きさなら `End`
/// - 後: 中身が 0 の裏の面。大きさが尽きれば HRESULT @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 変える: dxgi
/// - 失敗: 変えうる dxgi — 置いた後で鎖に持たせられずに止まる
///
/// 篩型で絞らない: 寸法と形はどの値でも (資源の作り方が確かめる)
#[flux_rs::spec(fn(&mut Dxgi, &str, Id, &[u32; _]) -> Result<Result<Id, u32>, End>)]
fn back(dxgi: &mut Dxgi, api: &'static str, chain: Id, desc: &[u32; 12]) -> Result<Result<Id, u32>, End> {
    let [width, height, format, _, samples, _, usage, ..] = *desc;
    match chain_buffer([width, height], format, usage_bind(usage), samples) {
        Ok(resource) => place(dxgi, Kind::Child(Child::Resource(Box::new(resource))), vec![chain], Vec::new()).map(Ok),
        Err(refused) => code(api, refused).map(Err),
    }
}

/// 作る鎖の、窓と説明。
pub(crate) struct Plan {
    /// 出す先のウィンドウ。
    window: Hwnd,
    /// DXGI_SWAP_CHAIN_DESC1 の語 (寸法はウィンドウの中の寸法に置き換えた後)。
    desc: [u32; 12],
    /// DXGI_SWAP_CHAIN_FULLSCREEN_DESC の語。
    full: [u32; 5],
}

/// 窓 `window` へ説明 `desc` の鎖を作れるか確かめ、0 の寸法を置き換える。
///
/// # 契約
/// - 拒む: 全画面の、無いウィンドウの、測っていない説明なら `End`
/// - 後: 受ければ作り方、実機の拒む説明は誤り @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
pub(crate) fn plan(ctx: &Ctx<'_, '_, Dxgi>, api: &'static str, window: Hwnd, mut desc: [u32; 12], full: [u32; 5], alpha: u32) -> Result<Result<Plan, Flaw>, End> {
    if full[4] != 1 {
        return Err(unsupported(api, DxgiCase::ChainFullscreen));
    }
    let (WindowFace::Hidden(client) | WindowFace::Shown(client)) = needs::window_face(ctx, window).ok_or(unsupported(api, DxgiCase::ChainWindow))?;
    match check(desc, alpha) {
        Ok(()) => {}
        Err(Flaw::Unmeasured(case)) => return Err(unsupported(api, case)),
        Err(flaw) => return Ok(Err(flaw)),
    }
    [desc[0], desc[1]] = sized([desc[0], desc[1]], client).ok_or(unsupported(api, DxgiCase::ZeroChain))?;
    Ok(Ok(Plan { window, desc, full }))
}

/// 作り方 `plan` の鎖を装置 `device` に作る。鎖の工場は装置のアダプタの工場で、尋ねた工場ではない。
///
/// # 契約
/// - 拒む: 測っていない大きさ、番号・参照の数・COM の区画が尽きれば `End`
/// - 後: 参照 1 の鎖の主な面の番地。大きさが尽きれば HRESULT。順に入れ替える出し方の最初の鎖は最後のエラーを 0 にする @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置いた後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(crate) fn chain_on(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, device: Id, plan: Plan) -> Result<Result<u32, u32>, End> {
    let Plan { window, desc, full } = plan;
    let adapter = ctx.dll().parent(device)?;
    let factory = ctx.dll().parent(adapter)?;
    let chain = Chain { window, desc, full, presents: 0 };
    let id = place(ctx.dll_mut(), Kind::SwapChain(Box::new(chain)), vec![device, factory, factory], Vec::new())?;
    let buffer = match back(ctx.dll_mut(), api, id, &desc)? {
        Ok(buffer) => buffer,
        Err(code) => return Ok(Err(code)),
    };
    ctx.dll_mut().keep(id, buffer)?;
    ctx.dll_mut().retain(id)?;
    let effect = desc[9];
    if flips(effect) && !ctx.dll().flipped {
        ctx.dll_mut().flipped = true;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    face(ctx, id, Face::Main).map(Ok)
}

/// 装置の面 `device` に、作り方 `flawed` の鎖を作って `out` に書く。
///
/// # 契約
/// - 拒む: 書けない出力先か、作れなければ `End`
/// - 後: 誤った説明は NULL を書いてその答え (作りかけて拒めば最後のエラーは ERROR_FILE_NOT_FOUND)、他は鎖を書いて S_OK @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
fn hand_chain(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, device: Id, planned: Result<Plan, Flaw>, out: u32) -> Result<Reply, End> {
    let plan = match planned {
        Ok(plan) => plan,
        Err(Flaw::Unmeasured(case)) => return Err(unsupported(api, case)),
        Err(Flaw::Early(code)) => return refuse(ctx, api, out, code),
        Err(Flaw::Late(code)) => {
            ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
            return refuse(ctx, api, out, code);
        }
    };
    match chain_on(ctx, api, device, plan)? {
        Ok(addr) => {
            put(ctx, api, out, &addr.to_le_bytes())?;
            Ok(Reply::Return(S_OK))
        }
        Err(code) => refuse(ctx, api, out, code),
    }
}

/// 面 `device` が装置なら、その番号。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 装置の面なら番号、他の面は `None` @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn device_id(ctx: &Ctx<'_, '_, Dxgi>, api: &'static str, device: u32) -> Result<Option<Id>, End> {
    let id = ctx.dll().id(api, device)?;
    let Kind::Device(_) = ctx.dll().object(id)?.kind else {
        return Ok(None);
    };
    Ok(Some(id))
}

/// IDXGIFactory::CreateSwapChain。
///
/// # 契約
/// - 拒む: 工場でない、全画面の、測っていない説明か窓、読み書きできない番地なら `End`
/// - 後: 装置・説明・出力先・窓のどれかが無ければ、出力先に触らず DXGI_ERROR_INVALID_CALL。他は [`hand_chain`] の答え @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_swap_chain(ctx: &mut Ctx<'_, '_, Dxgi>, (this, device, desc, out): (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIFactory::CreateSwapChain";
    ctx.dll().factory(API, this.0)?;
    if device.0 == 0 || desc.get() == 0 || out.get() == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    let Some(owner) = device_id(ctx, API, device.0)? else {
        return Ok(Reply::Return(INVALID_CALL));
    };
    let words: [u32; 15] = abi::read_value(ctx.process(), ctx.env(), desc).or_unsupported(API, DxgiCase::BadPointer)?;
    let Legacy { window, desc, full } = legacy(words);
    if window == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    let planned = plan(ctx, API, Hwnd(window), desc, full, ALPHA_IGNORE)?;
    hand_chain(ctx, API, owner, planned, out.get())
}

/// IDXGIFactory2::CreateSwapChainForHwnd。
///
/// # 契約
/// - 拒む: 工場でない、出力を渡した、全画面の、測っていない説明か窓、読み書きできない番地なら `End`
/// - 後: 装置・窓・説明のどれかが無ければ、出力先に触らず DXGI_ERROR_INVALID_CALL。他は [`hand_chain`] の答え @test(sake::guests d3d11swap::the_default_host_matches_windows) @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Hwnd, Va, Va, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_swap_chain_for_hwnd(ctx: &mut Ctx<'_, '_, Dxgi>, (this, device, hwnd, desc, full, output, out): (ComObject, ComObject, Hwnd, Va, Va, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIFactory2::CreateSwapChainForHwnd";
    ctx.dll().factory(API, this.0)?;
    if device.0 == 0 || hwnd.0 == 0 || desc.get() == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    let Some(owner) = device_id(ctx, API, device.0)? else {
        return Ok(Reply::Return(INVALID_CALL));
    };
    if output.0 != 0 {
        return Err(unsupported(API, DxgiCase::ChainOutput));
    }
    let desc: [u32; 12] = abi::read_value(ctx.process(), ctx.env(), desc).or_unsupported(API, DxgiCase::BadPointer)?;
    let full = if full.get() == 0 { WINDOWED } else { abi::read_value(ctx.process(), ctx.env(), full).or_unsupported(API, DxgiCase::BadPointer)? };
    let planned = plan(ctx, API, hwnd, desc, full, ALPHA_UNSPECIFIED)?;
    hand_chain(ctx, API, owner, planned, out.get())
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_buffer(ctx: &mut Ctx<'_, '_, Dxgi>, (this, index, iid, out): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn chain_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn chain_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain1::GetDesc1";
    let words = ctx.dll().chain(API, this.0)?.1.desc;
    answer(ctx, API, out.get(), &words)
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn chain_full_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain1::GetFullscreenDesc";
    let words = ctx.dll().chain(API, this.0)?.1.full;
    answer(ctx, API, out.get(), &words)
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn chain_window(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain1::GetHwnd";
    let window = ctx.dll().chain(API, this.0)?.1.window.0;
    answer(ctx, API, out.get(), &[window])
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_last_present_count(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::GetLastPresentCount";
    let presents = ctx.dll().chain(API, this.0)?.1.presents;
    answer(ctx, API, out.get(), &[presents])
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Hwnd, Flags)) -> Result<Reply, End>)]
pub(super) fn make_window_association(ctx: &mut Ctx<'_, '_, Dxgi>, (this, hwnd, flags): (ComObject, Hwnd, Flags)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_window_association(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIFactory::GetWindowAssociation";
    ctx.dll().factory(API, this.0)?;
    answer(ctx, API, out.get(), &[0])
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn is_windowed_stereo_enabled(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().factory("IDXGIFactory2::IsWindowedStereoEnabled", this.0)?;
    Ok(Reply::Return(0))
}
