//! シェーダーの番号と定数の方法を、装置一つの表で動かす。

use proptest::prelude::*;
use sake_winapi::args::{DataLength, Flags, Index, ShaderNumber};
use sake_winapi::guest::Va;

use super::*;
use crate::d3d8::fixed::tests::{AT, DEVICE, World, invalid, ok};

/// 宣言を置く番地。
const DECLARATION: u32 = AT;
/// コードを置く番地。
const FUNCTION: u32 = AT + 0x100;
/// 番号を受ける番地。
const OUT: u32 = AT + 0x200;
/// 大きさを置く番地。
const SIZE: u32 = AT + 0x204;
/// 語を受ける番地。
const DATA: u32 = AT + 0x300;

/// D3DVSD_STREAM(0)、v0 の float3、終わり。
const FVF: [u32; 3] = [0x2000_0000, 0x4002_0000, DECLARATION_END];
/// vs_1_1、`mov oPos, v0`、終わり。
const VS: [u32; 5] = [0xfffe_0101, 0x0000_0001, 0xc00f_0000, 0x90e4_0000, CODE_END];
/// ps_1_1、`mov r0, v0`、終わり。
const PS: [u32; 5] = [0xffff_0101, 0x0000_0001, 0x800f_0000, 0x90e4_0000, CODE_END];

/// 世界の `OUT` の番号。
fn handle(world: &mut World) -> ShaderNumber {
    let [handle]: [u32; 1] = world.read(OUT);
    ShaderNumber(handle)
}

