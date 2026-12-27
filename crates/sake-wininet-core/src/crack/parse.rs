//! URL を部分に分ける。

use super::{Mode, escape};
use sake_num::{Absent, OrAbsent as _};

/// URL の中の部分。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    /// 始まり (バイト)。
    pub at: usize,
    /// 戻した後のバイトの数。
    pub len: usize,
    /// 戻す前のバイトの数。
    pub raw: usize,
}

/// 分けられない URL。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// ERROR_INTERNET_INVALID_URL。
    Invalid,
    /// ERROR_INTERNET_UNRECOGNIZED_SCHEME。
    Unrecognized,
}

/// 分けた結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// その場で戻した後の URL。長さは受けた URL と同じ。分けられないときも、そこまでに戻した分は書き換わる。
    pub work: Vec<u8>,
    /// 部分。
    pub parts: Result<Cracked, Refusal>,
}

/// 分けた URL の部分。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cracked {
    /// INTERNET_SCHEME。
    pub scheme_id: i32,
    /// ポート。
    pub port: u16,
    /// スキーム。
    pub scheme: Piece,
    /// ホスト。無ければ `None`。
    pub host: Option<Piece>,
    /// 利用者。
    pub user: Option<Piece>,
    /// 合言葉。
    pub pass: Option<Piece>,
    /// 道。
    pub path: Piece,
    /// `?` か `#` から先。付け足しを別に求められ、それがあるときだけ。
    pub extra: Option<Piece>,
    /// `file:` のとき、バッファの道の元になる並び (`//` の後)。
    pub file: Option<Vec<u8>>,
}

/// スキームの名前の後の書き方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// `//` とその後が要る。
    Slashed,
    /// `//` の無いホスト。
    Bare,
    /// `//` があればホスト、無ければ道。
    Either,
}

/// 名前の付いたスキームの番号、書き方、決まったポート。
const SCHEMES: [(&str, i32, Form, u16); 11] = [
    ("ftp", 1, Form::Slashed, 21),
    ("gopher", 2, Form::Slashed, 0),
    ("http", 3, Form::Slashed, 80),
    ("https", 4, Form::Slashed, 443),
    ("file", 5, Form::Slashed, 0),
    ("news", 6, Form::Either, 0),
    ("mailto", 7, Form::Bare, 0),
    ("socks", 8, Form::Bare, 0),
    ("javascript", 9, Form::Bare, 0),
    ("vbscript", 10, Form::Bare, 0),
    ("res", 11, Form::Slashed, 0),
];

/// `file:` の番号。
const FILE: i32 = 5;
/// 空のホストを受けないスキームの番号 (ftp・http・https)。
const NEEDS_HOST: [i32; 3] = [1, 3, 4];

/// `url` の `from` 以上で最初に `stops` のどれかがある位置。無ければ終わり。
fn until(url: &[u8], from: usize, stops: &[u8]) -> usize {
    let found = url.get(from..).and_then(|rest| rest.iter().position(|c| stops.contains(c)));
    match found {
        Some(at) => from.wrapping_add(at),
        None => url.len(),
    }
}

/// `url[from..to]`。
fn span(url: &[u8], from: usize, to: usize) -> &[u8] {
    url.get(from..to).absent(Absent::PastEnd, &[])
}

/// 部分 `[from, to)` をその場で戻す。
fn decode(work: &mut [u8], from: usize, to: usize) -> Result<Piece, Refusal> {
    let out = escape::strict(span(work, from, to)).ok_or(Refusal::Invalid)?;
    for (place, byte) in work.iter_mut().skip(from).zip(&out) {
        *place = *byte;
    }
    Ok(Piece { at: from, len: out.len(), raw: to.wrapping_sub(from) })
}

/// ポートの並び。空なら決まった値。
fn port(digits: &[u8], default: u16) -> Result<u16, Refusal> {
    if digits.is_empty() {
        return Ok(default);
    }
    let mut value: u16 = 0;
    for &c in digits {
        let digit = char::from(c).to_digit(10).and_then(|d| u16::try_from(d).ok()).ok_or(Refusal::Invalid)?;
        value = value.checked_mul(10).and_then(|v| v.checked_add(digit)).ok_or(Refusal::Invalid)?;
    }
    Ok(value)
}

/// 権限部 `[from, to)` を利用者・合言葉・ホスト・ポートに分ける。
fn authority(work: &mut [u8], cracked: &mut Cracked, from: usize, to: usize, default: u16) -> Result<(), Refusal> {
    let at = until(span(work, 0, to), from, b"@");
    let host_from = if at < to { userinfo(work, cracked, from, at)? } else { from };
    let (host_to, port_from) = host_port(span(work, 0, to), host_from)?;
    let host = decode(work, host_from, host_to)?;
    // ポートの前の空のホストは無いのと同じ
    cracked.host = (host.len > 0 || port_from == host_to).then_some(host);
    let number = decode(work, port_from, to)?;
    cracked.port = port(span(work, number.at, number.at.wrapping_add(number.len)), default)?;
    Ok(())
}

