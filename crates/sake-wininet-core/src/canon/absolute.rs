//! `スキーム:残り` の書き換え。

use sake_num::{Absent, OrAbsent as _};

use super::text::{Dots, Folding, Style, cut, query_first, single_fragment, trim_end_by, is_blank};
use super::{Family, files};

/// 小文字にした名前 `scheme` と、その後の並び。`trail` は末尾の `.` を残すか。
pub(super) fn rewrite(scheme: &[u8], rest: &[u8], style: Style, trail: bool) -> Vec<u8> {
    let family = Family::of(scheme);
    let head = [scheme, b":"].concat();
    if scheme.len() == 1 {
        let (path, tail) = cut(rest, b"?");
        return [head, style.escape(path, b""), style.tail(tail)].concat();
    }
    match family {
        Family::File => files::scheme(trim_end_by(rest, is_blank), style),
        Family::Opaque => {
            let body = if style.spaces { rest.to_vec() } else { style.escape(rest, b"\\?#") };
            [head, body].concat()
        }
        Family::Convert | Family::Special | Family::Other => {
            let turned = if family == Family::Convert { forward(rest) } else { rest.to_vec() };
            let authority = turned.starts_with(b"//")
                || (family.hierarchical() && matches!(turned.as_slice(), [b'/' | b'\\', b'/' | b'\\', ..]));
            let kind = Kind { family, scheme, style, trail };
            if authority { kind.with_authority(&turned) } else { kind.without_authority(&turned) }
        }
    }
}

/// `?` と `#` の手前の `\` を `/` にする。
fn forward(rest: &[u8]) -> Vec<u8> {
    let (path, tail) = cut(rest, b"?#");
    path.iter().map(|&byte| if byte == b'\\' { b'/' } else { byte }).chain(tail.iter().copied()).collect()
}

/// 1 回の呼び出しのスキーム。
#[derive(Clone, Copy)]
struct Kind<'a> {
    family: Family,
    scheme: &'a [u8],
    style: Style,
    trail: bool,
}

