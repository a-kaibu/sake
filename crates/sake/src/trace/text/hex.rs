//! バイト列と 16 進の語の写し。

/// バイト列を 16 進の語にする。
///
/// # 契約
/// - 後: 空なら `-`、そうでなければバイトごとに小文字 2 桁の 16 進を並べた語
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> String)]
pub(super) fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_owned();
    }
    bytes.iter().fold(String::new(), |mut out, byte| {
        out.push_str(&format!("{byte:02x}"));
        out
    })
}

/// [`hex`] の書いた語を読む。
///
/// # 契約
/// - 拒む: 空、奇数の長さ、16 進でない文字なら `None`
/// - 後: `-` なら空、そうでなければ 2 桁ずつ読んだバイト列 (`hex` の逆)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str) -> Option<Vec<u8>>)]
pub(super) fn unhex(word: &str) -> Option<Vec<u8>> {
    if word == "-" {
        return Some(Vec::new());
    }
    if word.is_empty() || !word.len().is_multiple_of(2) {
        return None;
    }
    word.as_bytes()
        .chunks(2)
        .map(|pair| core::str::from_utf8(pair).ok().and_then(|pair| u8::from_str_radix(pair, 16).ok()))
        .collect()
}
