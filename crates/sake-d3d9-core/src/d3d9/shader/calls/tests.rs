//! シェーダーを作ることと読み戻すことを、装置を持つ小さな表で動かす。

use proptest::prelude::*;

use super::*;
use crate::d3d9::making::Creating;
use sake_winapi::step::{Operation, Step};
use crate::d3d9::world::{AT, DEVICE, NOWHERE, World, answer};

const SHADER: u32 = 2;
const CODE: u32 = AT;
const OUT: u32 = AT.wrapping_add(0x400);
const SIZE: u32 = AT.wrapping_add(0x800);
/// 色を写すだけの ps.1.1。
const PIXEL: [u32; 5] = [0xFFFF_0101, 0x0000_0001, 0x800F_0000, 0x90E4_0000, 0xFFFF];

fn start<const P: bool>(world: &mut World, this: u32, code: u32) -> Result<Step<NewChild, Va>, Halt> {
    Creating::<CreateShader<P>>::start(world.lent(), (ComObject(this), Va::new(code), Va::new(OUT)))
}

#[test]
fn only_accepted_words_make_a_shader() {
    let mut world = World::with([]);
    world.put(CODE, &PIXEL);
    world.put(OUT, &[7]);
    assert!(matches!(start::<false>(&mut world, DEVICE, CODE), Ok(Step::Done(done)) if done == Answer::new(INVALIDCALL)));
    assert_eq!(world.word(OUT), 7);
    let Ok(Step::Ask(made, out)) = start::<true>(&mut world, DEVICE, CODE) else { panic!("作る頼み") };
    assert!(matches!(made.kind.ready(), Kind::Shader(shader) if shader.words() == PIXEL.as_slice()));
    assert!(matches!(Creating::<CreateShader<true>>::resume(world.lent(), out, SHADER), Ok(Step::Done(done)) if done == Answer::new(D3D_OK)));
    assert_eq!(world.word(OUT), SHADER);
    world.put(CODE, &[0xFFFE_0101]);
    assert!(matches!(start::<true>(&mut world, DEVICE, CODE), Ok(Step::Done(done)) if done == Answer::new(INVALIDCALL)));
    assert_eq!(world.word(OUT), 0);
    assert!(matches!(start::<true>(&mut world, DEVICE, NOWHERE), Err(halt) if halt == refused(D3d9Case::UnreadableArgs)));
    assert!(matches!(start::<true>(&mut world, 99, CODE), Err(halt) if halt == refused(D3d9Case::NotDirect3dObject)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_words_come_back(words in prop::collection::vec(any::<u32>(), 1..32), written in any::<bool>()) {
        let mut world = World::with([(SHADER, Kind::Shader(Shader::new(DEVICE, Stage::Pixel, words.clone())))]);
        let out = if written { OUT } else { 0 };
        prop_assert_eq!(get_function(world.lent(), (ComObject(SHADER), Va::new(out), Va::new(SIZE))), answer(D3D_OK));
        prop_assert_eq!(usize::try_from(world.word(SIZE)).ok(), words.len().checked_mul(4));
        let found: Vec<u32> = (0u32..).step_by(4).take(words.len()).map(|offset| world.word(OUT.wrapping_add(offset))).collect();
        let count = words.len();
        prop_assert_eq!(found, if written { words } else { vec![0; count] });
        prop_assert_eq!(get_function(world.lent(), (ComObject(DEVICE), Va::new(out), Va::new(SIZE))), Err(refused(D3d9Case::NotShader)));
    }
}
