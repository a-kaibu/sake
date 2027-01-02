//! DC の ICC プロファイルのパス (GetICMProfileA・GetICMProfileW)。

use sake_winapi::args::RecordableDc;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::calls::Colors;
use super::{PROFILES, SRGB_PROFILE};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;

/// ERROR_INSUFFICIENT_BUFFER。
const INSUFFICIENT_BUFFER: WinError = WinError::code::<122>();

/// GetICMProfile の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// DC。
    pub dc: RecordableDc,
    /// 入れ物の文字数の番地。始めは呼ぶ側の大きさ、後は要る大きさ。
    pub size: Va,
    /// 入れ物の番地。
    pub out: Va,
}

/// どの DC でも同じ、sRGB のプロファイルのパスと終わりの 0 を `encoding` の文字で並べる。
fn profile_path(encoding: Encoding) -> Vec<u8> {
    let text = PROFILES.bytes().chain(SRGB_PROFILE.bytes()).chain([0]);
    text.flat_map(|byte| std::iter::once(byte).chain((encoding == Encoding::Wide).then_some(0))).collect()
}

/// 答えの分け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Room {
    /// 入れ物が無いか足りない: 要る大きさだけを知らせる。
    Short,
    /// パスを書く。
    Enough,
    /// W 版の NULL の入れ物に足りる大きさ (Windows は書き込みで落ちる)。
    Faulting,
}

/// `offered` 文字の入れ物 `out` に `needed` 文字のパスが書けるか。
const fn room(encoding: Encoding, out: Va, offered: u32, needed: u32) -> Room {
    match (offered >= needed, out.get() == 0, encoding) {
        (false, _, _) | (true, true, Encoding::Ansi) => Room::Short,
        (true, true, Encoding::Wide) => Room::Faulting,
        (true, false, _) => Room::Enough,
    }
}

/// DC のプロファイルのパスを書く。DC でなければ何も書かず ERROR_INVALID_PARAMETER。
fn get_profile(colors: Colors<'_>, Request { dc, size, out }: Request, encoding: Encoding) -> Result<Answer, Halt> {
    let Colors { spaces, mut guest } = colors;
    if !spaces.has_profile(Hgdi(dc.0)) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let [offered] = refuse_fault(guest.words::<1>(size), Gdi32Case::ProfileSize)?;
    let path = profile_path(encoding);
    let units = PROFILES.len().saturating_add(SRGB_PROFILE.len()).saturating_add(1);
    let needed = u32::try_from(units).map_err(|_| Halt::Refused(Gdi32Case::ProfileSize.into()))?;
    let fitting = room(encoding, out, offered, needed);
    if fitting == Room::Faulting {
        return Err(Halt::Refused(Gdi32Case::ProfileBuffer.into()));
    }
    guest.write_words(size, &[needed])?;
    if fitting == Room::Short {
        return Ok(Answer::fail(INSUFFICIENT_BUFFER, 0));
    }
    guest.write(out, &path)?;
    Ok(Answer::new(1))
}

/// `GetICMProfileA`
///
/// # Errors
///
/// 読めない大きさの番地、書けない番地。
pub fn get_icm_profile_a(colors: Colors<'_>, (dc, size, out): (RecordableDc, Va, Va)) -> Result<Answer, Halt> {
    get_profile(colors, Request { dc, size, out }, Encoding::Ansi)
}

/// `GetICMProfileW`
///
/// # Errors
///
/// [`get_icm_profile_a`] に加えて、NULL の入れ物に足りる大きさを告げたとき。
pub fn get_icm_profile_w(colors: Colors<'_>, (dc, size, out): (RecordableDc, Va, Va)) -> Result<Answer, Halt> {
    get_profile(colors, Request { dc, size, out }, Encoding::Wide)
}
