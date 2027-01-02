//! 画面へ出す鎖に尋ねる方法と、全画面と出力。
//!
//! 実機 (guest/d3d11swap.golden・d3d11output.golden、CI の Windows): 鎖は窓の中のまま。出力のあるアダプタの装置の鎖は
//! 尋ねるごとに新しい出力を返し、出力の無いアダプタの装置の鎖は DXGI_ERROR_UNSUPPORTED。

use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::lookup::{self, missing};
use super::machine::{Machine, shows};
use super::making::{Making, Which};
use super::{Chain, Kind};
use crate::cases::D3d11CoreCase;
use crate::faces::Face;
use crate::lives::{Id, Objects};

#[cfg(test)]
mod tests;

/// DXGI_ERROR_UNSUPPORTED。
const UNSUPPORTED: u32 = 0x887A_0004;

/// 面 `this` の鎖の番号と状態。
fn chain(objects: &Objects<Kind>, this: ComObject) -> Result<(Id, &Chain), Halt> {
    let id = objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    match &lookup::object_of(objects, id)?.kind {
        Kind::SwapChain(found) => Ok((id, found)),
        Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::Device(_) | Kind::Child(_) => Err(Halt::Refused(D3d11CoreCase::NotChain.into())),
    }
}

/// 面 `this` の鎖の装置のアダプタのうち、画面の出力のあるもの。
fn screen(objects: &Objects<Kind>, this: ComObject) -> Result<Option<Id>, Halt> {
    device_screen(objects, chain(objects, this)?.0)
}

/// 語を続けて `out` へ書いて S_OK。
fn told(machine: &mut Machine<'_>, out: Va, words: &[u32]) -> Result<Answer, Halt> {
    machine.guest.write_words(out, words)?;
    Ok(Answer::new(0))
}

/// IDXGISwapChain::GetDesc。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先
/// - 後: 今の大きさと形、作ったときの刷新の速さ・走査・伸ばし方・標本・使い道・数・窓・出し方・旗を書いて S_OK @test(sake_d3d11_core::object::presenting::tests::a_chain_tells_its_words) @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// # Errors
///
/// 鎖でないか書けなければ `Halt`。
pub fn chain_desc(mut machine: Machine<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let (_, chain) = chain(machine.objects, this)?;
    let [width, height, format, _, samples, quality, usage, buffers, _, effect, _, flags] = chain.desc;
    let [numerator, denominator, lines, scaling, windowed] = chain.full;
    let words = [width, height, numerator, denominator, format, lines, scaling, samples, quality, usage, buffers, chain.window.0, windowed, effect, flags];
    told(&mut machine, out, &words)
}

/// IDXGISwapChain1::GetDesc1。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先
/// - 後: 今の説明を書いて S_OK @test(sake_d3d11_core::object::presenting::tests::a_chain_tells_its_words) @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// # Errors
///
/// 鎖でないか書けなければ `Halt`。
pub fn chain_desc1(mut machine: Machine<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = chain(machine.objects, this)?.1.desc;
    told(&mut machine, out, &words)
}

/// IDXGISwapChain1::GetFullscreenDesc。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先
/// - 後: 作ったときの全画面の説明を書いて S_OK @test(sake_d3d11_core::object::presenting::tests::a_chain_tells_its_words) @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// # Errors
///
/// 鎖でないか書けなければ `Halt`。
pub fn chain_full_desc(mut machine: Machine<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = chain(machine.objects, this)?.1.full;
    told(&mut machine, out, &words)
}

/// IDXGISwapChain1::GetHwnd。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先
/// - 後: 出す先のウィンドウを書いて S_OK @test(sake_d3d11_core::object::presenting::tests::a_chain_tells_its_words) @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// # Errors
///
/// 鎖でないか書けなければ `Halt`。
pub fn chain_window(mut machine: Machine<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let window = chain(machine.objects, this)?.1.window.0;
    told(&mut machine, out, &[window])
}

/// IDXGISwapChain::GetLastPresentCount。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先
/// - 後: 出した数を書いて S_OK @test(sake_d3d11_core::object::presenting::tests::a_chain_tells_its_words) @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// # Errors
///
/// 鎖でないか書けなければ `Halt`。
pub fn get_last_present_count(mut machine: Machine<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let presents = chain(machine.objects, this)?.1.presents;
    told(&mut machine, out, &[presents])
}

/// DXGI_STATUS_OCCLUDED。出力の無いアダプタで全画面の鎖を作ったときの成功の答え。
pub(super) const OCCLUDED: u32 = 0x087A_0001;

/// 作る鎖の全画面の説明 `full` を、鎖のアダプタに出力があるか `output` で扱う。返すのは鎖に持たせる説明と、作れたときの答え。
///
/// # 契約
/// - 拒む: 出力のあるアダプタの全画面 (ウィンドウの切り替えを測り切っていない)
/// - 後: 窓の中の説明はそのままで 0。出力の無いアダプタの全画面は窓の中の鎖にして DXGI_STATUS_OCCLUDED (guest/dxginoscreen.golden) @test(sake_d3d11_core::object::presenting::tests::only_a_chain_without_an_output_falls_back)
///
/// # Errors
///
/// 上の拒む場合。
pub(super) fn windowing(mut full: [u32; 5], output: bool) -> Result<([u32; 5], u32), Halt> {
    if full[4] != 0 {
        full[4] = 1;
        return Ok((full, 0));
    }
    if output {
        return Err(Halt::Refused(D3d11CoreCase::ChainFullscreen.into()));
    }
    full[4] = 1;
    Ok((full, OCCLUDED))
}

