//! アトムの決まりは Windows 実機 (guest/atoms.golden) の通りに保つ。
//!
//! 前は "#0" を MAKEINTATOM(0) と同じに扱い、最後のエラーを変えずに 0 を返していた (実機は ERROR_INVALID_PARAMETER)。
//! また、プロパティの名前のアトムの参照の数は、壊したウィンドウの分を戻さないと表に残り続ける (実機は名前で付けた
//! プロパティごとに一つ減らす)。
//!
//! - atoms.rs の classify は "#" と数字の 0 を ERROR_INVALID_PARAMETER にする (`Named::Null` のまま返さない)。
//! - 消した番号は後に消したものから使い直す (`self.free.last()` と `self.free.pop()`、先頭から取る `remove(0)` は無い)。
//! - ウィンドウを壊すとき (DestroyWindow の最後とスレッドの終わり) に release_props でプロパティのアトムを戻す。

use crate::{Repo, Report, Rule};

const ATOMS_RS: &str = "crates/sake/src/win/kernel32/atoms.rs";
const USER_API_RS: &str = "crates/sake/src/win/user32/api.rs";
const CALLS_RS: &str = "crates/sake/src/win/calls.rs";

/// "#0" を誤りにする行。
const ZERO_FAILS: &str = "Named::Null => Ok(Named::Fail(WinError::INVALID_PARAMETER)),";
/// 後に消した番号から使い直す行。
const LIFO: &str = "self.free.last()";
/// 壊したウィンドウのプロパティを戻す行。
const DESTROY_RELEASE: &str = "super::atoms::release_props(win, &window.props);";
const EXIT_RELEASE: &str = "super::user32::atoms::release_props(self, &props);";

/// アトムの決まりを保つ。
pub fn atom_refs(repo: &Repo, report: &mut Report) {
    let atoms = repo.text(ATOMS_RS);
    if !atoms.contains(ZERO_FAILS) {
        report.add(ATOMS_RS, 1, "\"#0\" を ERROR_INVALID_PARAMETER にしない (実機は MAKEINTATOM(0) と違い誤り)");
    }
    if !atoms.contains(LIFO) {
        report.add(ATOMS_RS, 1, "消した番号を後に消したものから使い直さない (実機は後入れ先出し)");
    }
    for (at, line) in atoms.lines().enumerate() {
        if line.contains("self.free.remove(0)") {
            report.add(ATOMS_RS, at.saturating_add(1), "消した番号を先に消したものから使い直す (実機は後入れ先出し)");
        }
    }
    if !repo.text(USER_API_RS).contains(DESTROY_RELEASE) {
        report.add(USER_API_RS, 1, "DestroyWindow が名前で付けたプロパティのアトムの参照の数を戻さない");
    }
    if !repo.text(CALLS_RS).contains(EXIT_RELEASE) {
        report.add(CALLS_RS, 1, "スレッドの終わりで壊したウィンドウの、名前で付けたプロパティのアトムの参照の数を戻さない");
    }
}

/// 自己試験: "#0" を MAKEINTATOM(0) と同じにする。
fn zero_is_null(repo: &mut Repo) {
    repo.edit(ATOMS_RS, |text| text.replace(ZERO_FAILS, "Named::Null => Ok(Named::Null),"));
}

/// 自己試験: 先に消した番号から使い直す。
fn first_in_first_out(repo: &mut Repo) {
    repo.edit(ATOMS_RS, |text| text.replace(LIFO, "self.free.first()").replace("self.free.pop();", "self.free.remove(0);"));
}

/// 自己試験: 壊したウィンドウのプロパティを戻さない。
fn leak_on_destroy(repo: &mut Repo) {
    repo.edit(USER_API_RS, |text| text.replace(DESTROY_RELEASE, ""));
}

/// 自己試験: スレッドの終わりでプロパティを戻さない。
fn leak_on_exit(repo: &mut Repo) {
    repo.edit(CALLS_RS, |text| text.replace(EXIT_RELEASE, ""));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 4] = [zero_is_null, first_in_first_out, leak_on_destroy, leak_on_exit];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "atom-refs",
    kind: crate::Kind::Pin,
    about: "アトムは \"#0\" を誤りにし、消した番号を後入れ先出しで使い直し、壊したウィンドウのプロパティの参照の数を戻す",
    check: atom_refs,
    breaks: &BREAKS,
};
