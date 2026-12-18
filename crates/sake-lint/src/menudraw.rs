//! メニューの行の描画と枠の変化で、Windows 実機が覚えている状態を写す。WM_UAHINITMENU・WM_UAHDRAWMENU・
//! WM_UAHDRAWMENUITEM の旗はメニューの `bar` (並べたか・活性でない色か) から作り、並べたら覚える。位置で消した
//! メニューを付けたウィンドウは並べた長方形を忘れる。WM_GETICON はウィンドウで最初の枠の変化の時だけ送る。
//! DestroyWindow は WM_UAHDESTROYWINDOW の前に最後のエラーを 0 にし、前面の後ろの活性のウィンドウを壊すときは
//! フォーカスだけを外す。
//!
//! Windows 実機 (guest/showframed.golden・menuicon.golden・killmenu.golden・createerr.golden): 旗は並べる前 0x200、
//! 並べた後 0xa00、活性でない色で 0x10 を足す。WM_GETICON は二度目の DrawMenuBar では来ない。消した後の
//! GetMenuItemRect は並べ直すまで失敗する。
//!
//! 意味は試験 `sake::showframed`・`sake::menuicon`・`sake::killmenu`・`sake::createerr` が Windows 実機の結果と比べる。

use crate::pinned::body;
use crate::{Repo, Report, Rule};

/// メニューの行。
const MENU: &str = "crates/sake/src/win/user32/menu/mod.rs";
/// メニューを消す関数。
const MENUS: &str = "crates/sake/src/win/user32/menu/system.rs";
/// 枠を変える関数。
const SETMENU: &str = "crates/sake/src/win/user32/menu/set.rs";
/// 作成と破棄。
const API: &str = "crates/sake/src/win/user32/api.rs";
/// 並べたことを覚える行。
const LAID_OUT: &str = "menu.bar.laid_out = true;";
/// 項目を描く旗をメニューから作る行。
const ITEM_FLAGS: &str = "words[14] = menu.bar.flags();";
/// 位置で消したら並べた長方形を忘れる行。
const FORGET: &str = "forget_layout(win, menu);";
/// ウィンドウで最初の枠の変化を覚える行。
const WINDOW_FIRST: &str = "core::mem::replace(&mut window.frame_changed, true)";
/// 壊し始めに最後のエラーを 0 にする行。
const DESTROY_ZERO: &str = "win.set_last_error(env, at.thread, WinError::SUCCESS)?;";
/// 前面の後ろのウィンドウのフォーカスだけを外す行。
const DROP_FOCUS: &str = "steps.push(Step::DropFocus);";

/// 描く旗はメニューの状態から作り、消したら並べ直させ、WM_GETICON は最初の枠の変化だけ、破棄は最後のエラーを 0 にする。
pub fn menu_draw(repo: &Repo, report: &mut Report) {
    let menu = repo.text(MENU);
    if !body(menu, "calc_size").contains(LAID_OUT) {
        report.add(MENU, 1, "calc_size がメニューの行を並べたこと (bar.laid_out) を覚えない (並べた後の旗は 0xa00)");
    }
    if !body(menu, "draw_item_bytes").contains(ITEM_FLAGS) {
        report.add(MENU, 1, "draw_item_bytes の旗がメニューの状態 (bar.flags) から作られていない");
    }
    if !body(repo.text(MENUS), "delete_menu").contains(FORGET) {
        report.add(MENUS, 1, "delete_menu が位置で消した後に並べた長方形を忘れない (実機の GetMenuItemRect は並べ直すまで失敗する)");
    }
    if !body(repo.text(SETMENU), "frame_changed").contains(WINDOW_FIRST) {
        report.add(SETMENU, 1, "frame_changed がウィンドウで最初の枠の変化を覚えない (WM_GETICON は最初だけ)");
    }
    let api = repo.text(API);
    let destroy = body(api, "begin_destroy");
    match (destroy.find(DESTROY_ZERO), destroy.find("send(win, Hwnd(hwnd), WM_UAHDESTROYWINDOW")) {
        (Some(zero), Some(send)) if zero < send => {}
        _ => report.add(API, 1, "begin_destroy が WM_UAHDESTROYWINDOW の前に最後のエラーを 0 にしない"),
    }
    if !body(api, "hide_steps").contains(DROP_FOCUS) {
        report.add(API, 1, "hide_steps が前面の後ろの活性のウィンドウにも非活性化のメッセージを送る (実機はフォーカスだけを外す)");
    }
}

/// 自己試験: 並べたことを覚えない。
pub(crate) fn forget_laid_out(repo: &mut Repo) {
    repo.edit(MENU, |text| text.replacen(LAID_OUT, "", 1));
}

/// 自己試験: 項目の旗を決め打ちにする。
pub(crate) fn fixed_item_flags(repo: &mut Repo) {
    repo.edit(MENU, |text| text.replacen(ITEM_FLAGS, "words[14] = 0xa00;", 1));
}

/// 自己試験: 消しても長方形を忘れない。
pub(crate) fn keep_layout(repo: &mut Repo) {
    repo.edit(MENUS, |text| text.replacen(FORGET, "", 1));
}

/// 自己試験: 枠の変化ごとに WM_GETICON を送る。
pub(crate) fn every_geticon(repo: &mut Repo) {
    repo.edit(SETMENU, |text| text.replacen(WINDOW_FIRST, "true", 1));
}

/// 自己試験: 壊すときに最後のエラーを変えない。
pub(crate) fn destroy_keeps_error(repo: &mut Repo) {
    repo.edit(API, |text| text.replacen(&format!("    {DESTROY_ZERO}\n    send(win, Hwnd(hwnd), WM_UAHDESTROYWINDOW"), "    send(win, Hwnd(hwnd), WM_UAHDESTROYWINDOW", 1));
}

/// 自己試験: 前面の後ろでも非活性化を送る。
pub(crate) fn always_deactivate(repo: &mut Repo) {
    repo.edit(API, |text| text.replacen(DROP_FOCUS, "", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "menu-draw",
    kind: crate::Kind::Pin,
    about: "メニューの行を描く旗は並べたか・活性でない色かのメニューの状態から作り、位置で消すと並べ直させ、WM_GETICON はウィンドウで最初の枠の変化だけ、DestroyWindow は WM_UAHDESTROYWINDOW の前に最後のエラーを 0 にして前面の後ろのウィンドウのフォーカスだけを外す (Windows 実機 guest/showframed・menuicon・killmenu・createerr)",
    check: menu_draw,
    breaks: &[forget_laid_out, fixed_item_flags, keep_layout, every_geticon, destroy_keeps_error, always_deactivate],
};
