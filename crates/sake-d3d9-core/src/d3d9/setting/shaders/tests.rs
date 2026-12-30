//! 装置に据えるシェーダーを、装置と二種類のシェーダーを持つ小さな表で動かす。

use proptest::prelude::*;

use super::*;
use crate::d3d9::shader::Shader;
use crate::d3d9::world::{AT, DEVICE, NOWHERE, World, answer};

const VERTEX: u32 = 2;
const PIXEL: u32 = 3;

fn world() -> World {
    World::with([(VERTEX, Kind::Shader(Shader::new(DEVICE, Stage::Vertex, Vec::new()))), (PIXEL, Kind::Shader(Shader::new(DEVICE, Stage::Pixel, Vec::new())))])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_bound_shader_reads_back_with_a_reference(bound in any::<bool>()) {
        let mut world = world();
        let device = ComObject(DEVICE);
        let shader = if bound { PIXEL } else { 0 };
        prop_assert_eq!(SetShader::<true>::run(world.lent(), (device, ComObject(shader))), Ok((D3D_OK, Cleanup::default())));
        prop_assert_eq!(get_shader::<true>(world.lent(), (device, Va::new(AT))), answer(D3D_OK));
        prop_assert_eq!(world.word(AT), shader);
        prop_assert_eq!(world.refs(PIXEL), Some(if bound { 2 } else { 1 }));
        prop_assert_eq!(SetShader::<true>::run(world.lent(), (device, ComObject(VERTEX))), Err(refused(D3d9Case::NotShader)));
        prop_assert_eq!(SetShader::<false>::run(world.lent(), (device, ComObject(DEVICE))), Err(refused(D3d9Case::NotShader)));
        prop_assert!(matches!(get_shader::<false>(world.lent(), (device, Va::new(NOWHERE))), Err(Halt::Fault(_))));
    }
}
