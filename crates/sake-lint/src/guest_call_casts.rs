//! ゲストのマクロは、呼び出しの結果をキャストしただけの式に展開しない。
//!
//! `#define RELEASE(o) ((DWORD)CALL0(o, 2))` を、結果を捨てる文 `RELEASE(object);` として使うと、新しい clang は
//! 使わない値の誤り (-Wunused-value) にする。手元と CI の Linux の clang は通すので、CI の Windows だけで落ちる (PR 245)。
//! 値を返す関数なら、どの clang も捨てる呼び出しを通す。

use crate::{Repo, Report, Rule};

/// 名前に使える文字か。
const fn is_word(unit: u8) -> bool {
    unit.is_ascii_alphanumeric() || unit == b'_'
}

/// マクロの展開の全体が `((型)名前(..))` か。
fn casts_a_call(body: &str) -> bool {
    let Some(inner) = body.strip_prefix('(').and_then(|body| body.strip_suffix(')')) else { return false };
    let Some((kind, called)) = inner.strip_prefix('(').and_then(|inner| inner.split_once(')')) else { return false };
    let named = kind.bytes().next().is_some_and(is_word) && kind.bytes().all(|unit| is_word(unit) || matches!(unit, b' ' | b'*'));
    let called = called.trim_start();
    let name = called.bytes().take_while(|&unit| is_word(unit)).count();
    let Some(rest) = called.get(name..) else { return false };
    if !named || name == 0 || !rest.starts_with('(') {
        return false;
    }
    // 名前の後の括弧が、最後でだけ閉じる。
    let mut depth = 0_i32;
    for (at, unit) in rest.char_indices() {
        depth = match unit {
            '(' => depth.saturating_add(1),
            ')' => depth.saturating_sub(1),
            _ => depth,
        };
        if depth == 0 {
            return at.saturating_add(1) == rest.len();
        }
    }
    false
}

/// ゲストの C のマクロを全て見る。
fn guest_call_casts(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("guest/", ".c").chain(repo.under("guest/", ".h")) {
        for (at, line) in text.lines().enumerate() {
            let Some((name, rest)) = line.strip_prefix("#define ").and_then(|line| line.split_once('(')) else { continue };
            if name.bytes().all(is_word) && rest.split_once(") ").is_some_and(|(_, body)| casts_a_call(body.trim())) {
                report.add(path, at.saturating_add(1), format!("マクロ `{name}` が呼び出しの結果のキャストに展開する (捨てる文で新しい clang が落ちる)。値を返す static な関数にする"));
            }
        }
    }
}

/// 自己試験: 参照を減らす関数をマクロにする。
fn macro_release(repo: &mut Repo) {
    repo.edit("guest/wic.h", |text| format!("{text}#define DROP(o) ((DWORD)CALL0(o, 2))\n"));
}

/// 自己試験: ポインタへのキャスト。
fn macro_pointer(repo: &mut Repo) {
    repo.edit("guest/wic.h", |text| format!("{text}#define MAKE(kind, size) ((void *)make(kind, (size) + 1))\n"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "guest-call-casts",
    kind: crate::Kind::Ledger,
    about: "ゲストのマクロは、呼び出しの結果をキャストしただけの式に展開しない (結果を捨てる文が新しい clang の -Wunused-value で落ちる)",
    check: guest_call_casts,
    breaks: &[macro_release, macro_pointer],
};
