//! 頂点とインデックスのバッファ。

use proptest::prelude::*;

use super::*;
use crate::d3d9::world::{AT, DEVICE, World, answer, buffer};

const VERTICES: u32 = 2;
const INDICES: u32 = 3;
const OUT: u32 = AT;

fn world() -> World {
    World::with([(VERTICES, Kind::VertexBuffer(buffer(POOL_DEFAULT))), (INDICES, Kind::IndexBuffer(buffer(POOL_DEFAULT)))])
}

fn wanted(outcome: Result<Outcome, Halt>) -> Option<(bool, Buffered)> {
    match outcome {
        Ok(Outcome::Make(NewChild { kind: Wanted::Vertices(shape), .. }, _)) => Some((false, shape)),
        Ok(Outcome::Make(NewChild { kind: Wanted::Indices(shape), .. }, _)) => Some((true, shape)),
        Ok(Outcome::Make(..) | Outcome::Answer(_)) | Err(_) => None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_vertex_buffer_needs_a_vertex(length in 0u32..64) {
        let mut world = world();
        let args = (ComObject(DEVICE), DataLength(length), Flags(0), Flags(2), D3dPool(POOL_DEFAULT), Va::new(OUT), Va::new(0));
        let outcome = VertexBuffer::run(world.lent(), args);
        if length == 0 {
            prop_assert!(matches!(outcome, Ok(Outcome::Answer(INVALIDCALL))));
        } else if length < 12 {
            prop_assert_eq!(outcome.map(|_| ()), Err(refused(D3d9Case::VertexSize)));
        } else {
            prop_assert_eq!(wanted(outcome), Some((false, Buffered { length, usage: 0, form: 2, pool: POOL_DEFAULT })));
        }
    }

    #[test]
    fn an_index_buffer_needs_an_index_format(length in 0u32..64, format in 100u32..103) {
        let mut world = world();
        let args = (ComObject(DEVICE), DataLength(length), Flags(0), D3dFormat(format), D3dPool(POOL_DEFAULT), Va::new(OUT), Va::new(0));
        let outcome = IndexBuffer::run(world.lent(), args);
        if length == 0 || width(format).is_none() {
            prop_assert!(matches!(outcome, Ok(Outcome::Answer(INVALIDCALL))));
        } else {
            prop_assert_eq!(wanted(outcome), Some((true, Buffered { length, usage: 0, form: format, pool: POOL_DEFAULT })));
        }
    }

    #[test]
    fn a_buffer_says_what_it_is(at in VERTICES..=INDICES) {
        let mut world = world();
        let this = ComObject(at);
        let expected = if at == INDICES { TYPE_INDEXBUFFER } else { TYPE_VERTEXBUFFER };
        prop_assert_eq!(buffer_type(world.lent(), (this,)), answer(expected));
        let desc = if at == INDICES { index_buffer_desc(world.lent(), (this, Va::new(OUT))) } else { buffer_desc(world.lent(), (this, Va::new(OUT))) };
        prop_assert_eq!(desc, answer(D3D_OK));
        prop_assert_eq!(world.word(OUT.wrapping_add(4)), expected);
        prop_assert_eq!(buffer_type(world.lent(), (ComObject(DEVICE),)), Err(refused(D3d9Case::NotBuffer)));
    }

    #[test]
    fn a_buffer_lock_hands_out_the_offset(offset in 0u32..16) {
        let mut world = world();
        let this = ComObject(VERTICES);
        prop_assert_eq!(lock_buffer(world.lent(), (this, Offset(offset), DataLength(0), Va::new(OUT), Flags(0))), answer(D3D_OK));
        prop_assert_eq!(world.word(OUT), 0x9000u32.wrapping_add(offset));
        prop_assert_eq!(unlock_buffer(world.lent(), (this,)), answer(D3D_OK));
        prop_assert_eq!(lock_buffer(world.lent(), (this, Offset(offset), DataLength(0), Va::new(OUT), Flags(1))), Err(refused(D3d9Case::LockFlags)));
    }
}
