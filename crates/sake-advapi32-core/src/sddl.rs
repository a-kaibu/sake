//! SDDL の文字列を自己相対の記述子にする。
//!
//! 文字列は `O:`・`G:`・`D:`・`S:` の組で、順は問わず一度ずつ。`O:` と `G:` は SID、`D:` と `S:` は旗と項目
//! `(種類;旗;権利;対象の型;受け継ぐ型;SID)` の並び。記述子は頭、システムの一覧、許可の一覧、所有者、組の順に置く。
//!
//! 受け付ける形、値、失敗の番号は Windows 実機 (guest/sddlconv.golden・x64sddlconv.golden) のとおり。実機で測っていない形は
//! [`Failure::Unmeasured`] にして、呼び手が名前を付けて止める。

pub mod ace;
pub mod calls;
#[cfg(test)]
mod tests;
mod value;

use sake_winapi::error::WinError;

use self::ace::{Acl, Kind};
use crate::descriptor::{Head, REVISION};
use crate::sid::text::{Parsed, parse};

/// 記述子の制御の旗: 自己相対。
const SELF_RELATIVE: u16 = 0x8000;
/// 頭の大きさ。
const HEAD: usize = 20;

/// 変換できない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Windows が返す番号。
    Windows(WinError),
    /// 実機で測っていない形。
    Unmeasured,
}

/// `unit` が ASCII の `wanted` か。
fn is(unit: Option<&u16>, wanted: u8) -> bool {
    unit == Some(&u16::from(wanted))
}

/// 読み進める位置を持つ文字の列。
pub(crate) struct Cursor<'a> {
    rest: &'a [u16],
}

impl<'a> Cursor<'a> {
    /// 次の単位。
    pub(crate) const fn peek(&self) -> Option<&u16> {
        self.rest.first()
    }

    /// 次の次の単位。
    fn second(&self) -> Option<&u16> {
        self.rest.get(1)
    }

    /// 空白を飛ばす。
    fn skip_spaces(&mut self) {
        while is(self.peek(), b' ') {
            self.advance(1);
        }
    }

    /// `count` 単位進み、その単位を返す。足りなければ残りの全て。
    pub(crate) fn advance(&mut self, count: usize) -> &'a [u16] {
        match self.rest.split_at_checked(count) {
            Some((taken, rest)) => {
                self.rest = rest;
                taken
            }
            None => {
                let all = self.rest;
                self.rest = &[];
                all
            }
        }
    }

    /// 残りが大文字と小文字を区別せず `word` で始まれば進んで真。
    fn eat(&mut self, word: &str) -> bool {
        let mut units = self.rest.iter();
        for byte in word.bytes() {
            let unit = units.next();
            if !is(unit, byte) && !is(unit, byte.to_ascii_lowercase()) {
                return false;
            }
        }
        self.advance(word.len());
        true
    }

    /// 次が `X:` の形の組の始まりか。
    fn at_tag(&self) -> bool {
        self.peek().is_some() && is(self.second(), b':')
    }
}

/// 組の印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tag {
    Owner,
    Group,
    Dacl,
    Sacl,
}

impl Tag {
    fn of(unit: u16) -> Option<Tag> {
        match u8::try_from(unit).ok()? {
            b'O' => Some(Tag::Owner),
            b'G' => Some(Tag::Group),
            b'D' => Some(Tag::Dacl),
            b'S' => Some(Tag::Sacl),
            _ => None,
        }
    }
}

/// 読んだ記述子の中身。
#[derive(Default)]
struct Parts {
    owner: Option<Vec<u8>>,
    group: Option<Vec<u8>>,
    dacl: Option<Acl>,
    sacl: Option<Acl>,
}

