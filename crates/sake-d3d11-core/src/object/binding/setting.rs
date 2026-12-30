//! 段の口へ結び付ける方法。
//!
//! 実機 (guest/d3d11slots.golden): 口の見せる範囲は、範囲を渡さなければ 4096 個の全体。範囲は 16 の倍数で 4096 個までで、一つでも
//! 外れる組があれば呼び出しの全体を無視する。

use core::marker::PhantomData;

use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::Kind;
use super::super::child::Child;
use super::super::lookup;
use super::{Binding, Dropped, Dropping, Staged, attach, locked_out, pointers, resource_at, slots_of};
use crate::cases::D3d11CoreCase;
use crate::lives::Id;
use crate::pipeline::{RESOURCES, Slot, Unseen, fits};
use crate::resource::Shape;
use crate::states::Class;
use crate::view::Role;

/// 段ごとの定数のバッファの口の数 (D3D11_COMMONSHADER_CONSTANT_BUFFER_API_SLOT_COUNT)。
const BUFFERS: u32 = 14;
/// 段ごとの標本の取り方の口の数 (D3D11_COMMONSHADER_SAMPLER_SLOT_COUNT)。
const SAMPLERS: u32 = 16;
/// 定数のバッファにする旗 (D3D11_BIND_CONSTANT_BUFFER)。
const CONSTANT: u32 = 4;

type Set = Result<Step<Dropping, Dropped>, Halt>;

/// 外れた物があれば手放しを頼み、無ければ終わる。
fn done(released: Vec<Id>) -> Set {
    Ok(if released.is_empty() { Step::Done(Answer::new(0)) } else { Step::Ask(Dropping(released), Dropped) })
}

/// 面 `this` の定数のバッファ (NULL は空)。
fn constant_buffer(binding: &Binding<'_>, this: u32) -> Result<Option<Id>, Halt> {
    if this == 0 {
        return Ok(None);
    }
    let (id, resource) = resource_at(binding.objects, this)?;
    if resource.shape != Shape::Buffer {
        return Err(Halt::Refused(D3d11CoreCase::NotResource.into()));
    }
    if resource.bind & CONSTANT == 0 { Err(Halt::Refused(D3d11CoreCase::BufferBind.into())) } else { Ok(Some(id)) }
}

/// 面 `this` の標本の取り方 (NULL は空)。
fn sampler(binding: &Binding<'_>, this: u32) -> Result<Option<Id>, Halt> {
    if this == 0 {
        return Ok(None);
    }
    let id = binding.objects.id(this).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    match binding.objects.get(id).map(|object| &object.kind) {
        Some(Kind::Child(Child::State(state))) if state.class == Class::Sampler => Ok(Some(id)),
        _ => Err(Halt::Refused(D3d11CoreCase::NotState.into())),
    }
}

/// 面 `this` のシェーダの資源の見え方のうち、文脈 `context` の口に入れられるもの (NULL と入れられないものは空)。
fn shader_view(binding: &Binding<'_>, context: Id, this: u32) -> Result<Option<Id>, Halt> {
    if this == 0 {
        return Ok(None);
    }
    let id = binding.objects.id(this).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    let view_of = |id: Id| match binding.objects.get(id).map(|object| &object.kind) {
        Some(Kind::Child(Child::View(view))) => Some(view),
        _ => None,
    };
    let view = view_of(id).filter(|view| view.role == Role::Shader).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotView.into()))?;
    // 錠を持たない資源の見え方は結べない (guest/d3d11keyedbind.golden)。
    if locked_out(binding, view.resource) {
        return Ok(None);
    }
    let readable = lookup::pipeline(binding.objects, context)?.readable(view_of, view).map_err(|Unseen| lookup::missing("書く口の見え方が無い"))?;
    Ok(readable.then_some(id))
}

