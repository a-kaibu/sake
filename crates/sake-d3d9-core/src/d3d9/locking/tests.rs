//! 面とテクスチャの段の Lock と、書き換えた所。

use proptest::prelude::*;
use sake_num::host_len;

use super::*;
use crate::d3d9::image::window::Opening;
use crate::d3d9::image::{Image, POOL_DEFAULT, POOL_MANAGED, POOL_SYSTEMMEM, USAGE_RENDERTARGET};
use crate::d3d9::object::{Kind, Surface};
use crate::d3d9::surface::Shape;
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

/// 幅 `width`、高さ 4 の、窓を `MEMORY` に持つ描く先の面。
fn windowed(width: u32) -> World {
    let shape = Shape { format: 22, usage: USAGE_RENDERTARGET, pool: POOL_DEFAULT, width, height: 4, depth: 1 };
    let mut image = Image::hosted(shape).expect("面");
    image.opening = Opening::Window(Va::new(MEMORY));
    World::with([(SURFACE, Kind::Surface(Surface::Own { device: DEVICE, image }))])
}

proptest! {
    /// 窓に書いた画素は Unlock で面に移り、Lock の間の装置の塗りはその上に重なる。行は 8 の倍数のバイトごと。
    #[test]
    fn a_windowed_target_takes_writes_at_unlock(width in 1u32..6, writes in prop::collection::vec((0u32..5, 0u32..4, any::<u32>()), 0..8), left in 0u32..5, color in any::<u32>()) {
        let mut world = windowed(width);
        let this = ComObject(SURFACE);
        let pitch = width.div_ceil(2).saturating_mul(8);
        let lock = |world: &mut World, flags| lock_surface(world.lent(), (this, Va::new(OUT), Va::new(0), Flags(flags)));
        prop_assert_eq!(unlock_surface(world.lent(), (this,)), answer(INVALIDCALL));
        prop_assert_eq!(lock(&mut world, 0x1000), answer(INVALIDCALL));
        pixel(&mut world, width, 0);
        prop_assert_eq!(lock_surface(world.lent(), (this, Va::new(OUT), Va::new(RECT), Flags(0))), answer(INVALIDCALL));
        prop_assert_eq!(lock(&mut world, 0), answer(D3D_OK));
        prop_assert_eq!(world.words::<2>(OUT), [pitch, MEMORY]);
        let mut model = vec![0u32; host_len(width.saturating_mul(4))];
        for (x, y, value) in writes {
            if x < width {
                world.put(MEMORY.wrapping_add(y.wrapping_mul(pitch)).wrapping_add(x.wrapping_mul(4)), &[value]);
                model[host_len(y.wrapping_mul(width).wrapping_add(x))] = value;
            }
        }
        // 装置の塗りは、左端が `left` の列。
        if left < width {
            let part = Rect { left, top: 0, right: left.saturating_add(1), bottom: 4 };
            let painted = Spot::Surface(SURFACE).image_mut(&mut world.objects).expect("面").pixels.host_mut().expect("ホスト");
            painted.fill(part, color);
            for row in 0u32..4 {
                model[host_len(row.wrapping_mul(width).wrapping_add(left))] = color;
            }
        }
        prop_assert_eq!(unlock_surface(world.lent(), (this,)), answer(D3D_OK));
        let image = Spot::Surface(SURFACE).image_mut(&mut world.objects).expect("面");
        let seen = image.pixels.host_mut().expect("ホスト").pixels();
        let expected: Vec<u8> = model.iter().flat_map(|word| word.to_le_bytes()).collect();
        prop_assert_eq!(seen.as_slice(), expected.as_slice());
    }
}
