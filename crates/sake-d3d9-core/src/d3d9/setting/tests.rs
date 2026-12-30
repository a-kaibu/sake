//! 装置の状態の方法を、装置とバッファを持つ小さな表で動かす。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Flags, Index, Number};

use super::constants::{Bank, PixelBools, PixelFloats, PixelInts, SetConstants, VertexBools, VertexFloats, VertexInts, get_constants};
use super::numbered::{SetRenderState, SetSamplerState, SetTextureStageState, get_render_state, get_sampler_state, get_texture_stage_state};
use super::vertex::{GetVertexDeclaration, NewImplied, SetFvf, SetVertexDeclaration, get_fvf};
use super::*;
use crate::common::reclaim::Reclaiming;
use crate::common::table::Object;
use crate::d3d9::calling::refused;
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::world::{AT, DEVICE, NOWHERE, World, answer};
use sake_winapi::step::{Operation, Step};

const BUFFER: u32 = 2;
const MADE: u32 = 3;
const OUT: u32 = AT.wrapping_add(0x800);
/// D3DFVF_XYZ。
const XYZ: u32 = 2;

fn pins(world: &World, at: u32) -> Option<u32> {
    world.objects.get(&at).map(|object| object.pins)
}

fn done(value: u32) -> (u32, Cleanup<Va>) {
    (value, Cleanup::default())
}

