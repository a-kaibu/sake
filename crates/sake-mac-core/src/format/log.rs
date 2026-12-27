//! `syslog` の書式の、`printf` に無い指定。

/// `syslog` の書式から `%m` (errno の文) を除いた、`printf` の書式。`%m` は引数を取らないので、残りの指定と引数の
/// 対応は変わらない。
///
/// # 契約
/// - 後: `%%` はそのまま、`%m` は無くなり、他のバイトは順も値も変わらない @test(tests::the_errno_directive_takes_no_argument)
#[must_use]
pub fn without_errno(format: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut bytes = format.iter().copied().peekable();
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            out.push(byte);
        } else if bytes.next_if_eq(&b'm').is_none() {
            out.push(byte);
            out.extend(bytes.next_if_eq(&b'%'));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::without_errno;

    proptest! {
        #[test]
        fn the_errno_directive_takes_no_argument(pieces in proptest::collection::vec(proptest::sample::select(vec!["a", "%%", "%m", "%d", "m", " "]), 0..12)) {
            let expected: String = pieces.iter().filter(|piece| **piece != "%m").copied().collect();
            prop_assert_eq!(without_errno(pieces.concat().as_bytes()), expected.into_bytes());
        }
    }
}
