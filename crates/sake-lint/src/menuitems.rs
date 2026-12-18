//! メニューの項目を番号で探す (MF_BYCOMMAND) ときは、どの関数も [`Menus::find_command`] を通す。
//!
//! Windows 実機 (guest/menustate.golden) は番号で探すとき、位置の順に見てサブメニューの項目はその中 (入れ子も) を先に
//! 探す: NScripter が印を変える項目はどれもポップアップの中にあり、同じ番号がポップアップの中と後の最上段にあれば
//! ポップアップの中の項目が変わる (dup の行)。最上段だけを `Target::Command(id)` と比べて探すと、入れ子の項目が
//! 見つからない (ERROR_MENU_ITEM_NOT_FOUND) か、違う項目を変える。
//!
//! 意味は試験 `sake::menustate menustate::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use crate::pinned::body;
use crate::{Repo, Report, Rule};

/// メニューの集まり。
const MENU: &str = "crates/sake/src/win/user32/menu/mod.rs";
/// サブメニューへ先に入る行。
const DESCEND: &str = "Target::Popup(sub) => pending.push((sub, 0)),";
/// 位置の順に次の項目へ進む行 (サブメニューより先に積む)。
const NEXT: &str = "pending.push((at, index.saturating_add(1)));";
/// `find_command` の中で番号を比べる行。
const COMPARE: &str = "Target::Command(found) if found == id => return Some(Some((at, index))),";

/// 番号で探すのは `find_command` だけで、サブメニューの中を先に探す。
pub fn menu_by_command(repo: &Repo, report: &mut Report) {
    let find = body(repo.text(MENU), "find_command");
    let (Some(next), Some(descend)) = (find.find(NEXT), find.find(DESCEND)) else {
        report.add(MENU, 1, "Menus::find_command がサブメニューの中を探していない");
        return;
    };
    if !find.contains(COMPARE) {
        report.add(MENU, 1, "Menus::find_command が番号を比べていない");
    }
    if next > descend {
        report.add(MENU, 1, "Menus::find_command が次の項目をサブメニューより後に積んでいる (サブメニューの中が後回しになる)");
    }
    for (path, text) in repo.under("crates/sake/src/win/", ".rs") {
        for (number, line) in text.lines().enumerate() {
            let guarded = line.contains("Target::Command(") && line.contains(" if ");
            if line.contains("== Target::Command(") || (guarded && line.trim() != COMPARE) {
                report.add(path, number.saturating_add(1), "メニューの項目を番号と直に比べている (Menus::find_command を使う)");
            }
        }
    }
}

/// 自己試験: サブメニューへ入らない。
pub(crate) fn flat(repo: &mut Repo) {
    repo.edit(MENU, |text| text.replacen(DESCEND, "Target::Popup(_) => {}", 1));
}

/// 自己試験: 最上段だけを番号と比べて探す。
pub(crate) fn direct(repo: &mut Repo) {
    repo.edit(MENU, |text| text.replacen("let Some((owner, at)) = self.find_command(handle, id)? else {", "let Some((owner, at)) = self.menus.get(&handle)?.items.iter().position(|item| item.target == Target::Command(id)).map(|at| (handle, at)) else {", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "menu-by-command",
    kind: crate::Kind::Pin,
    about: "メニューの項目を番号で探すのは Menus::find_command だけで、位置の順にサブメニューの中を先に探す (Windows 実機 guest/menustate)",
    check: menu_by_command,
    breaks: &[flat, direct],
};
