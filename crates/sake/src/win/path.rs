//! Win32 のファイル名から、記憶域の根からの道筋を作る。
//!
//! 扱うのは、現在のディレクトリからの相対名と `C:\` からの絶対名である。名前のバイトは既定の ANSI
//! コードページで読む: 932 では Shift_JIS の文字にし (2 バイト目の 0x5C は区切りでない)、1252 では
//! ASCII だけを扱う。932 の読み方は日本語版 Windows 実機の出力 (guest/sjispath.ja-golden) に合わせる:
//! 変換できない組は MultiByteToWideChar のフラグ無しと同じ U+30FB に置き換え、名前の終わりの先頭の
//! バイトだけの文字は捨てる。
//! ドライブは `C:` だけで、`C:\` が記憶域の根に対応する。相対名と `C:名前` (現在のディレクトリは常に C: に
//! あるので、ドライブごとの現在のディレクトリは現在のディレクトリ) は現在のディレクトリ (SetCurrentDirectoryA で
//! 移る。始めは `C:\`) から読む (guest/curdir.golden)。それ以外の形は、エラーコードが
//! 決まっているものはそれを、決めていないものは対応範囲の外であることを返す。

use crate::host::HostPath;
use crate::run::CodePage;
use crate::win::codepage::cp932::{Encoded, Invalid, decode_one, encode, is_lead};
use crate::win::error::WinError;

/// 名前から道筋を作れなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathError {
    /// ゲストへ返すエラー。
    Guest(WinError),
    /// 対応範囲に無い形。
    Unsupported(&'static str),
}

/// 名前として使えない文字。
///
/// # 契約
/// - 前: なし
/// - 後: `c` が名前に使えない文字 (NUL を含む制御文字、`<>"|?*`) か。NUL はゲストの文字列の終わりなので名前の中には来ないが、切れ端で渡された名前の中の NUL も拒む
const fn forbidden(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{1F}' | '<' | '>' | '"' | '|' | '?' | '*')
}

/// 名前のバイトを、既定の ANSI コードページ `code_page` の文字にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: 1252 で ASCII でないバイトは扱わない
/// - 後: 932 は MultiByteToWideChar(932, 0) と同じ文字の列 (変換できない組は U+30FB) から、終わりの先頭のバイトだけの文字を除いたもの。1252 は ASCII のまま @test(shift_jis_names_decode_like_windows)
fn decode(name: &[u8], code_page: CodePage) -> Result<String, PathError> {
    match code_page {
        CodePage::Western if name.is_ascii() => Ok(name.iter().map(|byte| char::from(*byte)).collect()),
        CodePage::Western => Err(PathError::Unsupported("1252 で ASCII 以外の文字を含む名前")),
        CodePage::Japanese => {
            let mut text = String::with_capacity(name.len());
            let mut rest = name;
            while let Some((first, tail)) = rest.split_first() {
                // 終わりの先頭のバイトだけの文字は、Windows のファイルの関数が捨てる (MultiByteToWideChar は
                // U+30FB にする)。
                if tail.is_empty() && is_lead(*first) {
                    break;
                }
                let (unit, next) = decode_one(*first, tail, Invalid::Replace).map_err(|_| PathError::Unsupported("932 で読めない名前"))?;
                // 932 の表の文字は全て基本多言語面のサロゲートでない文字である。
                text.push(char::from_u32(u32::from(unit)).ok_or(PathError::Unsupported("932 の表のサロゲート"))?);
                rest = next;
            }
            Ok(text)
        }
    }
}

/// 拡張子を除いた名前が、DOS のデバイスの名前か。
///
/// # 契約
/// - 前: なし
/// - 後: 名前が DOS のデバイスの名前 (CON、PRN、AUX、NUL、CONIN$、CONOUT$、COM1-9、LPT1-9。大文字小文字を区別しない) か — 拡張子のある名前は含まない (実機は拡張子つきを普通のファイルとして作る)
pub(crate) fn is_device(part: &str) -> bool {
    // 実機: 拡張子のある名前 (nul.txt・lpt9.txt) はデバイスに行かず普通のファイルになる
    // (devprobe プローブ — 書き込んだバイトが読み返せる)。裸の名前だけがデバイス。
    let stem = part.trim_end_matches(' ');
    const FIXED: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
    if FIXED.iter().any(|name| stem.eq_ignore_ascii_case(name)) {
        return true;
    }
    // 名前は ASCII でない文字も含むので、バイトの位置ではなく文字で切る。
    let (head, digit) = stem.char_indices().nth(3).map_or((stem, ""), |(at, _)| stem.split_at(at));
    (head.eq_ignore_ascii_case("COM") || head.eq_ignore_ascii_case("LPT"))
        && digit.len() == 1
        && digit.bytes().all(|byte| byte.is_ascii_digit() && byte != b'0')
}

