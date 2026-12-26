//! SearchTreeForFile のディレクトリの歩き方と、MakeSureDirectoryPathExists の道筋の区切り方 (guest/treefind.golden)。
//!
//! SearchTreeForFile の規則 (Windows 実機):
//! - 根と名前は 260 単位までを持ち、それより長い文字列は空の文字列になる (根が空なら現在のディレクトリを探し、名前が空なら
//!   何も見つからない)。探すのは名前の最後の区切り (`\` か `/`) の後ろだけで、`*`・`?` は型紙になる。
//! - 根は `\` で終わらなければ `\` を足す。ディレクトリと名前をつないで 260 単位を超える所は、一覧を取らずに飛ばす (根が
//!   そうなら、最後のエラーは 0 のまま)。一覧は `*.*` を
//!   つないだ名前の長さの決まり (259 単位まで) で取れなくなり (ERROR_PATH_NOT_FOUND)、つないで 260 単位以上の名前の
//!   ファイルは見つからない。
//! - 各ディレクトリは合うファイルを先に探し、無ければ子のディレクトリを名前の順に深さ優先で歩く。子の一覧が取れなければ
//!   飛ばす。見つからなければ最後のエラーは ERROR_NO_MORE_FILES、根の一覧が取れなければその失敗。

use sake_num::{Absent, OrAbsent as _};

/// 区切り (`\`)。
const BACKSLASH: u16 = 0x5C;
/// もう一つの区切り (`/`)。
const SLASH: u16 = 0x2F;
/// `:`。
const COLON: u16 = 0x3A;
/// `.`。
const DOT: u16 = 0x2E;
/// 空白。
const SPACE: u16 = 0x20;
/// SearchTreeForFile が持てる単位の数。
const HELD: usize = 260;

/// 持てる長さの文字列 (長すぎるものは空になる)。
const fn held(units: &[u16]) -> &[u16] {
    if units.len() > HELD { &[] } else { units }
}

/// 探す名前 (受け取った名前の最後の区切りの後ろ)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted(Vec<u16>);

impl Wanted {
    /// 受け取った名前から。
    ///
    /// # 契約
    /// - 後: 260 単位を超える名前は空、他は最後の `\` か `/` の後ろから終わりの点と空白を除いたもの (`t*.` は `t*` になる) @test(sake::guests treefind::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (切り分けるだけ)
    #[must_use]
    pub fn new(name: &[u16]) -> Wanted {
        let name = held(name);
        let last = name.rsplit(|unit| matches!(*unit, BACKSLASH | SLASH)).next();
        let last = last.absent(Absent::Empty, name);
        let kept = last.iter().rposition(|unit| !matches!(*unit, DOT | SPACE)).map(|at| at.saturating_add(1)).absent(Absent::Empty, 0);
        Wanted(last.get(..kept).absent(Absent::PastEnd, last).to_vec())
    }

    /// 型紙の単位。
    #[must_use]
    pub fn units(&self) -> &[u16] {
        &self.0
    }
}

/// 歩いているディレクトリ (空か、区切りで終わる単位)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dir(Vec<u16>);

impl Dir {
    /// 受け取った根から。
    ///
    /// # 契約
    /// - 後: 260 単位を超える根は空 (現在のディレクトリ)、空でなく `\` で終わらなければ `\` を足す @test(sake::guests treefind::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[must_use]
    pub fn root(root: &[u16]) -> Dir {
        let mut units = held(root).to_vec();
        if units.last().is_some_and(|last| *last != BACKSLASH) {
            units.push(BACKSLASH);
        }
        Dir(units)
    }

    /// 単位の並び。
    #[must_use]
    pub fn units(&self) -> &[u16] {
        &self.0
    }

    /// このディレクトリで `wanted` を探すか (つないだ長さが持てる長さに収まるか)。
    #[must_use]
    pub const fn takes(&self, wanted: &Wanted) -> bool {
        self.0.len().saturating_add(wanted.0.len()) <= HELD
    }

    /// このディレクトリのファイルが `wanted` で見つかるか (つないだ名前が FindFirstFile に渡せる長さか)。
    #[must_use]
    pub const fn reaches(&self, wanted: &Wanted) -> bool {
        self.0.len().saturating_add(wanted.0.len()) < HELD
    }

