//! 頂点の宣言を作って読み戻すことを、装置を持つ小さな表で動かす。

use proptest::prelude::*;

use super::*;
use crate::d3d9::making::Creating;
use sake_winapi::step::{Operation, Step};
use crate::d3d9::world::{AT, DEVICE, World, answer};

const DECLARATION: u32 = 2;
const FROM: u32 = AT;
const OUT: u32 = AT.wrapping_add(0x400);
const COUNT: u32 = AT.wrapping_add(0x800);

fn start(world: &mut World, this: u32) -> Result<Step<NewChild, Va>, Halt> {
    Creating::<CreateVertexDeclaration>::start(world.lent(), (ComObject(this), Va::new(FROM), Va::new(OUT)))
}

/// 受ける要素: 最初の流れの、四の倍数の位置の値。
fn plain() -> impl Strategy<Value = Element> {
    (0u16..64, 0u8..=4, 0u8..=13, any::<u8>()).prop_map(|(quarter, kind, usage, index)| {
        let [low, high] = quarter.saturating_mul(4).to_le_bytes();
        [u32::from_le_bytes([0, 0, low, high]), u32::from_le_bytes([kind, 0, usage, index])]
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_declaration_keeps_its_elements(elements in prop::collection::vec(plain(), 0..=MOST_ELEMENTS)) {
        let mut world = World::with([]);
        let mut words = elements.as_flattened().to_vec();
        words.extend(END);
        world.put(FROM, &words);
        let Ok(Step::Ask(made, out)) = start(&mut world, DEVICE) else { panic!("作る頼み") };
        world.objects.extend(World::with([(DECLARATION, made.kind.ready())]).objects.into_iter().filter(|(at, _)| *at == DECLARATION));
        prop_assert!(matches!(Creating::<CreateVertexDeclaration>::resume(world.lent(), out, DECLARATION), Ok(Step::Done(done)) if done == Answer::new(D3D_OK)));
        prop_assert_eq!(world.word(OUT), DECLARATION);
        prop_assert_eq!(get_declaration(world.lent(), (ComObject(DECLARATION), Va::new(OUT), Va::new(COUNT))), answer(D3D_OK));
        prop_assert_eq!(usize::try_from(world.word(COUNT)).ok(), elements.len().checked_add(1));
        let found: Vec<u32> = (0u32..).step_by(4).take(words.len()).map(|offset| world.word(OUT.wrapping_add(offset))).collect();
        prop_assert_eq!(found, words);
        prop_assert_eq!(get_declaration(world.lent(), (ComObject(DEVICE), Va::new(OUT), Va::new(COUNT))), Err(refused(D3d9Case::NotDeclaration)));
    }
}

#[test]
fn a_strange_or_too_long_declaration_is_refused() {
    let mut world = World::with([]);
    world.put(FROM, &[1, 0]);
    assert!(matches!(start(&mut world, DEVICE), Err(halt) if halt == refused(D3d9Case::DeclarationElement)));
    let long: Vec<u32> = std::iter::repeat_n([0, 0], MOST_ELEMENTS.saturating_add(1)).flatten().collect();
    world.put(FROM, &long);
    assert!(matches!(start(&mut world, DEVICE), Err(halt) if halt == refused(D3d9Case::DeclarationElement)));
}
