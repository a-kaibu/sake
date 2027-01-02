//! 実行ファイルの import と、中に書かれた名前 (GetProcAddress で引く名前) から、使う DLL の関数を決める。

use std::collections::BTreeSet;

use crate::apps::Names;

/// 同じ名前を複数の DLL が公開するとき、先に取る順。
const FIRST: [&str; 5] = ["kernel32", "user32", "gdi32", "advapi32", "ntdll"];

/// `bytes` の中の、NUL で終わる Windows の関数の名前の形 (英数字と下線、4 文字以上、大文字を含む) の文字列。
///
/// 小文字だけの名前 (C の実行時の `atan2` など) は、静的に組み込んだ記号の名前と区別できないので取らない。
#[must_use]
pub fn strings(bytes: &[u8]) -> BTreeSet<String> {
    let mut runs: Vec<&[u8]> = bytes.split(|byte| !(byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == 0)).collect();
    runs.retain(|run| run.contains(&0));
    runs.iter()
        .flat_map(|run| {
            let mut words: Vec<&[u8]> = run.split(|byte| *byte == 0).collect();
            words.pop();
            words
        })
        .filter(|word| word.len() >= 4 && word.iter().any(u8::is_ascii_uppercase))
        .filter_map(|word| std::str::from_utf8(word).ok().map(str::to_owned))
        .collect()
}

/// `bytes` に ASCII か UTF-16 で書かれた、DLL の名前になりうる語 (小文字。末尾の ".dll" は外す)。
#[must_use]
pub fn mentioned(bytes: &[u8]) -> BTreeSet<String> {
    let part = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-');
    let narrow = bytes.split(|byte| !part(*byte)).map(<[u8]>::to_vec);
    // UTF-16 の ASCII は一つおきに 0 が入る。始まりは偶数とは限らないので、両方の位置から見る。
    let wide = [0, 1].into_iter().flat_map(|from| {
        let (pairs, _) = bytes.get(from..).unwrap_or_default().as_chunks::<2>();
        pairs.split(move |[low, high]| *high != 0 || !part(*low)).map(|run| run.iter().map(|[low, _]| *low).collect::<Vec<u8>>())
    });
    narrow
        .chain(wide)
        .filter_map(|word| String::from_utf8(word.to_ascii_lowercase()).ok())
        .filter(|word| !word.is_empty())
        .map(|word| word.strip_suffix(".dll").map_or_else(|| word.clone(), str::to_owned))
        .collect()
}

/// api-ms-win-* などの別名の DLL `dll` の `name` を、公開する DLL の名前にする。
#[must_use]
pub fn home<'a>(dll: &'a str, name: &str, exports: &'a Names) -> &'a str {
    if dll.starts_with("api-ms-win-crt-") {
        return "ucrtbase";
    }
    if !(dll.starts_with("api-ms-") || dll.starts_with("ext-ms-")) {
        return dll;
    }
    preferred(name, exports, |_| true).map_or(dll, |found| found)
}

/// `name` を公開し、`used` を満たす DLL。[`FIRST`] を先に見る。
#[must_use]
pub fn preferred<'a>(name: &str, exports: &'a Names, used: impl Fn(&str) -> bool) -> Option<&'a str> {
    let has = |dll: &str| exports.get(dll).is_some_and(|names| names.contains(name)) && used(dll);
    let first = FIRST.iter().find_map(|dll| exports.get_key_value(*dll).map(|(key, _)| key.as_str()).filter(|key| has(key)));
    first.or_else(|| exports.keys().map(String::as_str).find(|key| has(key)))
}

/// PE の `bytes` の export のディレクトリを無いものにした写し。import だけを読むときに使う: C++ の長い記号名を export する
/// ファイル (node.exe など) は、読み手の名前の長さの上限で丸ごと読めなくなる。PE の形でなければ `None`。
#[must_use]
pub fn without_exports(bytes: &[u8]) -> Option<Vec<u8>> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?));
    let pe = usize::try_from(u32::from_le_bytes(bytes.get(0x3C..0x40)?.try_into().ok()?)).ok()?;
    let optional = pe.checked_add(24)?;
    let directories = optional.checked_add(match u16_at(optional)? {
        0x10B => 96,
        0x20B => 112,
        _ => return None,
    })?;
    let mut copy = bytes.to_vec();
    copy.get_mut(directories..directories.checked_add(8)?)?.fill(0);
    Some(copy)
}
