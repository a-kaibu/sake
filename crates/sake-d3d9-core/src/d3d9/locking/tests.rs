//! 面とテクスチャの段の Lock と、書き換えた所。

use proptest::prelude::*;

use super::*;
use crate::d3d9::image::{POOL_DEFAULT, POOL_MANAGED, POOL_SYSTEMMEM};
use crate::d3d9::texture::Form;
use crate::d3d9::world::{AT, DEVICE, MEMORY, NOWHERE, World, answer, locked_texture, plain};

const SURFACE: u32 = 2;
const OUT: u32 = AT;
const RECT: u32 = AT.wrapping_add(0x100);

fn surface() -> World {
    World::with([(SURFACE, plain(POOL_SYSTEMMEM, MEMORY))])
}

/// 左上が (`left`, `top`) の 1×1 の矩形を `RECT` に置く。
fn pixel(world: &mut World, left: u32, top: u32) {
    world.put(RECT, &[left, top, left.wrapping_add(1), top.wrapping_add(1)]);
}

/// テクスチャ `at` の初めの面の、書き換えた所を取り出す。
fn dirty(world: &mut World, at: u32) -> Vec<(usize, Rect<u32>)> {
    texture_mut(&mut world.objects, at).map(crate::d3d9::texture::Texture::take_dirty).expect("テクスチャ")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_lock_hands_out_the_corner(left in 0u32..4, top in 0u32..4) {
        let mut world = surface();
        let this = ComObject(SURFACE);
        pixel(&mut world, left, top);
        prop_assert_eq!(lock_surface(world.lent(), (this, Va::new(OUT), Va::new(RECT), Flags(0))), answer(D3D_OK));
        let corner = MEMORY.wrapping_add(top.wrapping_mul(16)).wrapping_add(left.wrapping_mul(4));
        prop_assert_eq!(world.words::<2>(OUT), [16, corner]);
        prop_assert_eq!(lock_surface(world.lent(), (this, Va::new(OUT), Va::new(0), Flags(0))), answer(INVALIDCALL));
        prop_assert_eq!(unlock_surface(world.lent(), (this,)), answer(D3D_OK));
        let refused_out = lock_surface(world.lent(), (this, Va::new(NOWHERE), Va::new(0), Flags(0)));
        prop_assert!(matches!(refused_out, Err(Halt::Fault(_))));
        prop_assert_eq!(lock_surface(world.lent(), (this, Va::new(OUT), Va::new(0), Flags(0))), answer(D3D_OK));
    }

    #[test]
    fn only_measured_lock_flags_are_taken(flags in any::<u32>()) {
        let mut world = surface();
        let measured = flags & !(LOCK_READONLY | LOCK_NOSYSLOCK | LOCK_NO_DIRTY_UPDATE) == 0 || flags == LOCK_DISCARD;
        let locked = lock_surface(world.lent(), (ComObject(SURFACE), Va::new(OUT), Va::new(0), Flags(flags)));
        prop_assert_eq!(locked, if measured { answer(D3D_OK) } else { Err(refused(D3d9Case::LockFlags)) });
    }

    #[test]
    fn a_write_lock_soils_the_largest_level(left in 0u32..4, readonly in any::<bool>()) {
        let mut world = locked_texture(SURFACE, Form::Flat, POOL_MANAGED, 0);
        dirty(&mut world, SURFACE);
        pixel(&mut world, left, 0);
        let flags = if readonly { LOCK_READONLY } else { 0 };
        let level = ComObject(SURFACE.wrapping_add(1));
        prop_assert_eq!(lock_surface(world.lent(), (level, Va::new(OUT), Va::new(RECT), Flags(flags))), answer(D3D_OK));
        let soiled = Rect { left, top: 0, right: left.wrapping_add(1), bottom: 1 };
        let expected = if readonly { Vec::new() } else { vec![(0, soiled)] };
        prop_assert_eq!(dirty(&mut world, SURFACE), expected);
    }

    #[test]
    fn a_surface_says_what_it_is(pool in 0u32..4) {
        let mut world = World::with([(SURFACE, plain(pool, MEMORY))]);
        let this = ComObject(SURFACE);
        prop_assert_eq!(surface_type(world.lent(), (this,)), answer(TYPE_SURFACE));
        prop_assert_eq!(get_surface_desc(world.lent(), (this, Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.words::<8>(OUT)[1], 1);
        prop_assert_eq!(surface_type(world.lent(), (ComObject(DEVICE),)), Err(refused(D3d9Case::NotSurface)));
    }

    #[test]
    fn a_missing_level_is_refused(level in 1u32..100, face in 6u32..100) {
        let mut world = locked_texture(SURFACE, Form::Cube, POOL_MANAGED, 0);
        let this = ComObject(SURFACE);
        let (out, whole) = (Va::new(OUT), Va::new(0));
        prop_assert_eq!(lock_texture(world.lent(), (this, Index(level), out, whole, Flags(0))), answer(INVALIDCALL));
        prop_assert_eq!(unlock_texture(world.lent(), (this, Index(level))), answer(INVALIDCALL));
        prop_assert_eq!(lock_cube(world.lent(), (this, ValueType(face), Index(0), out, whole, Flags(0))), answer(INVALIDCALL));
        prop_assert_eq!(unlock_cube(world.lent(), (this, ValueType(face), Index(0))), answer(INVALIDCALL));
        prop_assert_eq!(lock_cube(world.lent(), (this, ValueType(5), Index(0), out, whole, Flags(0))), answer(D3D_OK));
        prop_assert_eq!(unlock_cube(world.lent(), (this, ValueType(5), Index(0))), answer(D3D_OK));
        prop_assert_eq!(lock_texture(world.lent(), (this, Index(0), out, whole, Flags(0))), answer(D3D_OK));
        prop_assert_eq!(unlock_texture(world.lent(), (this, Index(0))), answer(D3D_OK));
    }

    #[test]
    fn a_dirty_rect_stays_inside_the_level(left in 0u32..6, face in 0u32..6) {
        let mut world = locked_texture(SURFACE, Form::Cube, POOL_DEFAULT, 0);
        let this = ComObject(SURFACE);
        dirty(&mut world, SURFACE);
        pixel(&mut world, left, 0);
        let answered = if left < 4 { D3D_OK } else { INVALIDCALL };
        prop_assert_eq!(add_dirty_cube_rect(world.lent(), (this, ValueType(face), Va::new(RECT))), answer(answered));
        prop_assert_eq!(dirty(&mut world, SURFACE).len(), usize::from(left < 4));
        prop_assert_eq!(add_dirty_rect(world.lent(), (this, Va::new(0))), answer(D3D_OK));
        prop_assert_eq!(dirty(&mut world, SURFACE), vec![(0, Rect { left: 0, top: 0, right: 4, bottom: 4 })]);
    }
}
