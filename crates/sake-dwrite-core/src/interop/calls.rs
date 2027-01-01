//! IDWriteGdiInterop の LOGFONT との行き来の方法。
//!
//! 参照の数え方と引数の扱いは CI の Windows Server で測った (docs/measured/dwrite.md の「GDI との行き来」)。

use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{chosen, logfont};
use crate::cases::DwriteCase;
use crate::collections;
use crate::fonts::{Collections, Look};
use sake_font::sysface::FontFile;

const S_OK: u32 = 0;
const E_INVALIDARG: u32 = 0x8007_0057;
const DWRITE_E_NOFONT: u32 = 0x8898_5002;

/// LOGFONTW の大きさと、欄の位置。
const LOGFONT: usize = 92;
const WEIGHT: usize = 16;
const ITALIC: usize = 20;
const CHARSET: usize = 23;
const OUT_PRECISION: usize = 24;
const FACE: usize = 28;
/// lfCharSet と lfOutPrecision の、どの書体でも同じ値 (DEFAULT_CHARSET と OUT_OUTLINE_PRECIS)。
const DEFAULT_CHARSET: u8 = 1;
const OUT_OUTLINE_PRECIS: u8 = 8;

/// オブジェクトの表の、GDI との行き来の引き方。
pub trait Table: collections::Table {
    /// ポインタ `this` の GDI との行き来の工場。
    fn interop(&self, this: ComObject) -> Option<u32>;
}

/// 方法が借りるもの。
pub struct Interop<'a> {
    /// オブジェクトの表。
    pub table: &'a dyn Table,
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
    /// 機械の ANSI コードページの書体の集まり。
    pub machine: &'static Collections,
    /// 機械のフォントのファイル。
    pub files: &'a [FontFile],
}

impl Interop<'_> {
    pub(super) fn factory(&self, this: ComObject) -> Result<u32, Halt> {
        self.table.interop(this).ok_or(Halt::Refused(DwriteCase::NotObject.into()))
    }
}

/// 工場のシステムの集まりの書体 `look` を新しく渡してもらう頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Made {
    /// 工場。
    pub factory: u32,
    /// 書体を引く集まり。`None` は工場のシステムの集まり。
    pub collection: Option<u32>,
    /// 書体。
    pub look: Look,
}

impl Ask for Made {
    /// 書体のポインタ。
    type Reply = u32;
}

/// LOGFONTW `log` の名前と太さと傾きの書体を、集まり `collection` から渡してもらう。出力先はまず NULL。
pub(super) fn asked(interop: &mut Interop<'_>, factory: u32, collection: Option<u32>, (log, out): (Va, WordOut)) -> Result<Step<Made, WordOut>, Halt> {
    interop.guest.write(out.at(), &out.encoded(0))?;
    if log.get() == 0 {
        return Ok(Step::Done(Answer::new(E_INVALIDARG)));
    }
    let log: [u8; LOGFONT] = interop.guest.read(log)?;
    let (_, face) = log.split_at(FACE);
    let (units, _) = face.as_chunks::<2>();
    let name: Vec<u16> = units.iter().map(|unit| u16::from_le_bytes(*unit)).take_while(|&unit| unit != 0).collect();
    let [a, b, c, d] = [log[WEIGHT], log[WEIGHT + 1], log[WEIGHT + 2], log[WEIGHT + 3]];
    Ok(match chosen(interop.machine, &name, i32::from_le_bytes([a, b, c, d]), log[ITALIC] != 0) {
        Some(look) => Step::Ask(Made { factory, collection, look }, out),
        None => Step::Done(Answer::new(DWRITE_E_NOFONT)),
    })
}

/// IDWriteGdiInterop::CreateFontFromLOGFONT。
pub struct CreateFontFromLogfont;

impl Operation for CreateFontFromLogfont {
    type Args = (ComObject, Va, WordOut);
    type State<'a> = Interop<'a>;
    type Ask = Made;
    type Next = WordOut;

    fn start(mut interop: Interop<'_>, (this, log, out): Self::Args) -> Result<Step<Made, WordOut>, Halt> {
        let factory = interop.factory(this)?;
        asked(&mut interop, factory, None, (log, out))
    }

    fn resume(mut interop: Interop<'_>, out: WordOut, font: u32) -> Result<Step<Made, WordOut>, Halt> {
        interop.guest.write(out.at(), &out.encoded(font))?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}

/// 書体 `look` の LOGFONTW のバイト。
fn encoded(machine: &Collections, look: Look) -> Result<[u8; LOGFONT], Halt> {
    let found = logfont(machine, look).ok_or(Halt::Refused(DwriteCase::StrangeFace.into()))?;
    let mut bytes = [0; LOGFONT];
    for (to, from) in bytes[WEIGHT..].iter_mut().zip(found.weight.to_le_bytes()) {
        *to = from;
    }
    bytes[ITALIC] = found.italic;
    bytes[CHARSET] = DEFAULT_CHARSET;
    bytes[OUT_PRECISION] = OUT_OUTLINE_PRECIS;
    for (to, unit) in bytes[FACE..].as_chunks_mut::<2>().0.iter_mut().zip(found.face.encode_utf16()) {
        *to = unit.to_le_bytes();
    }
    Ok(bytes)
}

/// IDWriteGdiInterop::ConvertFontToLOGFONT。NULL の書体は LOGFONT を 0 にして E_INVALIDARG、システムの書体の印は FALSE。
///
/// # Errors
/// GDI との行き来でないか、書体でないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 書体の LOGFONT を書き、システムの書体の印を TRUE にして S_OK。最後のエラーは変えない @test(tests::a_font_is_written_as_a_logfont) @test(sake::guests dwgdi::the_default_host_matches_windows)
pub fn convert_font(mut interop: Interop<'_>, (this, font, log, system): (ComObject, ComObject, Va, Va)) -> Result<Answer, Halt> {
    interop.factory(this)?;
    if font.0 == 0 {
        interop.guest.write(log, &[0; LOGFONT])?;
        interop.guest.write(system, &[0; 4])?;
        return Ok(Answer::new(E_INVALIDARG));
    }
    let look = interop.table.font(font).ok_or(Halt::Refused(DwriteCase::NotObject.into()))?;
    interop.guest.write(log, &encoded(interop.machine, look)?)?;
    interop.guest.write(system, &1_u32.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}

/// IDWriteGdiInterop::ConvertFontFaceToLOGFONT。NULL の実体は LOGFONT を 0 にして E_INVALIDARG。
///
/// # Errors
/// GDI との行き来でないか、書体の実体でないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 実体の書体の LOGFONT を書いて S_OK。最後のエラーは変えない @test(tests::a_font_is_written_as_a_logfont) @test(sake::guests dwgdi::the_default_host_matches_windows)
pub fn convert_face(mut interop: Interop<'_>, (this, face, log): (ComObject, ComObject, Va)) -> Result<Answer, Halt> {
    interop.factory(this)?;
    if face.0 == 0 {
        interop.guest.write(log, &[0; LOGFONT])?;
        return Ok(Answer::new(E_INVALIDARG));
    }
    let look = interop.table.face(face).ok_or(Halt::Refused(DwriteCase::NotObject.into()))?;
    interop.guest.write(log, &encoded(interop.machine, look)?)?;
    Ok(Answer::new(S_OK))
}

#[cfg(test)]
pub(super) mod tests;
