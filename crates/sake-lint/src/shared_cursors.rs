//! 資源のカーソルは Windows 実機 (guest/rescursor.golden) の通りに共有する。
//!
//! 前は資源のディレクトリのあるモジュールの LoadCursorA を扱わなかった。実機は成功で最後のエラーを 0 にし、
//! (モジュール, 名前) ごとに同じハンドルを返し、DestroyCursor は今のカーソルでも TRUE を返して消さない。
//!
//! - rescursor.rs は見つけたカーソル (前に作ったものも新しいものも) を `WinError::SUCCESS` で返す。
//! - cursor.rs の DestroyCursor は資源の共有のカーソルを消さない (`rescursor::is_loaded`)。
//! - カーソルのハンドルは `Cursors::insert` だけが振る (cursor.rs の外で `cursors.cursors.insert(` を書かない)。

use crate::{Repo, Report, Rule};

const RESCURSOR_RS: &str = "crates/sake/src/win/user/rescursor.rs";
const CURSOR_RS: &str = "crates/sake/src/win/user/cursor.rs";

/// 前に作った共有のカーソルを返す行と、新しく作ったものを返す行。
const AGAIN: &str = "return win.fail(env, at.thread, WinError::SUCCESS, handle.0);";
const FRESH: &str = "    win.fail(env, at.thread, WinError::SUCCESS, handle.0)\n}";
/// DestroyCursor が共有のカーソルを残す行。
const KEEP: &str = "if super::icons::is_shared_cursor(handle) || super::rescursor::is_loaded(win, handle) {";

/// 資源のカーソルを共有する。
pub fn shared_cursors(repo: &Repo, report: &mut Report) {
    let rescursor = repo.text(RESCURSOR_RS);
    if !rescursor.contains(AGAIN) || !rescursor.contains(FRESH) {
        report.add(RESCURSOR_RS, 1, "資源のカーソルの LoadCursorA が成功で最後のエラーを 0 にしない (実機は 0)");
    }
    if !repo.text(CURSOR_RS).contains(KEEP) {
        report.add(CURSOR_RS, 1, "DestroyCursor が資源の共有のカーソルを消す (実機は TRUE を返して残す)");
    }
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        if path == CURSOR_RS {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if line.contains("cursors.cursors.insert(") {
                report.add(path, at.saturating_add(1), "カーソルのハンドルを Cursors::insert の外で振る");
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
    repo.append(RESCURSOR_RS, "\nfn _put(win: &mut Windows, cursor: Cursor) { win.user.cursors.cursors.insert(Hcursor(1), cursor); }\n");
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 3] = [keeps_error, destroys_shared, own_handles];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "shared-cursors",
    about: "資源のカーソルは成功で最後のエラーを 0 にして (モジュール, 名前) ごとに共有し、DestroyCursor で消さない",
    check: shared_cursors,
    breaks: &BREAKS,
};
