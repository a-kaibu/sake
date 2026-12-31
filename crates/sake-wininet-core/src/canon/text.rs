//! 書き換えで使う字の並びの部品: 旗の形、`%XX`、区切り、`.` と `..`。

use sake_num::{Absent, OrAbsent as _};

use super::{ENCODE_PERCENT, ENCODE_SPACES_ONLY, NO_ENCODE, NO_META};

/// 旗で決まる書き換え方。
#[derive(Clone, Copy, Debug)]
pub(super) struct Style {
    /// ICU_NO_ENCODE。
    no_encode: bool,
    /// ICU_ENCODE_SPACES_ONLY。
    pub(super) spaces: bool,
    /// ICU_NO_META。`.` と `..` を残す。
    pub(super) keep_dots: bool,
    /// ICU_ENCODE_PERCENT。
    percent: bool,
}

impl Style {
    /// 旗の値の書き換え方。
    pub(super) const fn of(flags: u32) -> Self {
        Self {
            no_encode: flags & NO_ENCODE != 0,
            spaces: flags & ENCODE_SPACES_ONLY != 0,
            keep_dots: flags & NO_META != 0,
            percent: flags & ENCODE_PERCENT != 0,
        }
    }

    /// ICU_NO_ENCODE が無いか (ICU_ENCODE_SPACES_ONLY は見ない)。
    pub(super) const fn encodes(self) -> bool {
        !self.no_encode
    }

    /// 字を `%XX` にする旗 (ICU_NO_ENCODE・ICU_ENCODE_SPACES_ONLY が無い) か。
    pub(super) const fn plain(self) -> bool {
        !(self.no_encode || self.spaces)
    }

    /// 道を `%XX` にする。`extra` は、この所だけ `%XX` にする字。
    pub(super) fn escape(self, text: &[u8], extra: &[u8]) -> Vec<u8> {
        if self.spaces {
            return spaced(text);
        }
        if self.no_encode {
            return text.to_vec();
        }
        let mut out = Vec::with_capacity(text.len());
        for &byte in text {
            let unsafe_byte = byte <= b' ' || byte >= 0x7f || b"\"<>&[]^`{|}".contains(&byte) || extra.contains(&byte);
            if unsafe_byte || (self.percent && byte == b'%') {
                out.extend_from_slice(&[b'%', hex(byte >> 4), hex(byte & 0xf)]);
            } else {
                out.push(byte);
            }
        }
        out
    }

    /// 付け足し (`?` と `#` から後) の書き方。空白を `%20` にする旗のときだけ変わる。
    pub(super) fn tail(self, text: &[u8]) -> Vec<u8> {
        if self.spaces { spaced(text) } else { text.to_vec() }
    }
}

/// 空白を `%20` にする。
pub(super) fn spaced(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for &byte in text {
        match byte {
            b' ' => out.extend_from_slice(b"%20"),
            _ => out.push(byte),
        }
    }
    out
}

/// 16 進の大文字の数字。
const fn hex(nibble: u8) -> u8 {
    match nibble {
        0..=9 => b'0'.wrapping_add(nibble),
        _ => b'A'.wrapping_add(nibble.wrapping_sub(10)),
    }
}

/// 端で切り落とす字 (空白と制御の字)。
pub(super) const fn is_blank(byte: u8) -> bool {
    byte <= b' '
}

/// 頭の、条件に合う字を除いた並び。
pub(super) fn trim_start_by(text: &[u8], drop: impl Fn(u8) -> bool) -> &[u8] {
    let start = text.iter().position(|&byte| !drop(byte)).absent(Absent::NotFound, text.len());
    text.get(start..).absent_default(Absent::PastEnd)
}

/// 末尾の、条件に合う字を除いた並び。
pub(super) fn trim_end_by(text: &[u8], drop: impl Fn(u8) -> bool) -> &[u8] {
    let end = text.iter().rposition(|&byte| !drop(byte)).map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
    text.get(..end).absent_default(Absent::PastEnd)
}

/// タブと改行を除く。
pub(super) fn without_controls(text: &[u8]) -> Vec<u8> {
    text.iter().copied().filter(|byte| !matches!(byte, b'\t' | b'\r' | b'\n')).collect()
}

/// `スキーム:残り` の形なら、両方。
pub(super) fn scheme_of(text: &[u8]) -> Option<(&[u8], &[u8])> {
    let colon = text.iter().position(|&byte| !(byte.is_ascii_alphanumeric() || b"+.-".contains(&byte)))?;
    let (name, rest) = text.split_at_checked(colon)?;
    let rest = rest.strip_prefix(b":")?;
    (!name.is_empty()).then_some((name, rest))
}

/// `C:` か `C|` で始まるか。
pub(super) const fn leading_drive(text: &[u8]) -> bool {
    matches!(text, [letter, b':' | b'|', ..] if letter.is_ascii_alphabetic())
}

/// 最初の `stops` の字の手前と、そこから後。
pub(super) fn cut<'a>(text: &'a [u8], stops: &[u8]) -> (&'a [u8], &'a [u8]) {
    let at = text.iter().position(|byte| stops.contains(byte)).absent(Absent::NotFound, text.len());
    text.split_at_checked(at).absent(Absent::PastEnd, (text, &[]))
}

