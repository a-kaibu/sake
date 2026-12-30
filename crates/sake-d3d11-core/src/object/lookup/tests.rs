use proptest::option;
use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

use super::{context, detached, device, pipeline, pipeline_mut, ten_current};
use super::profile;
use crate::ten::Profile;
use crate::cases::D3d11CoreCase;
use crate::object::Kind;
use sake_winapi::step::Halt;
use crate::object::testing::{ROOM, THIS, a_device, contexts, table};

proptest! {
    /// ID3D10Device の面は装置の直ちの文脈で、D3D10 の装置は最初の、D3D11 の装置は二つ目の文脈が効く。
    #[test]
    fn a_direct3d_10_face_reaches_its_context(ten in option::of(0u32..2), at in 1u32..0x800) {
        let (objects, first, second) = contexts(ten);
        let expected = if ten.is_some() { first } else { second };
        prop_assert_eq!(context(&objects, ROOM), Ok(expected));
        prop_assert!(context(&objects, THIS).is_err());
        prop_assert!(context(&objects, at).is_err());
    }

    /// 状態が残らないのは、今の状態の D3D のものでない文脈だけで、書けばその文脈を覚える。
    #[test]
    fn writing_a_detached_context_is_remembered(ten in option::of(0u32..2), topology in any::<u32>()) {
        let (mut objects, first, second) = contexts(ten);
        prop_assert_eq!(ten_current(&objects, first), Ok(false));
        prop_assert_eq!(detached(&objects, first), Ok(false));
        prop_assert_eq!(detached(&objects, second), Ok(true));
        let mut discarded = None;
        pipeline_mut(&mut objects, &mut discarded, first).map_err(|halt| format!("{halt:?}")).expect("文脈").topology = topology;
        prop_assert_eq!(discarded, None);
        prop_assert_eq!(pipeline(&objects, first).map(|known| known.topology), Ok(topology));
        pipeline_mut(&mut objects, &mut discarded, second).map_err(|halt| format!("{halt:?}")).expect("文脈").topology = topology;
        prop_assert_eq!(discarded, Some(second));
    }
}

#[test]
fn only_a_device_answers_as_a_device() {
    let device_table = table(a_device());
    let other = table(Kind::Output);
    assert!(device(&device_table, THIS).is_ok());
    assert_eq!(device(&other, THIS).err(), Some(Halt::Refused(D3d11CoreCase::NotDevice.into())));
}

#[test]
fn a_direct3d_11_device_is_emulated() {
    assert_eq!(profile(&table(a_device()), THIS).ok(), Some(Profile::Emulated));
}
