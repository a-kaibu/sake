//! API の呼び出しの引数と戻り値を記録する対象 (`--args` の型)。
//!
//! 型は `モジュール!名前` の並び。`*` は任意の文字の並びに当たる (`kernel32!*`、`*!CreateFileA`、`*`)。
//! 大文字と小文字は区別しない。一つの API ごとに記録する呼び出しの数に上限を持つ (よく呼ばれる API で
//! 記録が膨らまないように。上限までは最初の呼び出しから順に記録する)。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

/// 記録する API の型と、API ごとの上限。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Capture {
    /// 型 (小文字)。
    patterns: Vec<String>,
    /// 一つの API ごとに記録する呼び出しの数の上限。
    limit: u32,
    /// API ごとに記録した数。
    taken: BTreeMap<(String, String), u32>,
}

impl Capture {
    /// 何も記録しない。
    ///
    /// # 契約
    /// - 後: どの API にも当たらない対象 @test(argument_capture_follows_patterns_and_limits)
    #[must_use]
    pub fn none() -> Capture {
        Capture::default()
    }

    /// 型の並び `patterns` (`,` で区切る) に当たる API を、一つの API ごとに `limit` 回まで記録する。
    ///
    /// # 契約
    /// - 後: `,` で区切った空でない型 (前後の空白を除き小文字にする) に当たる API を `limit` 回まで記録する対象 @test(argument_capture_follows_patterns_and_limits)
    ///
    /// 篩型で絞らない: 上限は任意の値 (0 なら何も記録しない)
    #[must_use]
    pub fn new(patterns: &str, limit: u32) -> Capture {
        let mut kept = Vec::new();
        for pattern in patterns.split(',') {
            let pattern = pattern.trim();
            if !pattern.is_empty() {
                kept.push(pattern.to_ascii_lowercase());
            }
        }
        Capture { patterns: kept, limit, taken: BTreeMap::new() }
    }

    /// `module!name` を記録するか。真なら、その API の記録した数を一つ増やす。
    ///
    /// # 契約
    /// - 後: どれかの型に当たり、その API の記録した数が上限より少なければ真 (数を一つ増やす)。他は偽で何も変えない @test(argument_capture_follows_patterns_and_limits)
    /// - 変える: self.taken
    pub fn take(&mut self, module: &str, name: &str) -> bool {
        if self.patterns.is_empty() || self.limit == 0 {
            return false;
        }
        let full = format!("{module}!{name}").to_ascii_lowercase();
        if !self.patterns.iter().any(|pattern| matches(pattern, &full)) {
            return false;
        }
        let taken = self.taken.entry((module.to_owned(), name.to_owned())).or_insert(0);
        if *taken >= self.limit {
            return false;
        }
        *taken = taken.saturating_add(1);
        true
    }
}

/// `*` を任意の文字の並びとして、型 `pattern` が `text` 全体に当たるか。
///
/// # 契約
/// - 後: `*` を任意の (空も含む) 文字の並び、他の文字をそのものとして、`pattern` が `text` 全体に当たれば真 @test(argument_capture_follows_patterns_and_limits)
#[must_use]
pub fn matches(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(first) = parts.next() else { return text.is_empty() };
    let Some(mut rest) = text.strip_prefix(first) else { return false };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else { return rest.is_empty() };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = rest.get(at.saturating_add(part.len())..).absent(Absent::PastEnd, ""),
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}