impl Kind<'_> {
    /// `//` の無い形。
    fn without_authority(self, rest: &[u8]) -> Vec<u8> {
        let style = self.style;
        let head = [self.scheme, b":"].concat();
        let (path, tail) = cut(rest, b"?#");
        if self.family.hierarchical() {
            let dots = Dots { trail: self.trail, ..Dots::new(b"/\\", Folding::Opaque) };
            let mut body = dots.fold(b"", path, style);
            let mut tail = tail;
            if matches!(tail, b"?" | b"#") && body.ends_with(b" ") {
                body = trim_end_by(&body, |byte| byte == b' ').to_vec();
                tail = &[];
            }
            let extra: &[u8] = if self.family == Family::Convert { b"" } else { b"\\" };
            return [head, style.escape(&body, extra), style.tail(&single_fragment(tail))].concat();
        }
        let mut path = path.to_vec();
        if path.starts_with(b"/\\") {
            path = match path.get(2) {
                Some(b'\\') if style.plain() => [b"/", path.get(3..).absent_default(Absent::PastEnd)].concat(),
                Some(b'/') if style.plain() => [b"//", path.get(2..).absent_default(Absent::PastEnd)].concat(),
                _ => [b"/", path.get(2..).absent_default(Absent::PastEnd)].concat(),
            };
        }
        let (body, extra): (Vec<u8>, &[u8]) = if let Some(after) = path.strip_prefix(b"/") {
            (Dots::new(b"/", Folding::Loose).fold(b"/", after, style), b"\\")
        } else if path == b"." && !style.keep_dots {
            (Vec::new(), b"\\/")
        } else {
            (path.clone(), b"\\/")
        };
        [head, style.escape(&body, extra), style.tail(&query_first(tail, &path))].concat()
    }

    /// `//ホスト` のある形。
    fn with_authority(self, rest: &[u8]) -> Vec<u8> {
        let style = self.style;
        let special = self.family.hierarchical();
        let (lead, after) = rest.split_at_checked(2).absent(Absent::PastEnd, (rest, &[]));
        let stops: &[u8] = if self.scheme == b"res" { b"/" } else { b"/?#" };
        let (authority, rest) = cut(after, stops);
        let slashed = rest.starts_with(b"/");
        let authority = self.host(authority, rest);
        let head = self.head(lead, &authority, slashed);
        let inner_backslash = authority.get(1..).absent_default(Absent::PastEnd).contains(&b'\\');
        let colon_user = matches!(self.scheme, b"ftp" | b"mk") && authority.contains(&b':');
        let keeps = (!rest.is_empty() || colon_user) && inner_backslash && lead != b"//" && self.scheme != b"res";
        let mut rest = rest.to_vec();
        if !rest.starts_with(b"/") && !keeps {
            if self.scheme == b"res" {
                rest.push(b'/');
            } else {
                rest.insert(0, b'/');
            }
        }
        if self.scheme == b"res" && !rest.starts_with(b"/") {
            return [head, style.escape(&rest, b"")].concat();
        }
        let Some(after) = rest.strip_prefix(b"/") else {
            let tail = if special { single_fragment(&rest) } else { query_first(&rest, &head) };
            return [head, style.tail(&tail)].concat();
        };
        self.path(head, &authority, after)
    }

    /// ホストと利用者の書き方: 名前の小文字化と、既定のポートを省く所。
    fn host(self, authority: &[u8], rest: &[u8]) -> Vec<u8> {
        let web = matches!(self.scheme, b"http" | b"https" | b"ftp");
        let at = authority.iter().rposition(|&byte| byte == b'@').filter(|_| web);
        let (user, mut host) = match at {
            Some(at) => authority.split_at_checked(at.saturating_add(1)).absent(Absent::PastEnd, (&[], authority)),
            None => (&[][..], authority),
        };
        let mut authority = authority;
        if self.family.hierarchical() && rest.is_empty() {
            authority = trim_end_by(authority, is_blank);
            host = trim_end_by(host, is_blank);
        }
        let plain_names = matches!(self.scheme, b"res" | b"wais" | b"local" | b"mk" | b"search-ms");
        if !self.family.hierarchical() || authority.is_empty() || plain_names {
            return [user, host].concat();
        }
        let (name, more) = cut(host, b"\\");
        let (label, port) = cut(name, b":");
        let mut name = [label.to_ascii_lowercase().as_slice(), port].concat();
        if let Some(colon) = name.iter().rposition(|&byte| byte == b':') {
            let port = name.get(colon.saturating_add(1)..).absent_default(Absent::PastEnd);
            if port.iter().all(u8::is_ascii_digit) && default_port(self.scheme) == Some(port) {
                name.truncate(colon);
            }
        }
        [user, &name, more].concat()
    }

    /// `スキーム://ホスト` の所。
    fn head(self, lead: &[u8], authority: &[u8], slashed: bool) -> Vec<u8> {
        let style = self.style;
        let start = [self.scheme, b":"].concat();
        let written = match (self.family, self.scheme) {
            (_, b"res") => style.escape(&[lead, authority].concat(), b"\\"),
            (_, b"ftp") => {
                let extra: &[u8] = if lead == b"//" || !slashed { b"" } else { b"\\" };
                [style.escape(lead, b"\\"), style.escape(authority, extra)].concat()
            }
            (Family::Convert, _) => [lead, &style.escape(authority, b"")].concat(),
            (Family::Special, _) => [style.escape(lead, b"\\"), style.escape(authority, b"\\")].concat(),
            (Family::Opaque | Family::File | Family::Other, _) => [lead, &style.tail(authority)].concat(),
        };
        [start, written].concat()
    }

    /// ホストの後の `/` に続く道と付け足し。
    fn path(self, head: Vec<u8>, authority: &[u8], after: &[u8]) -> Vec<u8> {
        let style = self.style;
        let special = self.family.hierarchical();
        let convert = self.family == Family::Convert;
        let (path, mut tail) = cut(after, b"?#");
        let trimmed_host = trim_end_by(authority, |byte| byte == b'\\');
        let folding = if matches!(self.scheme, b"ftp" | b"mk" | b"res") && trimmed_host.contains(&b'\\') {
            Folding::Backslashed
        } else if special {
            Folding::Rooted
        } else {
            Folding::Loose
        };
        let separators: &[u8] = if special { b"/\\" } else { b"/" };
        let back: &[u8] = if !convert && style.plain() { b"/" } else { separators };
        let dots = Dots { separators, back, folding, trail: self.trail };
        let mut body = dots.fold(b"/", path, style);
        if special && tail.is_empty() {
            body = trim_end_by(&body, |byte| byte == b' ').to_vec();
        }
        if special && matches!(tail, b"?" | b"#") && body.ends_with(b" ") {
            body = trim_end_by(&body, |byte| byte == b' ').to_vec();
            tail = &[];
        }
        let extra: &[u8] = if convert { b"" } else { b"\\" };
        let tail = if special { single_fragment(tail) } else { query_first(tail, &head) };
        [head, style.escape(&body, extra), style.tail(&tail)].concat()
    }
}

/// 省くポート。
const fn default_port(scheme: &[u8]) -> Option<&'static [u8]> {
    match scheme {
        b"http" => Some(b"80"),
        b"https" => Some(b"443"),
        b"ftp" => Some(b"21"),
        b"gopher" => Some(b"70"),
        _ => None,
    }
}
