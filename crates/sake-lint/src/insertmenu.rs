//! InsertMenuItemA と GetMenuStringA は Windows 実機 (guest/insertmenu.golden) の通りに振る舞う。
//!
//! - InsertMenuItemA は cch を見ない (名前は最初の NUL まで。cch が短くても 0 でも名前の全て)。
//! - 番号で差し込むとき、無い番号なら渡したメニューの最後に足す (失敗しない)。
//! - メニューの行そのものへ差し込むと並べ方が変わるが測っていないので扱わない。
//! - GetMenuStringA は無い項目でも入れ物の初めに NUL を書く。
//!
//! `insert_menu_item_a`・`get_menu_string_a` がこれらを外さないことを確かめる。意味は試験
//! `sake::insertmenu insertmenu::the_default_host_matches_windows` が実機の結果と比べる。

use crate::accel::body;
use crate::{Repo, Report, Rule};

/// 関数の所。
const INSERT: &str = "crates/sake/src/win/user/insertmenu.rs";
/// cch (最後の語) を読まない形。
const NO_CCH: &str = "let Ok([size, mask, kind, _, id, _, _, _, _, name, _])";
/// 無い番号を渡したメニューの最後にする式。
const APPEND: &str = ".flatten().unwrap_or((menu, usize::MAX))";
/// メニューの行を拒む行。
const BAR: &str = "if is_bar(win, owner) {";
/// 無い項目の NUL を書く行。
const NUL: &str = "write_guest(win, env, at, out, &[0])";

/// 実機の通りの形を外さない。
pub fn insert_menu(repo: &Repo, report: &mut Report) {
    let text = repo.text(INSERT);
    let insert = body(text, "insert_menu_item_a");
    for (needle, what) in [
        (NO_CCH, "insert_menu_item_a が cch を読む (実機は名前を最初の NUL まで読み、cch を見ない)"),
        (APPEND, "insert_menu_item_a が無い番号を渡したメニューの最後に足さない (実機は TRUE で最後に足す)"),
        (BAR, "insert_menu_item_a がメニューの行そのものへの差し込みを拒まない (並べ方は測っていない)"),
    ] {
        if !insert.contains(needle) {
            report.add(INSERT, 1, what);
        }
    }
    if !body(text, "get_menu_string_a").contains(NUL) {
        report.add(INSERT, 1, "get_menu_string_a が無い項目で入れ物の初めに NUL を書かない (実機は書く)");
    }
}

/// 自己試験: cch を読む。
pub(crate) fn reads_cch(repo: &mut Repo) {
    repo.edit(INSERT, |text| text.replacen(NO_CCH, "let Ok([size, mask, kind, _, id, _, _, _, _, name, cch])", 1));
}

/// 自己試験: 無い番号で失敗する。
pub(crate) fn missing_fails(repo: &mut Repo) {
    repo.edit(INSERT, |text| text.replacen("    let (owner, index) = if by_position == FALSE {\n        win.user.menus.find_command(menu, item).flatten().unwrap_or((menu, usize::MAX))", "    let (owner, index) = if by_position == FALSE {\n        win.user.menus.find_command(menu, item).flatten().ok_or(unsupported(API, \"無い番号\"))?", 1));
}

/// 自己試験: メニューの行を拒まない。
pub(crate) fn bar_allowed(repo: &mut Repo) {
    repo.edit(INSERT, |text| text.replacen("    let (owner, index) = if by_position == FALSE {\n        win.user.menus.find_command(menu, item).flatten().unwrap_or((menu, usize::MAX))\n    } else {\n        (menu, crate::guest::host_len(item))\n    };\n    if is_bar(win, owner) {", "    let (owner, index) = if by_position == FALSE {\n        win.user.menus.find_command(menu, item).flatten().unwrap_or((menu, usize::MAX))\n    } else {\n        (menu, crate::guest::host_len(item))\n    };\n    if false {", 1));
}

/// 自己試験: 無い項目で NUL を書かない。
pub(crate) fn no_nul(repo: &mut Repo) {
    repo.edit(INSERT, |text| text.replacen(NUL, "Ok::<Result<(), Reply>, End>(Ok(()))", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "insert-menu",
    about: "InsertMenuItemA は cch を見ず、無い番号は渡したメニューの最後に足し、メニューの行そのものへは差し込まない。GetMenuStringA は無い項目でも NUL を書く (Windows 実機)",
    check: insert_menu,
    breaks: &[reads_cch, missing_fails, bar_allowed, no_nul],
};
