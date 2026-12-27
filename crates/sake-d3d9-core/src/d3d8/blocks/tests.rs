//! 状態の塊の方法を、装置一つの表で動かす。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, Index, Number, StateBlockNumber, ValueType};
use sake_winapi::guest::Va;

use super::*;
use crate::d3d8::bound::SetTexture;
use crate::d3d8::bound::tests::{TEXTURE, lent, world};
use crate::d3d8::fixed::tests::{AT, DEVICE, World, invalid, ok};
use crate::d3d8::render::{get_render_state, set_render_state};

/// D3DRS_FILLMODE。
const FILLMODE: u32 = 8;

/// 描画の状態 `FILLMODE` を据える。
fn set(world: &mut World, value: u32) {
    assert_eq!(set_render_state(world.lent(), (DEVICE, Number(FILLMODE), Number(value))), ok());
}

/// 描画の状態 `FILLMODE`。
fn state(world: &mut World) -> u32 {
    assert_eq!(get_render_state(world.lent(), (DEVICE, Number(FILLMODE), Va::new(AT))), ok());
    let [value]: [u32; 1] = world.read(AT);
    value
}

/// `AT` に書かれた塊の番号。
fn token(world: &mut World) -> StateBlockNumber {
    let [token]: [u32; 1] = world.read(AT);
    StateBlockNumber(token)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_block_holds_what_it_recorded(before in 1u32..4, inside in 1u32..4) {
        let mut world = world();
        set(&mut world, before);
        prop_assert_eq!(begin_state_block(lent(&mut world), (DEVICE,)), ok());
        prop_assert_eq!(begin_state_block(lent(&mut world), (DEVICE,)), invalid());
        set(&mut world, inside);
        prop_assert!(SetTexture::run(lent(&mut world), (DEVICE, Index(0), TEXTURE)).is_ok());
        prop_assert_eq!(end_state_block(lent(&mut world), (DEVICE, Va::new(AT))), ok());
        let made = token(&mut world);
        prop_assert_eq!(made, StateBlockNumber(1));
        prop_assert_eq!(state(&mut world), before);
        prop_assert_eq!(world.objects.get(&TEXTURE.0).map(|object| object.pins), Some(1));
        let (answer, mut freed) = CaptureStateBlock::run(lent(&mut world), (DEVICE, made)).expect("取り直す");
        prop_assert_eq!(answer, D3D_OK);
        let (answer, later) = DeleteStateBlock::run(lent(&mut world), (DEVICE, made)).expect("消す");
        prop_assert_eq!(answer, D3D_OK);
        freed.append(later);
        prop_assert!(!freed.is_empty());
        prop_assert_eq!(DeleteStateBlock::run(lent(&mut world), (DEVICE, made)), Err(refused(D3d8Case::BlockToken)));
    }

    #[test]
    fn a_block_brings_values_back(kept in 1u32..4, changed in 1u32..4) {
        let mut world = world();
        set(&mut world, kept);
        prop_assert_eq!(create_state_block(lent(&mut world), (DEVICE, ValueType(1), Va::new(AT))), ok());
        let made = token(&mut world);
        set(&mut world, changed);
        let applied = ApplyStateBlock::run(lent(&mut world), (DEVICE, made)).map(|(answer, _)| answer);
        prop_assert_eq!(applied, Ok(D3D_OK));
        prop_assert_eq!(state(&mut world), kept);
        prop_assert_eq!(create_state_block(lent(&mut world), (DEVICE, ValueType(4), Va::new(AT))), Err(refused(D3d8Case::BlockType)));
        prop_assert_eq!(ApplyStateBlock::run(lent(&mut world), (ComObject(99), made)).map(|_| ()), Err(refused(D3d8Case::NotDirect3dObject)));
    }
}
