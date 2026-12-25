//! 入れ物の組み立てと計算値の性質の試験。

use proptest::prelude::*;

use super::{assemble, intact};

/// 名前と中身の並び。
fn parts() -> impl Strategy<Value = Vec<([u8; 4], Vec<u8>)>> {
    prop::collection::vec((any::<[u8; 4]>(), prop::collection::vec(any::<u8>(), 0..80)), 0..6)
}

/// `at` からの 4 バイトの語。
fn word(bytes: &[u8], at: usize) -> u32 {
    let four = bytes.get(at..).and_then(<[u8]>::first_chunk::<4>).expect("入れ物の中の語");
    u32::from_le_bytes(*four)
}

/// 長さに合う位置。
fn length(value: u32) -> usize {
    usize::try_from(value).expect("小さい値")
}

proptest! {
    #[test]
    fn the_header_leads_to_every_part(parts in parts()) {
        let borrowed: Vec<_> = parts.iter().map(|(tag, body)| (*tag, body.as_slice())).collect();
        let container = assemble(&borrowed).expect("小さい入れ物");
        prop_assert!(intact(&container));
        prop_assert_eq!(length(word(&container, 24)), container.len());
        prop_assert_eq!(length(word(&container, 28)), parts.len());
        for (index, (tag, body)) in parts.iter().enumerate() {
            let part = container.get(length(word(&container, 32_usize.saturating_add(index.saturating_mul(4))))..).expect("部分の始まり");
            let (name, rest) = part.split_first_chunk::<4>().expect("部分の名前");
            prop_assert_eq!(name, tag);
            prop_assert_eq!(length(word(rest, 0)), body.len());
            prop_assert_eq!(rest.get(4..).and_then(|rest| rest.get(..body.len())), Some(body.as_slice()));
        }
    }

    #[test]
    fn a_change_outside_the_name_is_noticed(parts in parts(), at in any::<prop::sample::Index>(), bit in 0u32..8) {
        let borrowed: Vec<_> = parts.iter().map(|(tag, body)| (*tag, body.as_slice())).collect();
        let mut container = assemble(&borrowed).expect("小さい入れ物");
        let at = at.index(container.len());
        *container.get_mut(at).expect("入れ物の中の位置") ^= 1_u8.wrapping_shl(bit);
        prop_assert_eq!(intact(&container), at < 4);
    }
}
