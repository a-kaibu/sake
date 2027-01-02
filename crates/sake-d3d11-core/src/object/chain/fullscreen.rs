//! 鎖の全画面の切り替え。
//!
//! 実機 (CI の Windows の guest/dxgiscreen.golden): 出力のあるアダプタの鎖は、窓を画面いっぱいに置いて全画面になる (画面の解像度は
//! 替えない)。戻すと窓は全画面の前の様式と長方形になる。出力の無いアダプタの鎖は窓の中のまま (guest/dxginoscreen.golden)。

use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Screen, Seen, chain_mut, chain_of, done};
use crate::cases::D3d11CoreCase;
use crate::faces::Face;
use crate::lives::Objects;
use crate::object::lookup::missing;
use crate::object::machine::Machine;
use crate::object::making::{Making, Which};
use crate::object::presenting::device_screen;
use crate::object::watching::Watching;
use crate::object::{Chain, Kind};

#[cfg(test)]
mod tests;

/// DXGI_ERROR_UNSUPPORTED。
pub(crate) const UNSUPPORTED: u32 = 0x887A_0004;

/// DXGI_STATUS_OCCLUDED。出力の無いアダプタで全画面の鎖を作ったときの成功の答え。
pub(crate) const OCCLUDED: u32 = 0x087A_0001;

/// 全画面の前の窓の形 (戻すときの値)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Restore {
    /// 様式。
    pub style: u32,
    /// 拡張の様式。
    pub ex_style: u32,
    /// 長方形 (左、上、幅、高さ)。
    pub rect: [i32; 4],
}

/// 作る鎖の全画面の説明 `full` を、鎖のアダプタに出力があるか `output` で扱う。返すのは鎖に持たせる説明と、作れたときの答え。
///
/// # 契約
/// - 後: 窓の中 (0 でない語) は 1 にして 0。全画面は、出力があれば全画面の鎖のまま 0、無ければ窓の中の鎖にして DXGI_STATUS_OCCLUDED (guest/dxginoscreen.golden) @test(sake_d3d11_core::object::chain::fullscreen::tests::only_a_chain_without_an_output_falls_back)
pub(crate) const fn windowing(mut full: [u32; 5], output: bool) -> ([u32; 5], u32) {
    if full[4] != 0 {
        full[4] = 1;
        return (full, 0);
    }
    if output {
        return (full, 0);
    }
    full[4] = 1;
    (full, OCCLUDED)
}

/// 鎖が全画面か。
///
/// # 契約
/// - 後: 全画面の説明の Windowed が 0 なら真 @test(sake_d3d11_core::object::chain::fullscreen::tests::only_a_chain_without_an_output_falls_back)
#[must_use]
pub(crate) const fn is_full(chain: &Chain) -> bool {
    chain.full[4] == 0
}

/// 全画面にする呼び出し元。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Entry {
    /// SetFullscreenState と、工場で作る全画面の鎖。
    Switched,
    /// D3D11CreateDeviceAndSwapChain の全画面の鎖 (様式の後に枠を作り直す。guest/dxgiscreen.golden)。
    Opened,
}

/// 全画面にする途中。
#[derive(Clone, Copy, Debug, Save)]
pub enum Switching {
    /// 鎖の面 (番地) の窓の形を待つ。
    Shaped(u32, Entry),
    /// 窓の切り替えが戻るのを待つ。
    Switched,
}

impl Switching {
    /// 面 `this` の鎖を全画面にする始まり。
    ///
    /// # Errors
    ///
    /// 鎖でなければ `Halt`。
    pub(crate) fn begin(objects: &Objects<Kind>, this: u32, entry: Entry) -> Result<(Screen, Switching), Halt> {
        let window = chain_of(objects, ComObject(this))?.1.window;
        Ok((Screen::Shape(window), Switching::Shaped(this, entry)))
    }

    /// 次の頼み。済んでいれば `None`。
    ///
    /// # Errors
    ///
    /// 鎖が無いか、窓の形でない答えなら `Halt`。
    pub(crate) fn next(self, objects: &mut Objects<Kind>, seen: Seen) -> Result<Option<(Screen, Switching)>, Halt> {
        match self {
            Switching::Shaped(this, entry) => {
                let Seen::Shape(restore) = seen else { return Err(Halt::Refused(D3d11CoreCase::ChainWindow.into())) };
                let (id, _) = chain_of(objects, ComObject(this))?;
                let chain = chain_mut(objects, id)?;
                chain.restore = Some(restore);
                chain.full[4] = 0;
                Ok(Some((Screen::Enter(chain.window, entry), Switching::Switched)))
            }
            Switching::Switched => {
                done(seen)?;
                Ok(None)
            }
        }
    }
}

