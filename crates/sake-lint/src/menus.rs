//! メニューの行の大きさは Windows 実機で測った表から決め、メニューつきのウィンドウは計るメッセージを送ってから縮め、
//! 壊すウィンドウはメニューも壊す。
//!
//! - 文字の幅・項目の幅と高さは build/menu.rs が guest/menu.golden と guest/menu.rc から作る表 (`menu_table.rs`) だけから引く。
//!   表に無い文字は扱わない (既定の幅を足して並べない)。
//! - WM_NCCALCSIZE の既定の処理は、メニューつきのウィンドウなら `menu::calc_size` (WM_UAHINITMENU・WM_UAHMEASUREMENUITEM を
//!   送る) を通る (Windows 実機は作成の途中でこれらを手続きへ送る。guest/menu.golden の proc msg=0x00000093・0x00000094)。
//! - ウィンドウを忘れる `User::forget` はそのメニューを壊す (guest/menu.golden の .destroy count_after と destroyed.sub)。
//!
//! 意味は試験 `sake::menu menu::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use crate::pinned::body;
use crate::{Repo, Report, Rule};

/// メニューの実装。
const MENU: &str = "crates/sake/src/win/user32/menu/mod.rs";
/// ビルドの script。
const BUILD: &str = "crates/sake/build.rs";
/// 既定の処理。
const DEFPROC: &str = "crates/sake/src/win/user32/defproc.rs";
/// ウィンドウの集まり。
const USER: &str = "crates/sake/src/win/user32/mod.rs";
/// 測った表を取り込む行。
const TABLE: &str = "include!(concat!(env!(\"OUT_DIR\"), \"/menu_table.rs\"));";
/// 表を golden から作る行。
const GENERATE: &str = "menu::generate(&fs::read_to_string(&menu_golden)?";
/// golden の在りか。
const GOLDEN: &str = "guest.join(\"menu.golden\")";
/// 表に無い文字を拒む行。
const REFUSE: &str = "return Err(unsupported(LAYOUT, \"幅を測っていない文字\"));";
/// メニューつきのウィンドウの計る列。
const CALC: &str = "return super::menu::calc_size(win, env, at, hwnd, menu, lparam, rect);";
/// ウィンドウのメニューを壊す行。
const DESTROY: &str = "self.menus.destroy(menu.handle);";

/// メニューの行は測った表から並べ、計るメッセージを送り、壊すウィンドウはメニューも壊す。
pub fn menu_measured(repo: &Repo, report: &mut Report) {
    let menu = repo.text(MENU);
    if !menu.contains(TABLE) {
        report.add(MENU, 1, "メニューの文字の幅の表を guest/menu.golden から作った menu_table.rs から取り込んでいない");
    }
    let width = body(menu, "text_width");
    if !width.contains(REFUSE) || width.contains("unwrap_or") {
        report.add(MENU, 1, "text_width が表に無い文字を拒んでいない (測っていない幅で並べてはいけない)");
    }
    let build = repo.text(BUILD);
    if !build.contains(GOLDEN) || !build.contains(GENERATE) {
        report.add(BUILD, 1, "メニューの表を guest/menu.golden から作っていない");
    }
    if !body(repo.text(DEFPROC), "nc_calc_size").contains(CALC) {
        report.add(DEFPROC, 1, "nc_calc_size がメニューつきのウィンドウで menu::calc_size (WM_UAHINITMENU・WM_UAHMEASUREMENUITEM を送る) を通らない");
    }
    if !body(repo.text(USER), "forget").contains(DESTROY) {
        report.add(USER, 1, "forget がウィンドウのメニューを壊していない (Windows 実機は DestroyWindow でメニューも壊す)");
    }
}

/// 自己試験: 表に無い文字に幅 0 を足す。
pub(crate) fn default_width(repo: &mut Repo) {
    repo.edit(MENU, |text| text.replacen(REFUSE, "continue;", 1));
}

/// 自己試験: 表を手で書く。
pub(crate) fn hand_table(repo: &mut Repo) {
    repo.edit(BUILD, |text| text.replacen(GOLDEN, "guest.join(\"menu.txt\")", 1));
}

/// 自己試験: メニューつきのウィンドウも枠だけ縮める。
pub(crate) fn no_measuring(repo: &mut Repo) {
    repo.edit(DEFPROC, |text| text.replacen(CALC, "let _ = menu;", 1));
}

/// 自己試験: ウィンドウを忘れてもメニューを残す。
pub(crate) fn menu_kept(repo: &mut Repo) {
    repo.edit(USER, |text| text.replacen(DESTROY, "let _ = menu;", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "menu-measured",
    kind: crate::Kind::Pin,
    about: "メニューの行は guest/menu.golden から作った表だけで並べ (表に無い文字は拒む)、メニューつきのウィンドウの WM_NCCALCSIZE は計るメッセージを送り、ウィンドウを忘れるときはメニューも壊す",
    check: menu_measured,
    breaks: &[default_width, hand_table, no_measuring, menu_kept],
};
