//! 名前付きのパイプの名前の読み方 (Windows 実機 guest/npname.golden の name.*・spelled.*)。
//!
//! `\\.\` (区切りは `\` か `/`) の名前は、`.` と空の部分を除き `..` で一つ戻し、終わりの点と空白を捨てる。`\\?\` の名前は書いたまま読む。

use sake_num::{Absent, OrAbsent as _};

use crate::host::{FoldedPath, HostPath};
use crate::text::Wtf8;
use crate::win::cases::Kernel32Case;
use crate::win::kernel32::path::{BACKSLASH, COLON, DOT, PathError, SPACE, ascii_eq, is_device, separator};

/// `?` の UTF-16 の単位。
const QUESTION: u16 = 0x3F;

/// 名前の指す所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// `\\.\pipe\` の下の名前 (大文字と小文字の違いを除いたもの)。
    Pipe(FoldedPath),
    /// `\\localhost\pipe\` の下の名前。開くことはできるが、作ることはできない。
    Host(FoldedPath),
    /// パイプの入れ物そのもの (`\\.\pipe`・`\\.\pipe\`)。区切りで終わるか。
    Root(bool),
    /// パイプでない装置。後ろに続く名前があるか。
    Device(bool),
    /// 装置の名前空間の外の名前。
    Elsewhere,
}

/// 名前 `text` の指す所。
///
/// # 契約
/// - 拒む: 途中の部分が点か空白で終わる名前と、パイプの他の、コロンを含むか DOS の装置の名前で始まる装置は測っていない
/// - 後: 装置の名前空間なら、最初の部分が `pipe` かで分ける。`\\localhost\pipe\` の下は [`Place::Host`]、他は [`Place::Elsewhere`] @test(pipe_names_read_like_windows) @test(sake::guests npname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの単位の列でも (分けて比べるだけ)
pub(super) fn place(text: &[u16]) -> Result<Place, PathError> {
    let doubled = text.first().copied().is_some_and(separator) && text.get(1).copied().is_some_and(separator);
    if !doubled {
        return Ok(Place::Elsewhere);
    }
    let marked = text.get(3).copied().is_some_and(separator);
    if exact(text) {
        return device(&spread(text.get(4..).absent_default(Absent::PastEnd), true));
    }
    match text.get(2) {
        Some(&(DOT | QUESTION)) if marked => device(&folded_parts(text.get(4..).absent_default(Absent::PastEnd))?),
        _ => {
            let parts = folded_parts(text.get(2..).absent_default(Absent::PastEnd))?;
            Ok(match parts.split_first() {
                Some((host, rest)) if ascii_eq(host, b"localhost") => match device(rest)? {
                    Place::Pipe(name) => Place::Host(name),
                    Place::Host(_) | Place::Root(_) | Place::Device(_) | Place::Elsewhere => Place::Elsewhere,
                },
                Some(_) | None => Place::Elsewhere,
            })
        }
    }
}

/// `\\?\` で始まる、書いたまま読む名前か。
///
/// # 契約
/// - 後: 4 文字の頭が区切りも含めて `\\?\` か @test(pipe_names_read_like_windows)
///
/// 篩型で絞らない: 名前はどの単位の列でも (頭を比べるだけ)
pub(super) fn exact(text: &[u16]) -> bool {
    text.get(..4) == Some(&[BACKSLASH, BACKSLASH, QUESTION, BACKSLASH])
}

/// WaitNamedPipe の名前の指す所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Waited {
    /// パイプの名前。
    Pipe(FoldedPath),
    /// `\\.\pipe\` で終わる、名前の空いたもの。
    Nameless,
    /// パイプの下でない名前。
    Elsewhere,
}

/// WaitNamedPipe の名前 `text` の指す所。CreateFile と違い、`/` を `\` と読む他は書いたまま比べる。
///
/// # 契約
/// - 後: `\\.\pipe\` か `\\localhost\pipe\` の後ろの、`.` も `..` も終わりの点と空白も残した名前 (直後の重ねた区切りは一つ除く) @test(waited_names_read_as_written) @test(sake::guests npopen::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの単位の列でも (分けて比べるだけ)
pub(super) fn waited(text: &[u16]) -> Waited {
    let parts = spread(text, false);
    let Some((head, rest)) = parts.split_at_checked(4) else { return Waited::Elsewhere };
    let [before, slash, host, pipes] = head else { return Waited::Elsewhere };
    let here = host.as_slice() == [DOT] || ascii_eq(host, b"localhost");
    if !before.is_empty() || !slash.is_empty() || !here || !ascii_eq(pipes, b"pipe") {
        return Waited::Elsewhere;
    }
    match rest {
        [] => Waited::Elsewhere,
        [only] if only.is_empty() => Waited::Nameless,
        names => {
            // `pipe\` の直後の区切りを一つ重ねた名前は、重ねない名前と同じ。
            let names = match names.split_first() {
                Some((first, more)) if first.is_empty() => more,
                Some(_) | None => names,
            };
            Waited::Pipe(HostPath::new(names.iter().map(|part| Wtf8::from_units(part)).collect()).folded())
        }
    }
}

/// `text` を区切りで分ける。`exact` なら `/` は区切りでない。
///
/// # 契約
/// - 後: 部分をつなぐと区切りを除いた `text` になる @test(pipe_names_read_like_windows)
///
/// 篩型で絞らない: 名前はどの単位の列でも (分けて比べるだけ)
fn spread(text: &[u16], exact: bool) -> Vec<Vec<u16>> {
    let mut parts = Vec::new();
    let mut part = Vec::new();
    for unit in text {
        if *unit == BACKSLASH || !exact && separator(*unit) {
            parts.push(core::mem::take(&mut part));
        } else {
            part.push(*unit);
        }
    }
    parts.push(part);
    parts
}

