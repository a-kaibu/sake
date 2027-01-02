//! IDXGIFactory::CreateSwapChain と IDXGIFactory2::CreateSwapChainForHwnd。

use crate::object::chain::pacing::Queue;
use sake_raster::shading::contents::Contents;
use sake_save::Save;
use sake_winapi::args::{ComObject, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::spec::{ALPHA_IGNORE, ALPHA_UNSPECIFIED, Flaw, Legacy, check, legacy, sized};
use super::fullscreen::{Entry, Switching, is_full, windowing};
use super::{INVALID_CALL, Screen, Seen, chain_of, window};
use crate::cases::D3d11CoreCase;
use crate::describe::{Refused, plane, usage_bind};
use crate::object::parts::{Memory, Resource};
use crate::object::resources::found;
use crate::object::presenting::device_screen;
use crate::object::watching::Watching;
use crate::object::{Chain, Kind};
use crate::object::lookup::{missing, object_of};
use crate::refusal::refusal;

/// 全画面の説明を渡さないときの説明 (刷新の速さは 0/1、窓の中)。
const WINDOWED: [u32; 5] = [0, 1, 0, 0, 1];

/// 裏の面の寸法と形。
#[derive(Clone, Copy, Debug)]
pub struct Backing {
    /// 幅と高さ。
    pub size: [u32; 2],
    /// 形の番号。
    pub format: u32,
    /// 結び先の旗。
    pub bind: u32,
    /// 標本の数。
    pub samples: u32,
}

/// 画面へ出す鎖の裏の面 (2D のテクスチャ) の、結び先 `bind` と標本の数 `samples` の、中身が 0 の資源。
///
/// # 契約
/// - 拒む: 測っていない寸法か形は `Unmeasured`、大きさが尽きれば `TooBig`
/// - 後: 1 段・1 枚の DEFAULT のテクスチャ。多い標本の面も一画素に一つだけ持つ @test(sake_d3d11_core::object::chain::tests::a_back_buffer_is_blank)
///
/// # Errors
///
/// 上の拒む場合。
pub fn chain_buffer(asked: Backing) -> Result<Resource, Refused> {
    let Backing { size: [width, height], format, bind, samples } = asked;
    let resource = plane([width, height, 1, 1, format, samples, 0, 0, bind, 0, 0])?;
    let len = resource.allocation().and_then(|len| usize::try_from(len).ok());
    let len = len.ok_or(Refused::TooBig)?;
    Ok(resource.holding(Memory::Host(Contents::of(vec![0; len]))))
}

/// 鎖の裏の面を、説明 `desc` の大きさ・形・使い道・標本で作る。大きさが尽きれば HRESULT。
///
/// # 契約
/// - 拒む: 測っていない大きさ
/// - 後: 中身が 0 の裏の面か HRESULT @test(sake_d3d11_core::object::chain::tests::a_back_buffer_is_blank)
///
/// # Errors
///
/// 上の拒む場合。
pub fn back(desc: &[u32; 12]) -> Result<Result<Resource, u32>, Halt> {
    let [width, height, format, _, samples, _, usage, ..] = *desc;
    match chain_buffer(Backing { size: [width, height], format, bind: usage_bind(usage), samples }) {
        Ok(resource) => Ok(Ok(resource)),
        Err(refused) => refusal(refused).map(Err),
    }
}

/// 鎖の説明 `desc` を確かめ、0 の寸法を窓の中の寸法 `client` に置き換える。`alpha` は作り方の決める透けの扱い。
///
/// # 契約
/// - 拒む: 寸法が 0 のままになる
/// - 後: 置き換えた説明か、実機の拒む説明の誤り @test(sake_d3d11_core::object::chain::tests::settling_fills_a_zero_size)
///
/// # Errors
///
/// 上の拒む場合。
pub fn settled(mut desc: [u32; 12], alpha: u32, client: [u32; 2]) -> Result<Result<[u32; 12], Flaw>, Halt> {
    if let Err(flaw) = check(desc, alpha) {
        return Ok(Err(flaw));
    }
    [desc[0], desc[1]] = sized([desc[0], desc[1]], client).ok_or_else(|| Halt::Refused(D3d11CoreCase::ZeroChain.into()))?;
    Ok(Ok(desc))
}

/// 作る鎖の、装置と窓と説明と出力先。
#[derive(Clone, Copy, Debug, Save)]
pub struct Founding {
    /// 装置の面。
    device: u32,
    /// 出す先の窓。
    window: Hwnd,
    /// DXGI_SWAP_CHAIN_DESC1 の語。
    desc: [u32; 12],
    /// DXGI_SWAP_CHAIN_FULLSCREEN_DESC の語。
    full: [u32; 5],
    /// 作り方の決める透けの扱い。
    alpha: u32,
    /// 出力先。
    out: Va,
    /// 作れたときの答え。
    status: u32,
}

/// 鎖を作る途中。
#[derive(Clone, Copy, Debug, Save)]
pub enum Making {
    /// 窓の見え方を待つ。
    Seeing(Founding),
    /// 鎖の面の番地を待つ。
    Founded(Va, u32),
    /// 作った鎖を全画面にする途中 (済めば答え `u32`)。
    Entering(Switching, u32),
}

type Made = Result<Step<Screen, Making>, Halt>;

/// 面 `this` が工場であることを確かめる。
fn factory(state: &Watching<'_>, this: ComObject) -> Result<(), Halt> {
    let (id, _) = found(state.objects, this)?;
    let Kind::Factory { .. } = object_of(state.objects, id)?.kind else { return Err(Halt::Refused(D3d11CoreCase::NotFactory.into())) };
    Ok(())
}

/// 面 `device` が装置か。面でなければ拒む。
fn is_device(state: &Watching<'_>, device: ComObject) -> Result<bool, Halt> {
    let (id, _) = found(state.objects, device)?;
    Ok(matches!(object_of(state.objects, id)?.kind, Kind::Device(_)))
}

/// 作らずに `answer`。`out` へ NULL を書く。
fn refused(mut state: Watching<'_>, out: Va, answer: Answer) -> Made {
    state.guest.write(out, &0u32.to_le_bytes())?;
    Ok(Step::Done(answer))
}

/// 窓の中の寸法 `client` で鎖を作る。
fn founded(state: Watching<'_>, asked: Founding, client: [u32; 2]) -> Made {
    let Founding { device, window: hwnd, mut desc, full, alpha, out, status } = asked;
    match settled(desc, alpha, client)? {
        Ok(made) => desc = made,
        Err(Flaw::Unmeasured(case)) => return Err(Halt::Refused(case.into())),
        Err(Flaw::Early(code)) => return refused(state, out, Answer::new(code)),
        Err(Flaw::Late(code)) => return refused(state, out, Answer::fail(WinError::FILE_NOT_FOUND, code)),
    }
    let buffer = match back(&desc)? {
        Ok(buffer) => Box::new(buffer),
        Err(code) => return refused(state, out, Answer::new(code)),
    };
    let (device, _) = found(state.objects, ComObject(device))?;
    let chain = Box::new(Chain { window: hwnd, desc, full, presents: 0, queued: Queue::default(), restore: None });
    Ok(Step::Ask(Screen::Found { device, chain, buffer }, Making::Founded(out, status)))
}

/// 全画面の説明を装置のアダプタの出力で扱って、窓の見え方を尋ねる。
fn seeing(state: &Watching<'_>, mut asked: Founding) -> Made {
    let output = device_screen(state.objects, found(state.objects, ComObject(asked.device))?.0)?.is_some();
    (asked.full, asked.status) = windowing(asked.full, output);
    // 大きさを言わない全画面の鎖の裏の面は画面の大きさ (guest/dxgiscreen.golden)。
    let sized_by_screen = asked.full[4] == 0 && (asked.desc[0] == 0 || asked.desc[1] == 0);
    let ask = if sized_by_screen { Screen::Display } else { Screen::Face(asked.window) };
    Ok(Step::Ask(ask, Making::Seeing(asked)))
}

/// 続ける。
fn resumed(mut state: Watching<'_>, next: Making, seen: Seen) -> Made {
    match next {
        Making::Seeing(asked) => founded(state, asked, window(seen)?.1),
        Making::Founded(out, status) => {
            let Seen::Done(address) = seen else { return Err(missing("鎖の面の番地でない答え")) };
            state.guest.write(out, &address.to_le_bytes())?;
            if !is_full(chain_of(state.objects, ComObject(address))?.1) {
                return Ok(Step::Done(Answer::new(status)));
            }
            let (ask, next) = Switching::begin(state.objects, address, Entry::Switched)?;
            Ok(Step::Ask(ask, Making::Entering(next, status)))
        }
        Making::Entering(next, status) => Ok(match next.next(state.objects, seen)? {
            Some((ask, next)) => Step::Ask(ask, Making::Entering(next, status)),
            None => Step::Done(Answer::new(status)),
        }),
    }
}

/// IDXGIFactory::CreateSwapChain。
///
/// # 契約
/// - 拒む: 工場でない、全画面の、測っていない説明か窓、読み書きできない番地
/// - 後: 装置・説明・出力先・窓のどれかが無ければ、出力先に触らず DXGI_ERROR_INVALID_CALL。誤った説明は NULL を書いてその答え (作りかけて拒めば最後のエラーは ERROR_FILE_NOT_FOUND)、他は鎖を書いて S_OK @test(sake_d3d11_core::object::chain::tests::a_chain_is_founded_on_a_device) @test(sake::guests dxgilegacy::the_default_host_matches_windows)
pub struct CreateSwapChain;

impl Operation for CreateSwapChain {
    type Args = (ComObject, ComObject, Va, Va);
    type State<'a> = Watching<'a>;
    type Ask = Screen;
    type Next = Making;

    fn start(mut state: Watching<'_>, (this, device, desc, out): Self::Args) -> Made {
        factory(&state, this)?;
        if device.0 == 0 || desc.get() == 0 || out.get() == 0 || !is_device(&state, device)? {
            return Ok(Step::Done(Answer::new(INVALID_CALL)));
        }
        let Legacy { window: hwnd, desc, full } = legacy(state.guest.words::<15>(desc)?);
        if hwnd == 0 {
            return Ok(Step::Done(Answer::new(INVALID_CALL)));
        }
        seeing(&state, Founding { device: device.0, window: Hwnd(hwnd), desc, full, alpha: ALPHA_IGNORE, out, status: 0 })
    }

    fn resume(state: Watching<'_>, next: Making, seen: Seen) -> Made {
        resumed(state, next, seen)
    }
}

/// IDXGIFactory2::CreateSwapChainForHwnd。
///
/// # 契約
/// - 拒む: 工場でない、出力を渡した、全画面の、測っていない説明か窓、読み書きできない番地
/// - 後: 装置・窓・説明のどれかが無ければ、出力先に触らず DXGI_ERROR_INVALID_CALL。他は [`CreateSwapChain`] と同じ答え @test(sake_d3d11_core::object::chain::tests::a_chain_is_founded_on_a_device) @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub struct CreateSwapChainForHwnd;

impl Operation for CreateSwapChainForHwnd {
    type Args = (ComObject, ComObject, Hwnd, Va, Va, ComObject, Va);
    type State<'a> = Watching<'a>;
    type Ask = Screen;
    type Next = Making;

    fn start(mut state: Watching<'_>, (this, device, hwnd, desc, full, output, out): Self::Args) -> Made {
        factory(&state, this)?;
        if device.0 == 0 || hwnd.0 == 0 || desc.get() == 0 || !is_device(&state, device)? {
            return Ok(Step::Done(Answer::new(INVALID_CALL)));
        }
        if output.0 != 0 {
            return Err(Halt::Refused(D3d11CoreCase::ChainOutput.into()));
        }
        let desc = state.guest.words::<12>(desc)?;
        let full = if full.get() == 0 { WINDOWED } else { state.guest.words::<5>(full)? };
        seeing(&state, Founding { device: device.0, window: hwnd, desc, full, alpha: ALPHA_UNSPECIFIED, out, status: 0 })
    }

    fn resume(state: Watching<'_>, next: Making, seen: Seen) -> Made {
        resumed(state, next, seen)
    }
}
