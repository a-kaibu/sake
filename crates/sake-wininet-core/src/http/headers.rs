//! `HttpAddRequestHeaders`。

use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::strings::{read, read_counted};
use super::{Entry, Header, Hinternet, Node, Wire, case, done, refuse};
use crate::WininetCase;

/// HTTP_ADDREQ_FLAG_ADD_IF_NEW。
pub(super) const ADD_IF_NEW: u32 = 0x1000_0000;
/// HTTP_ADDREQ_FLAG_ADD。
const ADD: u32 = 0x2000_0000;
/// HTTP_ADDREQ_FLAG_COALESCE_WITH_COMMA。
const COMMA: u32 = 0x4000_0000;
/// HTTP_ADDREQ_FLAG_COALESCE_WITH_SEMICOLON。
const SEMICOLON: u32 = 0x0100_0000;
/// HTTP_ADDREQ_FLAG_REPLACE。
const REPLACE: u32 = 0x8000_0000;
/// 長さを渡さない (0 で終わる文字列)。
const TERMINATED: u32 = u32::MAX;

/// 一行を足せない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 名前が無い、区切りが無い、空の値を足す。
    Invalid,
    /// ADD_IF_NEW で名前が在る (ERROR_HTTP_HEADER_ALREADY_EXISTS)。
    Exists,
    /// 空の値で置き換える名前が無い (ERROR_HTTP_HEADER_NOT_FOUND)。
    Missing,
    /// 測っていない。
    Unmeasured,
}

/// 空白かタブか。
const fn blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// 一行を名前と値に分ける。値の前の `:` と空白とタブ、後の空白とタブは除く。
///
/// # 契約
/// - 拒む: `:` が無いか、名前が空なら [`Refusal::Invalid`] @test(lines_split_into_a_name_and_a_value)
/// - 後: 名前と値は前後に空白もタブも持たない
pub fn split(line: &[u8]) -> Result<Header, Refusal> {
    let colon = line.iter().position(|&byte| byte == b':').ok_or(Refusal::Invalid)?;
    let (name, rest) = line.split_at(colon);
    let start = name.iter().position(|&byte| !blank(byte)).absent(Absent::NotFound, name.len());
    let end = name.iter().rposition(|&byte| !blank(byte)).map(|last| last.saturating_add(1)).absent(Absent::NotFound, start);
    let name = name.get(start..end).absent_default(Absent::PastEnd);
    if name.is_empty() {
        return Err(Refusal::Invalid);
    }
    let from = rest.iter().position(|&byte| byte != b':' && !blank(byte)).absent(Absent::NotFound, rest.len());
    let to = rest.iter().rposition(|&byte| !blank(byte)).map(|last| last.saturating_add(1)).absent(Absent::NotFound, from);
    let value = rest.get(from..to).absent_default(Absent::PastEnd);
    Ok(Header { name: name.to_vec(), value: value.to_vec() })
}

/// 一行 `header` を、指定 `flags` の通りに `headers` へ足す。
///
/// # 契約
/// - 後: 他の名前のヘッダーの並びは変わらない @test(adding_keeps_the_other_headers)
pub fn apply(headers: &mut Vec<Header>, header: Header, flags: u32) -> Result<(), Refusal> {
    let found = headers.iter().position(|held| held.name.eq_ignore_ascii_case(&header.name));
    let empty = header.value.is_empty();
    if flags & REPLACE != 0 {
        if flags & ADD_IF_NEW != 0 {
            return Err(if found.is_some() { Refusal::Exists } else { Refusal::Unmeasured });
        }
        match found {
            Some(index) => {
                headers.remove(index);
            }
            None if empty => return Err(Refusal::Missing),
            None => {}
        }
        if !empty {
            headers.push(header);
        }
        return Ok(());
    }
    if empty {
        return Err(if flags & ADD != 0 { Refusal::Invalid } else { Refusal::Unmeasured });
    }
    if flags & ADD_IF_NEW != 0 {
        if found.is_some() {
            return Err(Refusal::Exists);
        }
    } else if flags & (COMMA | SEMICOLON) != 0
        && let Some(held) = found.and_then(|index| headers.get_mut(index))
    {
        held.value.extend_from_slice(if flags & SEMICOLON != 0 { b"; " } else { b", " });
        held.value.extend(header.value);
        return Ok(());
    }
    headers.push(header);
    Ok(())
}

/// `HttpAddRequestHeaders(要求, ヘッダー, 長さ, 指定)`。
///
/// # 契約
/// - 後: 要求でないハンドルは ERROR_INVALID_HANDLE か ERROR_INTERNET_INCORRECT_HANDLE_TYPE。NULL か長さ 0 は ERROR_INVALID_PARAMETER。行は CR と LF で分けて
///   空の行を飛ばし、順に足す。足せない行で止まる (それまでの行は足したまま) @test(adding_keeps_the_other_headers) @test(sake::guests wininethandles::the_default_host_matches_windows)
fn add(mut state: Wire<'_>, (request, text, length, flags): (Hinternet, Va, Number, Flags), strings: Encoding) -> Result<Answer, Halt> {
    match state.handles.get(request.0) {
        None => return Ok(refuse(WinError::INVALID_HANDLE)),
        Some(Entry { node: Node::Request { .. }, .. }) => {}
        Some(_) => return Ok(refuse(WinError::code::<12018>())),
    }
    if text.get() == 0 || length.0 == 0 {
        return Ok(refuse(WinError::INVALID_PARAMETER));
    }
    let text = match length.0 {
        TERMINATED => read(&mut state.guest, text, strings)?.absent_default(Absent::Omitted),
        count => read_counted(&mut state.guest, text, sake_num::host_len(count), strings)?,
    };
    let Some(Entry { node: Node::Request { headers, .. }, .. }) = state.handles.get_mut(request.0) else { return Ok(refuse(WinError::INVALID_HANDLE)) };
    match add_lines(headers, &text, flags.0) {
        Ok(()) => Ok(done()),
        Err(Refusal::Invalid) => Ok(refuse(WinError::INVALID_PARAMETER)),
        Err(Refusal::Exists) => Ok(refuse(WinError::code::<12155>())),
        Err(Refusal::Missing) => Ok(refuse(WinError::code::<12150>())),
        Err(Refusal::Unmeasured) => Err(case(WininetCase::UnmeasuredAdd)),
    }
}

/// CR と LF で分けた行を順に足す。足せない行で止まる。
///
/// # 契約
/// - 後: 他の名前のヘッダーの並びは変わらない @test(adding_keeps_the_other_headers)
pub(super) fn add_lines(headers: &mut Vec<Header>, text: &[u8], flags: u32) -> Result<(), Refusal> {
    for line in text.split(|&byte| matches!(byte, b'\r' | b'\n')) {
        if !line.is_empty() {
            apply(headers, split(line)?, flags)?;
        }
    }
    Ok(())
}

/// `HttpAddRequestHeadersA`。
pub fn add_a(state: Wire<'_>, args: (Hinternet, Va, Number, Flags)) -> Result<Answer, Halt> {
    add(state, args, Encoding::Ansi)
}

/// `HttpAddRequestHeadersW`。
pub fn add_w(state: Wire<'_>, args: (Hinternet, Va, Number, Flags)) -> Result<Answer, Halt> {
    add(state, args, Encoding::Wide)
}
