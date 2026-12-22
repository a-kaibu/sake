//! 規則 `last-input`: マウスの入力を送る測定は、最後の入力をキーボードにして終わる。
//!
//! Windows 実機は、最後の入力がマウスだとダイアログの下線とフォーカスの枠を隠し、WM_UPDATEUISTATE を送る。同じ
//! デスクトップで続けて動く測定の答えが、前の測定の最後の入力で変わる (guest/dinput5.c がマウスの入力のまま終わり、
//! guest/dlgowner.golden が合わなくなった)。
//!
//! `INPUT_MOUSE` を書く関数の呼び出しのうち最後のものより後に、`INPUT_KEYBOARD` を書く関数か、キーボードの入力だけを送る
//! guest/input.h の `leave_keyboard_last` の呼び出しがあることを、ファイルの行の順で見る。マウスで終わるゲストは、実機で動く順
//! (guest/guests.toml の順) のすぐ次のゲストが自分でキーボードの入力を送って終わるなら、その後の測定に残らない (input の次の gui)。

use crate::{Repo, Report, Rule};

/// マウスの入力を作る値。
const MOUSE_INPUT: &str = "INPUT_MOUSE";
/// キーボードの入力を作る値。
const KEYBOARD_INPUT: &str = "INPUT_KEYBOARD";
/// 最後の入力をキーボードに戻す guest/input.h の関数。
const RESTORE: &str = "leave_keyboard_last";

/// 関数の定義の始まりの行なら、その名前。
fn defined(line: &str) -> Option<&str> {
    if line.starts_with([' ', '/', '#', '}', '*', '\t']) || !line.ends_with('{') {
        return None;
    }
    line.split_once('(')?.0.rsplit([' ', '*']).next()
}

/// `line` が `name` を呼ぶか (定義の行を除く)。
fn calls(line: &str, name: &str) -> bool {
    line.starts_with(' ') && line.match_indices(name).any(|(at, _)| {
        let (before, rest) = line.split_at(at);
        !before.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_') && rest.strip_prefix(name).is_some_and(|rest| rest.starts_with('('))
    })
}

/// `text` の中で `kind` を書く関数の名前。
fn senders<'t>(text: &'t str, kind: &str) -> Vec<&'t str> {
    let mut names = Vec::new();
    let mut inside = None;
    for line in text.lines() {
        inside = defined(line).or(inside);
        if line.starts_with(' ') && line.contains(kind) {
            names.extend(inside);
        }
    }
    names
}

/// `names` のどれかを呼ぶ最後の行 (1 から)。
fn last_call(text: &str, names: &[&str]) -> Option<usize> {
    let found = text.lines().enumerate().filter(|(_, line)| names.iter().any(|name| calls(line, name))).last();
    found.map(|(at, _)| at.saturating_add(1))
}

/// ゲストの最後の入力。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// 入力を送らない。
    Silent,
    /// キーボード。
    Keyboard,
    /// マウス (最後の呼び出しの行)。
    Mouse(usize),
}

/// `text` の最後の入力。
fn ending(text: &str) -> Ending {
    let mouse = last_call(text, &senders(text, MOUSE_INPUT));
    let mut keyboards = senders(text, KEYBOARD_INPUT);
    keyboards.push(RESTORE);
    let keyboard = last_call(text, &keyboards);
    match mouse {
        Some(line) if keyboard < mouse => Ending::Mouse(line),
        None if text.contains(MOUSE_INPUT) => Ending::Mouse(1),
        _ if keyboard.is_some() => Ending::Keyboard,
        _ => Ending::Silent,
    }
}

/// 最後の入力がマウスのゲストは、動く順 (guest/guests.toml の順) ですぐ次のゲストがキーボードの入力で終わる。
fn last_input(repo: &Repo, report: &mut Report) {
    let names: Vec<&str> = repo.text(crate::guests::GUESTS_TOML).lines().filter_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"')).collect();
    for (path, text) in repo.under("guest/", ".c") {
        let Ending::Mouse(line) = ending(text) else { continue };
        let name = path.trim_start_matches("guest/").trim_end_matches(".c");
        let next = names.iter().skip_while(|known| **known != name).nth(1);
        if next.is_none_or(|next| ending(repo.text(&format!("guest/{next}.c"))) != Ending::Keyboard) {
            report.add(path, line, "最後の入力がマウスのまま終わる: 後に動く測定の答えが変わるので、この後でキーボードの入力を送るか leave_keyboard_last() を呼ぶ");
        }
    }
}

/// 規則 last-input と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "last-input",
    kind: crate::Kind::Structure,
    about: "マウスの入力 (INPUT_MOUSE) を送る測定は、最後の入力をキーボードにして終わる (キーボードの入力か leave_keyboard_last()) か、すぐ次に動く測定がそうして終わる (後に動く測定の答えを変えない)",
    check: last_input,
    breaks: &[
        |repo| repo.edit("guest/dinput5.c", |text| text.replacen("    leave_keyboard_last();\n", "", 1)),
        |repo| repo.edit("guest/nchit.c", |text| text.replacen("    leave_keyboard_last();\n", "", 1)),
        |repo| repo.edit("guest/gui.c", |text| text.replacen("    key('S');\n", "    key('S');\n    press(1, 1);\n", 1)),
        |repo| repo.edit(crate::guests::GUESTS_TOML, |text| text.replacen("name = \"input\"\n", "name = \"sdlwindow\"\n", 1).replacen("name = \"nchit\"\n", "name = \"input\"\n", 1)),
    ],
};
