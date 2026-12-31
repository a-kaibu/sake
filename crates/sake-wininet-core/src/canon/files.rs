//! ドライブの道、共有の道、`file:` の書き換え。

use sake_num::{Absent, OrAbsent as _};

use super::text::{Segment, Style, cut, leading_drive, pop, segments, spaced, trim_start_by};

/// ドライブ・ホスト・先頭が空の道を書き換える。道と付け足しを返す。
fn path(text: &[u8], style: Style) -> (Vec<u8>, Vec<u8>) {
    let (before, tail) = cut(text, b"?");
    let (start, fragment) = if style.plain() { (before, &[][..]) } else { cut(before, b"#") };
    let turned: Vec<u8> = start
        .iter()
        .map(|&byte| if byte == b'/' { b'\\' } else { byte })
        .chain(fragment.iter().map(|&byte| if byte == b'\\' { b'/' } else { byte }))
        .collect();
    let parts = segments(&turned, b"\\/");
    let mut parts = parts.into_iter();
    let mut out = Vec::new();
    if let Some(first) = parts.next() {
        out.extend_from_slice(first.name);
        out.extend_from_slice(first.separator);
    }
    let root = out.len();
    let mut dotted_end = false;
    for part in parts {
        dotted_end = part.is_dots();
        if part.name == b"." && !style.keep_dots {
            continue;
        }
        if part.name == b".." && !style.keep_dots {
            up(&mut out, root, part);
            continue;
        }
        out.extend_from_slice(part.name);
        out.extend_from_slice(part.separator);
    }
    if style.keep_dots && dotted_end {
        out.push(b'\\');
    }
    (style.escape(&out, b"#"), style.tail(tail))
}

/// 道の `..` を 1 つ畳む。根か `..` の上では残る。
fn up(out: &mut Vec<u8>, root: usize, part: Segment<'_>) {
    let above = out.len() > root
        && out.split_last().is_some_and(|(_, head)| segments(head, b"\\/").last().is_some_and(|last| last.name != b".."));
    if above {
        pop(out, b"\\/");
        return;
    }
    out.extend_from_slice(b"..");
    match part.separator {
        [] => out.push(if out.contains(&b'#') { b'/' } else { b'\\' }),
        separator => out.extend_from_slice(separator),
    }
}

/// `file://` に道と付け足しを続ける。
fn local(head: &[u8], text: &[u8], style: Style) -> Vec<u8> {
    let (body, tail) = path(text, style);
    [head, &body, &tail].concat()
}

/// `C:…` と `C|…`。
pub(super) fn drive(text: &[u8], style: Style) -> Vec<u8> {
    let (letter, rest) = text.split_at_checked(2).absent(Absent::PastEnd, (text, &[]));
    let (body, tail) = path(rest, style);
    let letter = if letter.ends_with(b"|") && style.plain() {
        [b"file://\\".as_slice(), &style.escape(letter, b"")].concat()
    } else {
        [b"file://".as_slice(), letter].concat()
    };
    [letter, body, tail].concat()
}

/// ホストとその後の道。
fn unc(text: &[u8], style: Style) -> Vec<u8> {
    let (before, tail) = cut(text, b"?");
    let (host, rest) = cut(before, b"\\/");
    let marked = host.contains(&b'#');
    let rest: &[u8] = match rest {
        [] if marked => b"/",
        [] => b"\\",
        _ => rest,
    };
    let stand_in: &[u8] = if marked { b"x#" } else { b"x" };
    let (written, _) = path(&[stand_in, rest].concat(), style);
    let mut body = written.get(style.escape(stand_in, b"#").len()..).absent_default(Absent::PastEnd).to_vec();
    if marked && matches!(body.as_slice(), b"\\" | b".\\") {
        body = body.iter().map(|&byte| if byte == b'\\' { b'/' } else { byte }).collect();
    }
    if marked && body == b"\\.\\" {
        body = b"/./".to_vec();
    }
    [b"file://\\\\".as_slice(), &style.tail(host), &body, &style.tail(tail)].concat()
}

