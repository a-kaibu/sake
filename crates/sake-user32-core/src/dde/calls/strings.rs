//! 文字列ハンドルの関数。文字の形は文字コードの指定で決まり、指定 0 は呼んだ関数の形 (guest/dde3.golden)。

use sake_winapi::encoding::Encoding;
use sake_kernel32_core::atoms::{FIRST_STRING_ATOM, NAME_MAX};
use sake_kernel32_core::codepage::cp932::{self, Invalid};
use sake_kernel32_core::codepage::western::western_unit;
use sake_kernel32_core::codepage::{CodePage, encode_into};
use sake_winapi::args::{Flags, Handle, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{DdeCase, INVALID_PARAMETER, View, refused};

/// CP_WINANSI。
const WIN_ANSI: u32 = 1004;
/// CP_WINUNICODE。
const WIN_UNICODE: u32 = 1200;
/// 読む単位の数 (長すぎる文字列を見分けるために一つ多い)。
const READ_LIMIT: usize = 257;

/// 呼んだ関数の形と、ANSI のコードページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strings {
    /// 呼んだ関数の文字種。
    pub encoding: Encoding,
    /// ANSI のコードページ。
    pub page: CodePage,
}

impl Strings {
    /// 文字コードの指定 `code` の文字種。扱わない指定は `None`。
    #[must_use]
    pub const fn encoding_of(self, code: u32) -> Option<Encoding> {
        match code {
            0 => Some(self.encoding),
            WIN_ANSI => Some(Encoding::Ansi),
            WIN_UNICODE => Some(Encoding::Wide),
            _ => None,
        }
    }

    /// `at` の 0 で終わる文字列。読む単位の数を超えれば `None`。
    fn read(self, guest: &mut Guest<'_>, at: Va, encoding: Encoding) -> Result<Option<Vec<u16>>, Halt> {
        if encoding == Encoding::Wide {
            return guest.wide_string(at, READ_LIMIT);
        }
        let Some(bytes) = guest.c_string(at, READ_LIMIT)? else { return Ok(None) };
        match self.page {
            CodePage::Western => Ok(Some(bytes.iter().map(|&byte| western_unit(byte)).collect())),
            CodePage::Japanese => cp932::decode(&bytes, Invalid::Fail).map(Some).map_err(|_| refused(DdeCase::InvalidText)),
        }
    }
}

/// 文字列ハンドルの番号 `raw` がアトムの番号の範囲なら、その番号。
fn atom_of(raw: u32) -> Option<u16> {
    match u16::try_from(raw) {
        Ok(atom) if atom >= FIRST_STRING_ATOM => Some(atom),
        Ok(_) | Err(_) => None,
    }
}

fn word(length: usize) -> Result<u32, Halt> {
    u32::try_from(length).map_err(|_| refused(DdeCase::QueryBuffer))
}

/// `DdeCreateStringHandle(実体, 文字列, 文字コード)`。空か 255 単位を超える文字列は 0。
///
/// # Errors
///
/// 読めない番地、正しくない文字列、尽きた番号、別のスレッドの実体。
pub fn create(view: View<'_>, strings: Strings, (instance, text, code): (Number, Va, Flags)) -> Result<Answer, Halt> {
    let View { dde, thread, mut guest, .. } = view;
    if !dde.usable(instance.0, thread)? {
        return Ok(Answer::new(0));
    }
    let Some(encoding) = strings.encoding_of(code.0) else {
        dde.invalid(thread);
        return Ok(Answer::new(0));
    };
    let Some(name) = strings.read(&mut guest, text, encoding)? else { return Ok(Answer::new(0)) };
    if name.is_empty() || name.len() > NAME_MAX {
        return Ok(Answer::new(0));
    }
    let atom = dde.strings.add(&name).ok_or_else(|| refused(DdeCase::OutOfStrings))?;
    Ok(Answer::new(u32::from(atom)))
}

/// `DdeQueryString(実体, 文字列ハンドル, 入れ物, 大きさ, 文字コード)`。入れ物に書いた単位の数か、入れ物が NULL なら長さ。NULL の
/// 文字列は、終わりの 0 を書いてそのバイトの数を返す。
///
/// # Errors
///
/// 書けない番地、測っていない入れ物と文字コード、別のスレッドの実体。
pub fn query(view: View<'_>, strings: Strings, (instance, string, out, room, code): (Number, Handle, Va, Number, Flags)) -> Result<Answer, Halt> {
    let View { dde, thread, mut guest, page, metrics } = view;
    if !dde.usable(instance.0, thread)? {
        return Ok(Answer::new(0));
    }
    let Some(encoding) = strings.encoding_of(code.0) else {
        return other_page(View { dde, thread, guest, page, metrics }, strings.encoding, (instance, string, out, room));
    };
    let width = encoding.pick(1, 2);
    let asking = out.get() == 0;
    let room = usize::try_from(room.0).map_err(|_| refused(DdeCase::QueryBuffer))?;
    if string.0 == 0 {
        if asking || room == 0 {
            return Err(refused(DdeCase::QueryBuffer));
        }
        guest.write(out, &vec![0; width])?;
        return Ok(Answer::new(word(width)?));
    }
    let Some(atom) = atom_of(string.0) else {
        if let Some(instance) = dde.instance(instance.0, thread)? {
            instance.error = INVALID_PARAMETER;
        }
        return Ok(Answer::new(0));
    };
    let Some(units) = dde.strings.name(atom) else {
        return if asking { Ok(Answer::new(0)) } else { Err(refused(DdeCase::QueryBuffer)) };
    };
    let encoded: Vec<u8> = if encoding == Encoding::Wide { units.iter().flat_map(|unit| unit.to_le_bytes()).collect() } else { encode_into(units, strings.page, true, b'?', None).bytes.into_vec() };
    let length = if encoding == Encoding::Wide { units.len() } else { encoded.len() };
    if asking {
        return Ok(Answer::new(word(length)?));
    }
    let copied = match room {
        0 => return Err(refused(DdeCase::QueryBuffer)),
        _ if length < room => length,
        1 => return Ok(Answer::new(0)),
        _ => room.saturating_sub(1),
    };
    let mut bytes: Vec<u8> = encoded.iter().copied().take(copied.saturating_mul(width)).collect();
    if encoding == Encoding::Ansi && strings.page == CodePage::Japanese && cp932::decode(&bytes, Invalid::Fail).is_err() {
        return Err(refused(DdeCase::SplitCharacter));
    }
    bytes.extend(core::iter::repeat_n(0, width));
    guest.write(out, &bytes)?;
    Ok(Answer::new(word(copied)?))
}