/// 区切りの字で分けた部分。
#[derive(Clone, Copy)]
pub(super) struct Segment<'a> {
    /// 区切りの手前の字。
    pub(super) name: &'a [u8],
    /// 区切り (末尾の部分は空)。
    pub(super) separator: &'a [u8],
}

impl Segment<'_> {
    /// `.` か `..` か。
    pub(super) const fn is_dots(self) -> bool {
        matches!(self.name, b"." | b"..")
    }
}

/// `separators` の字で分ける。少なくとも 1 つ (末尾の部分) を返す。
pub(super) fn segments<'a>(path: &'a [u8], separators: &[u8]) -> Vec<Segment<'a>> {
    let mut found = Vec::new();
    let mut rest = path;
    loop {
        let (name, after) = cut(rest, separators);
        let (separator, next) = after.split_at_checked(1).absent(Absent::Empty, (&[], &[]));
        found.push(Segment { name, separator });
        if separator.is_empty() {
            return found;
        }
        rest = next;
    }
}

/// `out` から最後の部分を落とす。末尾の字 (区切り) を除いた手前の区切りの後で切る。
pub(super) fn pop(out: &mut Vec<u8>, separators: &[u8]) {
    out.pop();
    let keep = out.iter().rposition(|byte| separators.contains(byte)).map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
    out.truncate(keep);
}

/// `..` の畳み方。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Folding {
    /// 階層のあるスキーム。根より上へは行かず、先頭が `.` か `..` なら何も畳まない。
    Rooted,
    /// ftp・mk・res で、ホストの中に `\` があるもの。
    Backslashed,
    /// 相対の道と、知らないスキーム。根より上の `..` は残る。
    Loose,
    /// `//` の無い階層のあるスキーム。書いた所まで畳む。
    Opaque,
}

/// 道の畳み方の指定。
#[derive(Clone, Copy)]
pub(super) struct Dots<'a> {
    /// 区切りの字。
    pub(super) separators: &'a [u8],
    /// `..` で戻るときの区切り。
    pub(super) back: &'a [u8],
    /// 畳み方。
    pub(super) folding: Folding,
    /// 末尾の `.` を残すか (空白の前の `.` だった)。
    pub(super) trail: bool,
}

impl<'a> Dots<'a> {
    /// `separators` で分けて戻る畳み方。
    pub(super) const fn new(separators: &'a [u8], folding: Folding) -> Self {
        Self { separators, back: separators, folding, trail: false }
    }

    /// `root` に続けて `path` を書く。
    pub(super) fn fold(self, root: &[u8], path: &[u8], style: Style) -> Vec<u8> {
        let parts = segments(path, self.separators);
        let mut out = root.to_vec();
        if style.keep_dots {
            out.extend_from_slice(path);
            if self.folding == Folding::Loose && parts.last().is_some_and(|part| part.is_dots()) {
                out.push(b'/');
            }
            return out;
        }
        if self.folding == Folding::Rooted && parts.first().is_some_and(|part| part.is_dots()) {
            out.extend_from_slice(path);
            return out;
        }
        let mut previous: &[u8] = &[];
        for (index, part) in parts.iter().enumerate() {
            let last = index.saturating_add(1) == parts.len();
            let after_slash = self.folding == Folding::Backslashed && (index == 0 || previous == b"/");
            previous = part.separator;
            if part.name == b"." && !((self.trail || after_slash) && last) {
                continue;
            }
            if part.name == b".." {
                self.up(&mut out, root.len());
                continue;
            }
            out.extend_from_slice(part.name);
            out.extend_from_slice(part.separator);
        }
        out
    }

    /// `..` を 1 つ畳む。
    fn up(self, out: &mut Vec<u8>, root: usize) {
        match self.folding {
            Folding::Rooted | Folding::Backslashed => {
                if out.len() > root {
                    pop(out, self.back);
                }
            }
            Folding::Opaque => {
                if !out.is_empty() {
                    pop(out, self.back);
                }
            }
            Folding::Loose => {
                let kept = match out.split_last_chunk::<3>() {
                    Some((before, b"../")) => before.last().is_none_or(|byte| self.back.contains(byte)),
                    _ => false,
                };
                if out.len() > root && !kept {
                    pop(out, self.back);
                } else {
                    out.extend_from_slice(b"../");
                }
            }
        }
    }
}

/// `?` の後の `#` を、最初の 1 つを除いて消す (階層のあるスキームの付け足し)。
pub(super) fn single_fragment(tail: &[u8]) -> Vec<u8> {
    if !tail.starts_with(b"?") {
        return tail.to_vec();
    }
    let (query, fragment) = cut(tail, b"#");
    let Some((mark, after)) = fragment.split_first() else { return query.to_vec() };
    let mut out = query.to_vec();
    out.push(*mark);
    for &byte in after {
        if byte != b'#' {
            out.push(byte);
        }
    }
    out
}

/// 道の後の `#..?..` は `?..#..` に入れ替える。
pub(super) fn query_first(tail: &[u8], path: &[u8]) -> Vec<u8> {
    if path.is_empty() || !tail.starts_with(b"#") {
        return tail.to_vec();
    }
    let (fragment, query) = cut(tail, b"?");
    [query, fragment].concat()
}