/// IDXGISwapChain::SetFullscreenState。
///
/// # 契約
/// - 拒む: 鎖でない、出力を渡した
/// - 後: 出力の無いアダプタの鎖は、全画面にするなら DXGI_ERROR_UNSUPPORTED、戻すなら S_OK。出力のあるアダプタの鎖は、今と違えば窓を切り替えて S_OK、同じなら何もせず S_OK。最後のエラーは変えない @test(sake_d3d11_core::object::chain::fullscreen::tests::only_a_chain_with_a_screen_switches) @test(sake::guests dxgiscreen::the_default_host_matches_windows) @test(sake::guests dxginoscreen::the_default_host_matches_windows)
pub struct SetFullscreenState;

impl Operation for SetFullscreenState {
    type Args = (ComObject, Bool32, ComObject);
    type State<'a> = Watching<'a>;
    type Ask = Screen;
    type Next = Switching;

    fn start(state: Watching<'_>, (this, full, output): Self::Args) -> Result<Step<Screen, Switching>, Halt> {
        let (id, chain) = chain_of(state.objects, this)?;
        let (window, now, restore) = (chain.window, is_full(chain), chain.restore);
        if output.0 != 0 {
            return Err(Halt::Refused(D3d11CoreCase::ChainFullscreen.into()));
        }
        if device_screen(state.objects, id)?.is_none() {
            return Ok(Step::Done(Answer::new(if full.0 != 0 { UNSUPPORTED } else { 0 })));
        }
        if (full.0 != 0) == now {
            return Ok(Step::Done(Answer::new(0)));
        }
        if full.0 != 0 {
            let (ask, next) = Switching::begin(state.objects, this.0, Entry::Switched)?;
            return Ok(Step::Ask(ask, next));
        }
        let restore = restore.ok_or_else(|| missing("全画面の鎖に戻す窓の形が無い"))?;
        let chain = chain_mut(state.objects, id)?;
        chain.full[4] = 1;
        chain.restore = None;
        Ok(Step::Ask(Screen::Leave { window, restore }, Switching::Switched))
    }

    fn resume(state: Watching<'_>, next: Switching, seen: Seen) -> Result<Step<Screen, Switching>, Halt> {
        Ok(match next.next(state.objects, seen)? {
            Some((ask, next)) => Step::Ask(ask, next),
            None => Step::Done(Answer::new(0)),
        })
    }
}

/// 出力の面の番地を書く続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Containing {
    pub(crate) out: u32,
}

/// IDXGISwapChain::GetFullscreenState。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先
/// - 後: 全画面かを書き、出力先があれば、全画面なら尋ねるごとに新しい、アダプタの参照を一つ持つ出力を、窓の中なら NULL を書いて S_OK @test(sake_d3d11_core::object::chain::fullscreen::tests::only_a_chain_with_a_screen_switches) @test(sake::guests dxgiscreen::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub struct GetFullscreenState;

impl Operation for GetFullscreenState {
    type Args = (ComObject, Va, Va);
    type State<'a> = Machine<'a>;
    type Ask = Making;
    type Next = Containing;

    fn start(mut machine: Machine<'_>, (this, full, output): Self::Args) -> Result<Step<Making, Containing>, Halt> {
        let (id, chain) = chain_of(machine.objects, this)?;
        let now = is_full(chain);
        if full.get() != 0 {
            machine.guest.write(full, &u32::from(now).to_le_bytes())?;
        }
        if output.get() == 0 {
            return Ok(Step::Done(Answer::new(0)));
        }
        if !now {
            machine.guest.write(output, &0u32.to_le_bytes())?;
            return Ok(Step::Done(Answer::new(0)));
        }
        let owner = device_screen(machine.objects, id)?.ok_or_else(|| missing("全画面の鎖の画面が無い"))?;
        let which = Which::New { kind: Box::new(Kind::Output), parents: vec![owner], held: Vec::new() };
        Ok(Step::Ask(Making { which, face: Face::Main, then: None }, Containing { out: output.get() }))
    }

    fn resume(mut machine: Machine<'_>, next: Containing, address: u32) -> Result<Step<Making, Containing>, Halt> {
        machine.guest.write(Va::new(next.out), &address.to_le_bytes())?;
        Ok(Step::Done(Answer::new(0)))
    }
}