/// ANSI 版の関数が受け取る名前の長さの上限 (終わりの 0 を含めない)。
pub const MAX_PATH_CHARS: usize = 259;

/// Win32 のファイル名を解釈する。
///
/// # 契約
/// - 前: なし
/// - 拒む: 文字にして空の名前は PATH_NOT_FOUND、使えない文字は INVALID_NAME、UNC は BAD_NETPATH、`\\?\` は剥がして解決・`\\.\` は FILE_NOT_FOUND、C: 以外のドライブは PATH_NOT_FOUND (ゲストへ返す)。MAX_PATH を超える、`decode` の扱わない、ストリーム、DOS のデバイスの名前は扱わない
/// - 後: `code_page` で文字にし、区切りか `C:\` で始まれば根から、他 (`C:名前` を含む) は現在のディレクトリ `current` から、`.` と空の部分を除き `..` で一つ戻した (根より上へは戻らない)、部分の末尾の点と空白を剥がした (剥がす前の点だけの部分は点の数だけ戻る)、C: の根からの部分の並び @test(names_fold_dots_like_the_model)
/// - 失敗: 何も変えない @test(any_name_is_plain_parts_or_refused)
pub fn resolve(name: &[u8], code_page: CodePage, current: &HostPath) -> Result<HostPath, PathError> {
    let decoded = decode(name, code_page)?;
    if decoded.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    let resolved = resolve_text(&decoded, current);
    if decoded.starts_with("\\\\?\\") {
        return resolved;
    }
    resolved.and_then(check_length)
}

