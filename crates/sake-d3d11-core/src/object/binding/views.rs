//! 描く先と順番の無い見え方の取り出し。

use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation};

use super::super::lookup;
use super::super::making::Making;
use super::getting::{Got, Handing, MAIN, Out, Shown, bound, pour, single, ten, went_on};
use super::{Binding, slots_of};
use crate::address::Slots;
use crate::cases::D3d11CoreCase;
use crate::faces::Face;
use crate::lives::Id;
use crate::pipeline::{Slot, TARGETS, VIEWS};

/// 描く先を `targets` へ、深さを `depth` へ書く出力先と、その文脈。
fn targets_and_depth(binding: &Binding<'_>, (this, count, targets, depth): (ComObject, u32, Va, Va), (colour, deep): (Shown, Shown)) -> Result<(Id, Vec<Out>), Halt> {
    let context = lookup::context(binding.objects, this.0)?;
    if count > TARGETS {
        return Err(Halt::Refused(D3d11CoreCase::TargetCount.into()));
    }
    // 出力先は後ろから書くので、深さを先に並べる。
    let mut places = single(binding, context, Slot::Depth, depth, deep)?;
    if targets.get() != 0 {
        places.extend(bound(binding, context, (targets, count), colour, Slot::Target)?);
    }
    Ok((context, places))
}

/// ID3D11DeviceContext::OMGetRenderTargets。
///
/// # 契約
/// - 拒む: 文脈でない、8 より多い、書けない出力先
/// - 後: NULL でない出力先に、描く先と深さ (参照を一つずつ増やす) か NULL @test(sake_d3d11_core::object::binding::tests::targets_are_handed_out_before_depth) @test(sake::guests d3d11views::the_default_host_matches_windows)
pub struct GetRenderTargets;

impl Operation for GetRenderTargets {
    type Args = (ComObject, DataLength, Va, Va);
    type State<'a> = Binding<'a>;
    type Ask = Making;
    type Next = Handing;

    fn start(binding: Binding<'_>, (this, count, targets, depth): Self::Args) -> Got {
        let (_, places) = targets_and_depth(&binding, (this, count.0, targets, depth), (MAIN, MAIN))?;
        pour(binding, places, Vec::new())
    }

    fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
        went_on(binding, next, address)
    }
}

/// ID3D10Device::OMGetRenderTargets。
///
/// # 契約
/// - 拒む: 文脈にできない面、8 より多い、書けない出力先
/// - 後: 描く先と深さの D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
pub struct GetRenderTargets10;

impl Operation for GetRenderTargets10 {
    type Args = (ComObject, DataLength, Va, Va);
    type State<'a> = Binding<'a>;
    type Ask = Making;
    type Next = Handing;

    fn start(binding: Binding<'_>, (this, count, targets, depth): Self::Args) -> Got {
        let faces = (ten(Face::D3d10TargetView), ten(Face::D3d10DepthView));
        let (_, places) = targets_and_depth(&binding, (this, count.0, targets, depth), faces)?;
        pour(binding, places, Vec::new())
    }

    fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
        went_on(binding, next, address)
    }
}

/// ID3D11DeviceContext::OMGetRenderTargetsAndUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先
/// - 後: NULL でない出力先に、描く先と深さと順番の無い見え方 (参照を一つずつ増やす) か NULL @test(sake::guests d3d11views::the_default_host_matches_windows)
pub struct GetRenderTargetsAndViews;

impl Operation for GetRenderTargetsAndViews {
    type Args = (ComObject, DataLength, Va, Va, Index, DataLength, Va);
    type State<'a> = Binding<'a>;
    type Ask = Making;
    type Next = Handing;

    fn start(binding: Binding<'_>, (this, count, targets, depth, start, many, views): Self::Args) -> Got {
        if !(Slots { start: start.0, count: many.0 }).fits(VIEWS) {
            return Err(Halt::Refused(D3d11CoreCase::OutsideSlots.into()));
        }
        let (context, places) = targets_and_depth(&binding, (this, count.0, targets, depth), (MAIN, MAIN))?;
        let mut all = if views.get() == 0 { Vec::new() } else { bound(&binding, context, (views, many.0), MAIN, |at| Slot::OutputView(Slots { start: start.0, count: 0 }.nth(at)))? };
        all.extend(places);
        pour(binding, all, Vec::new())
    }

    fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
        went_on(binding, next, address)
    }
}

/// ID3D11DeviceContext::CSGetUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先
/// - 後: 計算の口の見え方 (参照を一つずつ増やす) か NULL @test(sake::guests d3d11use::the_default_host_matches_windows)
pub struct GetUnorderedViews;

impl Operation for GetUnorderedViews {
    type Args = (ComObject, Index, DataLength, Va);
    type State<'a> = Binding<'a>;
    type Ask = Making;
    type Next = Handing;

    fn start(binding: Binding<'_>, (this, start, count, out): Self::Args) -> Got {
        let context = slots_of(&binding, this, VIEWS, (start.0, count.0))?;
        let places = bound(&binding, context, (out, count.0), MAIN, |at| Slot::ComputeView(Slots { start: start.0, count: 0 }.nth(at)))?;
        pour(binding, places, Vec::new())
    }

    fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
        went_on(binding, next, address)
    }
}
