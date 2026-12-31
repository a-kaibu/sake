//! 音の終端のオブジェクトの面。

use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn prop_things_answer_their_faces(held: u32, iid: [u8; 16]) {
        for thing in [Thing::Enumerator, Thing::Collection(Some(held)), Thing::Device([Some(held); 3]), Thing::Store, Thing::Client, Thing::Render(held)] {
            prop_assert_ne!(thing.face(Wanted::Unknown), Face::Refused);
            prop_assert_eq!(thing.face(Wanted::Capture), Face::Refused);
            prop_assert_eq!(thing.holds() != [None; 3], matches!(thing, Thing::Collection(_) | Thing::Device(_) | Thing::Render(_)));
        }
        prop_assert_eq!(Wanted::of(&IID_IUNKNOWN), Some(Wanted::Unknown));
        if let Some(found) = Wanted::of(&iid) {
            prop_assert_ne!(found, Wanted::Capture);
        }
    }
}
