//! 混ぜ方・深さの試し方・塗り方の状態の結び付けと取り出し。
//!
//! 実機 (guest/d3d11use.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, Flags, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use super::super::lookup;
use super::super::making::Making;
use super::getting::{Got, Handing, MAIN, Shown, bytes, pour, single, ten, went_on};
use super::setting::{Set, done};
use super::{Binding, Dropped, Dropping, attach, state_object};
use crate::address::stencil_reference;
use crate::faces::Face;
use crate::lives::Id;
use crate::pipeline::Slot;
use crate::states::Class;

/// 1.0 のビットの並び。
const ONE: u32 = 0x3F80_0000;

/// 口 `slot` の状態の物を `new` に替えて、外れた物の手放しを頼む。
fn replace(mut binding: Binding<'_>, context: Id, slot: Slot, new: Option<Id>) -> Set {
    let mut released = Vec::new();
    attach(&mut binding, context, slot, new, &mut released)?;
    done(released)
}

/// 混ぜ方の状態と係数と覆いを書く。
fn blend(binding: Binding<'_>, (this, out, factor, mask): (ComObject, Va, Va, Va), shown: Shown) -> Got {
    let context = lookup::context(binding.objects, this.0)?;
    let places = single(&binding, context, Slot::Blend, out, shown)?;
    let pipeline = lookup::pipeline(binding.objects, context)?;
    let mut after = Vec::new();
    if factor.get() != 0 {
        after.push((factor, bytes(pipeline.factor)));
    }
    if mask.get() != 0 {
        after.push((mask, pipeline.mask.to_le_bytes().to_vec()));
    }
    pour(binding, places, after)
}

/// 深さの試し方の状態とステンシルの基準を書く。
fn depth(binding: Binding<'_>, (this, out, reference): (ComObject, Va, Va), shown: Shown) -> Got {
    let context = lookup::context(binding.objects, this.0)?;
    let places = single(&binding, context, Slot::DepthState, out, shown)?;
    let known = lookup::pipeline(binding.objects, context)?.reference;
    let after = if reference.get() == 0 { Vec::new() } else { vec![(reference, known.to_le_bytes().to_vec())] };
    pour(binding, places, after)
}

/// 塗り方の状態を書く。
fn raster(binding: Binding<'_>, (this, out): (ComObject, Va), shown: Shown) -> Got {
    let context = lookup::context(binding.objects, this.0)?;
    let places = single(&binding, context, Slot::Raster, out, shown)?;
    pour(binding, places, Vec::new())
}

/// ID3D11DeviceContext::OMSetBlendState。
///
/// # 契約
/// - 拒む: 文脈と混ぜ方の状態でないか、読めない番地
/// - 後: 混ぜ方の状態 (NULL なら空)・混ぜる係数 (NULL なら全て 1)・標本の覆いが渡した値 @test(sake_d3d11_core::object::binding::tests::a_blend_state_keeps_its_factor_and_mask) @test(sake::guests d3d11use::the_default_host_matches_windows)
pub struct SetBlendState;

