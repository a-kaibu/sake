//! 書かれたモジュールの名前を、比べるための小文字の名前に、確保せずにする (GetModuleHandle)。
//!
//! 終わりの "." は拡張子が無い印として外し、拡張子の無い名前には ".dll" を足す (guest/modules.golden)。

use std::borrow::Cow;

use smallvec::SmallVec;

use crate::ledger::names::DLL_SUFFIX;

/// 小文字にした名前を置く所。MAX_PATH の名前に拡張子を足してもたいてい収まる。
pub type Folded = SmallVec<[u8; 64]>;

/// 書かれた名前を、比べるファイルの名前 (小文字) にする。64 バイトまでの名前は `space` に作り、確保しない。
///
/// # 契約
/// - 後: 終わりが "." ならそれを外した名前、拡張子が無ければ ".dll" を足した名前の、ASCII の大文字を小文字にした名前 @test(names_are_compared_as_they_are_folded)
pub fn folded<'a>(written: &str, space: &'a mut Folded) -> Cow<'a, str> {
    let (bare, suffix) = split_name(written);
    space.clear();
    space.extend(lowered(bare, suffix));
    // ASCII の大文字を小文字にしても UTF-8 は崩れないので、置き換わる文字は無い。
    String::from_utf8_lossy(space)
}

/// [`folded`] の名前を、確保した文字列で。
///
/// # 契約
/// - 後: `folded(written, ..)` @test(names_are_compared_as_they_are_folded)
#[must_use]
pub fn owned(written: &str) -> String {
    folded(written, &mut Folded::new()).into_owned()
}

/// 書かれた名前を、残す部分と足す拡張子に分ける。
fn split_name(written: &str) -> (&str, &'static str) {
    match written.strip_suffix('.') {
        Some(bare) => (bare, ""),
        None => (written, if written.contains('.') { "" } else { DLL_SUFFIX }),
    }
}

/// `bare` と `suffix` をつないで小文字にしたバイトの並び。
fn lowered<'a>(bare: &'a str, suffix: &'a str) -> impl Iterator<Item = u8> + 'a {
    bare.bytes().chain(suffix.bytes()).map(|byte| byte.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Folded, folded, owned};

    proptest! {
        /// 置き場に作る名前も、確保した名前も、素直に作った名前と同じ。
        #[test]
        fn names_are_compared_as_they_are_folded(written in "[a-cA-C.é]{0,80}") {
            let plain = match written.strip_suffix('.') {
                Some(bare) => bare.to_ascii_lowercase(),
                None if written.contains('.') => written.to_ascii_lowercase(),
                None => format!("{}.dll", written.to_ascii_lowercase()),
            };
            let mut space = Folded::new();
            let made = folded(&written, &mut space);
            prop_assert_eq!(made.as_ref(), plain.as_str());
            prop_assert_eq!(owned(&written), plain);
        }
    }
}