/// オブジェクト `id` の装置のアダプタに出力があるか。
///
/// # 契約
/// - 後: 出力のあるアダプタならそのアダプタ @test(sake_d3d11_core::object::presenting::tests::only_a_screen_has_an_output) @test(sake::guests dxginoscreen::the_default_host_matches_windows)
///
/// # Errors
///
/// 装置とアダプタの持ち主が無ければ `Halt`。
pub(super) fn device_screen(objects: &Objects<Kind>, id: Id) -> Result<Option<Id>, Halt> {
    let device = objects.above(id, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("DXGI のオブジェクトの持ち主に装置が無い"))?;
    let owner = lookup::object_of(objects, device)?.parents().first().copied().ok_or_else(|| missing("装置の持ち主がアダプタでない"))?;
    Ok(shows(objects, owner)?.then_some(owner))
}

/// IDXGISwapChain::SetFullscreenState。
///
/// # 契約
/// - 拒む: 鎖でない、出力のあるアダプタの鎖を全画面にする、出力を渡した
/// - 後: 窓の中に戻すなら S_OK、出力の無いアダプタの鎖を全画面にするなら DXGI_ERROR_UNSUPPORTED。最後のエラーは変えない @test(sake_d3d11_core::object::presenting::tests::a_chain_stays_windowed) @test(sake::guests dxginoscreen::the_default_host_matches_windows)
///
/// # Errors
///
/// 鎖でないか、出力のあるアダプタの鎖を全画面にするなら `Halt`。
pub fn set_fullscreen_state(machine: Machine<'_>, (this, full, output): (ComObject, Bool32, ComObject)) -> Result<Answer, Halt> {
    let shown = screen(machine.objects, this)?;
    if output.0 != 0 || full.0 != 0 && shown.is_some() {
        return Err(Halt::Refused(D3d11CoreCase::ChainFullscreen.into()));
    }
    Ok(Answer::new(if full.0 != 0 { UNSUPPORTED } else { 0 }))
}

/// IDXGISwapChain::GetFullscreenState。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先
/// - 後: 窓の中 (0) と NULL の出力を書いて S_OK @test(sake_d3d11_core::object::presenting::tests::a_chain_stays_windowed) @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// # Errors
///
/// 鎖でないか書けなければ `Halt`。
pub fn get_fullscreen_state(mut machine: Machine<'_>, (this, full, output): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    chain(machine.objects, this)?;
    told(&mut machine, full, &[0])?;
    told(&mut machine, output, &[0])
}

/// IDXGISwapChain::GetFrameStatistics。
///
/// # 契約
/// - 拒む: 鎖でないか、出力のあるアダプタの装置の鎖
/// - 後: 出力の無いアダプタの装置の鎖は DXGI_ERROR_UNSUPPORTED で何も書かない @test(sake_d3d11_core::object::presenting::tests::only_a_screen_has_an_output) @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// # Errors
///
/// 鎖でないか、測っていなければ `Halt`。
pub fn get_frame_statistics(machine: Machine<'_>, (this, _): (ComObject, Va)) -> Result<Answer, Halt> {
    if screen(machine.objects, this)?.is_some() {
        return Err(Halt::Refused(D3d11CoreCase::FrameStatistics.into()));
    }
    Ok(Answer::new(UNSUPPORTED))
}

/// 出力の面の番地を書く続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Containing {
    out: u32,
}

/// IDXGISwapChain::GetContainingOutput。
///
/// # 契約
/// - 拒む: 鎖でないか、書けない出力先
/// - 後: 装置のアダプタに出力があれば、尋ねるごとに新しい、アダプタの参照を一つ持つ出力で S_OK。無ければ NULL を書いて DXGI_ERROR_UNSUPPORTED。最後のエラーは変えない @test(sake_d3d11_core::object::presenting::tests::only_a_screen_has_an_output) @test(sake::guests d3d11output::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub struct GetContainingOutput;

impl Operation for GetContainingOutput {
    type Args = (ComObject, Va);
    type State<'a> = Machine<'a>;
    type Ask = Making;
    type Next = Containing;

    fn start(mut machine: Machine<'_>, (this, out): Self::Args) -> Result<Step<Making, Containing>, Halt> {
        let Some(owner) = screen(machine.objects, this)? else {
            machine.guest.write(out, &0u32.to_le_bytes())?;
            return Ok(Step::Done(Answer::new(UNSUPPORTED)));
        };
        let which = Which::New { kind: Box::new(Kind::Output), parents: vec![owner], held: Vec::new() };
        Ok(Step::Ask(Making { which, face: Face::Main, then: None }, Containing { out: out.get() }))
    }

    fn resume(mut machine: Machine<'_>, next: Containing, address: u32) -> Result<Step<Making, Containing>, Halt> {
        machine.guest.write(Va::new(next.out), &address.to_le_bytes())?;
        Ok(Step::Done(Answer::new(0)))
    }
}
