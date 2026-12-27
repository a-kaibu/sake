use proptest::prelude::*;

use super::{Full, fold};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

proptest! {
    /// 畳んだ名前をもう一度畳んでも変わらず、`.` と `..` の部分は残らず、最後の部分の始まりは区切りの次を指す。
    #[test]
    fn folding_is_stable(parts in proptest::collection::vec(prop_oneof![Just("."), Just(".."), Just("a"), Just("b c"), Just("d.e")], 0..8), rooted in any::<bool>(), here in proptest::collection::vec("[a-z]{1,4}", 0..3)) {
        let current = units(&format!("C:\\{}", here.join("\\")));
        let head = if rooted { "\\" } else { "" };
        let mut parts = parts;
        parts.push("x");
        let name = units(&[head, &parts.join("\\")].concat());
        let Some(Full { bytes, part, .. }) = fold(&name, &current) else {
            return Err(TestCaseError::fail("短い名前は畳める"));
        };
        prop_assert!(bytes.split(|&unit| unit == u16::from(b'\\')).all(|piece| piece != units(".") && piece != units("..")));
        let at = part.and_then(|at| at.checked_sub(1)).and_then(|at| bytes.get(at));
        prop_assert_eq!(at, Some(&u16::from(b'\\')));
        prop_assert_eq!(fold(&bytes, &current).map(|again| again.bytes), Some(bytes));
    }
}