/// `text` の部分。
///
/// # 契約
/// - 拒む: 途中の部分が点か空白で終わる名前は測っていない
/// - 後: `.` と空の部分を除き、`..` で一つ戻し、終わりの点と空白を捨てた部分。区切りで終わる名前の後には空の部分がある @test(pipe_names_read_like_windows)
///
/// 篩型で絞らない: 名前はどの単位の列でも (分けて比べるだけ)
fn folded_parts(text: &[u16]) -> Result<Vec<Vec<u16>>, PathError> {
    let mut parts: Vec<Vec<u16>> = Vec::new();
    let mut open = false;
    let all = spread(text, false);
    let last = all.len().saturating_sub(1);
    for (at, part) in all.into_iter().enumerate() {
        open = false;
        match part.as_slice() {
            [] => open = at == last && !parts.is_empty(),
            [DOT] => {}
            [DOT, DOT] => drop(parts.pop()),
            [.., DOT | SPACE] if at < last => return Err(PathError::Unsupported(Kernel32Case::NameEndsWithDotOrSpace)),
            units => {
                let kept = units.iter().rposition(|unit| !matches!(*unit, DOT | SPACE)).map(|end| end.saturating_add(1)).absent(Absent::NotFound, 0);
                if kept > 0 {
                    parts.push(units.iter().copied().take(kept).collect());
                }
            }
        }
    }
    if open {
        parts.push(Vec::new());
    }
    Ok(parts)
}

/// 装置の名前空間の部分 `parts` の指す所。
///
/// # 契約
/// - 拒む: コロンを含むか DOS の装置の名前で始まる、パイプでない装置は測っていない
/// - 後: 最初の部分が `pipe` なら、続く名前があれば [`Place::Pipe`]、無ければ [`Place::Root`] (区切りで終わるかを添える)。他は [`Place::Device`] @test(pipe_names_read_like_windows)
///
/// 篩型で絞らない: 名前はどの単位の列でも (分けて比べるだけ)
fn device(parts: &[Vec<u16>]) -> Result<Place, PathError> {
    let Some((first, rest)) = parts.split_first() else { return Ok(Place::Device(false)) };
    if ascii_eq(first, b"pipe") {
        return Ok(if rest.iter().all(Vec::is_empty) { Place::Root(!rest.is_empty()) } else { Place::Pipe(HostPath::new(rest.iter().map(|part| Wtf8::from_units(part)).collect()).folded()) });
    }
    if first.contains(&COLON) || is_device(first) {
        return Err(PathError::Unsupported(Kernel32Case::UncOrDeviceNamespace));
    }
    Ok(Place::Device(!rest.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Place {
        place(&text.encode_utf16().collect::<Vec<u16>>()).unwrap()
    }

    fn pipe(parts: &[&str]) -> Place {
        Place::Pipe(HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect()).folded())
    }

    #[test]
    fn waited_names_read_as_written() {
        let read = |text: &str| waited(&text.encode_utf16().collect::<Vec<u16>>());
        let text = [r"\\.\pipe\SaKe", "//./pipe/sake", r"\\localhost\pipe\sake", r"\\.\pipe\x\..\sake", r"\\.\pipe\sake. ", r"\\.\pipe\a/b", r"\\.\pipe\", r"\\localhost\pipe\", r"\\?\pipe\sake", r"\\.\pipe", r"\\.\sake\two", r"C:\pipe\sake", ""];
        let named = |joined: &str| Waited::Pipe(HostPath::new(joined.split('|').map(Wtf8::from).collect()).folded());
        let expected = [named("sake"), named("sake"), named("sake"), named("x|..|sake"), named("sake. "), named("a|b"), Waited::Nameless, Waited::Nameless, Waited::Elsewhere, Waited::Elsewhere, Waited::Elsewhere, Waited::Elsewhere, Waited::Elsewhere];
        assert_eq!(text.map(read), expected);
    }

    #[test]
    fn pipe_names_read_like_windows() {
        for text in [r"\\.\pipe\sake", r"\\.\PIPE\SAKE", "//./pipe/sake", r"\\?\pipe\sake", r"\\.\pipe\sake. ", r"\\.\pipe\a\..\sake"] {
            assert_eq!(at(text), pipe(&["sake"]), "{text}");
        }
        let folded: [(&str, &[&str]); 6] = [(r"\\.\pipe\SaKe/TwO", &["sake", "two"]), (r"\\.\pipe\a\.\\sake", &["a", "sake"]), (r"\\.\pipe\sake\", &["sake", ""]), (r"\\?\pipe\sake/two", &["sake/two"]), (r"\\?\pipe\sake. ", &["sake. "]), (r"\\?\pipe\a\..\sake", &["a", "..", "sake"])];
        for (text, parts) in folded {
            assert_eq!(at(text), pipe(parts), "{text}");
        }
        assert!(matches!(at(r"\\localhost\pipe\sake"), Place::Host(_)));
        for (text, tail) in [(r"\\.\pipe", false), (r"\\.\pipe\", true)] {
            assert_eq!(at(text), Place::Root(tail), "{text}");
        }
        assert_eq!(at(r"\\.\sake\two"), Place::Device(true));
        assert_eq!(at(r"\\.\pipes\sake"), Place::Device(true));
        assert_eq!(at(r"\\.\sake"), Place::Device(false));
        for text in ["sake.pipe", r"C:\sake", r"\sake", r"\\other\pipe\sake", r"\\", ""] {
            assert_eq!(at(text), Place::Elsewhere, "{text}");
        }
        for text in [r"\\.\C:\sake", r"\\.\pipe\a.\sake"] {
            assert!(place(&text.encode_utf16().collect::<Vec<u16>>()).is_err(), "{text}");
        }
    }
}