/// 解決した絶対の道筋の長さの縁 (MAX_PATH の会計)。
///
/// # 契約
/// - 前: なし
/// - 拒む: C:\ からの長さがちょうど 259 なら INVALID_NAME、260 以上なら PATH_NOT_FOUND (ゲストへ返す)
/// - 後: 258 以下の道筋はそのまま (guest/pathcases.golden の abs_254-270 — 相対名も現在の
///   ディレクトリを畳んだ絶対の長さで同じ会計とみえる、同 rel_254-260)
/// - 失敗: 何も変えない
fn check_length(path: HostPath) -> Result<HostPath, PathError> {
    // C:\a\b の長さ: 3 (C:\) + 部分の長さの和 + 区切り (部分 - 1)。根だけなら 3。
    let inner: usize = path.parts().iter().map(|part| part.chars().count()).sum();
    let total = if path.parts().is_empty() { 3 } else { 3usize.wrapping_add(inner).wrapping_add(path.parts().len()).wrapping_sub(1) };
    if total == 259 {
        return Err(PathError::Guest(WinError::INVALID_NAME));
    }
    if total >= 260 {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    Ok(path)
}

/// UTF-16 の名前 (W 版の関数) を文字にした `text` を、現在のディレクトリ `current` から解釈する。
///
/// # 契約
/// - 前: なし
/// - 拒む: 空の名前は PATH_NOT_FOUND。他は `resolve` と同じ
/// - 後: `resolve` と同じ部分の並び (A 版の関数は名前を UTF-16 にしてから W 版と同じに読む) @test(sake::widefiles widefiles::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::widefiles widefiles::the_default_host_matches_windows)
pub fn resolve_wide(text: &str, current: &HostPath) -> Result<HostPath, PathError> {
    if text.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    let resolved = resolve_text(text, current);
    // \\?\ の拡張の名前は長さの会計を抜ける (実機の拡張の名前の意味そのもの)。
    if text.starts_with("\\\\?\\") {
        return resolved;
    }
    resolved.and_then(check_length)
}

/// 文字にした空でない名前 `text` を、現在のディレクトリ `current` から解釈する。
///
/// # 契約
/// - 前: なし
/// - 拒む: `resolve` と同じ (使えない文字は INVALID_NAME、UNC、C: 以外のドライブ、ストリーム、点か空白で終わる、DOS のデバイスの名前は扱わない)
/// - 後: `resolve` と同じ部分の並び @test(names_fold_dots_like_the_model)
/// - 失敗: 何も変えない
fn resolve_text(text: &str, current: &HostPath) -> Result<HostPath, PathError> {
    let separator = |c: char| c == '\\' || c == '/';
    if text.starts_with(separator) && text.chars().nth(1).is_some_and(separator) {
        // UNC は ERROR_BAD_NETPATH (guest/pathcases.golden の attr.unc_*)。\\?\C:\... は拡張の
        // 名前で、実機は prefix を剥がして普通に解決する — 剥がして続ける (ただし実機では拡張の
        // 名前では末尾の点・空白の剥がしが効かない — その差は扱わない)。\\.\ はデバイスの
        // 名前空間そのもので、sake は扱わないので問い合わせの失敗 (ERROR_FILE_NOT_FOUND) として返す。
        if text.chars().nth(2) == Some('.') {
            return Err(PathError::Guest(WinError::FILE_NOT_FOUND));
        }
        if text.chars().nth(2) == Some('?') && text.chars().nth(3).is_some_and(separator) {
            let inner = &text[4..];
            if inner.len() >= 3 && inner.as_bytes().get(1) == Some(&b':') && separator(inner.chars().nth(2).unwrap_or(' ')) {
                return resolve_text(inner, current);
            }
            return Err(PathError::Guest(WinError::FILE_NOT_FOUND));
        }
        return Err(PathError::Guest(WinError::BAD_NETPATH));
    }
    // 残りの切れ端の型紙 (`[drive, b':', tail @ ..]`) は Flux が扱えないので、位置で読む。
    let bytes = text.as_bytes();
    let rest = match (bytes.first(), bytes.get(1)) {
        (Some(drive), Some(b':')) if drive.is_ascii_alphabetic() => {
            if !drive.eq_ignore_ascii_case(&b'C') {
                return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
            }
            text.get(2..).unwrap_or_default()
        }
        _ => text,
    };
    let mut parts: Vec<String> = if rest.starts_with(separator) { Vec::new() } else { current.parts().to_vec() };
    for part in rest.split(separator) {
        // 末尾の点と空白は Windows が部分ごとに剥がす (guest/pathcases.golden の attr.dot_*・
        // attr.space_*・attr.dotspace — 剥がした名前で既存のファイルに着く)。点だけの部分 (剥がした
        // 残りが点だけのものも — `.. ` は親、同 attr.dotdot_sp) は点の数だけ上る (`...` は 2 つ上 — 同
        // attr.in_dots3 は pcdir\pcfile.txt に着かず PATH_NOT_FOUND)。空白だけなど空に剥がれる部分は
        // PATH_NOT_FOUND (同 attr.only_spaces)。
        match part {
            "" => {}
            _ => {
                let stripped = part.trim_end_matches(['.', ' ']);
                if stripped.is_empty() {
                    // 全部剥がれた — 先頭が点ならその連なりは航海の部分として残る
                    // (`.. ` は親 — guest/pathcases.golden の attr.dotdot_sp)。空白だけなら
                    // PATH_NOT_FOUND (同 attr.only_spaces)。
                    let dots = part.bytes().take_while(|byte| *byte == b'.').count();
                    if dots > 0 {
                        for _ in 1..dots {
                            parts.pop();
                        }
                        continue;
                    }
                    return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
                }
                if stripped.bytes().all(|byte| byte == b'.') {
                    for _ in 1..stripped.len() {
                        parts.pop();
                    }
                    continue;
                }
                if stripped.chars().any(forbidden) {
                    return Err(PathError::Guest(WinError::INVALID_NAME));
                }
                // 実機は名前の中のコロン (NTFS のストリーム) を開ける (membad プローブの cf.stream) —
                // ホストのファイルシステムへそのまま渡す。DOS のデバイスの名前は create_file が横取りする。
                // ただしコロンが一つで基底か流れの名が空なら INVALID_NAME、二つ以上なら
                // PATH_NOT_FOUND (colonprobe プローブ: `:a`・`ab:` は 0x7b、`::`・`a:b:c` は 3)。
                let colons = stripped.bytes().filter(|byte| *byte == b':').count();
                if colons == 1 && (stripped.starts_with(':') || stripped.ends_with(':')) {
                    return Err(PathError::Guest(WinError::INVALID_NAME));
                }
                if colons >= 2 {
                    return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
                }
                parts.push(stripped.to_owned());
            }
        }
    }
    Ok(HostPath::new(parts))
}

/// 完全な名前 (`GetFullPathNameA` の答え)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FullName {
    /// `C:\` から始まる名前のバイト (終わりの 0 を含めない)。
    pub bytes: Vec<u8>,
    /// 最後の部分の始まりのバイトの位置。名前が区切りで終わるときは無い。
    pub part: Option<usize>,
}

