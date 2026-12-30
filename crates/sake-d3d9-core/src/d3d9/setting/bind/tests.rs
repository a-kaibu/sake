//! 装置に据える物を、装置・バッファ・テクスチャでない物を持つ小さな表で動かす。

use proptest::prelude::*;

use super::*;
use crate::d3d9::world::{AT, DEVICE, NOWHERE, World, answer, buffer};

const VERTICES: u32 = 2;
const INDICES: u32 = 3;
const OUT: u32 = AT;
const START: u32 = AT.wrapping_add(4);
const STEP: u32 = AT.wrapping_add(8);

fn world() -> World {
    World::with([(VERTICES, Kind::VertexBuffer(buffer(0))), (INDICES, Kind::IndexBuffer(buffer(0)))])
}

fn done(value: u32) -> Result<(u32, Cleanup<Va>), Halt> {
    Ok((value, Cleanup::default()))
}

#[test]
fn a_bound_object_reads_back_with_a_reference() {
    let mut world = world();
    let device = ComObject(DEVICE);
    assert_eq!(SetIndices::run(world.lent(), (device, ComObject(INDICES))), done(D3D_OK));
    assert_eq!(get_indices(world.lent(), (device, Va::new(OUT))), answer(D3D_OK));
    assert_eq!((world.word(OUT), world.refs(INDICES)), (INDICES, Some(2)));
    assert_eq!(SetIndices::run(world.lent(), (device, ComObject(VERTICES))), Err(refused(D3d9Case::NotIndexBuffer)));
    assert_eq!(SetTexture::run(world.lent(), (device, Index(0), ComObject(VERTICES))), Err(refused(D3d9Case::NotTexture)));
    assert_eq!(SetTexture::run(world.lent(), (device, Index(0), ComObject(0))), done(D3D_OK));
    assert_eq!(get_texture(world.lent(), (device, Index(0), Va::new(OUT))), answer(D3D_OK));
    assert_eq!(world.word(OUT), 0);
    assert_eq!(get_texture(world.lent(), (device, Index(100), Va::new(OUT))), Err(refused(D3d9Case::StateIndex)));
    assert_eq!(get_indices(world.lent(), (device, Va::new(NOWHERE))), Err(refused(D3d9Case::UnwritableOut)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_stream_reads_back_with_its_start_and_stride(stream in 0u32..16, offset in any::<u32>(), stride in any::<u32>()) {
        let mut world = world();
        let device = ComObject(DEVICE);
        let args = (device, Index(stream), ComObject(VERTICES), Offset(offset), DataLength(stride));
        prop_assert_eq!(SetStreamSource::run(world.lent(), args), done(D3D_OK));
        prop_assert_eq!(get_stream_source(world.lent(), (device, Index(stream), Va::new(OUT), Va::new(START), Va::new(STEP))), answer(D3D_OK));
        prop_assert_eq!([world.word(OUT), world.word(START), world.word(STEP)], [VERTICES, offset, stride]);
        prop_assert_eq!(world.refs(VERTICES), Some(2));
        let other = (device, Index(16), ComObject(VERTICES), Offset(offset), DataLength(stride));
        prop_assert_eq!(SetStreamSource::run(world.lent(), other), Err(refused(D3d9Case::StreamIndex)));
    }

    #[test]
    fn only_taken_frequencies_are_kept(stream in 0u32..16, setting in prop_oneof![0u32..4, Just(INDEXED_DATA | 2), Just(INSTANCE_DATA | 1), any::<u32>()]) {
        let mut world = world();
        let device = ComObject(DEVICE);
        let taken = takes_frequency(stream, setting);
        prop_assert_eq!(SetStreamSourceFreq::run(world.lent(), (device, Index(stream), Number(setting))), done(if taken { D3D_OK } else { INVALIDCALL }));
        prop_assert_eq!(get_stream_source_freq(world.lent(), (device, Index(stream), Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.word(OUT), if taken { setting } else { 1 });
    }
}
