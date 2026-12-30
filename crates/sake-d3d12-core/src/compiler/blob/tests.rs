//! ID3DBlob の表の性質: 乱数で作った呼び出しの列を、小さな手本と同じ順に当てる。

use proptest::collection::vec;
use proptest::prelude::{prop_assert, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;

use super::{Blob, Blobs};

proptest! {
    #[test]
    fn blobs_follow_a_model(calls in vec((0u8..3, 0u32..4, 0u32..100), 0..64)) {
        let mut blobs = Blobs::default();
        let mut model: BTreeMap<u32, (u32, Blob)> = BTreeMap::new();
        for (call, address, size) in calls {
            match call {
                0 if !model.contains_key(&address) => {
                    let blob = Blob { data: address, size };
                    blobs.adopt(address, blob);
                    model.insert(address, (1, blob));
                }
                1 => match model.get_mut(&address) {
                    Some((refs, _)) => {
                        *refs = refs.saturating_add(1);
                        prop_assert_eq!(blobs.retain(address).ok(), Some(*refs));
                    }
                    None => prop_assert!(blobs.retain(address).is_err()),
                },
                _ => match model.get(&address).copied() {
                    Some((refs, blob)) => {
                        let left = refs.saturating_sub(1);
                        if left == 0 {
                            model.remove(&address);
                        } else {
                            model.insert(address, (left, blob));
                        }
                        let made = blobs.release(address).ok().map(|released| (released.left, released.gone));
                        prop_assert_eq!(made, Some((left, (left == 0).then_some(blob))));
                    }
                    None => prop_assert!(blobs.release(address).is_err()),
                },
            }
            prop_assert_eq!(blobs.blob(address).ok(), model.get(&address).map(|(_, blob)| *blob));
        }
    }
}