/// 文字を既定の ANSI コードページ `code_page` のバイトにする。
///
/// # 契約
/// - 前: なし
/// - 拒む: そのコードページに無い文字は扱わない
/// - 後: 932 は WideCharToMultiByte(932, WC_NO_BEST_FIT_CHARS) と同じバイト、1252 は ASCII のまま @test(shift_jis_names_decode_like_windows)
pub fn encode_text(text: &str, code_page: CodePage) -> Result<Vec<u8>, PathError> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        match code_page {
            CodePage::Western => out.push(u8::try_from(c).ok().filter(u8::is_ascii).ok_or(PathError::Unsupported("1252 で ASCII 以外の文字"))?),
            CodePage::Japanese => {
                let unit = u16::try_from(u32::from(c)).map_err(|_| PathError::Unsupported("基本多言語面の外の文字"))?;
                match encode(unit, false) {
                    Encoded::One(byte) => out.push(byte),
                    Encoded::Two(lead, trail) => out.extend([lead, trail]),
                    Encoded::Default => return Err(PathError::Unsupported("932 に無い文字")),
                }
            }
        }
    }
    Ok(out)
}

/// `name` の、現在のディレクトリ `current` での完全な名前。
///
/// # 契約
/// - 前: なし
/// - 拒む: `resolve` の拒む名前と、根そのもの (部分の無い道筋) は扱わない
/// - 後: `C:\` に `resolve` の部分を `\` で繋ぎ、名前が区切りで終われば `\` を足したバイト。最後の部分の位置 (区切りで終われば無い)。日本語版 Windows 実機と同じ (guest/sjispath.ja-golden の full.*) @test(the_japanese_host_matches_japanese_windows)
pub fn full_name(name: &[u8], code_page: CodePage, current: &HostPath) -> Result<FullName, PathError> {
    let path = resolve(name, code_page, current)?;
    let Some((last, parents)) = path.parts().split_last() else {
        return Err(PathError::Unsupported("根の完全な名前"));
    };
    let trailing = decode(name, code_page)?.ends_with(['\\', '/']);
    let mut text = String::from("C:\\");
    for parent in parents {
        text.push_str(parent);
        text.push('\\');
    }
    let before = encode_text(&text, code_page)?.len();
    text.push_str(last);
    if trailing {
        text.push('\\');
    }
    Ok(FullName { bytes: encode_text(&text, code_page)?, part: (!trailing).then_some(before) })
}

/// 現在のディレクトリ `current` の名前 (`GetCurrentDirectoryA` の答え)。
///
/// # 契約
/// - 前: なし
/// - 拒む: `code_page` に無い文字は扱わない
/// - 後: 根は `C:\`、他は `C:\` に部分を `\` で繋いだバイト (終わりに区切りを付けない、guest/curdir.golden) @test(sake::curdir curdir::the_default_host_matches_windows)
pub fn current_name(current: &HostPath, code_page: CodePage) -> Result<Vec<u8>, PathError> {
    let text = format!("C:\\{}", current.parts().join("\\"));
    encode_text(&text, code_page)
}

/// FindFirstFileA の名前を分けた結果: 探すディレクトリと、最後の部分の型紙。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    /// 探すディレクトリ。
    pub dir: HostPath,
    /// 最後の部分 (`*` と `?` を含みうる)。
    pub pattern: String,
}

/// FindFirstFileA の名前 `name` を、探すディレクトリと型紙に分ける。
///
/// # 契約
/// - 前: なし
/// - 拒む: 空の名前は PATH_NOT_FOUND、区切りで終わる名前は INVALID_PARAMETER (ゲストへ返す、guest/findfile.golden の empty_pattern・trailing)。ディレクトリの部分は `resolve` と同じ。型紙の `*`・`?` 以外の使えない文字、コロン、点か空白で終わる型紙、`.`・`..` だけの型紙、区切りの無い `C:` の名前は扱わない
/// - 後: 最後の区切りまでを `resolve` で解釈したディレクトリ (区切りが無ければ現在のディレクトリ) と、その後ろの型紙 @test(search_names_split_like_windows)
/// - 失敗: 何も変えない @test(search_names_split_like_windows)
pub fn search(name: &[u8], code_page: CodePage, current: &HostPath) -> Result<Search, PathError> {
    let text = decode(name, code_page)?;
    if text.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    let separator = |c: char| c == '\\' || c == '/';
    let (dir, pattern) = match text.rfind(separator) {
        Some(at) => {
            let (head, tail) = text.split_at(at);
            (resolve_text(&format!("{head}\\"), current)?, tail.get(1..).unwrap_or_default())
        }
        None if text.chars().nth(1) == Some(':') => return Err(PathError::Unsupported("区切りの無いドライブの名前")),
        None => (current.clone(), text.as_str()),
    };
    if pattern.is_empty() {
        return Err(PathError::Guest(WinError::INVALID_PARAMETER));
    }
    // 型紙のコロンは ERROR_INVALID_NAME (guest/pathcases.golden の find.colon)。
    if pattern.contains(':') {
        return Err(PathError::Guest(WinError::INVALID_NAME));
    }
    if pattern.chars().any(|c| c != '*' && c != '?' && forbidden(c)) {
        return Err(PathError::Unsupported("型紙の使えない文字"));
    }
    // 型紙も末尾の点と空白は剥がれる (guest/pathcases.golden の find.dot — pcfile.txt. は
    // pcfile.txt に合う)。
    let pattern = pattern.trim_end_matches(['.', ' ']);
    if pattern.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    Ok(Search { dir, pattern: pattern.to_owned() })
}

