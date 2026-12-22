//! 規則 `last-input`: マウスの入力を送る測定は、最後の入力をキーボードに戻して終わる。
//!
//! Windows 実機は、最後の入力がマウスだとダイアログの下線とフォーカスの枠を隠し、WM_UPDATEUISTATE を送る。同じ
//! デスクトップで続けて動く測定の答えが、前の測定の最後の入力で変わる (guest/dinput5.c がマウスの入力のまま終わり、
//! guest/dlgowner.golden が合わなくなった)。

use crate::{Repo, Report, Rule};

/// マウスの入力を作る値。
const MOUSE_INPUT: &str = "INPUT_MOUSE";
/// 測定の終わり。
const FINISH: &str = "    ExitProcess(42);";
/// 終わりのすぐ前に要る行。
const RESTORE: &str = "    leave_keyboard_last();";

/// マウスの入力を送るゲストは、どの `ExitProcess(42)` のすぐ前でも最後の入力をキーボードに戻す。
fn last_input(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("guest/", ".c") {
        if !text.contains(MOUSE_INPUT) {
            continue;
        }
        let mut before = "";
        for (at, line) in text.lines().enumerate() {
            if line == FINISH && before != RESTORE {
                report.add(path, at.saturating_add(1), "マウスの入力を送ったまま終わる: 後に動く測定の答えが変わるので、すぐ前で leave_keyboard_last() を呼ぶ");
            }
            before = line;
        }
    }
}

/// 規則 last-input と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "last-input",
    kind: crate::Kind::Structure,
    about: "マウスの入力 (INPUT_MOUSE) を送る測定は、leave_keyboard_last() で最後の入力をキーボードに戻してから終わる (後に動く測定の答えを変えない)",
    check: last_input,
    breaks: &[
        |repo| repo.edit("guest/dinput5.c", |text| text.replacen("    leave_keyboard_last();\n", "", 1)),
        |repo| repo.edit("guest/nchit.c", |text| text.replacen("    leave_keyboard_last();\n", "    leave_keyboard_last();\n    put(\"end\\r\\n\");\n", 1)),
    ],
};
