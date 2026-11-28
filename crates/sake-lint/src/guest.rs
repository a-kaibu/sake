//! 縦断シナリオのゲスト (guest/*.c) の約束: 入口は何かを書く前に標準出力のハンドルを取る。
//! 取らなければ、書いたものは全て黙って消え (WriteFile が NULL のハンドルで失敗する)、実機の
//! 出力が空になる。

use crate::{Repo, Report};

/// ゲストの源。
const GUEST_DIR: &str = "guest/";
/// 入口。
const ENTRY: &str = "void entry(void) {";
/// 標準出力のハンドルを取る文。
const STDOUT: &str = "out = GetStdHandle(STD_OUTPUT_HANDLE);";
/// 書く関数 (out.h)。
const WRITES: [&str; 3] = ["put(", "line(", "put_hex("];

/// 入口は、書く前に標準出力のハンドルを取る。
pub fn stdout_first(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(GUEST_DIR, ".c") {
        let Some(start) = text.find(ENTRY) else { continue };
        let body = text.get(start..).unwrap_or("");
        let first_write = WRITES.iter().filter_map(|write| body.find(write)).min();
        let line = text.get(..start).map_or(0, |before| before.lines().count()).saturating_add(1);
        match (body.find(STDOUT), first_write) {
            (Some(handle), Some(write)) if handle < write => {}
            (Some(_), None) => {}
            (Some(_) | None, _) => report.add(path, line, format!("入口が書く前に {STDOUT} を呼ばない (出力が全て消える)")),
        }
    }
}

/// 自己試験: GUI のゲストが標準出力のハンドルを取らない。
pub(crate) fn missing_stdout(repo: &mut Repo) {
    repo.edit("guest/gui.c", |text| text.replace(&format!("    {STDOUT}\n"), ""));
}