/// 段の定数のバッファを、見せる範囲 `ranges` (最初の定数の並びと数の並び) と共に結び付ける。
fn buffers<S: Staged>(mut binding: Binding<'_>, (this, start, count, list): (ComObject, u32, u32, Va), (firsts, counts): (Va, Va)) -> Set {
    let context = slots_of(&binding, this, BUFFERS, (start, count))?;
    let whole = firsts.get() == 0 && counts.get() == 0;
    if !whole && (firsts.get() == 0 || counts.get() == 0) {
        return Err(Halt::Refused(D3d11CoreCase::HalfRange.into()));
    }
    let list = pointers(&mut binding.guest, list, count)?;
    let given = if whole { 0 } else { count };
    let firsts = pointers(&mut binding.guest, firsts, given)?;
    let counts = pointers(&mut binding.guest, counts, given)?;
    let ranges: Vec<[u32; 2]> = firsts.into_iter().zip(counts).map(|(first, count)| [first, count]).collect();
    if !ranges.iter().all(|range| fits(*range)) {
        return done(Vec::new());
    }
    let mut ranges = ranges.into_iter();
    let mut released = Vec::new();
    for (slot, this) in (start..BUFFERS).zip(list) {
        let new = constant_buffer(&binding, this)?;
        let known = &mut lookup::pipeline_mut(binding.objects, binding.discarded, context)?.ranges;
        known.remove(&(S::STAGE, slot));
        if let Some(range) = ranges.next()
            && new.is_some()
        {
            known.insert((S::STAGE, slot), range);
        }
        attach(&mut binding, context, Slot::Constants(S::STAGE, slot), new, &mut released)?;
    }
    done(released)
}

/// ID3D11DeviceContext の *SetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地
/// - 後: 口がそのバッファの全体 (NULL なら空) @test(sake_d3d11_core::object::binding::tests::a_buffer_is_held_while_bound) @test(sake::guests d3d11slots::the_default_host_matches_windows)
pub struct SetConstantBuffers<S>(PhantomData<S>);

impl<S: Staged> Operation for SetConstantBuffers<S> {
    type Args = (ComObject, Index, DataLength, Va);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(binding: Binding<'_>, (this, start, count, list): Self::Args) -> Set {
        buffers::<S>(binding, (this, start.0, count.0, list), (Va::new(0), Va::new(0)))
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// ID3D11DeviceContext1 の *SetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地
/// - 後: 口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake_d3d11_core::object::binding::tests::a_range_that_cannot_be_shown_changes_nothing) @test(sake::guests d3d11slots::the_default_host_matches_windows)
pub struct SetConstantBuffers1<S>(PhantomData<S>);

impl<S: Staged> Operation for SetConstantBuffers1<S> {
    type Args = (ComObject, Index, DataLength, Va, Va, Va);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(binding: Binding<'_>, (this, start, count, list, firsts, counts): Self::Args) -> Set {
        buffers::<S>(binding, (this, start.0, count.0, list), (firsts, counts))
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// ID3D11DeviceContext の *SetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地
/// - 後: 口がその状態 (NULL なら空) @test(sake_d3d11_core::object::binding::tests::a_sampler_replaces_the_one_before) @test(sake::guests d3d11slots::the_default_host_matches_windows)
pub struct SetSamplers<S>(PhantomData<S>);

impl<S: Staged> Operation for SetSamplers<S> {
    type Args = (ComObject, Index, DataLength, Va);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(mut binding: Binding<'_>, (this, start, count, list): Self::Args) -> Set {
        let context = slots_of(&binding, this, SAMPLERS, (start.0, count.0))?;
        let mut released = Vec::new();
        for (slot, this) in (start.0..SAMPLERS).zip(pointers(&mut binding.guest, list, count.0)?) {
            let new = sampler(&binding, this)?;
            attach(&mut binding, context, Slot::Sampler(S::STAGE, slot), new, &mut released)?;
        }
        done(released)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// ID3D11DeviceContext の *SetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地
/// - 後: 口がその見え方。描く先か深さに結び付けた番を見る見え方と、錠を持たない資源の見え方の口は空 @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11keyedbind::the_default_host_matches_windows)
pub struct SetShaderResources<S>(PhantomData<S>);

impl<S: Staged> Operation for SetShaderResources<S> {
    type Args = (ComObject, Index, DataLength, Va);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(mut binding: Binding<'_>, (this, start, count, list): Self::Args) -> Set {
        let context = slots_of(&binding, this, RESOURCES, (start.0, count.0))?;
        let mut released = Vec::new();
        for (slot, this) in (start.0..RESOURCES).zip(pointers(&mut binding.guest, list, count.0)?) {
            let new = shader_view(&binding, context, this)?;
            attach(&mut binding, context, Slot::Resource(S::STAGE, slot), new, &mut released)?;
        }
        done(released)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}
