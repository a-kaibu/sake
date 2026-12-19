//! 公開の接続 (crates/sake/src/session.rs) の約束: 製品へ見せるのは接続の型とホストの境界だけで、
//! 互換層の表 (ウィンドウ、ハンドル、スレッド、カーネル) と実行統括の中身は見せない。

use crate::{Repo, Report, Rule};

/// 公開の接続。
const SESSION_RS: &str = "crates/sake/src/session.rs";
/// 実行統括。
const RUN_RS: &str = "crates/sake/src/run.rs";
/// 公開の接続の公開の項目が名指してはならない、内部の型とモジュール。
const INTERNAL: [&str; 9] = ["Windows", "Runtime", "Kernel", "Backings", "Hwnd", "Hgdi", "crate::win", "crate::mem", "Stopped"];

/// 公開の項目の行 (`pub ` で始まり、`pub(crate)`・`pub(super)` ではない)。
fn public_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines().enumerate().filter(|(_, line)| line.trim_start().starts_with("pub ")).map(|(at, line)| (at.saturating_add(1), line))
}

/// 公開の接続は内部の型を見せず、実行統括の `Runtime` は crate の外へ出ない。
pub fn session_surface(repo: &Repo, report: &mut Report) {
    let session = repo.text(SESSION_RS);
    if !session.contains("pub struct Session<") {
        report.add(SESSION_RS, 1, "公開の接続 (pub struct Session) が無い");
    }
    for (line, text) in public_lines(session) {
        for name in INTERNAL.iter().filter(|name| text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ':')).any(|word| word == **name)) {
            report.add(SESSION_RS, line, format!("公開の接続の公開の項目が内部の {name} を見せている"));
        }
    }
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        for (line, row) in public_lines(text) {
            if row.contains("struct Runtime") || row.contains("use crate::run::Runtime") || row.contains("Runtime,") {
                report.add(path, line, "実行統括の Runtime を crate の外へ見せている (製品は session::Session を使う)");
            }
        }
    }
    if !repo.text(RUN_RS).contains("pub(crate) struct Runtime<") {
        report.add(RUN_RS, 1, "実行統括の Runtime (pub(crate) struct Runtime) が無い");
    }
}

/// 自己試験: 接続が互換層の表を見せる。
pub(crate) fn exposed_windows(repo: &mut Repo) {
    repo.edit(SESSION_RS, |text| {
        text.replace(
            "        Status { steps, time, inputs, outputs: self.inner.runtime.held(), requests }\n    }\n",
            "        Status { steps, time, inputs, outputs: self.inner.runtime.held(), requests }\n    }\n\n    /// 互換層。\n    pub fn windows(&self) -> &Windows {\n        &self.inner.win\n    }\n",
        )
    });
}

/// 自己試験: 実行統括が crate の外へ出る。
pub(crate) fn public_runtime(repo: &mut Repo) {
    repo.edit(RUN_RS, |text| text.replace("pub(crate) struct Runtime<", "pub struct Runtime<"));
}

/// 接続の試験。
const SESSION_TESTS: &str = "crates/sake/tests/session.rs";

/// 接続の試験は出力を一つの列として比べ (画面と音を種類ごとに分けると、その間の順の入れ替わりを見ない)、
/// 終わるまで進める区切りの列に正の長さを必ず含める (0 命令の区切りは何も実行しないので、0 だけの列では
/// 終わらない。0 の性質は有限回の別の試験で見る。レビュー ada52fb7 §4)。
pub fn session_tests(repo: &Repo, report: &mut Report) {
    let text = repo.text(SESSION_TESTS);
    for (at, line) in text.lines().enumerate() {
        if line.contains(".frames()") || line.contains(".sounds()") {
            report.add(SESSION_TESTS, at.saturating_add(1), "出力を種類ごとに分けて比べている (host.outputs() と出た順のまま比べる)");
        }
        if line.contains("slices in prop::collection::vec(0u64") {
            report.add(SESSION_TESTS, at.saturating_add(1), "区切りの列が 0 だけになりうる (slicing() で正の長さを含める)");
        }
    }
    if !text.contains("assert!(slices.iter().any(|steps| *steps > 0)") {
        report.add(SESSION_TESTS, 1, "drive が正の長さの区切りを確かめていない");
    }
}

/// 自己試験: 画面と音を種類ごとに分けて比べる。
pub(crate) fn split_outputs(repo: &mut Repo) {
    repo.edit(SESSION_TESTS, |text| text.replacen("        assert_eq!(taken, host.outputs());\n", "        assert_eq!(taken.len(), host.frames().len() + host.sounds().len());\n", 1));
}

/// 自己試験: 0 だけの区切りの列を作りうる。
pub(crate) fn zero_only_slices(repo: &mut Repo) {
    repo.edit(SESSION_TESTS, |text| text.replacen("fn any_slicing_runs_the_same(slices in slicing(),", "fn any_slicing_runs_the_same(slices in prop::collection::vec(0u64..40_000, 1..6),", 1));
}

/// 規則。
pub(crate) const TESTS_RULE: Rule = Rule {
    id: "session-tests",
    about: "接続の試験は出力を一つの列として比べ、終わるまで進める区切りに正の長さを含める",
    check: session_tests,
    breaks: &[split_outputs, zero_only_slices],
};
