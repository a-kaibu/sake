//! シェーダと頂点の並びの結び付けと取り出し。
//!
//! 実機 (guest/d3d11use.golden・d3d10pipe.golden)。

use core::marker::PhantomData;

use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use super::super::Kind;
use super::super::child::Child;
use super::super::lookup;
use super::super::making::Making;
use super::getting::{Got, Handing, MAIN, Shown, pour, single, ten, went_on};
use super::setting::{Set, done};
use super::{Binding, Dropped, Dropping, Geometry, Pixel, Staged, Vertex, attach};
use crate::cases::D3d11CoreCase;
use crate::dxbc::Stage;
use crate::faces::Face;
use crate::lives::Id;
use crate::pipeline::Slot;

/// ID3D10Device のシェーダの段。
pub trait TenStage: Staged {
    /// シェーダの D3D10 の面。
    const SHADER: Face;
}

impl TenStage for Vertex {
    const SHADER: Face = Face::D3d10VertexShader;
}

impl TenStage for Geometry {
    const SHADER: Face = Face::D3d10GeometryShader;
}

impl TenStage for Pixel {
    const SHADER: Face = Face::D3d10PixelShader;
}

/// 面 `this` の、`fits` に合う物 (NULL は空)。
fn chosen<F: Fn(&Kind) -> bool>(binding: &Binding<'_>, this: u32, fits: F) -> Result<Option<Id>, Halt> {
    if this == 0 {
        return Ok(None);
    }
    let id = binding.objects.id(this).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    if binding.objects.get(id).is_some_and(|object| fits(&object.kind)) { Ok(Some(id)) } else { Err(Halt::Refused(D3d11CoreCase::NotShader.into())) }
}

/// 段 `stage` のシェーダを結び付ける。
fn shader(mut binding: Binding<'_>, stage: Stage, this: ComObject, shader: ComObject, classes: u32) -> Set {
    let context = lookup::context(binding.objects, this.0)?;
    if classes != 0 {
        return Err(Halt::Refused(D3d11CoreCase::ClassLinkage.into()));
    }
    let new = chosen(&binding, shader.0, |kind| matches!(kind, Kind::Child(Child::Shader(of)) if of.stage == stage))?;
    let mut released = Vec::new();
    attach(&mut binding, context, Slot::Shader(stage), new, &mut released)?;
    done(released)
}

/// 口 `slot` の物を `out` へ書き、NULL でない `count` へ 0 を書く。
fn handed(binding: Binding<'_>, this: ComObject, slot: Slot, (out, count): (Va, Va), shown: Shown) -> Got {
    let context = lookup::context(binding.objects, this.0)?;
    let places = single(&binding, context, slot, out, shown)?;
    let after = if count.get() == 0 { Vec::new() } else { vec![(count, 0u32.to_le_bytes().to_vec())] };
    pour(binding, places, after)
}

/// ID3D11DeviceContext の *SetShader。
///
/// # 契約
/// - 拒む: 文脈と段の合うシェーダでない、クラスのインスタンスがある
/// - 後: 段の口がそのシェーダ (NULL なら空) @test(sake_d3d11_core::object::binding::tests::a_shader_goes_only_to_its_own_stage) @test(sake::guests d3d11use::the_default_host_matches_windows)
pub struct SetShader<S>(PhantomData<S>);

impl<S: Staged> Operation for SetShader<S> {
    type Args = (ComObject, ComObject, Va, DataLength);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(binding: Binding<'_>, (this, of, _, classes): Self::Args) -> Set {
        shader(binding, S::STAGE, this, of, classes.0)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// ID3D10Device の *SetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面、段の合うシェーダでない
/// - 後: 段の口がそのシェーダ (NULL なら空) @test(sake::guests d3d10pipe::the_default_host_matches_windows)
pub struct SetShader10<S>(PhantomData<S>);

impl<S: TenStage> Operation for SetShader10<S> {
    type Args = (ComObject, ComObject);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(binding: Binding<'_>, (this, of): Self::Args) -> Set {
        shader(binding, S::STAGE, this, of, 0)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// ID3D11DeviceContext の *GetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先
/// - 後: 段のシェーダ (参照を一つ増やす) か NULL と、インスタンスの数 0 @test(sake::guests d3d11use::the_default_host_matches_windows)
pub struct GetShader<S>(PhantomData<S>);

impl<S: Staged> Operation for GetShader<S> {
    type Args = (ComObject, Va, Va, Va);
    type State<'a> = Binding<'a>;
    type Ask = Making;
    type Next = Handing;

    fn start(binding: Binding<'_>, (this, out, _, count): Self::Args) -> Got {
        handed(binding, this, Slot::Shader(S::STAGE), (out, count), MAIN)
    }

    fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
        went_on(binding, next, address)
    }
}

/// ID3D10Device の *GetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先
/// - 後: 段のシェーダの D3D10 の面 (参照を一つ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
pub struct GetShader10<S>(PhantomData<S>);

impl<S: TenStage> Operation for GetShader10<S> {
    type Args = (ComObject, Va);
    type State<'a> = Binding<'a>;
    type Ask = Making;
    type Next = Handing;

    fn start(binding: Binding<'_>, (this, out): Self::Args) -> Got {
        handed(binding, this, Slot::Shader(S::STAGE), (out, Va::new(0)), ten(S::SHADER))
    }

    fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
        went_on(binding, next, address)
    }
}

/// ID3D11DeviceContext::IASetInputLayout。
///
/// # 契約
/// - 拒む: 文脈と頂点の並びでない
/// - 後: 頂点の並び (NULL なら空) @test(sake::guests d3d11use::the_default_host_matches_windows)
pub struct SetInputLayout;

impl Operation for SetInputLayout {
    type Args = (ComObject, ComObject);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(mut binding: Binding<'_>, (this, layout): Self::Args) -> Set {
        let context = lookup::context(binding.objects, this.0)?;
        let new = chosen(&binding, layout.0, |kind| matches!(kind, Kind::Child(Child::Layout(_))))?;
        let mut released = Vec::new();
        attach(&mut binding, context, Slot::Layout, new, &mut released)?;
        done(released)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// ID3D11DeviceContext::IAGetInputLayout。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先
/// - 後: 頂点の並び (参照を一つ増やす) か NULL @test(sake::guests d3d11use::the_default_host_matches_windows)
pub struct GetInputLayout;

impl Operation for GetInputLayout {
    type Args = (ComObject, Va);
    type State<'a> = Binding<'a>;
    type Ask = Making;
    type Next = Handing;

    fn start(binding: Binding<'_>, (this, out): Self::Args) -> Result<Step<Making, Handing>, Halt> {
        handed(binding, this, Slot::Layout, (out, Va::new(0)), MAIN)
    }

    fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
        went_on(binding, next, address)
    }
}

/// ID3D10Device::IAGetInputLayout。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先
/// - 後: 頂点の並びの D3D10 の面 (参照を一つ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
pub struct GetInputLayout10;

impl Operation for GetInputLayout10 {
    type Args = (ComObject, Va);
    type State<'a> = Binding<'a>;
    type Ask = Making;
    type Next = Handing;

    fn start(binding: Binding<'_>, (this, out): Self::Args) -> Got {
        handed(binding, this, Slot::Layout, (out, Va::new(0)), ten(Face::D3d10Layout))
    }

    fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
        went_on(binding, next, address)
    }
}
