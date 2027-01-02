use proptest::prelude::*;

use sake_winapi::step::Halt;

use super::{Environment, Text, expanded, expanded_units, substituted};
use crate::cases::Kernel32Case;
use crate::codepage::CodePage;

/// 書いた変数は一度だけ展開し (値は展開し直さない形を拒む)、無い変数・空の名前・閉じない % はそのまま残す。
#[test]
fn environment_names_expand_once() {
    let mut environment = Environment::default();
    let text = |bytes: &[u8]| Text::from_bytes(bytes.to_vec(), CodePage::Western).unwrap();
    for (name, value) in [("SAKEGUEST_VALUE", "xyz"), ("PCT", "1%")] {
        environment.set(text(name.as_bytes()), Some(text(value.as_bytes())), CodePage::Western).unwrap();
    }
    let cases: [(&[u8], Result<&[u8], Kernel32Case>); 6] = [
        (b"a%sakeguest_value%b", Ok(b"axyzb")),
        (b"a%NONE%b", Ok(b"a%NONE%b")),
        (b"a%%b", Ok(b"a%%b")),
        (b"a%SAKEGUEST_VALUE", Ok(b"a%SAKEGUEST_VALUE")),
        (b"%PCT%", Err(Kernel32Case::ExpandPercentInValue)),
        (b"%NONE%x%SAKEGUEST_VALUE%", Err(Kernel32Case::ExpandAfterKeptName)),
    ];
    for (text, want) in cases {
        assert_eq!(expanded(&environment, text, CodePage::Western).unwrap(), want.map(<[u8]>::to_vec), "{}", String::from_utf8_lossy(text));
    }
}

proptest! {
    #[test]
    fn units_expand_like_bytes(text in "[a-c%]{0,8}") {
        let mut environment = Environment::default();
        let held = |s: &str| Text::from_bytes(s.as_bytes().to_vec(), CodePage::Western).unwrap();
        environment.set(held("a"), Some(held("xy")), CodePage::Western).unwrap();
        let units: Vec<u16> = text.encode_utf16().collect();
        let bytes = expanded(&environment, text.as_bytes(), CodePage::Western).unwrap();
        let refused = |case: Kernel32Case| Halt::Refused(case.into());
        prop_assert_eq!(expanded_units(&environment, &units, CodePage::Western), bytes.clone().map(|bytes| bytes.into_iter().map(u16::from).collect::<Vec<_>>()).map_err(refused));
        let replaced = substituted(text.as_bytes(), |name| Ok((name == b"a").then(|| b"xy".to_vec()))).unwrap();
        prop_assert_eq!(replaced.map(|found| found.text), bytes);
    }
}