/// `\\…` で始まる並び。
pub(super) fn share(text: &[u8], style: Style) -> Vec<u8> {
    let after = text.get(2..).absent_default(Absent::PastEnd);
    if after.starts_with(b"?") {
        return [b"/\\".as_slice(), after].concat();
    }
    let body = trim_start_by(after, |byte| matches!(byte, b'/' | b'\\'));
    if body.is_empty() {
        return b"file://\\".to_vec();
    }
    if body.starts_with(b"?") {
        return [b"file://\\".as_slice(), body].concat();
    }
    if leading_drive(body) {
        return drive(body, style);
    }
    if after.len().saturating_sub(body.len()) >= 3 {
        return local(b"file://", &[b"/", body].concat(), style);
    }
    hosted(body, style)
}

/// `host` から始まる共有の道。`localhost` は自分の機械。
fn hosted(body: &[u8], style: Style) -> Vec<u8> {
    let (host, rest) = cut(body, b"\\/?");
    if host.eq_ignore_ascii_case(b"localhost") {
        let rest = if rest.is_empty() { b"/".as_slice() } else { rest };
        return local(b"file://", rest, style);
    }
    unc(body, style)
}

/// `file:` の後。
pub(super) fn scheme(rest: &[u8], style: Style) -> Vec<u8> {
    let body = trim_start_by(rest, |byte| matches!(byte, b'/' | b'\\'));
    if leading_drive(body) {
        return drive(body, style);
    }
    match rest.len().saturating_sub(body.len()) {
        0 => bare(rest, style),
        1 | 3 => local(b"file://", &[b"/", body].concat(), style),
        _ if body.is_empty() => b"file://\\".to_vec(),
        _ if body.starts_with(b"?") => [b"file://\\".as_slice(), body].concat(),
        _ => hosted(body, style),
    }
}

/// `/` の無い `file:`。
fn bare(rest: &[u8], style: Style) -> Vec<u8> {
    if rest.is_empty() {
        return b"file:".to_vec();
    }
    let query = rest.starts_with(b"?");
    let (body, tail) = if query { (&[][..], rest) } else { cut(rest, b"?") };
    let parts = segments(body, b"/\\");
    let mut out = Vec::new();
    for part in &parts {
        if part.name == b"." && !style.keep_dots {
            continue;
        }
        if part.name == b".." && !style.keep_dots {
            if !out.is_empty() && !out.ends_with(b"..\\") {
                pop(&mut out, b"/\\");
            } else {
                out.extend_from_slice(b"..\\");
            }
            continue;
        }
        out.extend_from_slice(part.name);
        out.extend_from_slice(part.separator);
    }
    if style.keep_dots && parts.last().is_some_and(|part| part.is_dots()) {
        out.push(b'\\');
    }
    if out.is_empty() && !query {
        out.push(if style.plain() { b'\\' } else { b'/' });
    }
    out.extend_from_slice(tail);
    headed(&out, style)
}

/// `/` の無い `file:` の、畳んだ並びの書き方。頭の 2 字の区切りの向きは、頭の字と旗で決まる。
fn headed(out: &[u8], style: Style) -> Vec<u8> {
    let (head, after) = out.split_at_checked(2).absent(Absent::PastEnd, (out, &[]));
    let first = head.first().copied();
    let turn = |from: u8, to: u8| head.iter().map(|&byte| if byte == from { to } else { byte }).collect::<Vec<u8>>();
    let head = if first == Some(b'?') || (style.plain() && first == Some(b'\\')) {
        head.to_vec()
    } else if (first == Some(b'#') && style.plain()) || (first == Some(b' ') && style.encodes()) {
        turn(b'/', b'\\')
    } else {
        turn(b'\\', b'/')
    };
    let (middle, query) = cut(after, b"?");
    let (start, fragment) = cut(middle, b"#");
    let start: Vec<u8> = start.iter().map(|&byte| if byte == b'/' { b'\\' } else { byte }).collect();
    let fragment: Vec<u8> =
        if head.contains(&b'?') { fragment.to_vec() } else { fragment.iter().map(|&byte| if byte == b'\\' { b'/' } else { byte }).collect() };
    let whole = [head, start, fragment].concat();
    if style.spaces {
        return [b"file:".as_slice(), &spaced(&whole), &spaced(query)].concat();
    }
    if style.plain() {
        let prefix: &[u8] = if whole.starts_with(b"\\") { b"file://" } else { b"file:" };
        let extra: &[u8] = if whole.starts_with(b"?") { b"" } else { b"#" };
        return [prefix, &style.escape(&whole, extra), query].concat();
    }
    [b"file:".as_slice(), &whole, query].concat()
}
