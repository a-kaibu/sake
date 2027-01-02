//! 名前で渡す地域の指す先 (guest/locex.golden)。

use super::names::is_listed;
use super::{Accepted, UNNUMBERED, id_of, same_name};

/// 名前の指す地域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ByName {
    /// 既定の地域 (`!x-sys-default-locale`)。
    Default,
    /// 不変の地域 (空の名前)。
    Invariant,
    /// 表に無い、正しい形の名前。
    Unknown,
    /// 表の地域。番号の無い地域は `None`。
    Listed(Option<u32>),
    /// 名前の形でない。
    Bad,
}

/// 0 で終わらない列 `name` の指す地域。
///
/// # 契約
/// - 後: 表の名前は大文字と小文字、`-` と `_` を区別せずに引く @test(names_point_at_their_locales) @test(sake::guests locex::the_default_host_matches_windows)
pub(crate) fn by_name(name: &[u16]) -> ByName {
    if name.is_empty() {
        return ByName::Invariant;
    }
    if same_name(name, "!x-sys-default-locale") {
        return ByName::Default;
    }
    match id_of(&mut Accepted::default(), name, true) {
        None => ByName::Bad,
        Some(UNNUMBERED) if is_listed(name) => ByName::Listed(None),
        Some(UNNUMBERED) => ByName::Unknown,
        Some(id) => ByName::Listed(Some(id)),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{ByName, by_name};

    proptest! {
        /// 名前は大文字と小文字を区別せずに同じ地域を指す。
        #[test]
        fn names_point_at_their_locales(name in prop_oneof![Just(""), Just("en-US"), Just("ja-JP"), Just("xx-ZZ"), Just("english"), Just("!x-sys-default-locale"), Just("en-US ")]) {
            let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
            let found = by_name(&units(name));
            prop_assert_eq!(found, by_name(&units(&name.to_ascii_uppercase())));
            let expected = match name {
                "" => ByName::Invariant,
                "en-US" => ByName::Listed(Some(0x409)),
                "ja-JP" => ByName::Listed(Some(0x411)),
                "xx-ZZ" => ByName::Unknown,
                "!x-sys-default-locale" => ByName::Default,
                _ => ByName::Bad,
            };
            prop_assert_eq!(found, expected);
        }
    }
}
