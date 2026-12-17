//! 関数の表の引数の数は `MAX_ARGS` までで、呼び出しは表の数の引数を全て読む。
//!
//! 引数の数が上限を超える行 (CreateFontA の 14) を足したとき、呼び出しが数を上限に切り詰めると、処理の関数には少ない
//! 引数が渡り「引数の数が表と違う」で止まるまで誤りが隠れる。`api!` は行ごとに上限をコンパイルで確かめ (超えれば
//! コンパイルの誤り)、`calls.rs` は数を切り詰めずに読む (足りない入れ物は状態の誤りにする)。

use crate::{Repo, Report, Rule};

/// 表の行を作る所。
const API: &str = "crates/sake/src/win/api.rs";
/// 呼び出し。
const CALLS: &str = "crates/sake/src/win/calls.rs";
/// 行ごとに上限を確かめる式。
const CHECKED: &str = "const _: () = assert!($crate::win::api::MAX_ARGS.checked_sub($count).is_some()";
/// 数を読む行。
const COUNT: &str = "let count = usize::from(spec.args);";

/// 上限をコンパイルで確かめ、数を切り詰めない。
pub fn api_args(repo: &Repo, report: &mut Report) {
    if !repo.text(API).contains(CHECKED) {
        report.add(API, 1, "api! が引数の数が MAX_ARGS を超えないことをコンパイルで確かめない");
    }
    let calls = repo.text(CALLS);
    if !calls.contains(COUNT) || calls.contains(".min(api::MAX_ARGS)") {
        report.add(CALLS, 1, "呼び出しが表の引数の数を MAX_ARGS に切り詰める (少ない引数が処理の関数に渡る)");
    }
}

/// 自己試験: 上限を確かめない。
pub(crate) fn unchecked(repo: &mut Repo) {
    repo.edit(API, |text| text.replacen(CHECKED, "const _: () = assert!(true", 1));
}

/// 自己試験: 数を切り詰める。
pub(crate) fn clamped(repo: &mut Repo) {
    repo.edit(CALLS, |text| text.replacen(COUNT, "let count = usize::from(spec.args).min(api::MAX_ARGS);", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "api-args",
    kind: crate::Kind::Pin,
    about: "関数の表の引数の数は api! がコンパイルで MAX_ARGS までと確かめ、呼び出しは数を切り詰めずに読む",
    check: api_args,
    breaks: &[unchecked, clamped],
};
