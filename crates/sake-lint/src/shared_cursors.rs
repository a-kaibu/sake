//! 資源のカーソルは Windows 実機 (guest/rescursor.golden) の通りに共有する。
//!
//! 前は資源のディレクトリのあるモジュールの LoadCursorA を扱わなかった。実機は成功で最後のエラーを 0 にし、
//! (モジュール, 名前) ごとに同じハンドルを返し、DestroyCursor は今のカーソルでも TRUE を返して消さない。
//!
//! 成功で最後のエラーを 0 にすること、DestroyCursor・DestroyIcon が資源のものを残すことは docs/guards.toml の試験が守る。
//!
//! - カーソルのハンドルは `Cursors::insert` だけが振る (cursor.rs の外で `cursors.cursors.insert(` を書かない)。
//! - 資源のアイコン (guest/resicon.golden) も (モジュール, 名前) ごとに共有し、ハンドルは `Cursors::insert_icon` だけが
//!   カーソルと同じ並びで振る (`cursors.icons.insert(` を cursor.rs の外で書かない)。

use crate::{Repo, Report, Rule};

const RESCURSOR_RS: &str = "crates/sake/src/win/user32/rescursor.rs";
const CURSOR_RS: &str = "crates/sake/src/win/user32/cursor.rs";

/// 資源のカーソルを共有する。
pub fn shared_cursors(repo: &Repo, report: &mut Report) {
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

/// 自己試験: ハンドルを別に振る。
fn own_handles(repo: &mut Repo) {
    repo.append(RESCURSOR_RS, "\nfn _put(win: &mut Windows, cursor: Cursor) { win.user32.cursors.cursors.insert(Hcursor(1), cursor); }\n");
}

/// 自己試験: 資源のアイコンのハンドルを別に振る。
fn own_icon_handles(repo: &mut Repo) {
    repo.append(RESCURSOR_RS, "\nfn _icon(win: &mut Windows, key: Key) { win.user32.cursors.icons.insert((0, key), Hcursor(1)); }\n");
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 2] = [own_handles, own_icon_handles];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "shared-cursors",
    kind: crate::Kind::Pin,
    about: "資源のカーソルとアイコンは成功で最後のエラーを 0 にして (モジュール, 名前) ごとに共有し (ハンドルは Cursors の一つの並び)、DestroyCursor・DestroyIcon で消さない",
    check: shared_cursors,
    breaks: &BREAKS,
};
