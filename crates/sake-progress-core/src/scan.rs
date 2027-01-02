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

/// `bytes` に DLL の名前 `dll` が ASCII か UTF-16 で書かれているか (大文字と小文字は区別しない)。
#[must_use]
pub fn mentions(lowercase_bytes: &[u8], dll: &str) -> bool {
    let narrow = dll.as_bytes();
    let wide: Vec<u8> = narrow.iter().flat_map(|byte| [*byte, 0]).collect();
    !narrow.is_empty() && (lowercase_bytes.windows(narrow.len()).any(|at| at == narrow) || lowercase_bytes.windows(wide.len()).any(|at| at == wide))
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
