//! 利用者の名前の HLSL での書き方と、その戻し方。

/// 利用者の名前の、HLSL での書き方。
pub(crate) fn spelled(prefix: &str, name: &[u8]) -> String {
    let text = String::from_utf8_lossy(name);
    // 構造体の欄の名前の `.` は HLSL に書けない。利用者の名前は数字で始まらないので、`0` の後の書き方は重ならない。
    if text.contains('.') { format!("{prefix}0{}", text.replace('_', "_u").replace('.', "_d").replace('[', "_b").replace(']', "_c")) } else { format!("{prefix}{text}") }
}

/// [`spelled`] の、前置きを除いた書き方から名前を戻す。
pub(crate) fn unspelled(text: &str) -> Vec<u8> {
    match text.strip_prefix('0') {
        // `_u` は先に戻すと他の印と混ざるので、後に戻す。利用者の `_` は全て `_u` なので、他の `_` の印は記号だけ。
        Some(encoded) => encoded.replace("_d", ".").replace("_b", "[").replace("_c", "]").replace("_u", "_").into_bytes(),
        None => text.as_bytes().to_vec(),
    }
}
