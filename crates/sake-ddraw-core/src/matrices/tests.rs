use super::{IDENTITY, Matrices, Refusal};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

/// 行列の呼び出し。
#[derive(Clone, Debug)]
enum Call {
    Create,
    Set(u32, u32),
    Get(u32),
    Delete(u32),
}

fn call() -> impl Strategy<Value = Call> {
    prop_oneof![Just(Call::Create), (0u32..8, any::<u32>()).prop_map(|(handle, word)| Call::Set(handle, word)), (0u32..8).prop_map(Call::Get), (0u32..8).prop_map(Call::Delete)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの呼び出しの列でも、表と同じ答えになり、番号は使い回さない。
    #[test]
    fn the_matrices_follow_a_table_of_handles(calls in prop::collection::vec(call(), 0..40)) {
        let mut matrices = Matrices::default();
        let mut model = BTreeMap::new();
        let mut made = 0u32;
        let refusal = |handle: u32| if handle == 0 { Refusal::Zero } else { Refusal::Unknown };
        for call in calls {
            match call {
                Call::Create => {
                    made = made.saturating_add(1);
                    prop_assert_eq!(matrices.create(), Some(made));
                    model.insert(made, IDENTITY);
                }
                Call::Set(handle, word) => {
                    let expected = model.get_mut(&handle).map(|slot| *slot = [word; 16]).ok_or(refusal(handle));
                    prop_assert_eq!(matrices.set(handle, [word; 16]), expected);
                }
                Call::Get(handle) => prop_assert_eq!(matrices.get(handle), model.get(&handle).copied().ok_or(refusal(handle))),
                Call::Delete(handle) => prop_assert_eq!(matrices.delete(handle), model.remove(&handle).map(|_| ()).ok_or(refusal(handle))),
            }
        }
    }
}
