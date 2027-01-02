//! `NSString` の道の計算。

/// `/` の UTF-16。
const SLASH: u16 = 0x2F;

/// `stringByAppendingPathComponent:`: `base` と `part` を `/` でつなぎ、続く `/` は一つにし、終わりの `/` は除く
/// (道が `/` だけのときは残す)。
///
/// # 契約
/// - 後: 空でない要素を `/` でつないだ道 @test(sake-mac-core foundation::path::tests::joins_the_components)
#[must_use]
pub fn appending(base: &[u16], part: &[u16]) -> Vec<u16> {
    let separator: &[u16] = if base.is_empty() { &[] } else { &[SLASH] };
    let mut joined = [base, separator, part].concat();
    joined.dedup_by(|next, last| *next == SLASH && *last == SLASH);
    if joined.len() > 1 && joined.last() == Some(&SLASH) {
        joined.pop();
    }
    joined
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::appending;

    proptest! {
        #[test]
        fn joins_the_components(base in "[a/.~]{0,8}", part in "[a/.~]{0,8}") {
            let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
            // (モデル: 空でない要素を並べ直す)
            let whole = if base.is_empty() { part.clone() } else { format!("{base}/{part}") };
            let names: Vec<&str> = whole.split('/').filter(|name| !name.is_empty()).collect();
            let root = if whole.starts_with('/') { "/" } else { "" };
            prop_assert_eq!(appending(&units(&base), &units(&part)), units(&format!("{root}{}", names.join("/"))));
        }
    }
}
