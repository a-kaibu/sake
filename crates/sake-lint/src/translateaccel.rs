//! TranslateAcceleratorA とメニューの灰色の項目 (Windows 実機 guest/translateaccel.golden)。
//!
//! - `accel-translate`: 実機は MSG のウィンドウでなく渡したウィンドウへ WM_COMMAND を送り、WM_KEYDOWN・WM_SYSKEYDOWN・
//!   WM_CHAR の他は表を見る前に 0 を返し (表が NULL でも最後のエラーを変えない)、修飾のキーの状態を見て行を合わせ、
//!   WM_UNINITMENUPOPUP の lParam は最上段の位置でなく 0。`translate_accelerator_a` がこれらを外さないことを確かめる
//!   (押した修飾のキーとの合い方は測っていないので、押していれば扱わない)。
//! - `menu-grayed`: メニューの項目の印 (`.checked`) を読む関数は灰色 (`grayed`) も見る。灰色の項目は WM_COMMAND を送らず、
//!   描き方・GetMenuState・SetMenuItemInfoA での扱いは測っていないので、印だけを見る関数を足すと灰色を黙って見落とす。
//!
//! 意味は試験 `sake::translateaccel translateaccel::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use crate::accel::body;
use crate::{Repo, Report, Rule};

/// TranslateAcceleratorA の所。
const ACCEL: &str = "crates/sake/src/win/user/accel.rs";
/// MSG のウィンドウを読まない行。
const MSG_READ: &str = "let Ok([_, message, wparam]) = super::api::words::<3>(win, env, msg)? else {";
/// 渡したウィンドウを宛先にする行。
const TARGET: &str = "let target = Hwnd(hwnd);";
/// 修飾のキーを見る式。
const MODIFIERS: &str = "[VK_SHIFT, VK_CONTROL, VK_MENU].iter().any(|&vk| keys.down(vk))";
/// キーのメッセージでなければ返す行。
const NOT_KEY: &str = "_ => return Ok(Reply::Return(0)),";
/// 表を引く式。
const TABLE: &str = "win.user.accels.rows(table)";
/// WM_UNINITMENUPOPUP を送る式。
const UNINIT: &str = "Send::values(target, WM_UNINITMENUPOPUP, sub, 0)";

/// TranslateAcceleratorA が実機の宛先・順・修飾の扱いを外さない。
pub fn accel_translate(repo: &Repo, report: &mut Report) {
    let translate = body(repo.text(ACCEL), "translate_accelerator_a");
    for (needle, what) in [
        (MSG_READ, "MSG のウィンドウを読んでいる (実機は渡したウィンドウへ送る)"),
        (TARGET, "宛先が渡したウィンドウでない"),
        (MODIFIERS, "修飾のキー (Shift・Ctrl・Alt) の状態を見ない"),
        (UNINIT, "WM_UNINITMENUPOPUP の lParam が 0 でない (実機は 0)"),
    ] {
        if !translate.contains(needle) {
            report.add(ACCEL, 1, format!("translate_accelerator_a: {what}"));
        }
    }
    match (translate.find(NOT_KEY), translate.find(TABLE)) {
        (Some(not_key), Some(table)) if not_key < table => {}
        _ => report.add(ACCEL, 1, "translate_accelerator_a: キーのメッセージでないものを表を見る前に 0 で返していない (実機は表が NULL でも最後のエラーを変えない)"),
    }
}

/// 自己試験: MSG のウィンドウへ送る。
pub(crate) fn msg_window(repo: &mut Repo) {
    repo.edit(ACCEL, |text| text.replacen(MSG_READ, "let Ok([msg_hwnd, message, wparam]) = super::api::words::<3>(win, env, msg)? else {", 1).replacen(TARGET, "let target = Hwnd(msg_hwnd);", 1));
}

/// 自己試験: 修飾のキーを見ない。
pub(crate) fn no_modifiers(repo: &mut Repo) {
    repo.edit(ACCEL, |text| text.replacen(MODIFIERS, "false", 1));
}

/// 自己試験: 表を先に引く。
pub(crate) fn table_first(repo: &mut Repo) {
    repo.edit(ACCEL, |text| text.replacen("    let input = match message {", "    let _ = win.user.accels.rows(table);\n    let input = match message {", 1));
}

/// 自己試験: WM_UNINITMENUPOPUP に最上段の位置を渡す。
pub(crate) fn uninit_position(repo: &mut Repo) {
    repo.edit(ACCEL, |text| text.replacen(UNINIT, "Send::values(target, WM_UNINITMENUPOPUP, sub, position)", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "accel-translate",
    kind: crate::Kind::Pin,
    about: "TranslateAcceleratorA は渡したウィンドウへ送り、キーのメッセージでなければ表を見る前に 0、修飾のキーの状態を見て、WM_UNINITMENUPOPUP の lParam は 0 (Windows 実機)",
    check: accel_translate,
    breaks: &[msg_window, no_modifiers, table_first, uninit_position],
};

/// メニューの項目を扱う所。
const MENU_FILES: [&str; 4] = ["crates/sake/src/win/user/menu.rs", "crates/sake/src/win/user/menus.rs", "crates/sake/src/win/user/menustate.rs", ACCEL];

/// `.checked` (`.checked_add` などを除く) を読む行か。
fn reads_checked(line: &str) -> bool {
    line.match_indices(".checked").any(|(at, found)| !line.get(at.saturating_add(found.len())..).is_some_and(|rest| rest.starts_with('_')))
}

/// 印を読む関数は灰色も見る。
pub fn menu_grayed(repo: &Repo, report: &mut Report) {
    for path in MENU_FILES {
        let text = repo.text(path);
        let lines: Vec<&str> = text.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            if !reads_checked(line) {
                continue;
            }
            let start = lines.get(..index).and_then(|before| before.iter().rposition(|line| line.contains("fn "))).unwrap_or(0);
            let close = if lines.get(start).is_some_and(|line| line.starts_with("    ")) { "    }" } else { "}" };
            let end = lines.get(index..).and_then(|after| after.iter().position(|line| *line == close)).map_or(lines.len(), |at| index.saturating_add(at));
            if !lines.get(start..end).is_some_and(|body| body.iter().any(|line| line.contains("grayed"))) {
                report.add(path, index.saturating_add(1), "メニューの項目の印 (.checked) を読む関数が灰色 (grayed) を見ない (灰色の項目の扱いは実機で測った所の他は扱わない)");
            }
        }
    }
}

/// 自己試験: GetMenuState が灰色を見ない。
pub(crate) fn state_ignores_gray(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user/menustate.rs", |text| text.replacen("    if entry.grayed {\n        return Err(unsupported(API, \"灰色の項目\"));\n    }\n    let mark", "    let mark", 1));
}

/// 自己試験: 描くときに灰色を見ない。
pub(crate) fn draw_ignores_gray(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user/menu.rs", |text| text.replacen("    if menu.items.iter().any(|item| item.grayed) {\n        return Err(unsupported(DRAW, \"灰色の最上段の項目を描く\"));\n    }\n", "", 1));
}

/// 規則。
pub(crate) const GRAYED_RULE: Rule = Rule {
    id: "menu-grayed",
    kind: crate::Kind::Pin,
    about: "メニューの項目の印 (.checked) を読む関数は灰色 (grayed) も見る (灰色の項目は WM_COMMAND を送らず、他の扱いは測っていない)",
    check: menu_grayed,
    breaks: &[state_ignores_gray, draw_ignores_gray],
};