/// 利用者と合言葉 `[from, at)` (`at` は `@`)。ホストの始まりを返す。
fn userinfo(work: &mut [u8], cracked: &mut Cracked, from: usize, at: usize) -> Result<usize, Refusal> {
    let colon = until(span(work, 0, at), from, b":");
    if colon < at {
        let pass_from = colon.wrapping_add(1);
        if span(work, pass_from, at).contains(&b':') {
            return Err(Refusal::Invalid);
        }
        if colon > from {
            cracked.user = Some(decode(work, from, colon)?);
        }
        cracked.pass = Some(decode(work, pass_from, at)?);
    } else {
        cracked.user = Some(decode(work, from, at)?);
    }
    Ok(at.wrapping_add(1))
}

/// `[from, 終わり)` のホストの終わりと、ポートの始まり。
fn host_port(text: &[u8], from: usize) -> Result<(usize, usize), Refusal> {
    let to = text.len();
    if span(text, from, to).first() != Some(&b'[') {
        let colon = until(text, from, b":");
        // 二つ目の `:` のあるホストは、戻す前に拒む
        if span(text, colon.wrapping_add(1), to).contains(&b':') {
            return Err(Refusal::Invalid);
        }
        return Ok((colon, to.min(colon.wrapping_add(1))));
    }
    let close = until(text, from, b"]");
    if close >= to {
        return Err(Refusal::Invalid);
    }
    let after = close.wrapping_add(1);
    if after >= to {
        return Ok((after, to));
    }
    if span(text, after, to).first() == Some(&b':') { Ok((after, after.wrapping_add(1))) } else { Err(Refusal::Invalid) }
}

/// 道と付け足し `[from, 終わり)` を分ける。
fn tail(work: &mut [u8], cracked: &mut Cracked, from: usize, mode: Mode, extra_wanted: bool) -> Result<(), Refusal> {
    let raw = work.len().wrapping_sub(from);
    let mut end = work.len();
    if mode == Mode::Escape {
        let out = escape::lenient(span(work, from, end));
        if out.contains(&0) {
            return Err(Refusal::Invalid);
        }
        for (place, byte) in work.iter_mut().skip(from).zip(&out) {
            *place = *byte;
        }
        end = from.wrapping_add(out.len());
    }
    let mark = until(span(work, 0, end), from, b"?#");
    let split = if extra_wanted && mark < end { mark } else { end };
    let len = split.wrapping_sub(from);
    cracked.path = Piece { at: from, len, raw: len };
    if split < end {
        let rest = end.wrapping_sub(split);
        cracked.extra = Some(Piece { at: split, len: rest, raw: rest });
    }
    if cracked.scheme_id == FILE {
        cracked.file = Some(span(work, from, from.wrapping_add(raw)).to_vec());
    }
    Ok(())
}

/// `url` を分ける。`extra_wanted` は、付け足しを道と別に求められているか。
///
/// # 契約
/// - 後: 部分はどれも `url` の中にある @test(pieces_stay_inside_the_url) @test(sake::guests crackurl::the_default_host_matches_windows)
#[must_use]
pub fn crack(url: &[u8], mode: Mode, extra_wanted: bool) -> Parsed {
    let mut work = url.to_vec();
    let parts = parted(&mut work, mode, extra_wanted);
    Parsed { work, parts }
}

/// スキームの番号、書き方、決まったポート。
fn scheme_of(name: &[u8]) -> (i32, Form, u16) {
    for (word, id, form, default) in SCHEMES {
        if name.eq_ignore_ascii_case(word.as_bytes()) {
            return (id, form, default);
        }
    }
    if name.is_empty() { (0, Form::Bare, 0) } else { (-1, Form::Either, 0) }
}

/// [`crack`] の中身。`work` はその場で戻した URL になる。
fn parted(work: &mut [u8], mode: Mode, extra_wanted: bool) -> Result<Cracked, Refusal> {
    let colon = work.iter().position(|&c| c == b':').ok_or(Refusal::Unrecognized)?;
    let name = span(work, 0, colon);
    let (scheme_id, form, default) = scheme_of(name);
    let mut cracked = Cracked {
        scheme_id,
        port: default,
        scheme: Piece { at: 0, len: colon, raw: colon },
        host: None,
        user: None,
        pass: None,
        path: Piece { at: 0, len: 0, raw: 0 },
        extra: None,
        file: None,
    };
    let after = colon.wrapping_add(1);
    let rest = span(work, after, work.len());
    let slashes = rest.starts_with(b"//") && rest.len() > 2;
    let bare_slashes = rest == b"//";
    let start = match form {
        Form::Slashed if !slashes => return Err(Refusal::Unrecognized),
        Form::Slashed => Some(after.wrapping_add(2)),
        Form::Bare if slashes => return Err(Refusal::Unrecognized),
        Form::Bare => (!bare_slashes).then_some(after),
        Form::Either => slashes.then(|| after.wrapping_add(2)),
    };
    if form == Form::Bare && bare_slashes {
        cracked.host = Some(Piece { at: after, len: 0, raw: 0 });
    }
    let from = match start {
        Some(from) if scheme_id == FILE => from,
        Some(from) => {
            let to = until(work, from, b"/?#");
            authority(work, &mut cracked, from, to, default)?;
            let empty = cracked.host.is_none_or(|host| host.len == 0);
            if empty && NEEDS_HOST.contains(&scheme_id) {
                return Err(Refusal::Invalid);
            }
            to
        }
        None => after,
    };
    tail(work, &mut cracked, from, mode, extra_wanted)?;
    Ok(cracked)
}
