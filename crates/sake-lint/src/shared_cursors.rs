//! 資源のカーソルは Windows 実機 (guest/rescursor.golden) の通りに共有する。
//!
//! 前は資源のディレクトリのあるモジュールの LoadCursorA を扱わなかった。実機は成功で最後のエラーを 0 にし、
//! (モジュール, 名前) ごとに同じハンドルを返し、DestroyCursor は今のカーソルでも TRUE を返して消さない。
//!
//! - rescursor.rs は見つけたカーソル (前に作ったものも新しいものも) を `WinError::SUCCESS` で返す。
//! - cursor.rs の DestroyCursor は資源の共有のカーソルを消さない (`rescursor::is_loaded`)。
//! - カーソルのハンドルは `Cursors::insert` だけが振る (cursor.rs の外で `cursors.cursors.insert(` を書かない)。
//! - 資源のアイコン (guest/resicon.golden) も (モジュール, 名前) ごとに共有し、ハンドルは `Cursors::insert_icon` だけが
//!   カーソルと同じ並びで振る (`cursors.icons.insert(` を cursor.rs の外で書かない)。DestroyIcon は消さない
//!   (`rescursor::is_loaded_icon`)。

use crate::{Repo, Report, Rule};

const RESCURSOR_RS: &str = "crates/sake/src/win/user32/rescursor.rs";
const CURSOR_RS: &str = "crates/sake/src/win/user32/cursor.rs";

/// 前に作った共有のカーソルを返す行と、新しく作ったものを返す行。
const AGAIN: &str = "return win.fail(env, at.thread, WinError::SUCCESS, handle.0);";
const FRESH: &str = "    win.fail(env, at.thread, WinError::SUCCESS, handle.0)\n}";
/// DestroyCursor が共有のカーソルを残す行。
const KEEP: &str = "if super::icons::is_shared_cursor(handle) || super::rescursor::is_loaded(win, handle) {";
/// DestroyIcon が資源のアイコンを残す行。
const KEEP_ICON: &str = "if shared_kind(Hcursor(icon)) == Some(Kind::Icon) || super::rescursor::is_loaded_icon(win, Hcursor(icon)) {";
const ICONS_RS: &str = "crates/sake/src/win/user32/icons.rs";

/// 資源のカーソルを共有する。
pub fn shared_cursors(repo: &Repo, report: &mut Report) {
    let rescursor = repo.text(RESCURSOR_RS).replace("\r\n", "\n");
    if !rescursor.contains(AGAIN) || !rescursor.contains(FRESH) {
        report.add(RESCURSOR_RS, 1, "資源のカーソルの LoadCursorA が成功で最後のエラーを 0 にしない (実機は 0)");
    }
    if !repo.text(CURSOR_RS).contains(KEEP) {
        report.add(CURSOR_RS, 1, "DestroyCursor が資源の共有のカーソルを消す (実機は TRUE を返して残す)");
    }
    if !repo.text(ICONS_RS).contains(KEEP_ICON) {
        report.add(ICONS_RS, 1, "DestroyIcon が資源の共有のアイコンを消す (実機は TRUE を返して残す)");
    }
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        if path == CURSOR_RS {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if line.contains("cursors.cursors.insert(") {
                report.add(path, at.saturating_add(1), "カーソルのハンドルを Cursors::insert の外で振る");
            }
            if line.contains("cursors.icons.insert(") {
                report.add(path, at.saturating_add(1), "資源のアイコンのハンドルを Cursors::insert_icon の外で振る (カーソルと重なりうる)");
            }
        }
    }
}

/// 自己試験: 前に作ったカーソルを最後のエラーを変えずに返す。
fn keeps_error(repo: &mut Repo) {
    repo.edit(RESCURSOR_RS, |text| text.replace(AGAIN, "return Ok(Reply::Return(handle.0));"));
}

/// 自己試験: 共有のカーソルを消す。
fn destroys_shared(repo: &mut Repo) {
    repo.edit(CURSOR_RS, |text| text.replace(KEEP, "if super::icons::is_shared_cursor(handle) {"));
}

/// 自己試験: ハンドルを別に振る。
fn own_handles(repo: &mut Repo) {
    repo.append(RESCURSOR_RS, "\nfn _put(win: &mut Windows, cursor: Cursor) { win.user32.cursors.cursors.insert(Hcursor(1), cursor); }\n");
}

/// 自己試験: 資源のアイコンを DestroyIcon で消すものにする。
fn destroys_icon(repo: &mut Repo) {
    repo.edit(ICONS_RS, |text| text.replace(KEEP_ICON, "if shared_kind(Hcursor(icon)) == Some(Kind::Icon) {"));
}

/// 自己試験: 資源のアイコンのハンドルを別に振る。
fn own_icon_handles(repo: &mut Repo) {
    repo.append(RESCURSOR_RS, "\nfn _icon(win: &mut Windows, key: Key) { win.user32.cursors.icons.insert((0, key), Hcursor(1)); }\n");
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 5] = [keeps_error, destroys_shared, own_handles, destroys_icon, own_icon_handles];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "shared-cursors",
    kind: crate::Kind::Pin,
    about: "資源のカーソルとアイコンは成功で最後のエラーを 0 にして (モジュール, 名前) ごとに共有し (ハンドルは Cursors の一つの並び)、DestroyCursor・DestroyIcon で消さない",
    check: shared_cursors,
    breaks: &BREAKS,
};
