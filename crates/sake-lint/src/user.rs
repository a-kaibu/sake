//! ウィンドウとメッセージの約束: sake が自分で送るメッセージ (CreateWindowExA・DestroyWindow・
//! 活性化・フォーカス・入力の取り出しの順序) は、どれも sake の DefWindowProcA が扱う。扱わなければ、
//! ゲストが既定の処理へ渡したところで「扱わない使い方」として止まってしまう。

use crate::{Repo, Report};

/// DefWindowProcA。
const DEFPROC_RS: &str = "crates/sake/src/win/user/defproc.rs";
/// sake が手続きへメッセージを送る所。
const USER_DIR: &str = "crates/sake/src/win/user/";

/// 手続きへ送る形 (`send(`・`Send::values(`・`Send {`・取り出しの `call(win,`)。
const SENDS: [&str; 4] = ["send(", "Send::values(", "Send {", "call(win,"];

/// 送る形のある行の WM_X と行。
fn sent(text: &str) -> Vec<(String, usize)> {
    let mut names = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if !SENDS.iter().any(|form| line.contains(form)) {
            continue;
        }
        for word in line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|word| word.starts_with("WM_")) {
            names.push((word.to_owned(), at.saturating_add(1)));
        }
    }
    names
}

/// DefWindowProcA の本体。
fn default_body(text: &str) -> &str {
    let Some(start) = text.find("fn def_window_proc_a(") else { return "" };
    let rest = text.get(start..).unwrap_or("");
    let end = rest.get(1..).and_then(|tail| tail.find("\nfn ")).map_or(rest.len(), |end| end.saturating_add(1));
    rest.get(..end).unwrap_or(rest)
}

/// match の腕の型の部分 (`=>` の前と、`|` で始まるか終わる続きの行)。
fn patterns(body: &str) -> impl Iterator<Item = &str> {
    body.lines().filter_map(|row| match row.split_once("=>") {
        Some((pattern, _)) => Some(pattern),
        None => {
            let trimmed = row.trim();
            (trimmed.starts_with('|') || trimmed.ends_with('|') || trimmed.starts_with("WM_")).then_some(trimmed)
        }
    })
}

/// sake が送るメッセージは全て DefWindowProcA が扱う。
pub fn default_handles_sent(repo: &Repo, report: &mut Report) {
    let body = default_body(repo.text(DEFPROC_RS));
    if body.is_empty() {
        report.add(DEFPROC_RS, 1, "DefWindowProcA (fn def_window_proc_a) が無い");
    }
    for (path, text) in repo.under(USER_DIR, ".rs") {
        for (name, line) in sent(text) {
            // match の腕の型 (`=>` の前と、`|` で続く行) の中に、その名前が一つの語として現れる。
            let handled = patterns(body).any(|pattern| pattern.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| word == name));
            if !handled {
                report.add(path, line, format!("sake が送る {name} を DefWindowProcA が扱わない"));
            }
        }
    }
}

/// 自己試験: DefWindowProcA が 0x0090 を扱わなくなる。
pub(crate) fn unhandled_destroy(repo: &mut Repo) {
    repo.edit(DEFPROC_RS, |text| text.replace(" | WM_UAHDESTROYWINDOW", ""));
}

/// 自己試験: 活性化で送る WM_NCACTIVATE を DefWindowProcA が扱わなくなる。
pub(crate) fn unhandled_activation(repo: &mut Repo) {
    repo.edit(DEFPROC_RS, |text| text.replace("        WM_NCACTIVATE => Ok(Reply::Return(TRUE)),\n", ""));
}
