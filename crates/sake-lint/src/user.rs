//! ウィンドウとメッセージの約束: sake が自分で送るメッセージ (CreateWindowExA・DestroyWindow の
//! 順序) は、どれも sake の DefWindowProcA が扱う。扱わなければ、ゲストが既定の処理へ渡した
//! ところで「扱わない使い方」として止まってしまう。

use crate::{Repo, Report};

/// クラスとウィンドウの関数 (DefWindowProcA もここ)。
const USER_API_RS: &str = "crates/sake/src/win/user/api.rs";
/// sake が手続きへメッセージを送る所。
const USER_DIR: &str = "crates/sake/src/win/user/";

/// `send(win, <宛先>, WM_X, ...)` の WM_X と行。
fn sent(text: &str) -> Vec<(String, usize)> {
    let mut names = Vec::new();
    for (at, line) in text.lines().enumerate() {
        for piece in line.split("send(win, ").skip(1) {
            if let Some(name) = piece.split(", ").nth(1).filter(|name| name.starts_with("WM_")) {
                names.push((name.to_owned(), at.saturating_add(1)));
            }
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

/// sake が送るメッセージは全て DefWindowProcA が扱う。
pub fn default_handles_sent(repo: &Repo, report: &mut Report) {
    let body = default_body(repo.text(USER_API_RS));
    if body.is_empty() {
        report.add(USER_API_RS, 1, "DefWindowProcA (fn def_window_proc_a) が無い");
    }
    for (path, text) in repo.under(USER_DIR, ".rs") {
        for (name, line) in sent(text) {
            // match の腕 (`=>` のある行) の型の中に、その名前が一つの語として現れる。
            let handled = body.lines().filter_map(|row| row.split_once("=>")).any(|(pattern, _)| {
                pattern.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| word == name)
            });
            if !handled {
                report.add(path, line, format!("sake が送る {name} を DefWindowProcA が扱わない"));
            }
        }
    }
}

/// 自己試験: DefWindowProcA が 0x0090 を扱わなくなる。
pub(crate) fn unhandled_destroy(repo: &mut Repo) {
    repo.edit(USER_API_RS, |text| text.replace(" | WM_UAHDESTROYWINDOW", ""));
}