#[test]
fn a_bound_object_is_held_until_replaced() {
    let mut world = World::indexed(BUFFER);
    assert_eq!(set_value(&mut world.objects, DEVICE, Key::Indices, BUFFER.into()), Ok(Cleanup::default()));
    assert_eq!(pins(&world, BUFFER), Some(1));
    assert_eq!(set_value(&mut world.objects, DEVICE, Key::Indices, 0.into()), Ok(Cleanup::default()));
    assert_eq!(pins(&world, BUFFER), Some(0));
    assert_eq!(set_value(&mut world.objects, DEVICE, Key::Indices, BUFFER.into()), Ok(Cleanup::default()));
    assert_eq!(clear_value(&mut world.objects, DEVICE, Key::Indices), Ok(Cleanup::default()));
    assert_eq!((pins(&world, BUFFER), clear_value(&mut world.objects, DEVICE, Key::Indices)), (Some(0), Ok(Cleanup::default())));
    assert_eq!(set_value(&mut world.objects, BUFFER, Key::Patch, 0.into()), Err(refused(D3d9Case::NotDevice)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn scenes_come_in_pairs(turns in prop::collection::vec(any::<bool>(), 0..16)) {
        let mut world = World::indexed(BUFFER);
        let mut inside = false;
        for begin in turns {
            let turned = if begin { begin_scene(world.lent(), (ComObject(DEVICE),)) } else { end_scene(world.lent(), (ComObject(DEVICE),)) };
            prop_assert_eq!(turned, answer(if inside == begin { INVALIDCALL } else { D3D_OK }));
            inside = begin;
        }
    }

    #[test]
    fn a_numbered_state_reads_back(value in any::<u32>()) {
        let mut world = World::indexed(BUFFER);
        let device = ComObject(DEVICE);
        prop_assert_eq!(SetRenderState::run(world.lent(), (device, Number(22), Number(value))), Ok(done(D3D_OK)));
        prop_assert_eq!(get_render_state(world.lent(), (device, Number(22), Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.word(OUT), value);
        prop_assert_eq!(SetTextureStageState::run(world.lent(), (device, Index(0), Number(1), Number(value))), Ok(done(D3D_OK)));
        prop_assert_eq!(get_texture_stage_state(world.lent(), (device, Index(0), Number(1), Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.word(OUT), value);
        prop_assert_eq!(SetSamplerState::run(world.lent(), (device, Index(0), Number(1), Number(value))), Ok(done(D3D_OK)));
        prop_assert_eq!(get_sampler_state(world.lent(), (device, Index(0), Number(1), Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.word(OUT), value);
        prop_assert_eq!(get_render_state(world.lent(), (device, Number(22), Va::new(NOWHERE))), Err(refused(D3d9Case::UnwritableOut)));
        prop_assert_eq!(SetRenderState::run(world.lent(), (device, Number(100_000), Number(value))), Err(refused(D3d9Case::StateIndex)));
    }

    #[test]
    fn constants_come_back(first in 0u32..300, words in prop::collection::vec(any::<u32>(), 4..16)) {
        round_trip::<VertexFloats>(first, &words)?;
        round_trip::<VertexInts>(first % 20, &words)?;
        round_trip::<VertexBools>(first % 20, &words)?;
        round_trip::<PixelFloats>(first, &words)?;
        round_trip::<PixelInts>(first % 20, &words)?;
        round_trip::<PixelBools>(first % 20, &words)?;
    }

    #[test]
    fn a_declaration_and_a_form_replace_each_other(fvf in prop_oneof![Just(0u32), Just(XYZ)]) {
        let mut world = World::indexed(BUFFER);
        let device = ComObject(DEVICE);
        let form = |world: &mut World| get_fvf(world.lent(), (device, Va::new(OUT))).map(|found| (found, world.word(OUT)));
        prop_assert_eq!(SetFvf::run(world.lent(), (device, Flags(XYZ))), Ok(done(D3D_OK)));
        prop_assert_eq!(form(&mut world), Ok((Answer::new(D3D_OK), XYZ)));
        prop_assert_eq!(SetVertexDeclaration::run(world.lent(), (device, ComObject(0))), Ok(done(D3D_OK)));
        prop_assert_eq!(form(&mut world), Ok((Answer::new(D3D_OK), 0)));
        prop_assert_eq!(SetFvf::run(world.lent(), (device, Flags(fvf))), Ok(done(D3D_OK)));
        prop_assert_eq!(form(&mut world), Ok((Answer::new(D3D_OK), fvf)));
        prop_assert_eq!(SetVertexDeclaration::run(world.lent(), (device, ComObject(BUFFER))), Err(refused(D3d9Case::NotDeclaration)));
    }
}

/// 並び `B` に書いた語は、同じ番号から読める。並びの外は何もしない。
fn round_trip<B: Bank>(first: u32, words: &[u32]) -> Result<(), TestCaseError> {
    let mut world = World::indexed(BUFFER);
    let width = B::REGISTERS.width;
    let count = u32::try_from(words.len()).unwrap_or_default().checked_div(width).unwrap_or_default();
    let length = sake_num::host_len(count.saturating_mul(width));
    let args = |at| (ComObject(DEVICE), Index(first), Va::new(at), DataLength(count));
    world.put(AT, words);
    let inside = first.checked_add(count).is_some_and(|end| end <= B::REGISTERS.count);
    let answered = if inside { D3D_OK } else { INVALIDCALL };
    prop_assert_eq!(SetConstants::<B>::run(world.lent(), args(AT)), Ok(done(answered)));
    prop_assert_eq!(get_constants::<B>(world.lent(), args(OUT)), answer(answered));
    let found: Vec<u32> = (0u32..).step_by(4).take(length).map(|offset| world.word(OUT.wrapping_add(offset))).collect();
    prop_assert_eq!(found, if inside { words.iter().copied().take(length).collect() } else { vec![0; length] });
    Ok(())
}

#[test]
fn a_form_has_one_declaration() {
    let mut world = World::indexed(BUFFER);
    let device = ComObject(DEVICE);
    let ask = |world: &mut World| GetVertexDeclaration::start(world.lent(), (device, Va::new(OUT)));
    assert!(matches!(ask(&mut world), Ok(Step::Done(found)) if found == Answer::new(D3D_OK)));
    assert_eq!(world.word(OUT), 0);
    assert_eq!(SetFvf::run(world.lent(), (device, Flags(XYZ))), Ok(done(D3D_OK)));
    let Ok(Step::Ask(NewImplied(kind), showing)) = ask(&mut world) else { panic!("作る頼み") };
    world.objects.insert(MADE, Object::new(0, kind.owner(), kind));
    assert!(matches!(GetVertexDeclaration::resume(world.lent(), showing, MADE), Ok(Step::Done(found)) if found == Answer::new(D3D_OK)));
    assert_eq!((world.word(OUT), world.refs(MADE), pins(&world, MADE)), (MADE, Some(1), Some(1)));
    assert!(matches!(ask(&mut world), Ok(Step::Done(_))));
    assert_eq!(world.refs(MADE), Some(2));
}
