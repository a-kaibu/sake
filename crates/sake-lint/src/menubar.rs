//! メニューの行を並べ直すとき (SetMenu・DrawMenuBar・メニューつきの WM_NCCALCSIZE)、WM_UAHMEASUREMENUITEM は計って
//! いない最上段の項目だけに送り、SetMenuItemInfoA は変えた項目を計っていないことにする。枠を変える WM_NCCALCSIZE は
//! まだ送っていない WM_SIZE と WM_MOVE を送ったことにしない。
//!
//! Windows 実機 (guest/setmenu.golden・setmenuerr.golden): 一度計ったメニューを並べ直すと WM_UAHINITMENU だけを送り、
//! 最上段の項目の印を変えた後はその一つだけを計り直す。項目を計ると最後のエラーが 0 になるので、計る数を誤ると
//! メッセージの列も最後のエラーも違う。WM_CREATE の中の SetMenu の後、CreateWindowExA は WM_SIZE と WM_MOVE を
//! 送らない (NScripter の起動)。
//!
//! 意味は試験 `sake::setmenu setmenu::the_default_host_matches_windows` と `sake::setmenuerr` が Windows 実機の結果と比べる。

use crate::accel::body;
use crate::{Repo, Report, Rule};

/// メニューの行。
const MENU: &str = "crates/sake/src/win/user/menu.rs";
/// 項目の印。
const STATE: &str = "crates/sake/src/win/user/menustate.rs";
/// 送るメッセージの列。
const SEQ: &str = "crates/sake/src/win/user/seq.rs";
/// ウィンドウのメニューを替える関数。
const SETMENU: &str = "crates/sake/src/win/user/setmenu.rs";
/// 計っていない項目だけを計る行。
const ONLY_UNMEASURED: &str = ".enumerate().filter(|(_, (item, _))| !item.measured) {";
/// 変えた項目を計っていないことにする行。
const FORGET: &str = "entry.measured = false;";
/// 枠を変える WM_NCCALCSIZE は WM_SIZE を送ったことにしない行。
const KEEP_PENDING: &str = "if matches!(sent.check, Check::CalcSize(_)) {";

/// 計っていない項目だけを計り、印を変えた項目を計り直し、枠を変える列は WM_SIZE の保留を消さない。
pub fn menu_remeasure(repo: &Repo, report: &mut Report) {
    if !body(repo.text(MENU), "calc_size").contains(ONLY_UNMEASURED) {
        report.add(MENU, 1, "calc_size が計った項目にも WM_UAHMEASUREMENUITEM を送る");
    }
    if !body(repo.text(STATE), "set_menu_item_info_a").contains(FORGET) {
        report.add(STATE, 1, "SetMenuItemInfoA が変えた項目を計っていないことにしない");
    }
    if !body(repo.text(SEQ), "returned").contains(KEEP_PENDING) {
        report.add(SEQ, 1, "枠を変える WM_NCCALCSIZE (Check::Framed) が WM_SIZE と WM_MOVE の保留を消す");
    }
    let setmenu = repo.text(SETMENU);
    for name in ["set_menu", "draw_menu_bar"] {
        if !body(setmenu, name).contains("frame_changed(win, env, at, ") {
            report.add(SETMENU, 1, format!("{name} が枠を変える列 (frame_changed) を通らない"));
        }
    }
    if !body(setmenu, "frame_changed").contains("Check::Framed(hwnd)") {
        report.add(SETMENU, 1, "frame_changed の WM_NCCALCSIZE が Check::Framed でない");
    }
}

/// 自己試験: 計った項目も計る。
pub(crate) fn measure_all(repo: &mut Repo) {
    repo.edit(MENU, |text| text.replacen(ONLY_UNMEASURED, ".enumerate() {", 1));
}

/// 自己試験: 印を変えても計り直さない。
pub(crate) fn keep_measured(repo: &mut Repo) {
    repo.edit(STATE, |text| text.replacen(FORGET, "", 1));
}

/// 自己試験: 枠を変えても WM_SIZE の保留を消す。
pub(crate) fn clear_pending(repo: &mut Repo) {
    repo.edit(SEQ, |text| text.replacen(KEEP_PENDING, "{", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "menu-remeasure",
    kind: crate::Kind::Pin,
    about: "メニューの行は計っていない最上段の項目だけを計り、SetMenuItemInfoA は変えた項目を計り直させ、SetMenu・DrawMenuBar の枠を変える列は WM_SIZE と WM_MOVE の保留を消さない (Windows 実機 guest/setmenu・setmenuerr)",
    check: menu_remeasure,
    breaks: &[measure_all, keep_measured, clear_pending],
};