/// 宣言とコードを置いた世界で、頂点シェーダーを 1 つ作る。
fn with_vertex_shader() -> (World, ShaderNumber) {
    let mut world = World::new();
    world.put(DECLARATION, &FVF);
    world.put(FUNCTION, &VS);
    assert_eq!(create_vertex_shader(world.lent(), (DEVICE, Va::new(DECLARATION), Va::new(FUNCTION), Va::new(OUT), Flags(0))), ok());
    let made = handle(&mut world);
    (world, made)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn a_shader_comes_back(room in 20u32..200) {
        let (mut world, made) = with_vertex_shader();
        prop_assert_eq!(made, ShaderNumber(3));
        prop_assert_eq!(set_vertex_shader(world.lent(), (DEVICE, made)), ok());
        prop_assert_eq!(get_vertex_shader(world.lent(), (DEVICE, Va::new(OUT))), ok());
        prop_assert_eq!(handle(&mut world), made);
        world.put(SIZE, &[room]);
        prop_assert_eq!(get_vertex_shader_function(world.lent(), (DEVICE, made, Va::new(DATA), DataLength(SIZE))), ok());
        let code: [u32; 5] = world.read(DATA);
        prop_assert_eq!(code, VS);
        let len: [u32; 1] = world.read(SIZE);
        prop_assert_eq!(len, [20]);
        world.put(SIZE, &[room]);
        prop_assert_eq!(get_vertex_shader_declaration(world.lent(), (DEVICE, made, Va::new(DATA), DataLength(SIZE))), ok());
        let declaration: [u32; 3] = world.read(DATA);
        prop_assert_eq!(declaration, FVF);
        world.put(SIZE, &[4]);
        prop_assert_eq!(get_vertex_shader_declaration(world.lent(), (DEVICE, made, Va::new(DATA), DataLength(SIZE))), Err(refused(D3d8Case::ShaderSize)));
        prop_assert_eq!(set_vertex_shader(world.lent(), (DEVICE, ShaderNumber(5))), Err(refused(D3d8Case::ShaderHandle)));
    }

    #[test]
    fn a_pixel_shader_comes_back(room in 20u32..200) {
        let mut world = World::new();
        world.put(FUNCTION, &PS);
        prop_assert_eq!(create_pixel_shader(world.lent(), (DEVICE, Va::new(FUNCTION), Va::new(OUT))), ok());
        let made = handle(&mut world);
        prop_assert_eq!(made, ShaderNumber(1));
        prop_assert_eq!(set_pixel_shader(world.lent(), (DEVICE, made)), ok());
        prop_assert_eq!(get_pixel_shader(world.lent(), (DEVICE, Va::new(OUT))), ok());
        prop_assert_eq!(handle(&mut world), made);
        world.put(SIZE, &[room]);
        prop_assert_eq!(get_pixel_shader_function(world.lent(), (DEVICE, made, Va::new(DATA), DataLength(SIZE))), ok());
        let code: [u32; 5] = world.read(DATA);
        prop_assert_eq!(code, PS);
        prop_assert_eq!(delete_pixel_shader(world.lent(), (DEVICE, made)), ok());
        prop_assert_eq!(delete_pixel_shader(world.lent(), (DEVICE, made)), invalid());
        prop_assert_eq!(get_pixel_shader(world.lent(), (DEVICE, Va::new(OUT))), ok());
        prop_assert_eq!(handle(&mut world), ShaderNumber(0));
    }

    #[test]
    fn a_deleted_shader_is_unset(other in 0u32..100) {
        let (mut world, made) = with_vertex_shader();
        prop_assert_eq!(set_vertex_shader(world.lent(), (DEVICE, made)), ok());
        prop_assert_eq!(delete_vertex_shader(world.lent(), (DEVICE, made)), ok());
        prop_assert_eq!(delete_vertex_shader(world.lent(), (DEVICE, made)), invalid());
        prop_assert_eq!(get_vertex_shader(world.lent(), (DEVICE, Va::new(OUT))), ok());
        prop_assert_eq!(handle(&mut world), ShaderNumber(0));
        prop_assert_eq!(set_vertex_shader(world.lent(), (DEVICE, ShaderNumber(other.wrapping_mul(2)))), ok());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn only_made_handles_exist(number in any::<u32>()) {
        let (mut world, made) = with_vertex_shader();
        let set = set_vertex_shader(world.lent(), (DEVICE, ShaderNumber(number)));
        let exists = number % 2 == 0 || number == made.0;
        prop_assert_eq!(set.is_ok(), exists);
        let pixel = set_pixel_shader(world.lent(), (DEVICE, ShaderNumber(number)));
        prop_assert_eq!(pixel.is_ok(), number == 0);
        let (vertex, pixel) = (BTreeMap::new(), BTreeMap::new());
        prop_assert_eq!(shader_exists(Key::VertexShader, number, &vertex, &pixel), number % 2 == 0);
        prop_assert_eq!(shader_exists(Key::PixelShader, number, &vertex, &pixel), number == 0);
        prop_assert!(shader_exists(Key::Material, number, &vertex, &pixel));
    }

    #[test]
    fn constants_come_back(first in 0u32..100, count in 0u32..5, seed in any::<u32>(), vertex in any::<bool>()) {
        let mut world = World::new();
        let words: Vec<u32> = (0..count.wrapping_mul(4)).map(|at| seed.wrapping_add(at)).collect();
        world.put(DATA, &words);
        let limit = if vertex { 96 } else { 8 };
        let args = (DEVICE, Index(first), Va::new(DATA), DataLength(count));
        let set = if vertex { set_vertex_shader_constant(world.lent(), args) } else { set_pixel_shader_constant(world.lent(), args) };
        let args = (DEVICE, Index(first), Va::new(AT.wrapping_add(0x400)), DataLength(count));
        let got = if vertex { get_vertex_shader_constant(world.lent(), args) } else { get_pixel_shader_constant(world.lent(), args) };
        if first.wrapping_add(count) <= limit {
            prop_assert_eq!(set, ok());
            prop_assert_eq!(got, ok());
            for (at, word) in (0u32..).zip(&words) {
                let read: [u32; 1] = world.read(AT.wrapping_add(0x400).wrapping_add(at.wrapping_mul(4)));
                prop_assert_eq!(read, [*word]);
            }
        } else {
            prop_assert_eq!(set, Err(refused(D3d8Case::ConstantIndex)));
            prop_assert_eq!(got, Err(refused(D3d8Case::ConstantIndex)));
        }
    }
}