/// SID の文字 `units` のバイト。
///
/// # 契約
/// - 後: 空なら ERROR_NONE_MAPPED、SID でなければ ERROR_INVALID_SID @test(recorded_texts_convert_as_windows_does)
pub(crate) fn sid(units: &[u16]) -> Result<Vec<u8>, Failure> {
    if units.is_empty() {
        return Err(Failure::Windows(WinError::NONE_MAPPED));
    }
    match parse(units) {
        Parsed::Sid(bytes) => Ok(bytes),
        Parsed::Refused => Err(Failure::Windows(WinError::INVALID_SID)),
        Parsed::Cleared => Err(Failure::Unmeasured),
    }
}

/// `O:` と `G:` の値の SID の文字を取る。`S-` で始まれば数と `-` の続く所まで、他は 2 文字。
fn sid_token<'a>(cursor: &mut Cursor<'a>) -> &'a [u16] {
    if cursor.peek().is_none() || cursor.at_tag() {
        return &[];
    }
    if !(matches!(cursor.peek(), Some(0x53 | 0x73)) && is(cursor.second(), b'-')) {
        return cursor.advance(2);
    }
    let mut len = 1;
    while let Some(unit) = cursor.rest.get(len) {
        let part = u8::try_from(*unit).is_ok_and(|byte| byte == b'-' || byte.is_ascii_digit());
        if !part {
            break;
        }
        len = len.saturating_add(1);
    }
    cursor.advance(len)
}

/// 文字列を組ごとに読む。
fn parts(text: &[u16]) -> Result<Parts, Failure> {
    let bad = Failure::Windows(WinError::INVALID_PARAMETER);
    let mut parts = Parts::default();
    let mut cursor = Cursor { rest: text };
    cursor.skip_spaces();
    while cursor.peek().is_some() {
        let tag = cursor.peek().copied().and_then(Tag::of);
        let Some(tag) = tag.filter(|_| cursor.at_tag()) else {
            return Err(bad);
        };
        cursor.advance(2);
        let seen = match tag {
            Tag::Owner => parts.owner.replace(sid(sid_token(&mut cursor))?).is_some(),
            Tag::Group => parts.group.replace(sid(sid_token(&mut cursor))?).is_some(),
            Tag::Dacl => {
                if parts.dacl.is_some() {
                    return Err(bad);
                }
                parts.dacl = Some(ace::acl(&mut cursor, Kind::Access)?);
                false
            }
            Tag::Sacl => {
                if parts.sacl.is_some() {
                    return Err(bad);
                }
                parts.sacl = Some(ace::acl(&mut cursor, Kind::Audit)?);
                false
            }
        };
        if seen {
            return Err(bad);
        }
        cursor.skip_spaces();
    }
    Ok(parts)
}

/// `bytes` を `out` の後に足し、その頭からの距離を返す。
fn place(out: &mut Vec<u8>, bytes: &[u8]) -> Result<u32, Failure> {
    let at = u32::try_from(out.len()).map_err(|_| Failure::Unmeasured)?;
    out.extend_from_slice(bytes);
    Ok(at)
}

/// SDDL の文字列 `text` の自己相対の記述子。
///
/// # 契約
/// - 後: 記述子のバイトか、Windows の番号か、測っていない形 @test(recorded_texts_convert_as_windows_does)
///
/// # Errors
/// [`Failure`]。
pub fn convert(text: &[u16]) -> Result<Vec<u8>, Failure> {
    let parts = parts(text)?;
    let mut head = Head { revision: REVISION, control: SELF_RELATIVE, ..Head::EMPTY };
    let mut out = vec![0; HEAD];
    for (acl, system) in [(&parts.sacl, true), (&parts.dacl, false)] {
        let Some(acl) = acl else { continue };
        head.control |= acl.control(system);
        let at = match acl.bytes()? {
            Some(bytes) => place(&mut out, &bytes)?,
            None => 0,
        };
        if system {
            head.sacl = at;
        } else {
            head.dacl = at;
        }
    }
    if let Some(owner) = &parts.owner {
        head.owner = place(&mut out, owner)?;
    }
    if let Some(group) = &parts.group {
        head.group = place(&mut out, group)?;
    }
    if let Some(start) = out.get_mut(..HEAD) {
        start.copy_from_slice(&head.bytes());
    }
    Ok(out)
}
