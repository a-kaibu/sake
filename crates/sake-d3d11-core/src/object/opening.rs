//! D3D11CreateDevice(AndSwapChain) と D3D10CreateDevice(1)(AndSwapChain(1))。
//!
//! 実機 (guest/d3d11device.golden・dxgilegacy.golden・d3d10make.golden・d3d10chain.golden): アダプタを渡すなら種類は UNKNOWN、
//! 渡さないなら UNKNOWN の他。装置も文脈も鎖も頼まなければ S_FALSE で最後のエラーは ERROR_MOD_NOT_FOUND (段は書く)。鎖の説明が
//! 拒まれれば、装置を作らずに渡した出力先へ 0 を書き、最後のエラーは装置を作った後の 0 (作りかけの鎖は ERROR_FILE_NOT_FOUND)。

use crate::object::chain::pacing::Queue;
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Flags, Hinstance, Hwnd, Revision, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::chain::founding::{back, settled};
use super::chain::spec::{ALPHA_IGNORE, Flaw, Legacy, legacy};
use super::machine::shows;
use super::chain::fullscreen::{Entry, Switching, is_full, windowing};
use super::chain::{INVALID_CALL, E_INVALIDARG, Opening, Screen, Seen, chain_of, window};
use super::device::{Device, LATENCY};
use super::lookup::{missing, object_of};
use super::resources::found;
use super::watching::Watching;
use super::{Chain, Kind};
use crate::address::Table;
use crate::cases::D3d11CoreCase;
use crate::device::{Accepted, accepted, known_level};
use crate::faces::Face;
use crate::gate::Gate;
use crate::lives::Id;

mod ten;
pub use ten::{CreateDeviceAndSwapChainTen, CreateDeviceAndSwapChainTenOne, CreateDeviceTen, CreateDeviceTenOne};
#[cfg(test)]
mod tests;

/// D3D11_SDK_VERSION。
const SDK_VERSION: u32 = 7;
/// 段の並びを渡さないときの能力の段。
const DEFAULT_LEVEL: u32 = 0xB000;

/// D3D_DRIVER_TYPE_UNKNOWN。
const UNKNOWN: u32 = 0;
/// D3D_DRIVER_TYPE_HARDWARE。
const HARDWARE: u32 = 1;
/// D3D_DRIVER_TYPE_WARP。
const WARP: u32 = 5;

/// S_FALSE。
const S_FALSE: u32 = 1;
/// DXGI_ERROR_UNSUPPORTED。
const UNSUPPORTED: u32 = 0x887A_0004;
/// DXGI_ERROR_SDK_COMPONENT_MISSING。
const SDK_COMPONENT_MISSING: u32 = 0x887A_002D;

/// 出力先。0 は渡していない。
#[derive(Clone, Copy, Debug, Save)]
pub struct Outs {
    /// 装置。
    device: u32,
    /// 段。
    level: u32,
    /// 直ちの文脈。
    context: u32,
    /// 鎖。
    chain: u32,
}

/// 作ると決めた装置。
#[derive(Clone, Copy, Debug, Save)]
pub struct Plan {
    /// アダプタの面。0 は渡していない。
    adapter: u32,
    /// 能力の段。
    level: u32,
    /// 作る旗。
    flags: u32,
    /// Direct3D 10 の装置なら、ドライバの種類。
    ten: Option<u32>,
    /// 出力先。
    outs: Outs,
}

/// 装置を作る途中。
#[derive(Clone, Copy, Debug, Save)]
pub enum Born {
    /// 窓の見え方を待つ。
    Seeing {
        /// 作る装置。
        plan: Plan,
        /// 出す先の窓。
        window: Hwnd,
        /// DXGI_SWAP_CHAIN_DESC1 の語。
        desc: [u32; 12],
        /// DXGI_SWAP_CHAIN_FULLSCREEN_DESC の語。
        full: [u32; 5],
        /// 作れたときの答え。
        status: u32,
    },
    /// 装置の番地を待つ。
    Writing(Outs, u32, u32),
    /// 作った鎖を全画面にする途中 (済めば答え `u32`)。
    Entering(Switching, u32),
}

type Opened = Result<Step<Screen, Born>, Halt>;

/// 渡した出力先の全てに 0 を書いて `answer`。
fn refused(mut state: Watching<'_>, outs: Outs, answer: Answer) -> Opened {
    for out in [outs.device, outs.level, outs.context, outs.chain] {
        if out != 0 {
            state.guest.write(Va::new(out), &0u32.to_le_bytes())?;
        }
    }
    Ok(Step::Done(answer))
}

/// 鎖の説明の誤りで、装置を作らずに返す答え。最後のエラーは装置を作った後の 0 (作りかけの鎖は ERROR_FILE_NOT_FOUND)。
fn flawed(state: Watching<'_>, outs: Outs, flaw: Flaw) -> Opened {
    match flaw {
        Flaw::Unmeasured(case) => Err(Halt::Refused(case.into())),
        Flaw::Early(code) => refused(state, outs, Answer::fail(WinError::SUCCESS, code)),
        Flaw::Late(code) => refused(state, outs, Answer::fail(WinError::FILE_NOT_FOUND, code)),
    }
}