impl Operation for SetBlendState {
    type Args = (ComObject, ComObject, Va, Flags);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(mut binding: Binding<'_>, (this, blend, factor, mask): Self::Args) -> Set {
        let context = lookup::context(binding.objects, this.0)?;
        let new = state_object(&binding, blend.0, Class::Blend)?;
        let factor = if factor.get() == 0 { None } else { Some(binding.guest.words::<4>(factor)?) }.absent(Absent::Omitted, [ONE; 4]);
        let pipeline = lookup::pipeline_mut(binding.objects, binding.discarded, context)?;
        (pipeline.factor, pipeline.mask) = (factor, mask.0);
        replace(binding, context, Slot::Blend, new)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// ID3D11DeviceContext::OMSetDepthStencilState。
///
/// # 契約
/// - 拒む: 文脈と深さの状態でない
/// - 後: 深さの状態 (NULL なら空) と、下の 8 ビットのステンシルの基準 @test(sake::guests d3d11use::the_default_host_matches_windows)
pub struct SetDepthStencilState;

impl Operation for SetDepthStencilState {
    type Args = (ComObject, ComObject, Number);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(binding: Binding<'_>, (this, depth, reference): Self::Args) -> Set {
        let context = lookup::context(binding.objects, this.0)?;
        let new = state_object(&binding, depth.0, Class::Depth)?;
        lookup::pipeline_mut(binding.objects, binding.discarded, context)?.reference = stencil_reference(reference.0);
        replace(binding, context, Slot::DepthState, new)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// ID3D11DeviceContext::RSSetState。
///
/// # 契約
/// - 拒む: 文脈と塗り方の状態でない
/// - 後: 塗り方の状態 (NULL なら空) @test(sake::guests d3d11use::the_default_host_matches_windows)
pub struct SetRasterState;

impl Operation for SetRasterState {
    type Args = (ComObject, ComObject);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(binding: Binding<'_>, (this, raster): Self::Args) -> Set {
        let context = lookup::context(binding.objects, this.0)?;
        let new = state_object(&binding, raster.0, Class::Raster)?;
        replace(binding, context, Slot::Raster, new)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// 状態の取り出しを並べる。
macro_rules! getters {
    ($($(#[$doc:meta])* $name:ident: $args:ty = |$binding:ident, $given:ident| $start:expr;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Binding<'a>;
            type Ask = Making;
            type Next = Handing;

            fn start($binding: Binding<'_>, $given: Self::Args) -> Result<Step<Making, Handing>, Halt> {
                $start
            }

            fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
                went_on(binding, next, address)
            }
        }
    )*};
}

getters! {
    /// ID3D11DeviceContext::OMGetBlendState。
    ///
    /// # 契約
    /// - 拒む: 文脈でないか、書けない出力先
    /// - 後: 状態 (参照を一つ増やす) か NULL と、係数と覆い @test(sake::guests d3d11use::the_default_host_matches_windows)
    GetBlendState: (ComObject, Va, Va, Va) = |binding, args| blend(binding, args, MAIN);
    /// ID3D10Device::OMGetBlendState。
    ///
    /// # 契約
    /// - 拒む: 文脈にできない面か、書けない出力先
    /// - 後: 状態の D3D10 の面 (参照を一つ増やす) か NULL と、係数と覆い @test(sake::guests d3d10pipe::the_default_host_matches_windows)
    GetBlendState10: (ComObject, Va, Va, Va) = |binding, args| blend(binding, args, ten(Face::D3d10Blend));
    /// ID3D11DeviceContext::OMGetDepthStencilState。
    ///
    /// # 契約
    /// - 拒む: 文脈でないか、書けない出力先
    /// - 後: 状態 (参照を一つ増やす) か NULL と、基準 @test(sake::guests d3d11use::the_default_host_matches_windows)
    GetDepthStencilState: (ComObject, Va, Va) = |binding, args| depth(binding, args, MAIN);
    /// ID3D10Device::OMGetDepthStencilState。
    ///
    /// # 契約
    /// - 拒む: 文脈にできない面か、書けない出力先
    /// - 後: 状態の D3D10 の面 (参照を一つ増やす) か NULL と、基準 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
    GetDepthStencilState10: (ComObject, Va, Va) = |binding, args| depth(binding, args, ten(Face::D3d10Depth));
    /// ID3D11DeviceContext::RSGetState。
    ///
    /// # 契約
    /// - 拒む: 文脈でないか、書けない出力先
    /// - 後: 状態 (参照を一つ増やす) か NULL @test(sake::guests d3d11use::the_default_host_matches_windows)
    GetRasterState: (ComObject, Va) = |binding, args| raster(binding, args, MAIN);
    /// ID3D10Device::RSGetState。
    ///
    /// # 契約
    /// - 拒む: 文脈にできない面か、書けない出力先
    /// - 後: 状態の D3D10 の面 (参照を一つ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
    GetRasterState10: (ComObject, Va) = |binding, args| raster(binding, args, ten(Face::D3d10Raster));
}