/// 型紙の一文字 (Windows の FindFirstFile が NT の型紙へ変えたもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Glob {
    /// 普通の文字 (大文字と小文字を区別しない)。
    Char(char),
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
/// - 前: なし
/// - 後: 各々の文字を変えた型紙 @test(dos_wildcards_match_like_windows)
fn globs(pattern: &str) -> Vec<Glob> {
    if pattern == "*.*" {
        return vec![Glob::Star];
    }
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = Vec::with_capacity(chars.len());
    for (at, c) in chars.iter().enumerate() {
        let next = chars.get(at.saturating_add(1)).copied();
        out.push(match (*c, next) {
            ('?', _) => Glob::DosQm,
            ('.', Some('?' | '*')) => Glob::DosDot,
            ('*', Some('.')) => Glob::DosStar,
            ('*', _) => Glob::Star,
            (other, _) => Glob::Char(other),
        });
    }
    out
}

/// 一文字を大文字にした形 (NTFS の大文字の表の照合)。
///
/// # 契約
/// - 前: なし
/// - 後: 大文字が一文字ならその大文字、他はそのまま @test(dos_wildcards_match_like_windows)
fn upper(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(one), None) => one,
        (Some(_), Some(_)) | (None, _) => c,
    }
}

/// NT の型紙 `globs` が名前 `name` に合うか。
///
/// # 契約
/// - 前: なし
/// - 後: 各々の型紙の文字の決まりで名前の全てに合えば真 @test(dos_wildcards_match_like_windows)
fn glob_matches(globs: &[Glob], name: &[char]) -> bool {
    let Some((first, rest)) = globs.split_first() else { return name.is_empty() };
    match first {
        Glob::Star => (0..=name.len()).any(|at| glob_matches(rest, name.get(at..).unwrap_or_default())),
        Glob::DosStar => {
            let limit = name.iter().rposition(|c| *c == '.').unwrap_or(name.len());
            (0..=limit).any(|at| glob_matches(rest, name.get(at..).unwrap_or_default()))
        }
        Glob::DosQm => match name.split_first() {
            None | Some(('.', _)) => glob_matches(rest, name),
            Some((_, after)) => glob_matches(rest, after),
        },
        Glob::DosDot => match name.split_first() {
            None => glob_matches(rest, name),
            Some(('.', after)) => glob_matches(rest, after),
            Some(_) => false,
        },
        Glob::Char(c) => match name.split_first() {
            Some((got, after)) => upper(*got) == upper(*c) && glob_matches(rest, after),
            None => false,
        },
    }
}

/// FindFirstFileA の型紙 `pattern` が名前 `name` に合うか。
///
/// # 契約
/// - 前: なし
/// - 後: 型紙を NT の型紙にして名前に合えば真 (guest/findfile.golden の all・txt・five・dotted・none) @test(dos_wildcards_match_like_windows)
#[must_use]
pub fn matches(pattern: &str, name: &str) -> bool {
    let name: Vec<char> = name.chars().collect();
    glob_matches(&globs(pattern), &name)
}

/// NTFS の名前の順の鍵 (大文字にした UTF-16 の並び)。
///
/// # 契約
/// - 前: なし
/// - 後: 各々の文字を大文字にした UTF-16 の単位の並び @test(dos_wildcards_match_like_windows)
#[must_use]
pub fn ntfs_order(name: &str) -> Vec<u16> {
    let upper: String = name.chars().map(upper).collect();
    upper.encode_utf16().collect()
}
