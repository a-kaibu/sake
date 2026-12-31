//! 検索の模様 (`*`・`?` など) の照合。

use sake_host::fold_code_point;
use sake_num::{Absent, OrAbsent as _};
use sake_text::{CodePoint, Wtf8};

/// 型紙と名前の符号点の並び (よくある長さの名前は置き場を確保しない)。
pub(super) type Short<T> = smallvec::SmallVec<[T; 64]>;

/// 型紙の一文字 (Windows の FindFirstFile が NT の型紙へ変えたもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Glob {
    /// 普通の符号点 (大文字と小文字を区別しない)。
    Char(CodePoint),
    /// `*`: 何文字でも。
    Star,
    /// `*` の後が `.` (DOS_STAR): 名前の最後の `.` の手前までの何文字でも。
    DosStar,
    /// `?` (DOS_QM): 一文字。`.` か名前の終わりでは 0 文字。
    DosQm,
    /// `?`・`*` の前の `.` (DOS_DOT): `.` か、名前の終わりの 0 文字。
    DosDot,
}

/// 型紙 `pattern` を NT の型紙にする (`*.*` は `*`、`?` は DOS_QM、`?`・`*` の前の `.` は DOS_DOT、`.` の前の `*` は DOS_STAR)。
///
/// # 契約
/// - 後: 各々の文字を変えた型紙 @test(dos_wildcards_match_like_windows)
pub(super) fn globs(pattern: &Wtf8) -> Short<Glob> {
    let codes: Short<CodePoint> = pattern.codes().collect();
    if codes.iter().map(|code| code.ascii()).eq([Some(b'*'), Some(b'.'), Some(b'*')]) {
        return core::iter::once(Glob::Star).collect();
    }
    let mut out = Short::with_capacity(codes.len());
    for (at, code) in codes.iter().enumerate() {
        let next = codes.get(at.saturating_add(1)).and_then(|next| next.ascii());
        out.push(match (code.ascii(), next) {
            (Some(b'?'), _) => Glob::DosQm,
            (Some(b'.'), Some(b'?' | b'*')) => Glob::DosDot,
            (Some(b'*'), Some(b'.')) => Glob::DosStar,
            (Some(b'*'), _) => Glob::Star,
            (_, _) => Glob::Char(*code),
        });
    }
    out
}

/// 符号点が ASCII の `byte` か。
///
/// # 契約
/// - 後: ASCII の文字 `byte` の符号点なら真 @test(dos_wildcards_match_like_windows)
pub(super) fn is_ascii(code: CodePoint, byte: u8) -> bool {
    code.ascii() == Some(byte)
}

/// NT の型紙 `globs` が名前 `name` (符号点の並び) に合うか。
///
/// # 契約
/// - 後: 各々の型紙の文字の決まりで名前の全てに合えば真 (普通の符号点は名前の照合の大文字の表 [`fold_code_point`] で比べる) @test(dos_wildcards_match_like_windows)
pub(super) fn glob_matches(globs: &[Glob], name: &[CodePoint]) -> bool {
    let Some((first, rest)) = globs.split_first() else { return name.is_empty() };
    match first {
        Glob::Star => (0..=name.len()).any(|at| glob_matches(rest, name.get(at..).absent_default(Absent::PastEnd))),
        Glob::DosStar => {
            let limit = name.iter().rposition(|code| is_ascii(*code, b'.')).absent(Absent::NotFound, name.len());
            (0..=limit).any(|at| glob_matches(rest, name.get(at..).absent_default(Absent::PastEnd)))
        }
        Glob::DosQm => match name.split_first() {
            None => glob_matches(rest, name),
            Some((code, _)) if is_ascii(*code, b'.') => glob_matches(rest, name),
            Some((_, after)) => glob_matches(rest, after),
        },
        Glob::DosDot => match name.split_first() {
            None => glob_matches(rest, name),
            Some((code, after)) if is_ascii(*code, b'.') => glob_matches(rest, after),
            Some(_) => false,
        },
        Glob::Char(c) => match name.split_first() {
            Some((got, after)) => fold_code_point(*got) == fold_code_point(*c) && glob_matches(rest, after),
            None => false,
        },
    }
}

/// FindFirstFileA の型紙 `pattern` が名前 `name` に合うか。
///
/// # 契約
/// - 後: 型紙を NT の型紙にして名前に合えば真 (guest/findfile.golden の all・txt・five・dotted・none) @test(dos_wildcards_match_like_windows)
#[must_use]
pub fn matches(pattern: &Wtf8, name: &Wtf8) -> bool {
    let name: Short<CodePoint> = name.codes().collect();
    glob_matches(&globs(pattern), &name)
}
