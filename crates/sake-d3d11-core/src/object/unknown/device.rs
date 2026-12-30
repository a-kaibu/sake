//! 装置の子の持ち主の装置と、装置の直ちの文脈の取り出し。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::Kind;
use super::super::lookup::{self, missing};
use super::super::making::{Making, Which};
use super::{Unknown, face_of};
use crate::cases::D3d11CoreCase;
use crate::faces::Face;
use crate::lives::Id;

/// 面を書く先。
#[derive(Clone, Debug, Save)]
pub struct Handed {
    /// 出力先。
    pub(super) out: Va,
}

type Given = Result<Step<Making, Handed>, Halt>;

/// 面 `this` の持ち主の装置。
fn owner(unknown: &Unknown<'_>, this: ComObject) -> Result<Id, Halt> {
    let id = face_of(unknown.objects, this.0)?;
    unknown.objects.above(id, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("DXGI のオブジェクトの持ち主に装置が無い"))
}

/// 面を頼む。
const fn ask(id: Id, face: Face, out: Va) -> Step<Making, Handed> {
    Step::Ask(Making { which: Which::Known(id), face, then: None }, Handed { out })
}

/// 番地を書いて終わる。
pub(super) fn written(mut unknown: Unknown<'_>, next: Handed, address: u32) -> Given {
    unknown.guest.write(next.out, &address.to_le_bytes())?;
    Ok(Step::Done(Answer::new(0)))
}

/// ID3D11DeviceChild::GetDevice — 装置の子はどれも同じ。
///
/// # 契約
/// - 拒む: 面でないか、書けない出力先
/// - 後: 装置の主な面を書き、参照を一つ増やす @test(sake_d3d11_core::object::unknown::tests::a_child_hands_out_its_device) @test(sake::guests d3d11device::the_default_host_matches_windows)
pub struct GetDevice;

impl Operation for GetDevice {
    type Args = (ComObject, Va);
    type State<'a> = Unknown<'a>;
    type Ask = Making;
    type Next = Handed;

    fn start(unknown: Unknown<'_>, (this, out): Self::Args) -> Given {
        Ok(ask(owner(&unknown, this)?, Face::Main, out))
    }

    fn resume(unknown: Unknown<'_>, next: Handed, address: u32) -> Given {
        written(unknown, next, address)
    }
}

/// ID3D10DeviceChild::GetDevice。
///
/// # 契約
/// - 拒む: 面でないか、書けない出力先
/// - 後: ID3D10Device の面を持つ装置 (D3D10 の装置と、その形の状態を作った D3D11 の装置) の資源なら面を返して参照を一つ増やし、ほかは NULL @test(sake::guests d3d10res::the_default_host_matches_windows) @test(sake::guests d3d11ctxten::the_default_host_matches_windows)
pub struct GetDevice10;

impl Operation for GetDevice10 {
    type Args = (ComObject, Va);
    type State<'a> = Unknown<'a>;
    type Ask = Making;
    type Next = Handed;

    fn start(mut unknown: Unknown<'_>, (this, out): Self::Args) -> Given {
        let device = owner(&unknown, this)?;
        if lookup::object_of(unknown.objects, device)?.held().len() > 1 {
            return Ok(ask(device, Face::Device10, out));
        }
        unknown.guest.write(out, &0u32.to_le_bytes())?;
        Ok(Step::Done(Answer::new(0)))
    }

    fn resume(unknown: Unknown<'_>, next: Handed, address: u32) -> Given {
        written(unknown, next, address)
    }
}

/// ID3D11Device::GetImmediateContext。
///
/// # 契約
/// - 拒む: 装置でない、何も描かない描画器の装置、書けない出力先
/// - 後: 直ちの文脈 (D3D10 の形の状態を作った装置では D3D11 の方) を書き、参照を一つ増やす @test(sake::guests d3d11device::the_default_host_matches_windows)
pub struct GetImmediateContext;

impl Operation for GetImmediateContext {
    type Args = (ComObject, Va);
    type State<'a> = Unknown<'a>;
    type Ask = Making;
    type Next = Handed;

    fn start(unknown: Unknown<'_>, (this, out): Self::Args) -> Given {
        let (device, state) = lookup::device(unknown.objects, this.0)?;
        if state.draws_nothing() {
            // 何も描かないドライバの装置の文脈が描かないことは、まだ描く側に無い。文脈を渡さない。
            return Err(Halt::Refused(D3d11CoreCase::DriverType.into()));
        }
        let held = lookup::object_of(unknown.objects, device)?.held();
        let context = match held.get(1) {
            Some(second) if state.is_ten() => *second,
            Some(_) | None => *held.first().ok_or_else(|| missing("装置の直ちの文脈が無い"))?,
        };
        Ok(ask(context, Face::Main, out))
    }

    fn resume(unknown: Unknown<'_>, next: Handed, address: u32) -> Given {
        written(unknown, next, address)
    }
}
