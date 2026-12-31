//! スキームの無い (相対の) 並びの書き換え。

use sake_num::{Absent, OrAbsent as _};

use super::text::{Dots, Folding, Style, cut, query_first};

/// `text` はタブと改行を除いた並び、`raw` は頭の空白を除いた呼び出しの並び。
pub(super) fn rewrite(text: &[u8], raw: &[u8], style: Style) -> Vec<u8> {
    if text.starts_with(b"#") {
        return text.to_vec();
    }
    let network = text.starts_with(b"//");
    let mut text = text.to_vec();
    if text.starts_with(b"\\") {
        text = slashed(&text, 1, style);
    }
    if raw.starts_with(b"/\\") {
        text = slashed(&text, 2, style);
    }
    let loose = Dots::new(b"/", Folding::Loose);
    if network {
        let (authority, rest) = cut(text.get(2..).absent_default(Absent::PastEnd), b"/?#");
        let rest = rest.strip_prefix(b"/").absent(Absent::NotFound, rest);
        let (path, tail) = cut(rest, b"?#");
        let body = style.escape(&loose.fold(b"/", path, style), b"\\");
        return [b"//".as_slice(), &style.tail(authority), &body, &style.tail(&query_first(tail, b"//"))].concat();
    }
    let (path, tail) = cut(&text, b"?#");
    let mut out = match path.split_first() {
        None => Vec::new(),
        Some((b'/', after)) => loose.fold(b"/", after, style),
        Some(_) => loose.fold(b"", path, style),
    };
    if let Some((root, after)) = drive_root(path) {
        out = loose.fold(root, after, style);
    }
    if out.is_empty() && !path.is_empty() {
        out.push(b'/');
    }
    if out.starts_with(b"/\\") && style.plain() {
        out = [b"/", out.get(2..).absent_default(Absent::PastEnd)].concat();
    }
    [style.escape(&out, b"\\"), style.tail(&query_first(tail, path))].concat()
}

/// 頭の `at` 字を `/` か `//` にする。`at` の字が `/` で `%XX` にする旗なら `//`。
fn slashed(text: &[u8], at: usize, style: Style) -> Vec<u8> {
    let head: &[u8] = if text.get(at) == Some(&b'/') && style.plain() { b"//" } else { b"/" };
    [head, text.get(at..).absent_default(Absent::PastEnd)].concat()
}

/// `/C:/…` の根と、その後の道。
const fn drive_root(path: &[u8]) -> Option<(&[u8], &[u8])> {
    let length = match path {
        [b'/', letter, b':' | b'|', b'/', ..] if letter.is_ascii_alphabetic() => 4,
        [b'/', letter, b':' | b'|'] if letter.is_ascii_alphabetic() => 3,
        _ => return None,
    };
    path.split_at_checked(length)
}