/// 文字コードの指定がどれでもないときに大きさを問うと返す数 (guest/dde6.golden)。
const UNKNOWN_PAGE_LENGTH: u32 = 513;

/// 0・1004・1200 でない文字コードの DdeQueryString。入れ物の大きさはバイトに直して扱い、UTF-16 を入る分だけ書いて、その
/// バイトの数より一つ多い数を返す (guest/dde3.golden・dde6.golden)。
fn other_page(view: View<'_>, encoding: Encoding, (instance, string, out, room): (Number, Handle, Va, Number)) -> Result<Answer, Halt> {
    let View { dde, thread, mut guest, .. } = view;
    let _checked = dde.instance(instance.0, thread)?;
    let atom = atom_of(string.0).ok_or_else(|| refused(DdeCase::QueryCodePage))?;
    let units = dde.strings.name(atom).ok_or_else(|| refused(DdeCase::QueryCodePage))?;
    if out.get() == 0 {
        return if encoding == Encoding::Wide { Err(refused(DdeCase::QueryCodePage)) } else { Ok(Answer::new(UNKNOWN_PAGE_LENGTH)) };
    }
    let bytes = if encoding == Encoding::Wide { room.0.checked_mul(2) } else { Some(room.0) };
    let bytes = bytes.ok_or_else(|| refused(DdeCase::QueryBuffer))?;
    let fits = usize::try_from(bytes / 2).map_err(|_| refused(DdeCase::QueryBuffer))?;
    let copied = units.len().min(fits.checked_sub(1).ok_or_else(|| refused(DdeCase::QueryBuffer))?);
    let mut written: Vec<u8> = units.iter().take(copied).flat_map(|unit| unit.to_le_bytes()).collect();
    written.extend([0, 0]);
    guest.write(out, &written)?;
    Ok(Answer::new(bytes.saturating_add(1)))
}

/// `DdeFreeStringHandle(実体, 文字列ハンドル)`。NULL と、アトムの番号の範囲の番号は、消えていても TRUE。
///
/// # Errors
///
/// 別のスレッドの実体。
pub fn free(view: View<'_>, (instance, string): (Number, Handle)) -> Result<Answer, Halt> {
    let View { dde, thread, .. } = view;
    if !dde.usable(instance.0, thread)? {
        return Ok(Answer::new(FALSE));
    }
    if string.0 == 0 {
        return Ok(Answer::new(TRUE));
    }
    let Some(atom) = atom_of(string.0) else {
        if let Some(instance) = dde.instance(instance.0, thread)? {
            instance.error = INVALID_PARAMETER;
        }
        return Ok(Answer::new(FALSE));
    };
    // 消えた番号は、表を変えずに TRUE (guest/dde.golden)。
    dde.strings.delete(atom);
    Ok(Answer::new(TRUE))
}

/// `DdeKeepStringHandle(実体, 文字列ハンドル)`。生きている番号の参照の数を増やす。
///
/// # Errors
///
/// アトムでない番号か、別のスレッドの実体。
pub fn keep(view: View<'_>, (instance, string): (Number, Handle)) -> Result<Answer, Halt> {
    let View { dde, thread, .. } = view;
    if !dde.usable(instance.0, thread)? {
        return Ok(Answer::new(FALSE));
    }
    let atom = atom_of(string.0).ok_or_else(|| refused(DdeCase::KeepOther))?;
    let Some(name) = dde.strings.name(atom).map(<[u16]>::to_vec) else { return Ok(Answer::new(FALSE)) };
    dde.strings.add(&name).ok_or_else(|| refused(DdeCase::OutOfStrings))?;
    Ok(Answer::new(TRUE))
}

/// `DdeCmpStringHandles(一つ目, 二つ目)`。番号の大小を -1・0・1 で返す。
///
/// # Errors
///
/// 無い (処理の関数の形をそろえる)。
pub fn compare(_view: View<'_>, (one, other): (Handle, Handle)) -> Result<Answer, Halt> {
    let value = match one.0.cmp(&other.0) {
        core::cmp::Ordering::Less => u32::MAX,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    };
    Ok(Answer::new(value))
}
