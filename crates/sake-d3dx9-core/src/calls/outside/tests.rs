//! ファイルと資源の頼みの答えの性質。

use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn each_failure_keeps_its_reason(bytes in proptest::collection::vec(any::<u8>(), 0..16), value in 7u32..) {
        let read = Returned { value: 0, blocks: vec![bytes.clone()] };
        prop_assert_eq!(opened(read), Ok(Ok(bytes)));
        for why in Unopened::ALL {
            prop_assert_ne!(why.code(), 0);
            prop_assert_eq!(Unopened::ALL.into_iter().filter(|other| other.code() == why.code()).count(), 1);
            let answer = opened(Returned { value: why.code(), blocks: Vec::new() });
            prop_assert_eq!(answer, Ok(Err(why.answer())));
        }
        let unknown = opened(Returned { value, blocks: Vec::new() }).is_err();
        prop_assert!(unknown);
        prop_assert_eq!(Unopened::Empty.answer(), Answer::fail(WinError::INVALID_HANDLE, INVALIDCALL));
    }

    #[test]
    fn a_resource_has_a_place_and_a_size(at in 1u32.., size in any::<u32>()) {
        let reply = Returned { value: at, blocks: vec![size.to_le_bytes().to_vec()] };
        prop_assert_eq!(found(&reply), Ok(Some((Va::new(at), size))));
        prop_assert_eq!(found(&Returned { value: 0, blocks: Vec::new() }), Ok(None));
        let sizeless = found(&Returned { value: at, blocks: Vec::new() }).is_err();
        prop_assert!(sizeless);
    }

    #[test]
    fn a_name_keeps_its_place(at in any::<u32>()) {
        prop_assert_eq!(Text::Ansi(Va::new(at)).at(), Va::new(at));
        prop_assert_eq!(Text::Wide(Va::new(at)).at(), Va::new(at));
    }
}