/// アダプタ `adapter` の面の番号。0 は `None`。
fn owner(state: &Watching<'_>, adapter: u32) -> Result<Option<Id>, Halt> {
    if adapter == 0 {
        return Ok(None);
    }
    let (id, _) = found(state.objects, ComObject(adapter))?;
    let Kind::Adapter { .. } = object_of(state.objects, id)?.kind else { return Err(Halt::Refused(D3d11CoreCase::NotAdapter.into())) };
    Ok(Some(id))
}

/// 装置を置く頼み。鎖 `chain` があれば鎖も作る。
fn born(state: Watching<'_>, plan: Plan, chain: Option<Chain>, status: u32) -> Opened {
    let Plan { adapter, level, flags, ten, outs } = plan;
    let chain = match chain {
        Some(chain) => {
            let Ok(buffer) = back(&chain.desc)? else { return Err(Halt::Refused(D3d11CoreCase::HugeChain.into())) };
            Some((Box::new(chain), Box::new(buffer)))
        }
        None => None,
    };
    let device = Device { level, flags, raise: 0, urgency: 0, latency: LATENCY, ten, protected: None, gate: Gate::default() };
    let face = (outs.device != 0).then_some(if ten.is_some() { Face::Device10 } else { Face::Main });
    let asked = Opening { adapter: owner(&state, adapter)?, device, face, context: outs.context != 0, mark: ten.is_none(), chain };
    Ok(Step::Ask(Screen::Open(Box::new(asked)), Born::Writing(outs, level, status)))
}

/// 古い形の鎖の説明 `desc` があれば、窓の見え方を尋ねてから装置を置く。
fn planned(mut state: Watching<'_>, plan: Plan, desc: Va) -> Opened {
    if plan.outs.chain == 0 || desc.get() == 0 {
        return born(state, plan, None, 0);
    }
    let Legacy { window: hwnd, desc, full } = legacy(state.guest.words::<15>(desc)?);
    if hwnd == 0 {
        return flawed(state, plan.outs, Flaw::Early(INVALID_CALL));
    }
    // アダプタを渡さないときの画面は測っていないので、出力があるものとして断る。
    let output = match owner(&state, plan.adapter)? {
        Some(adapter) => shows(state.objects, adapter)?,
        None => true,
    };
    // アダプタを渡さない装置の鎖はソフトウェアの描画器にあるので、全画面は測っていない。
    if full[4] == 0 && plan.adapter == 0 {
        return Err(Halt::Refused(D3d11CoreCase::ChainFullscreen.into()));
    }
    let (full, status) = windowing(full, output);
    Ok(Step::Ask(Screen::Face(Hwnd(hwnd)), Born::Seeing { plan, window: Hwnd(hwnd), desc, full, status }))
}

/// 続ける。
fn resumed(mut state: Watching<'_>, next: Born, seen: Seen) -> Opened {
    match next {
        Born::Seeing { plan, window: hwnd, desc, full, status } => {
            let (_, client) = window(seen)?;
            match settled(desc, ALPHA_IGNORE, client)? {
                Ok(desc) => born(state, plan, Some(Chain { window: hwnd, desc, full, presents: 0, queued: Queue::default(), restore: None }), status),
                Err(flaw) => flawed(state, plan.outs, flaw),
            }
        }
        Born::Writing(outs, level, status) => {
            let Seen::Opened { device, context, chain } = seen else { return Err(missing("装置の番地でない答え")) };
            for (out, word) in [(outs.device, device), (outs.context, context), (outs.level, level), (outs.chain, chain)] {
                if out != 0 {
                    state.guest.write(Va::new(out), &word.to_le_bytes())?;
                }
            }
            if chain == 0 || !is_full(chain_of(state.objects, ComObject(chain))?.1) {
                return Ok(Step::Done(Answer::fail(WinError::SUCCESS, status)));
            }
            let (ask, next) = Switching::begin(state.objects, chain, Entry::Opened)?;
            Ok(Step::Ask(ask, Born::Entering(next, status)))
        }
        Born::Entering(next, status) => Ok(match next.next(state.objects, seen)? {
            Some((ask, next)) => Step::Ask(ask, Born::Entering(next, status)),
            None => Step::Done(Answer::fail(WinError::SUCCESS, status)),
        }),
    }
}

/// D3D11CreateDevice の引数のうち、装置を選ぶもの。
#[derive(Clone, Copy)]
struct Chosen {
    adapter: u32,
    kind: u32,
    software: u32,
    flags: u32,
    levels: (Va, DataLength),
    sdk: u32,
}

