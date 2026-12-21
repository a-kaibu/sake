//! 規則 `window-rects`: 生きたウィンドウの長方形は `moving::relocate` だけが替える。
//!
//! 子孫の長方形は画面の座標で持つので、親のクライアントの左上を動かせば、子孫も同じだけ動かなければならない (Windows 実機
//! guest/topmove.golden)。ウィンドウの長方形へ直に書くと、子がその場に取り残される。直に書いてよいのは、まだ子の無い作成の途中
//! (create.rs) と、子を持たない像の Static (control/messages.rs) だけ。

use crate::{Repo, Report, Rule};

/// 見る範囲。
const USER32: &str = "crates/sake/src/win/user32/";
/// 長方形を直に書くファイル。
const WRITERS: [&str; 3] = ["crates/sake/src/win/user32/moving.rs", "crates/sake/src/win/user32/create.rs", "crates/sake/src/win/user32/control/messages.rs"];
/// 自己試験で壊すファイル。
const SEQ_RS: &str = "crates/sake/src/win/user32/seq.rs";
/// 長方形を替える呼び出し (自己試験で直の書き込みに替える)。
const RELOCATE: &str = "super::moving::relocate(ctx.dll_mut(), hwnd, rect, client)?;";

/// `line` が欄 `window` か `client` へ書くか。
fn writes_rect(line: &str) -> bool {
    [".window", ".client"].iter().any(|field| {
        line.match_indices(field).any(|(at, _)| {
            let after = line[at..].strip_prefix(field).unwrap_or_default();
            let place = after.strip_prefix(".left").or_else(|| after.strip_prefix(".top")).or_else(|| after.strip_prefix(".right")).or_else(|| after.strip_prefix(".bottom")).unwrap_or(after).trim_start();
            place.starts_with('=') && !place.starts_with("==") && !place.starts_with("=>")
        })
    })
}

/// 長方形へ書くのは [`WRITERS`] だけ。
fn window_rects(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(USER32, ".rs") {
        if WRITERS.contains(&path) || path.ends_with("proofs.rs") || path.ends_with("tests.rs") {
            continue;
        }
        for (number, line) in (1..).zip(text.lines()) {
            if !line.trim_start().starts_with("//") && writes_rect(line) {
                report.add(path, number, "ウィンドウの長方形へ直に書くと子孫が取り残される (moving::relocate を通す)");
            }
        }
    }
}

/// 規則 window-rects と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "window-rects",
    kind: crate::Kind::Structure,
    about: "生きたウィンドウの長方形は moving::relocate だけが替える (直に書くと子孫が取り残される)",
    check: window_rects,
    breaks: &[
        |repo| repo.edit(SEQ_RS, |text| text.replacen(RELOCATE, "if let Some(window) = ctx.dll_mut().windows.get_mut(&hwnd) { window.window = rect; }", 1)),
        |repo| repo.edit(SEQ_RS, |text| text.replacen(RELOCATE, "if let Some(window) = ctx.dll_mut().windows.get_mut(&hwnd) {\n                window.client.left = client.left;\n            }", 1)),
    ],
};
