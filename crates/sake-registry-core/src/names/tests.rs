use proptest::prelude::*;

use super::*;

proptest! {
    /// 開く読み方は空の区切りを飛ばし、作る読み方は空の区切りの無い名前だけを受ける。
    #[test]
    fn parts_join_back_to_the_name(list in prop::collection::vec("[a-c]{0,2}", 1..5)) {
        let name = list.join("\\");
        let kept: Vec<Vec<u16>> = list.iter().filter(|part| !part.is_empty()).map(|part| units(part)).collect();
        let name = units(&name);
        let whole = kept.len() == list.len();
        let owned = |parts: Vec<&[u16]>| parts.into_iter().map(<[u16]>::to_vec).collect::<Vec<_>>();
        let leading = name.first() == Some(&BACKSLASH);
        prop_assert_eq!(parts(&name, Spelling::Open).ok().map(owned), if leading { None } else { Some(kept.clone()) });
        prop_assert_eq!(parts(&name, Spelling::Strict).ok().map(owned), if whole { Some(kept) } else { None });
    }
}