    /// 中の名前 `name` をつないだ道筋。
    #[must_use]
    pub fn file(&self, name: &[u16]) -> Vec<u16> {
        let mut units = self.0.clone();
        units.extend_from_slice(name);
        units
    }

    /// 子のディレクトリ。
    #[must_use]
    pub fn child(&self, name: &[u16]) -> Dir {
        let mut units = self.file(name);
        units.push(BACKSLASH);
        Dir(units)
    }
}

/// 一覧の一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 名前。
    pub name: Vec<u16>,
    /// ディレクトリか。
    pub directory: bool,
}

/// 歩く木 (記憶域の一覧と名前の合い方)。
pub trait Tree {
    /// 一覧が取れないときのゲストのエラー。
    type Error;
    /// 歩くのをやめる失敗。
    type Stop;

    /// `dir` の中身 (名前の順、`.` と `..` は無い)。
    ///
    /// # Errors
    ///
    /// 内側はゲストのエラー、外側は歩くのをやめる失敗。
    fn list(&mut self, dir: &Dir) -> Result<Result<Vec<Entry>, Self::Error>, Self::Stop>;

    /// ファイルの名前 `name` が型紙 `wanted` に合うか。
    fn matches(&self, wanted: &Wanted, name: &[u16]) -> bool;
}

/// 歩いた結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found<E> {
    /// 見つけた道筋。
    Path(Vec<u16>),
    /// 根を最後まで歩いて無かった。
    Nothing,
    /// 根の一覧が取れなかった。
    Unlisted(E),
    /// 根と名前が長すぎて、一覧を取らなかった。
    Skipped,
}

/// `root` の下から `wanted` に合うファイルを探す。
///
/// # 契約
/// - 後: 合うファイルがあれば、浅い順でなく深さ優先で最初の道筋 (各ディレクトリはファイルが先) @test(walking_finds_a_file_whenever_one_fits)
/// - 失敗: [`Tree::list`] の外側の失敗
///
/// 篩型で絞らない: 深さは長さの決まりで 260 段までになる
///
/// # Errors
///
/// [`Tree::list`] の外側の失敗。
pub fn walk<T: Tree>(tree: &mut T, root: &Dir, wanted: &Wanted) -> Result<Found<T::Error>, T::Stop> {
    if !root.takes(wanted) {
        return Ok(Found::Skipped);
    }
    let entries = match tree.list(root)? {
        Ok(entries) => entries,
        Err(error) => return Ok(Found::Unlisted(error)),
    };
    for entry in &entries {
        if !entry.directory && root.reaches(wanted) && tree.matches(wanted, &entry.name) {
            return Ok(Found::Path(root.file(&entry.name)));
        }
    }
    for entry in &entries {
        if entry.directory {
            match walk(tree, &root.child(&entry.name), wanted)? {
                Found::Path(path) => return Ok(Found::Path(path)),
                Found::Nothing | Found::Unlisted(_) | Found::Skipped => {}
            }
        }
    }
    Ok(Found::Nothing)
}

/// MakeSureDirectoryPathExists が順に作る道筋の長さ (どれも区切り `\` の手前まで)。
///
/// # 契約
/// - 後: `\\サーバー\共有\` と `ドライブ:` (と続く `\`) の後ろの `\` の位置の並び (小さい順)。`/` は区切りでない @test(prefixes_end_at_separators) @test(sake::guests treefind::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[must_use]
pub fn prefixes(path: &[u16]) -> Vec<usize> {
    let start = skipped(path);
    path.iter().enumerate().skip(start).filter_map(|(at, unit)| (*unit == BACKSLASH).then_some(at)).collect()
}

/// 作らずに飛ばす頭の長さ。
fn skipped(path: &[u16]) -> usize {
    if path.starts_with(&[BACKSLASH, BACKSLASH]) {
        // サーバーと共有の名前を、それぞれの後ろの区切りまで飛ばす。
        let mut at: usize = 2;
        for _ in 0..2 {
            let rest = path.get(at..).absent_default(Absent::PastEnd);
            at = match rest.iter().position(|unit| *unit == BACKSLASH) {
                Some(found) => at.saturating_add(found).saturating_add(1),
                None => return path.len(),
            };
        }
        at
    } else if path.get(1) == Some(&COLON) {
        if path.get(2) == Some(&BACKSLASH) { 3 } else { 2 }
    } else {
        0
    }
}

#[cfg(test)]
mod tests;