/// ゲストの段の並び `levels` (`count` 個) の最初の段。NULL なら 11_0 (ソフトウェアの描画器はどの段も持つ)。
fn requested_level(state: &mut Watching<'_>, (levels, count): (Va, DataLength)) -> Result<u32, Halt> {
    let unknown = || Halt::Refused(D3d11CoreCase::FeatureLevel.into());
    if levels.get() == 0 {
        return if count.0 == 0 { Ok(DEFAULT_LEVEL) } else { Err(unknown()) };
    }
    let mut first = None;
    for at in 0..count.0 {
        let address = Table { base: levels.get(), stride: 4 }.at(at).ok_or_else(|| Halt::Refused(D3d11CoreCase::BadPointer.into()))?;
        let [level] = state.guest.words::<1>(Va::new(address))?;
        if !known_level(level) {
            return Err(unknown());
        }
        first = first.or(Some(level));
    }
    first.ok_or_else(unknown)
}

/// D3D11 の装置を作る。
fn open(mut state: Watching<'_>, asked: Chosen, outs: Outs, desc: Va) -> Opened {
    let fits = match (asked.adapter, asked.kind) {
        (0, WARP) => true,
        (0, UNKNOWN) | (1.., HARDWARE) => false,
        (1.., UNKNOWN) if asked.software == 0 => true,
        _ => return Err(Halt::Refused(D3d11CoreCase::DriverType.into())),
    };
    let answer = if fits && asked.sdk == SDK_VERSION { accepted(asked.flags).ok_or_else(|| Halt::Refused(D3d11CoreCase::CreationFlags.into()))? } else { Accepted::Bad };
    let code = match answer {
        Accepted::Made => None,
        Accepted::Missing => Some(SDK_COMPONENT_MISSING),
        Accepted::Unsupported => Some(UNSUPPORTED),
        Accepted::Bad => Some(E_INVALIDARG),
    };
    if let Some(code) = code {
        return refused(state, outs, Answer::new(code));
    }
    let level = requested_level(&mut state, asked.levels)?;
    let wants_chain = outs.chain != 0 && desc.get() != 0;
    if outs.device == 0 && outs.context == 0 && !wants_chain {
        if outs.chain != 0 {
            return Err(Halt::Refused(D3d11CoreCase::NullOut.into()));
        }
        if outs.level != 0 {
            state.guest.write(Va::new(outs.level), &level.to_le_bytes())?;
        }
        return Ok(Step::Done(Answer::fail(WinError::MOD_NOT_FOUND, S_FALSE)));
    }
    planned(state, Plan { adapter: asked.adapter, level, flags: asked.flags, ten: None, outs }, desc)
}

/// 装置を作る操作。
macro_rules! opening {
    ($($(#[$doc:meta])* $name:ident($args:ty) = |$state:ident, $pattern:pat_param| $body:expr;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Watching<'a>;
            type Ask = Screen;
            type Next = Born;

            fn start($state: Watching<'_>, $pattern: Self::Args) -> Opened {
                $body
            }

            fn resume(state: Watching<'_>, next: Born, seen: Seen) -> Opened {
                resumed(state, next, seen)
            }
        }
    )*};
}

opening! {
    /// D3D11CreateDevice。
    ///
    /// # 契約
    /// - 拒む: 測っていない種類・旗・段・組、アダプタでないポインタ、読み書きできない番地
    /// - 後: 受ければ、頼んだ装置・直ちの文脈・段を書いて S_OK で、最後のエラーは 0 @test(sake_d3d11_core::object::opening::tests::only_a_fitting_driver_makes_a_device) @test(sake::guests d3d11device::the_default_host_matches_windows)
    CreateDevice((ComObject, ValueType, Hinstance, Flags, Va, DataLength, Revision, Va, Va, Va)) = |state, (adapter, kind, software, flags, levels, count, sdk, device, level, context)| {
        let asked = Chosen { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, levels: (levels, count), sdk: sdk.0 };
        open(state, asked, Outs { device: device.get(), level: level.get(), context: context.get(), chain: 0 }, Va::new(0))
    };
    /// D3D11CreateDeviceAndSwapChain。
    ///
    /// # 契約
    /// - 拒む: [`CreateDevice`] の拒むものと、全画面の、測っていない鎖の説明か窓
    /// - 後: [`CreateDevice`] の答えに加えて鎖を書く @test(sake_d3d11_core::object::opening::tests::only_a_fitting_driver_makes_a_device) @test(sake::guests dxgilegacy::the_default_host_matches_windows)
    CreateDeviceAndSwapChain((ComObject, ValueType, Hinstance, Flags, Va, DataLength, Revision, Va, Va, Va, Va, Va)) = |state, (adapter, kind, software, flags, levels, count, sdk, desc, chain, device, level, context)| {
        let asked = Chosen { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, levels: (levels, count), sdk: sdk.0 };
        open(state, asked, Outs { device: device.get(), level: level.get(), context: context.get(), chain: chain.get() }, desc)
    };
}
